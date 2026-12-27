//! Hooks into the running game.
//!
//! The game reaches its servers through PlayFab's `MakeApiCall`. That function is replaced
//! here: a request is put into a queue and answered on the next frame by the backend in this
//! DLL, through the very function that would have received the server's response. No network,
//! no local server.
//!
//! All addresses belong to one build of `GameAssembly.dll`. Nothing is touched unless the
//! file is that build and every function starts with the expected bytes.

mod addresses;

use crate::backend::{Backend, error_reply};
use crate::log;
use crate::paths::wide;
use crate::versus::MAX_STARTS_SMALL;
use addresses::*;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
    VirtualAlloc, VirtualProtect,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// A managed object. Only ever handled through pointers.
type Object = c_void;

// Managed exceptions are C++ exceptions. "C-unwind" lets them pass through our functions.
type ApiCall = unsafe extern "C-unwind" fn(*mut Object, *mut Object, *const c_void);
type Update = unsafe extern "C-unwind" fn(*mut Object, *const c_void);
type Flag = unsafe extern "C-unwind" fn(*mut Object, *const c_void) -> bool;
type SetText = unsafe extern "C-unwind" fn(*mut Object, *mut Object, *const c_void);
/// Static functions of the game get an empty object first.
type Count = unsafe extern "C-unwind" fn(*mut Object, *const c_void) -> i32;
type SetCount = unsafe extern "C-unwind" fn(*mut Object, i32, bool, *const c_void);
type OnEvent = unsafe extern "C-unwind" fn(*mut Object, *mut Object, *const c_void);
type AddCell = unsafe extern "C-unwind" fn(*mut Object, i32, *const c_void);
type OnResponse = unsafe extern "C-unwind" fn(*mut Object, *mut Object, *mut Object, *const c_void);

/// Whole instructions at the start of `PlayFabHttp.Update` that work from any address. It
/// happens to be the same number for `OnPlayButtonClick` and `set_spriteName`.
const PROLOGUE: usize = 15;
const JUMP: usize = 14;

struct Il2cpp {
    string_new_utf16: unsafe extern "C-unwind" fn(*const u16, i32) -> *mut Object,
    gchandle_new: unsafe extern "C-unwind" fn(*mut Object, i32) -> u32,
    gchandle_get_target: unsafe extern "C-unwind" fn(u32) -> *mut Object,
    gchandle_free: unsafe extern "C-unwind" fn(u32),
    original_update: Update,
    on_response: OnResponse,
    original_play_click: Update,
    is_enabled: Flag,
    original_set_sprite: SetText,
    number_of_players: Count,
    set_players: SetCount,
    update_room: Update,
}

static API: OnceLock<Il2cpp> = OnceLock::new();
static BACKEND: OnceLock<Mutex<Backend>> = OnceLock::new();
/// Garbage collector handles of the requests waiting for an answer, and when to give it.
static QUEUE: Mutex<VecDeque<(u32, Instant)>> = Mutex::new(VecDeque::new());
static QUEUED: AtomicUsize = AtomicUsize::new(0);
/// The FIND MATCH button while it is disabled, its picture, and the handle that keeps both
/// alive, so that these addresses cannot come to mean something else.
static GREY_BUTTON: AtomicUsize = AtomicUsize::new(0);
static GREY_SPRITE: AtomicUsize = AtomicUsize::new(0);
static GREY_HANDLE: AtomicUsize = AtomicUsize::new(0);

/// Cell where player one begins in the level that is about to start, or -1.
static MAIN_START: AtomicI32 = AtomicI32::new(-1);

pub fn set_main_start(cell: Option<usize>) {
    MAIN_START.store(cell.map_or(-1, |c| c as i32), Ordering::Release);
}

pub fn set_backend(b: Backend) {
    let _ = BACKEND.set(Mutex::new(b));
}

/// The game freezes the picture after the last knockout and shows the winners as soon as the
/// server has answered. In recordings of the original this took a little over a second;
/// answering at once would cut the end of the match short.
const MATCH_END_DELAY: Duration = Duration::from_millis(1200);

fn is_match_end(payload: &[u8]) -> bool {
    let name = b"\"EndOfflineMatch\"";
    payload.windows(name.len()).any(|w| w == name)
}

// ------------------------------------------------------------------------- detours

unsafe extern "C-unwind" fn make_api_call(
    _this: *mut Object,
    container: *mut Object,
    _method: *const c_void,
) {
    let Some(api) = API.get() else { return };
    if container.is_null() {
        return;
    }
    let mut due = Instant::now();
    if is_match_end(&unsafe { read_bytes(field(container, CONTAINER_PAYLOAD)) }) {
        due += MATCH_END_DELAY;
    }
    let handle = unsafe { (api.gchandle_new)(container, 0) };
    QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push_back((handle, due));
    QUEUED.fetch_add(1, Ordering::Release);
}

unsafe extern "C-unwind" fn update(this: *mut Object, method: *const c_void) {
    let Some(api) = API.get() else { return };
    unsafe { (api.original_update)(this, method) };
    // Requests made by the callbacks below are answered in the next frame.
    for _ in 0..QUEUED.load(Ordering::Acquire) {
        let next = {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let ready = queue.iter().position(|(_, due)| *due <= now);
            ready.and_then(|i| queue.remove(i))
        };
        let Some((handle, _)) = next else { return };
        QUEUED.fetch_sub(1, Ordering::AcqRel);
        unsafe { answer(api, handle) };
    }
}

/// The Play menu opens. The game disables FIND MATCH there, as there are no servers.
unsafe extern "C-unwind" fn play_click(this: *mut Object, method: *const c_void) {
    let Some(api) = API.get() else { return };
    unsafe {
        (api.original_play_click)(this, method);
        let button = field(this, PAGE_FIND_MATCH) as *mut Object;
        if button.is_null() || (api.is_enabled)(button, std::ptr::null()) {
            return;
        }
        let sprite = field(button, BUTTON_SPRITE) as *mut Object;
        if sprite.is_null() {
            return;
        }
        let old = GREY_HANDLE.swap((api.gchandle_new)(button, 0) as usize, Ordering::AcqRel);
        GREY_BUTTON.store(button as usize, Ordering::Release);
        GREY_SPRITE.store(sprite as usize, Ordering::Release);
        if old != 0 {
            (api.gchandle_free)(old as u32);
        }
        set_sprite(
            sprite,
            field(button, BUTTON_DISABLED_NAME) as *mut Object,
            std::ptr::null(),
        );
    }
}

/// In the game's menu, the other buttons of the Play menu change the picture of FIND MATCH
/// instead of their own, so it would turn blue whenever one of them is highlighted.
unsafe extern "C-unwind" fn set_sprite(
    this: *mut Object,
    name: *mut Object,
    method: *const c_void,
) {
    let Some(api) = API.get() else { return };
    let grey = !this.is_null() && this as usize == GREY_SPRITE.load(Ordering::Acquire);
    unsafe {
        let name = if grey {
            field(
                GREY_BUTTON.load(Ordering::Acquire) as *mut Object,
                BUTTON_DISABLED_NAME,
            ) as *mut Object
        } else {
            name
        };
        (api.original_set_sprite)(this, name, method)
    }
}

/// Adds a start to the list of the map, as the game does. The game goes through the level
/// from the top left, gives the first start to player one, and in timed levels sends everyone
/// back to it. So the level's own start has to come first, before those added for friends.
unsafe extern "C-unwind" fn create_spawn_point(
    this: *mut Object,
    cell: i32,
    _method: *const c_void,
) {
    if this.is_null() {
        return;
    }
    unsafe {
        let list = field(this, MAP_SPAWNS).cast_mut();
        let count = this.cast::<u8>().add(MAP_SPAWN_COUNT).cast::<i32>();
        if list.is_null() {
            return;
        }
        let n = count.read().max(0) as usize;
        if n >= list.add(ARRAY_LEN).cast::<u32>().read() as usize {
            return;
        }
        let cells = list.add(ARRAY_DATA).cast::<i32>();
        cells.add(n).write(cell);
        count.write(n as i32 + 1);
        if cell == MAIN_START.load(Ordering::Acquire) {
            cells.swap(cells.add(n));
        }
    }
}

/// Somebody joined on the Exhibition page. Small maps have six starts, and the game's menu
/// turns to a large map as soon as more than six players are chosen. It does not look when
/// people join, though, so tell it their number then.
unsafe extern "C-unwind" fn player_joined(
    this: *mut Object,
    _event: *mut Object,
    _method: *const c_void,
) {
    let Some(api) = API.get() else { return };
    let null = std::ptr::null();
    unsafe {
        let players = (api.number_of_players)(std::ptr::null_mut(), null);
        if players > MAX_STARTS_SMALL as i32 {
            (api.set_players)(this, players, true, null); // Also updates the room.
        } else {
            (api.update_room)(this, null);
        }
    }
}

unsafe extern "C-unwind" fn internet_reachability(_method: *const c_void) -> i32 {
    2 // Reachable over the local network
}

unsafe fn answer(api: &Il2cpp, handle: u32) {
    let container = unsafe { (api.gchandle_get_target)(handle) };
    if container.is_null() {
        unsafe { (api.gchandle_free)(handle) };
        return;
    }
    let endpoint = unsafe { read_string(field(container, CONTAINER_ENDPOINT)) };
    let payload = unsafe { read_bytes(field(container, CONTAINER_PAYLOAD)) };
    // No foreign code runs in here, so this can only catch our own mistakes.
    let reply = catch_unwind(AssertUnwindSafe(|| {
        // Only the very first request can get here before the maps have been read.
        BACKEND
            .wait()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .respond(&endpoint, &payload)
    }))
    .unwrap_or_else(|_| error_reply("Internal error in the offline mod"));
    let text: Vec<u16> = reply.encode_utf16().collect();
    unsafe {
        let string = (api.string_new_utf16)(text.as_ptr(), text.len() as i32);
        // `container` stays on this stack, which the garbage collector scans, so the
        // handle can go first. Then nothing leaks even if a callback throws.
        (api.gchandle_free)(handle);
        (api.on_response)(std::ptr::null_mut(), string, container, std::ptr::null());
    }
    std::hint::black_box(container);
}

unsafe fn field(object: *mut Object, offset: usize) -> *const u8 {
    unsafe { object.cast::<u8>().add(offset).cast::<*const u8>().read() }
}

unsafe fn read_string(s: *const u8) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let len = s.add(STRING_LEN).cast::<i32>().read().max(0) as usize;
        String::from_utf16_lossy(std::slice::from_raw_parts(
            s.add(STRING_CHARS).cast::<u16>(),
            len,
        ))
    }
}

unsafe fn read_bytes(a: *const u8) -> Vec<u8> {
    if a.is_null() {
        return Vec::new();
    }
    unsafe {
        let len = a.add(ARRAY_LEN).cast::<u32>().read() as usize;
        std::slice::from_raw_parts(a.add(ARRAY_DATA), len).to_vec()
    }
}

// ------------------------------------------------------------------------- installing

/// Checks that the module at `base` is the known build of the game.
///
/// # Safety
/// `base` has to be the start of a loaded module.
pub unsafe fn verify(base: *const u8) -> Result<(), String> {
    let (stamp, size) = unsafe {
        let pe = base.add(base.add(0x3c).cast::<u32>().read_unaligned() as usize);
        (
            pe.add(8).cast::<u32>().read_unaligned(),
            pe.add(24 + 56).cast::<u32>().read_unaligned(),
        )
    };
    if (stamp, size) != (TIMESTAMP, IMAGE_SIZE) {
        return Err(format!(
            "unknown version of GameAssembly.dll ({stamp:08x}, {size:x})"
        ));
    }
    for t in TARGETS {
        let found = unsafe { std::slice::from_raw_parts(base.add(t.rva), t.bytes.len()) };
        if found != t.bytes {
            return Err(format!("{} looks different: {found:02x?}", t.name));
        }
    }
    Ok(())
}

fn jump_to(target: usize) -> [u8; JUMP] {
    let mut j = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]; // jmp [rip+0]
    j[6..].copy_from_slice(&(target as u64).to_le_bytes());
    j
}

/// Overwrites the start of a function with a jump to `to`.
unsafe fn redirect(at: *mut u8, to: usize) -> Result<(), String> {
    unsafe { patch(at, &jump_to(to)) }
}

/// Overwrites code of the game.
unsafe fn patch(at: *mut u8, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let mut old = 0;
        if VirtualProtect(at.cast(), bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(format!("cannot change the protection of {at:p}"));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        VirtualProtect(at.cast(), bytes.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at.cast(), bytes.len());
    }
    Ok(())
}

/// Copies the start of a function to a new place, followed by a jump to the rest of it.
unsafe fn trampoline(at: *const u8) -> Result<usize, String> {
    unsafe {
        let page = VirtualAlloc(
            std::ptr::null(),
            64,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
        .cast::<u8>();
        if page.is_null() {
            return Err("no memory for the trampoline".into());
        }
        std::ptr::copy_nonoverlapping(at, page, PROLOGUE);
        let rest = jump_to(at as usize + PROLOGUE);
        std::ptr::copy_nonoverlapping(rest.as_ptr(), page.add(PROLOGUE), JUMP);
        let mut old = 0;
        if VirtualProtect(page.cast(), 64, PAGE_EXECUTE_READ, &mut old) == 0 {
            return Err("cannot make the trampoline executable".into());
        }
        FlushInstructionCache(GetCurrentProcess(), page.cast(), 64);
        Ok(page as usize)
    }
}

/// Installs all hooks, or none if anything is not as expected.
///
/// # Safety
/// `base` has to be the start of the loaded `GameAssembly.dll`, before the game has started
/// to use the functions in question.
pub unsafe fn install(base: *mut u8) -> Result<(), String> {
    unsafe { verify(base)? };
    macro_rules! import {
        ($name:literal) => {{
            let f = unsafe { GetProcAddress(base.cast(), concat!($name, "\0").as_ptr()) };
            let f = f.ok_or_else(|| format!("{} is missing", $name))?;
            #[allow(clippy::missing_transmute_annotations)]
            unsafe {
                std::mem::transmute(f)
            }
        }};
    }
    let api = Il2cpp {
        string_new_utf16: import!("il2cpp_string_new_utf16"),
        gchandle_new: import!("il2cpp_gchandle_new"),
        gchandle_get_target: import!("il2cpp_gchandle_get_target"),
        gchandle_free: import!("il2cpp_gchandle_free"),
        original_update: unsafe {
            std::mem::transmute::<usize, Update>(trampoline(base.add(HTTP_UPDATE.rva))?)
        },
        on_response: unsafe {
            std::mem::transmute::<*mut u8, OnResponse>(base.add(ON_RESPONSE.rva))
        },
        original_play_click: unsafe {
            std::mem::transmute::<usize, Update>(trampoline(base.add(PLAY_CLICK.rva))?)
        },
        is_enabled: unsafe { std::mem::transmute::<*mut u8, Flag>(base.add(IS_ENABLED.rva)) },
        original_set_sprite: unsafe {
            std::mem::transmute::<usize, SetText>(trampoline(base.add(SET_SPRITE.rva))?)
        },
        number_of_players: unsafe {
            std::mem::transmute::<*mut u8, Count>(base.add(NUMBER_OF_PLAYERS.rva))
        },
        set_players: unsafe { std::mem::transmute::<*mut u8, SetCount>(base.add(SET_PLAYERS.rva)) },
        update_room: unsafe { std::mem::transmute::<*mut u8, Update>(base.add(UPDATE_ROOM.rva)) },
    };
    API.set(api).map_err(|_| "already installed")?;
    let api_call = make_api_call as ApiCall as usize;
    unsafe {
        // First the function that answers, then those that ask.
        redirect(base.add(HTTP_UPDATE.rva), update as Update as usize)?;
        for t in [&UNITY_HTTP, &WEB_REQUEST, &WWW] {
            redirect(base.add(t.rva), api_call)?;
        }
        redirect(
            base.add(REACHABILITY.rva),
            internet_reachability as unsafe extern "C-unwind" fn(*const c_void) -> i32 as usize,
        )?;
        redirect(base.add(SET_SPRITE.rva), set_sprite as SetText as usize)?;
        redirect(base.add(PLAY_CLICK.rva), play_click as Update as usize)?;
        redirect(
            base.add(SPAWN_POINT.rva),
            create_spawn_point as AddCell as usize,
        )?;
        redirect(
            base.add(PLAYER_JOINED.rva),
            player_joined as OnEvent as usize,
        )?;
        patch(base.add(FIRST_LEVEL_KILLS), &[DOGS])?;
    }
    Ok(())
}

/// Waits until the game has loaded its code, then installs the hooks.
pub fn wait_and_install() {
    let name = wide("GameAssembly.dll");
    for _ in 0..120_000 {
        let base = unsafe { GetModuleHandleW(name.as_ptr()) };
        if !base.is_null() {
            match unsafe { install(base.cast()) } {
                Ok(()) => log!("hooks: installed"),
                Err(e) => log!("hooks: NOT installed, the game is left as it is: {e}"),
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    log!("hooks: GameAssembly.dll was never loaded");
}

#[cfg(test)]
mod tests {
    //! Runs the hooks against stand-ins for the game's functions.
    use super::*;
    use crate::{assets::GameData, config::Config};

    static HANDLES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    unsafe extern "C-unwind" fn string(p: *const u16, n: i32) -> *mut Object {
        let s = unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(p, n as usize)) };
        Box::into_raw(Box::new(s)).cast()
    }
    unsafe extern "C-unwind" fn new(o: *mut Object, _pinned: i32) -> u32 {
        let mut h = HANDLES.lock().unwrap();
        h.push(o as usize);
        h.len() as u32
    }
    unsafe extern "C-unwind" fn target(h: u32) -> *mut Object {
        HANDLES.lock().unwrap()[h as usize - 1] as *mut Object
    }
    unsafe extern "C-unwind" fn free(h: u32) {
        HANDLES.lock().unwrap()[h as usize - 1] = 0;
    }
    unsafe extern "C-unwind" fn original(_: *mut Object, _: *const c_void) {
        SEEN.lock().unwrap().push("update".into());
    }
    unsafe extern "C-unwind" fn response(
        _: *mut Object,
        s: *mut Object,
        container: *mut Object,
        _: *const c_void,
    ) {
        let s = unsafe { *Box::from_raw(s.cast::<String>()) };
        assert!(!container.is_null());
        // Games ask for the next thing from within the callback of the last one.
        let more = SEEN.lock().unwrap().len() < 4;
        SEEN.lock().unwrap().push(s);
        if more {
            unsafe { make_api_call(std::ptr::null_mut(), container, std::ptr::null()) };
        }
    }

    unsafe extern "C-unwind" fn disabled(_: *mut Object, _: *const c_void) -> bool {
        false
    }
    static SPRITES: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    unsafe extern "C-unwind" fn paint(sprite: *mut Object, name: *mut Object, _: *const c_void) {
        SPRITES
            .lock()
            .unwrap()
            .push((sprite as usize, name as usize));
    }

    static PLAYERS: AtomicI32 = AtomicI32::new(0);
    static ROOM: Mutex<Vec<i32>> = Mutex::new(Vec::new());
    unsafe extern "C-unwind" fn players(_: *mut Object, _: *const c_void) -> i32 {
        PLAYERS.load(Ordering::Acquire)
    }
    unsafe extern "C-unwind" fn choose(_: *mut Object, n: i32, exact: bool, _: *const c_void) {
        assert!(exact);
        ROOM.lock().unwrap().push(n);
    }
    unsafe extern "C-unwind" fn refresh(_: *mut Object, _: *const c_void) {
        ROOM.lock().unwrap().push(0);
    }

    #[test]
    fn player_one_gets_the_start_of_the_level() {
        let starts = |main: Option<usize>, cells: &[i32]| {
            set_main_start(main);
            let mut list = [0i32; 8 + 4]; // room for four
            list[ARRAY_LEN / 4] = 4;
            let mut map = [0usize; 32];
            map[MAP_SPAWNS / 8] = list.as_mut_ptr() as usize;
            for c in cells {
                unsafe { create_spawn_point(map.as_mut_ptr().cast(), *c, std::ptr::null()) };
            }
            set_main_start(None);
            (list[ARRAY_DATA / 4..].to_vec(), map[MAP_SPAWN_COUNT / 8])
        };
        assert_eq!(
            starts(Some(134), &[132, 133, 134, 135]),
            (vec![134, 133, 132, 135], 4)
        );
        assert_eq!(
            starts(Some(5), &[5, 6, 7]).0[..3],
            [5, 6, 7],
            "already the first"
        );
        assert_eq!(starts(None, &[3, 1, 2, 4, 9]), (vec![3, 1, 2, 4], 4));
        unsafe { create_spawn_point(std::ptr::null_mut(), 1, std::ptr::null()) };
    }

    #[test]
    fn only_the_end_of_a_match_waits() {
        assert!(is_match_end(br#"{"FunctionName":"EndOfflineMatch","x":1}"#));
        assert!(!is_match_end(br#"{"FunctionName":"StartOfflineMatch"}"#));
        assert!(!is_match_end(b""));
    }

    #[test]
    fn requests_are_answered_in_the_next_frame() {
        let dir = std::env::temp_dir().join(format!("bzt_game_{}", crate::util::unix_nanos()));
        set_backend(Backend::new(
            GameData::default(),
            Config::default(),
            dir.clone(),
            None,
        ));
        let api = Il2cpp {
            string_new_utf16: string,
            gchandle_new: new,
            gchandle_get_target: target,
            gchandle_free: free,
            original_update: original,
            on_response: response,
            original_play_click: original,
            is_enabled: disabled,
            original_set_sprite: paint,
            number_of_players: players,
            set_players: choose,
            update_room: refresh,
        };
        assert!(API.set(api).is_ok());

        let mut endpoint = vec![0u8; STRING_CHARS];
        let text: Vec<u16> = "/Client/GetFriendsList".encode_utf16().collect();
        endpoint[STRING_LEN..STRING_LEN + 4].copy_from_slice(&(text.len() as i32).to_le_bytes());
        endpoint.extend(text.iter().flat_map(|c| c.to_le_bytes()));
        let mut payload = vec![0u8; ARRAY_DATA];
        payload[ARRAY_LEN] = 2;
        payload.extend(b"{}");
        let mut container = [0usize; 16];
        container[CONTAINER_ENDPOINT / 8] = endpoint.as_ptr() as usize;
        container[CONTAINER_PAYLOAD / 8] = payload.as_ptr() as usize;

        let null = std::ptr::null_mut();
        unsafe {
            make_api_call(null, container.as_mut_ptr().cast(), std::ptr::null());
            assert!(
                SEEN.lock().unwrap().is_empty(),
                "must not answer within the call"
            );
            update(null, std::ptr::null());
            assert_eq!(
                SEEN.lock().unwrap().len(),
                2,
                "a request from a callback has to wait"
            );
            update(null, std::ptr::null());
            update(null, std::ptr::null());
        }
        let seen = SEEN.lock().unwrap();
        assert_eq!(seen.iter().filter(|s| *s == "update").count(), 3);
        assert!(
            seen.iter()
                .filter(|s| *s != "update")
                .all(|s| s.contains(r#""Friends":[]"#))
        );
        assert_eq!(QUEUED.load(Ordering::Acquire), QUEUE.lock().unwrap().len());
        drop(seen);

        // The end of a match is held back, without holding up what comes after it.
        let count = || {
            SEEN.lock()
                .unwrap()
                .iter()
                .filter(|s| *s != "update")
                .count()
        };
        let mut end = vec![0u8; ARRAY_DATA];
        let text = br#"{"FunctionName":"EndOfflineMatch"}"#;
        end[ARRAY_LEN] = text.len() as u8;
        end.extend(text);
        let mut last = container;
        last[CONTAINER_PAYLOAD / 8] = end.as_ptr() as usize;
        let (before, asked) = (count(), Instant::now());
        unsafe {
            make_api_call(null, last.as_mut_ptr().cast(), std::ptr::null());
            make_api_call(null, container.as_mut_ptr().cast(), std::ptr::null());
            update(null, std::ptr::null());
            assert_eq!(count(), before + 1);
            while count() == before + 1 && asked.elapsed() < MATCH_END_DELAY * 4 {
                std::thread::sleep(Duration::from_millis(5));
                update(null, std::ptr::null());
            }
        }
        assert_eq!(count(), before + 2);
        assert!(asked.elapsed() >= MATCH_END_DELAY);
        assert!(
            HANDLES.lock().unwrap().iter().all(|h| *h == 0),
            "handles leak"
        );
        let _ = std::fs::remove_dir_all(dir);

        // Without a button nothing happens; with one, its picture stays the grey one.
        let (sprite, other) = ([0usize; 4], [0usize; 4]);
        let mut button = [0usize; 16];
        let mut page = [0usize; 16];
        button[BUTTON_SPRITE / 8] = sprite.as_ptr() as usize;
        button[BUTTON_DISABLED_NAME / 8] = 5;
        let ptr = |a: &[usize; 4]| a.as_ptr() as *mut Object;
        unsafe {
            play_click(page.as_mut_ptr().cast(), std::ptr::null());
            assert!(SPRITES.lock().unwrap().is_empty());
            page[PAGE_FIND_MATCH / 8] = button.as_ptr() as usize;
            play_click(page.as_mut_ptr().cast(), std::ptr::null());
            play_click(page.as_mut_ptr().cast(), std::ptr::null());
            set_sprite(ptr(&sprite), 8 as *mut Object, std::ptr::null());
            set_sprite(ptr(&other), 8 as *mut Object, std::ptr::null());
        }
        let (a, b) = (ptr(&sprite) as usize, ptr(&other) as usize);
        assert_eq!(*SPRITES.lock().unwrap(), [(a, 5), (a, 5), (a, 5), (b, 8)]);
        let held = HANDLES.lock().unwrap().iter().filter(|h| **h != 0).count();
        assert_eq!(held, 1, "only the last button is kept");

        // More than six players do not stay on a small map.
        for n in [2, 6, 7, 8] {
            PLAYERS.store(n, Ordering::Release);
            unsafe { player_joined(null, null, std::ptr::null()) };
        }
        assert_eq!(*ROOM.lock().unwrap(), [0, 0, 7, 8]);
    }
}

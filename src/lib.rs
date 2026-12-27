//! Offline mod for *Blast Zone! Tournament*, as a drop-in `version.dll`.

pub mod assets;
pub mod backend;
pub mod board;
pub mod config;
pub mod game;
pub mod level;
pub mod log;
pub mod paths;
pub mod proxy;
pub mod save;
pub mod story;
pub mod util;
pub mod versus;
pub mod zones;

use std::ffi::c_void;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

fn start() {
    let Some(exe) = paths::exe() else { return };
    let Some(assets) = paths::game_assets(&exe) else {
        return;
    };
    let data = paths::user_data();
    log::init(&data.join("bzt_offline.log"));
    log!(
        "bzt_offline {} for {}",
        env!("CARGO_PKG_VERSION"),
        exe.display()
    );
    std::panic::set_hook(Box::new(|info| log!("PANIC: {info}")));

    // The hooks have to be in place before the game logs in; reading the maps can wait.
    let hooks = std::thread::spawn(game::wait_and_install);
    let config = config::Config::load(&exe.with_file_name("bzt_offline.ini"));
    log!("config: {config:?}");
    // Whatever happens here, the backend has to come up: the game waits for it.
    let game_data = std::panic::catch_unwind(|| assets::GameData::load(&assets))
        .unwrap_or_else(|_| Err("reading the maps failed".into()))
        .unwrap_or_else(|e| {
            log!("assets: {e}");
            assets::GameData::default()
        });
    log!(
        "assets: {} story maps, {} multiplayer maps, {} items",
        game_data.story.len(),
        game_data.versus.len(),
        game_data.items.len()
    );
    let account = paths::steam_account().and_then(backend::steam_id_from_account);
    game::set_backend(backend::Backend::new(
        game_data,
        config,
        data.join("OfflineSaves"),
        account,
    ));
    let _ = hooks.join();
}

/// # Safety
/// Called by Windows only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(
    _module: *mut c_void,
    reason: u32,
    _reserved: *mut c_void,
) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        // Only starts the thread; it runs once Windows is done loading this DLL.
        let _ = std::thread::Builder::new()
            .name("bzt_offline".into())
            .spawn(|| {
                let _ = std::panic::catch_unwind(start);
            });
    }
    1
}

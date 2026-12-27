//! Where things are on disk, and who is playing according to Steam.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppDataLow, SHGetKnownFolderPath};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// Full path of the running program.
pub fn exe() -> Option<PathBuf> {
    let mut buf = vec![0u16; 32_768];
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) }
        as usize;
    (n > 0 && n < buf.len()).then(|| OsString::from_wide(&buf[..n]).into())
}

/// `resources.assets` of the Unity game `exe`, if it is one. Other programs in the same
/// folder, such as the crash handler, load version.dll too and must be left alone.
pub fn game_assets(exe: &Path) -> Option<PathBuf> {
    let mut data = exe.file_stem()?.to_owned();
    data.push("_Data");
    let p = exe.with_file_name(data).join("resources.assets");
    p.is_file().then_some(p)
}

/// The game's own data folder below `AppData\LocalLow`.
pub fn user_data() -> PathBuf {
    let mut p = std::ptr::null_mut();
    let hr =
        unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppDataLow, 0, std::ptr::null_mut(), &mut p) };
    let known = (hr >= 0 && !p.is_null()).then(|| unsafe {
        let n = (0..).take_while(|i| *p.add(*i) != 0).count();
        PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(p, n)))
    });
    unsafe { CoTaskMemFree(p.cast()) };
    known
        .or_else(|| {
            Some(
                PathBuf::from(std::env::var_os("USERPROFILE")?)
                    .join("AppData")
                    .join("LocalLow"),
            )
        })
        .unwrap_or_else(std::env::temp_dir)
        .join("Victory Lap Games")
        .join("BZ")
}

/// Account number of the user signed in to Steam, as Steam itself notes it down.
pub fn steam_account() -> Option<u32> {
    let (key, name) = (
        wide("Software\\Valve\\Steam\\ActiveProcess"),
        wide("ActiveUser"),
    );
    let (mut v, mut len) = (0u32, 4u32);
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut v).cast(),
            &mut len,
        )
    };
    (rc == 0 && v != 0).then_some(v)
}

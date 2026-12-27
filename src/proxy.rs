//! Stands in for Windows' own version.dll: every export is passed on to the real one.

use crate::paths::wide;
use std::ffi::{CStr, c_void};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{ERROR_PROC_NOT_FOUND, SetLastError};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

fn real_module() -> *mut c_void {
    static MODULE: OnceLock<usize> = OnceLock::new();
    *MODULE.get_or_init(|| {
        let mut buf = [0u16; 512];
        let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n == 0 || n >= buf.len() {
            return 0;
        }
        let path = format!("{}\\version.dll", String::from_utf16_lossy(&buf[..n]));
        unsafe { LoadLibraryW(wide(path).as_ptr()) as usize }
    }) as *mut c_void
}

fn real(name: &CStr) -> Option<unsafe extern "system" fn() -> isize> {
    let m = real_module();
    if m.is_null() {
        return None;
    }
    unsafe { GetProcAddress(m, name.as_ptr().cast()) }
}

// On x64 all of these take at most eight integer or pointer arguments and return an integer,
// so one signature that hands on eight machine words fits them all.
type Any =
    unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize;

macro_rules! forward {
    ($($name:ident)*) => {
        $(
            #[unsafe(no_mangle)]
            #[allow(non_snake_case, clippy::too_many_arguments, clippy::missing_safety_doc)]
            pub unsafe extern "system" fn $name(
                a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize,
            ) -> usize {
                static REAL: OnceLock<Option<Any>> = OnceLock::new();
                let real = REAL.get_or_init(|| {
                    let name = concat!(stringify!($name), "\0");
                    let f = real(CStr::from_bytes_with_nul(name.as_bytes()).ok()?)?;
                    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Any>(f) })
                });
                match real {
                    Some(real) => unsafe { real(a, b, c, d, e, f, g, h) },
                    None => {
                        unsafe { SetLastError(ERROR_PROC_NOT_FOUND) };
                        0
                    }
                }
            }
        )*
        /// Names of all exports, for the tests.
        pub const EXPORTS: &[&str] = &[$(stringify!($name)),*];
    };
}

forward! {
    GetFileVersionInfoA GetFileVersionInfoByHandle GetFileVersionInfoExA GetFileVersionInfoExW
    GetFileVersionInfoSizeA GetFileVersionInfoSizeExA GetFileVersionInfoSizeExW GetFileVersionInfoSizeW
    GetFileVersionInfoW VerFindFileA VerFindFileW VerInstallFileA VerInstallFileW
    VerLanguageNameA VerLanguageNameW VerQueryValueA VerQueryValueW
}

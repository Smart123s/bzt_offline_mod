//! The built DLL as Windows sees it, and the hooks on the real `GameAssembly.dll`. The game
//! itself is never started: its code is only mapped into memory.

mod common;
use std::path::PathBuf;
use version::paths::wide;
use version::proxy::EXPORTS;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{
    DONT_RESOLVE_DLL_REFERENCES, GetProcAddress, LoadLibraryExW, LoadLibraryW,
};

#[test]
fn hooks_fit_the_installed_game() {
    let Some(dir) = common::game_dir() else {
        return;
    };
    unsafe {
        let base = LoadLibraryExW(
            wide(dir.join("GameAssembly.dll")).as_ptr(),
            std::ptr::null_mut(),
            DONT_RESOLVE_DLL_REFERENCES,
        )
        .cast::<u8>();
        assert!(!base.is_null());
        version::game::verify(base).unwrap();
        let read = |rva: usize, n: usize| std::slice::from_raw_parts(base.add(rva), n).to_vec();
        let start = read(0x3f_6c40, 15);
        version::game::install(base).unwrap();
        for rva in [
            0x3f_d590, 0x3f_edb0, 0x40_14f0, 0x3f_6c40, 0xf2_1190, 0x15_70c0, 0x7e_4300,
        ] {
            assert_eq!(read(rva, 6), [0xff, 0x25, 0, 0, 0, 0], "{rva:x}");
        }
        assert_eq!(
            start,
            [
                0x40, 0x57, 0x48, 0x83, 0xec, 0x60, 0x48, 0xc7, 0x44, 0x24, 0x20, 0xfe, 0xff, 0xff,
                0xff
            ]
        );
        // Jungle 1-1 is won after two dead dogs: cmp esi,2.
        assert_eq!(read(0x13_faf6, 5), [0x83, 0xfe, 0x02, 0x7c, 0x14]);
        // The replacement for Application.internetReachability can be called as it is.
        let f: extern "C" fn(usize) -> i32 = std::mem::transmute(base.add(0xf2_1190));
        assert_eq!(f(0), 2);
        // Once patched it is no longer the expected file, so nothing is ever patched twice.
        assert!(version::game::verify(base).is_err());
    }
}

/// `BZT_DLL` names the finished version.dll; without it this test has nothing to look at.
#[test]
fn built_dll_works_as_version_dll() {
    let Some(dll) = std::env::var_os("BZT_DLL").map(PathBuf::from) else {
        eprintln!("SKIPPED: BZT_DLL is not set");
        return;
    };
    assert!(dll.is_absolute(), "BZT_DLL has to be a full path");
    type Size = unsafe extern "system" fn(*const u16, *mut u32) -> u32;
    type Info = unsafe extern "system" fn(*const u16, u32, u32, *mut u8) -> i32;
    type Query = unsafe extern "system" fn(*const u8, *const u16, *mut *mut u8, *mut u32) -> i32;
    unsafe {
        let m = LoadLibraryW(wide(&dll).as_ptr());
        assert!(!m.is_null(), "error {}", GetLastError());
        let get = |n: &str| {
            GetProcAddress(m, format!("{n}\0").as_ptr())
                .unwrap_or_else(|| panic!("{n} is not exported"))
        };
        assert_eq!(EXPORTS.len(), 17);
        for e in EXPORTS {
            get(e);
        }
        let size: Size = std::mem::transmute(get("GetFileVersionInfoSizeW"));
        let info: Info = std::mem::transmute(get("GetFileVersionInfoW"));
        let query: Query = std::mem::transmute(get("VerQueryValueW"));
        let file = wide(r"C:\Windows\System32\kernel32.dll");
        let n = size(file.as_ptr(), &mut 0);
        assert!(n > 100, "error {}", GetLastError());
        let mut buf = vec![0u8; n as usize];
        assert_ne!(info(file.as_ptr(), 0, n, buf.as_mut_ptr()), 0);
        let (mut p, mut len) = (std::ptr::null_mut(), 0);
        assert_ne!(
            query(buf.as_ptr(), wide("\\").as_ptr(), &mut p, &mut len),
            0
        );
        assert_eq!(p.cast::<u32>().read_unaligned(), 0xfeef_04bd);
    }
}

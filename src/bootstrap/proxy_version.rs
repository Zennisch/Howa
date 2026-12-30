#![allow(non_upper_case_globals)]

use std::ffi::CStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use widestring::U16CString;
use windows::Win32::Foundation::{HMODULE, MAX_PATH};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::core::{PCSTR, PCWSTR};

macro_rules! proxy_proc {
    ($name:ident, $orig_var:ident) => {
        static $orig_var: AtomicUsize = AtomicUsize::new(0);
        core::arch::global_asm!(
            concat!(".globl ", stringify!($name)),
            concat!(stringify!($name), ":"),
            "    jmp qword ptr [rip + {orig}]",
            orig = sym $orig_var,
        );
    };
}

proxy_proc!(GetFileVersionInfoA, GetFileVersionInfoA_orig);
proxy_proc!(GetFileVersionInfoByHandle, GetFileVersionInfoByHandle_orig);
proxy_proc!(GetFileVersionInfoExA, GetFileVersionInfoExA_orig);
proxy_proc!(GetFileVersionInfoExW, GetFileVersionInfoExW_orig);
proxy_proc!(GetFileVersionInfoSizeA, GetFileVersionInfoSizeA_orig);
proxy_proc!(GetFileVersionInfoSizeExA, GetFileVersionInfoSizeExA_orig);
proxy_proc!(GetFileVersionInfoSizeExW, GetFileVersionInfoSizeExW_orig);
proxy_proc!(GetFileVersionInfoSizeW, GetFileVersionInfoSizeW_orig);
proxy_proc!(GetFileVersionInfoW, GetFileVersionInfoW_orig);
proxy_proc!(VerFindFileA, VerFindFileA_orig);
proxy_proc!(VerFindFileW, VerFindFileW_orig);
proxy_proc!(VerInstallFileA, VerInstallFileA_orig);
proxy_proc!(VerInstallFileW, VerInstallFileW_orig);
proxy_proc!(VerLanguageNameA, VerLanguageNameA_orig);
proxy_proc!(VerLanguageNameW, VerLanguageNameW_orig);
proxy_proc!(VerQueryValueA, VerQueryValueA_orig);
proxy_proc!(VerQueryValueW, VerQueryValueW_orig);

fn get_proc(module: HMODULE, name: &CStr) -> usize {
    unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }
        .map(|f| f as usize)
        .unwrap_or(0)
}

/// Loads `System32\version.dll` and populates all 17 jump forwarder targets.
/// Safe to call inside `DllMain` (`DLL_PROCESS_ATTACH`).
pub fn init() -> Result<(), String> {
    let mut sys_buf = [0u16; MAX_PATH as usize];
    let len = unsafe { GetSystemDirectoryW(Some(&mut sys_buf)) } as usize;
    if len == 0 || len >= sys_buf.len() {
        return Err("GetSystemDirectoryW failed".to_string());
    }

    let sys_dir = String::from_utf16_lossy(&sys_buf[..len]);
    let dll_path = format!("{sys_dir}\\version.dll");
    let dll_cstr =
        U16CString::from_str(&dll_path).map_err(|e| format!("invalid system path: {e}"))?;

    let handle = unsafe { LoadLibraryW(PCWSTR(dll_cstr.as_ptr())) }
        .map_err(|e| format!("LoadLibraryW(System32\\version.dll) failed: {e}"))?;

    GetFileVersionInfoA_orig.store(get_proc(handle, c"GetFileVersionInfoA"), Ordering::Release);
    GetFileVersionInfoByHandle_orig.store(
        get_proc(handle, c"GetFileVersionInfoByHandle"),
        Ordering::Release,
    );
    GetFileVersionInfoExA_orig.store(
        get_proc(handle, c"GetFileVersionInfoExA"),
        Ordering::Release,
    );
    GetFileVersionInfoExW_orig.store(
        get_proc(handle, c"GetFileVersionInfoExW"),
        Ordering::Release,
    );
    GetFileVersionInfoSizeA_orig.store(
        get_proc(handle, c"GetFileVersionInfoSizeA"),
        Ordering::Release,
    );
    GetFileVersionInfoSizeExA_orig.store(
        get_proc(handle, c"GetFileVersionInfoSizeExA"),
        Ordering::Release,
    );
    GetFileVersionInfoSizeExW_orig.store(
        get_proc(handle, c"GetFileVersionInfoSizeExW"),
        Ordering::Release,
    );
    GetFileVersionInfoSizeW_orig.store(
        get_proc(handle, c"GetFileVersionInfoSizeW"),
        Ordering::Release,
    );
    GetFileVersionInfoW_orig.store(get_proc(handle, c"GetFileVersionInfoW"), Ordering::Release);
    VerFindFileA_orig.store(get_proc(handle, c"VerFindFileA"), Ordering::Release);
    VerFindFileW_orig.store(get_proc(handle, c"VerFindFileW"), Ordering::Release);
    VerInstallFileA_orig.store(get_proc(handle, c"VerInstallFileA"), Ordering::Release);
    VerInstallFileW_orig.store(get_proc(handle, c"VerInstallFileW"), Ordering::Release);
    VerLanguageNameA_orig.store(get_proc(handle, c"VerLanguageNameA"), Ordering::Release);
    VerLanguageNameW_orig.store(get_proc(handle, c"VerLanguageNameW"), Ordering::Release);
    VerQueryValueA_orig.store(get_proc(handle, c"VerQueryValueA"), Ordering::Release);
    VerQueryValueW_orig.store(get_proc(handle, c"VerQueryValueW"), Ordering::Release);

    Ok(())
}

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{PCSTR, w};

const LDR_DLL_NOTIFICATION_REASON_LOADED: u32 = 1;

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

#[repr(C)]
struct LdrDllLoadedNotificationData {
    flags: u32,
    full_dll_name: *const UnicodeString,
    base_dll_name: *const UnicodeString,
    dll_base: *mut c_void,
    size_of_image: u32,
}

type LdrDllNotificationCallback = unsafe extern "system" fn(
    notification_reason: u32,
    notification_data: *const LdrDllLoadedNotificationData,
    context: *mut c_void,
);

type LdrRegisterDllNotificationFn = unsafe extern "system" fn(
    flags: u32,
    notification_function: LdrDllNotificationCallback,
    context: *mut c_void,
    cookie: *mut *mut c_void,
) -> i32;

type LdrUnregisterDllNotificationFn = unsafe extern "system" fn(cookie: *mut c_void) -> i32;

static COOKIE_ADDR: AtomicUsize = AtomicUsize::new(0);
static UNREGISTER_FN_ADDR: AtomicUsize = AtomicUsize::new(0);
static READY_CALLBACK_ADDR: AtomicUsize = AtomicUsize::new(0);
static TRIGGERED: AtomicBool = AtomicBool::new(false);

fn is_module_loaded(name: windows::core::PCWSTR) -> bool {
    unsafe { GetModuleHandleW(name) }.is_ok_and(|h| !h.is_invalid())
}

fn spawn_worker(on_ready: fn()) {
    std::thread::spawn(move || {
        unregister();
        on_ready();
    });
}

/// Starts watching for IL2CPP readiness without hooking `LoadLibraryW`.
/// Uses `ntdll!LdrRegisterDllNotification` for early boot, or spawns immediately on late-attach.
pub fn start(on_ready: fn()) -> Result<(), String> {
    READY_CALLBACK_ADDR.store(on_ready as usize, Ordering::Release);

    if is_module_loaded(w!("GameAssembly.dll")) && is_module_loaded(w!("cri_ware_unity.dll")) {
        if !TRIGGERED.swap(true, Ordering::AcqRel) {
            spawn_worker(on_ready);
        }
        return Ok(());
    }

    let ntdll = unsafe { GetModuleHandleW(w!("ntdll.dll")) }
        .map_err(|e| format!("GetModuleHandleW(ntdll.dll) failed: {e}"))?;

    let reg_addr =
        unsafe { GetProcAddress(ntdll, PCSTR(c"LdrRegisterDllNotification".as_ptr().cast())) }
            .ok_or_else(|| "LdrRegisterDllNotification not found in ntdll.dll".to_string())?;
    let unreg_addr = unsafe {
        GetProcAddress(
            ntdll,
            PCSTR(c"LdrUnregisterDllNotification".as_ptr().cast()),
        )
    }
    .ok_or_else(|| "LdrUnregisterDllNotification not found in ntdll.dll".to_string())?;

    UNREGISTER_FN_ADDR.store(unreg_addr as usize, Ordering::Release);

    let register_fn: LdrRegisterDllNotificationFn = unsafe { std::mem::transmute(reg_addr) };
    let mut cookie: *mut c_void = std::ptr::null_mut();
    let status = unsafe {
        register_fn(
            0,
            dll_notification_callback,
            std::ptr::null_mut(),
            &mut cookie,
        )
    };

    if status < 0 {
        return Err(format!(
            "LdrRegisterDllNotification returned NTSTATUS {status:#x}"
        ));
    }

    COOKIE_ADDR.store(cookie as usize, Ordering::Release);
    Ok(())
}

/// Unregisters the `ntdll` loader notification callback if still active.
/// Must be called outside the loader lock (e.g., from worker thread or `FreeLibrary`).
pub fn unregister() {
    let cookie = COOKIE_ADDR.swap(0, Ordering::AcqRel);
    let unreg_addr = UNREGISTER_FN_ADDR.load(Ordering::Acquire);
    if cookie != 0 && unreg_addr != 0 {
        let unreg_fn: LdrUnregisterDllNotificationFn = unsafe { std::mem::transmute(unreg_addr) };
        let _ = unsafe { unreg_fn(cookie as *mut c_void) };
    }
}

unsafe extern "system" fn dll_notification_callback(
    notification_reason: u32,
    notification_data: *const LdrDllLoadedNotificationData,
    _context: *mut c_void,
) {
    if notification_reason != LDR_DLL_NOTIFICATION_REASON_LOADED || notification_data.is_null() {
        return;
    }

    let data = unsafe { &*notification_data };
    if data.base_dll_name.is_null() {
        return;
    }

    let base_name = unsafe { &*data.base_dll_name };
    if base_name.buffer.is_null() || base_name.length == 0 {
        return;
    }

    let utf16_len = (base_name.length as usize) / 2;
    let slice = unsafe { std::slice::from_raw_parts(base_name.buffer, utf16_len) };
    let dll_name = String::from_utf16_lossy(slice);

    if dll_name.eq_ignore_ascii_case("cri_ware_unity.dll")
        && !TRIGGERED.swap(true, Ordering::AcqRel)
    {
        let cb_addr = READY_CALLBACK_ADDR.load(Ordering::Acquire);
        if cb_addr != 0 {
            let on_ready: fn() = unsafe { std::mem::transmute(cb_addr) };
            spawn_worker(on_ready);
        }
    }
}

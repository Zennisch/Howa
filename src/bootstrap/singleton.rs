use std::sync::atomic::{AtomicBool, Ordering};

static INITIALIZED: AtomicBool = AtomicBool::new(false);

/// Acquires an in-process singleton lock to prevent double initialization
/// if Howa is accidentally loaded both as `version.dll` and `howa.dll`.
pub fn try_acquire() -> bool {
    if INITIALIZED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }

    #[cfg(windows)]
    {
        if !try_acquire_named_mutex() {
            INITIALIZED.store(false, Ordering::Release);
            return false;
        }
    }

    true
}

#[cfg(windows)]
fn try_acquire_named_mutex() -> bool {
    use widestring::U16CString;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};

    let pid = unsafe { GetCurrentProcessId() };
    let name = format!("Local\\Howa_Runtime_Active_{pid}");
    let Ok(name_u16) = U16CString::from_str(&name) else {
        return true;
    };

    // Intentionally leak the mutex handle for the lifetime of the process
    // so the named lock remains held until process termination.
    let handle = unsafe { CreateMutexW(None, false, PCWSTR(name_u16.as_ptr())) };
    match handle {
        Ok(h) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                let _ = unsafe { windows::Win32::Foundation::CloseHandle(h) };
                false
            } else {
                true
            }
        }
        Err(_) => false,
    }
}

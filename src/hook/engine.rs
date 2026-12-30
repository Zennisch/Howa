use crate::logging;
use minhook::MinHook;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, UnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

static HOOK_MUTEX: OnceLock<Mutex<()>> = OnceLock::new();
static FAULT_LOG_COUNT: AtomicUsize = AtomicUsize::new(0);
const MAX_FAULT_LOGS: usize = 5;

fn hook_lock() -> &'static Mutex<()> {
    HOOK_MUTEX.get_or_init(|| Mutex::new(()))
}

/// Installs and enables an inline detour hook using `MinHook`, serialized by a mutex.
/// Returns the trampoline address on success.
///
/// # Safety
///
/// `target_addr` must point to a valid, executable function prologue and `detour_addr`
/// must match its exact ABI signature.
pub unsafe fn install_hook(target_addr: usize, detour_addr: usize) -> Result<usize, String> {
    if target_addr == 0 || detour_addr == 0 {
        return Err("target or detour address is zero".to_string());
    }

    let _guard = hook_lock()
        .lock()
        .map_err(|_| "hook mutex poisoned".to_string())?;

    let trampoline =
        unsafe { MinHook::create_hook(target_addr as *mut c_void, detour_addr as *mut c_void) }
            .map_err(|e| format!("MinHook::create_hook failed: {e:?}"))?;
    unsafe { MinHook::enable_hook(target_addr as *mut c_void) }
        .map_err(|e| format!("MinHook::enable_hook failed: {e:?}"))?;

    Ok(trampoline as usize)
}

/// Executes a read-only capture closure inside a dual SEH + `catch_unwind` containment boundary.
/// Never allows Rust panics or Windows hardware exceptions to unwind across FFI into the game.
pub fn safe_capture_guard<F>(label: &'static str, f: F)
where
    F: FnOnce() + UnwindSafe,
{
    let mut opt = Some(f);
    let seh_result = microseh::try_seh(|| {
        if let Some(func) = opt.take() {
            let panic_res = std::panic::catch_unwind(AssertUnwindSafe(func));
            if panic_res.is_err()
                && FAULT_LOG_COUNT.fetch_add(1, Ordering::Relaxed) < MAX_FAULT_LOGS
            {
                logging::error(
                    "hook",
                    format!("Contained Rust panic inside '{label}' capture"),
                );
            }
        }
    });

    if let Err(ex) = seh_result
        && FAULT_LOG_COUNT.fetch_add(1, Ordering::Relaxed) < MAX_FAULT_LOGS
    {
        logging::error(
            "hook",
            format!("Contained Windows SEH exception inside '{label}' capture: {ex:?}"),
        );
    }
}

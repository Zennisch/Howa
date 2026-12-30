pub mod host_guard;
#[cfg(windows)]
pub mod loader_watch;
#[cfg(windows)]
pub mod proxy_version;
pub mod singleton;

#[cfg(windows)]
mod windows_lifecycle {
    use super::{host_guard, loader_watch, proxy_version, singleton};
    use crate::config::{self, ConfigLoadStatus};
    use crate::logging;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::time::Duration;
    use windows::Win32::Foundation::{HMODULE, MAX_PATH};
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

    static GAME_DIR: OnceLock<PathBuf> = OnceLock::new();

    fn module_path(hmodule: Option<HMODULE>) -> Option<PathBuf> {
        let mut buf = [0u16; MAX_PATH as usize];
        let len = unsafe { GetModuleFileNameW(hmodule, &mut buf) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }

    fn on_il2cpp_ready() {
        let Some(game_dir) = GAME_DIR.get() else {
            return;
        };

        let mods = host_guard::detect_coexisting_mods(game_dir);
        if mods.hachimi_present || mods.horseact_present {
            logging::info(
                "bootstrap",
                format!(
                    "Coexisting mods detected (hachimi={}, horseACT={}); waiting 300ms settle delay",
                    mods.hachimi_present, mods.horseact_present
                ),
            );
            std::thread::sleep(Duration::from_millis(300));
        }

        crate::il2cpp::initialize_and_verify(game_dir);
    }

    pub fn on_process_attach(hmodule: HMODULE) -> bool {
        let is_version_proxy = module_path(Some(hmodule))
            .and_then(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned))
            .is_some_and(|name| name.eq_ignore_ascii_case("version.dll"));

        if is_version_proxy && proxy_version::init().is_err() {
            return false;
        }

        let Some(exe_path) = module_path(None) else {
            return true;
        };
        if !host_guard::is_supported_game_exe_path(&exe_path) {
            // Non-game host (e.g., UmaHowa SAC Pre-Flight Probe): stay no-op and succeed immediately.
            return true;
        }

        if !singleton::try_acquire() {
            return true;
        }

        let Some(game_dir) = exe_path.parent().map(PathBuf::from) else {
            return true;
        };
        let _ = GAME_DIR.set(game_dir.clone());

        let cfg_outcome = config::load_from_path(&config::default_config_path(&game_dir));
        logging::init_global(
            logging::default_log_path(&game_dir),
            cfg_outcome.config.diagnostics,
        );
        logging::info(
            "bootstrap",
            format!(
                "Howa v{} attached (proxy_mode={})",
                env!("CARGO_PKG_VERSION"),
                is_version_proxy
            ),
        );

        if let ConfigLoadStatus::InvalidFallback(reason) = &cfg_outcome.status {
            logging::warn(
                "config",
                format!("Invalid config.json ({reason}); using safe defaults"),
            );
        }

        if !cfg_outcome.config.enabled {
            logging::info("bootstrap", "Howa is disabled in config.json; skipping IL2CPP init");
            return true;
        }

        if let Some(unexpected) = host_guard::detect_unexpected_anticheat_in_dir(&game_dir) {
            logging::warn(
                "canary",
                format!("Unexpected anti-cheat entry '{unexpected}' detected; hibernating safely"),
            );
            return true;
        }

        if let Err(e) = loader_watch::start(on_il2cpp_ready) {
            logging::error("bootstrap", format!("Failed to start loader watcher: {e}"));
        }

        true
    }

    pub fn on_process_detach(reserved: *mut c_void) {
        if reserved.is_null() {
            loader_watch::unregister();
        }
        logging::flush_global_nonblocking();
    }
}

#[cfg(windows)]
pub use windows_lifecycle::{on_process_attach, on_process_detach};

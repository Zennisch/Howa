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
    use crate::modules::{init_runtime, install_default_modules};
    use crate::pipeline::worker::CapturePipeline;
    use crate::pipeline::{resolve_output_dir, PipelineConfig};
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;
    use windows::Win32::Foundation::{HMODULE, MAX_PATH};
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

    struct BootstrapContext {
        game_dir: PathBuf,
        host_exe: String,
        is_version_proxy: bool,
    }

    static BOOTSTRAP_CTX: OnceLock<BootstrapContext> = OnceLock::new();
    static PIPELINE: OnceLock<Mutex<Option<CapturePipeline>>> = OnceLock::new();

    fn module_path(hmodule: Option<HMODULE>) -> Option<PathBuf> {
        let mut buf = [0u16; MAX_PATH as usize];
        let len = unsafe { GetModuleFileNameW(hmodule, &mut buf) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }

    fn on_il2cpp_ready() {
        let Some(ctx) = BOOTSTRAP_CTX.get() else {
            return;
        };

        let cfg_outcome = config::load_from_path(&config::default_config_path(&ctx.game_dir));
        logging::init_global(
            logging::default_log_path(&ctx.game_dir),
            cfg_outcome.config.diagnostics,
        );
        logging::info(
            "bootstrap",
            format!(
                "Howa v{} ready (host={}, proxy_mode={})",
                env!("CARGO_PKG_VERSION"),
                ctx.host_exe,
                ctx.is_version_proxy
            ),
        );

        if let ConfigLoadStatus::InvalidFallback(reason) = &cfg_outcome.status {
            logging::warn(
                "config",
                format!("Invalid config.json ({reason}); using safe defaults"),
            );
        }

        if !cfg_outcome.config.enabled {
            logging::info(
                "bootstrap",
                "Howa is disabled in config.json; skipping IL2CPP init",
            );
            return;
        }

        if let Some(unexpected) = host_guard::detect_unexpected_anticheat_in_dir(&ctx.game_dir) {
            logging::warn(
                "canary",
                format!("Unexpected anti-cheat entry '{unexpected}' detected; hibernating safely"),
            );
            return;
        }

        let initial_mods = host_guard::detect_coexisting_mods(&ctx.game_dir);
        if initial_mods.hachimi_present || initial_mods.horseact_present {
            logging::info(
                "bootstrap",
                "Hachimi / plugin environment detected; waiting 500ms settle delay",
            );
            std::thread::sleep(Duration::from_millis(500));
            let settled_mods = host_guard::detect_coexisting_mods(&ctx.game_dir);
            logging::info(
                "bootstrap",
                format!(
                    "Post-settle coexistence status (hachimi={}, horseACT={})",
                    settled_mods.hachimi_present, settled_mods.horseact_present
                ),
            );
        }

        let Some(api) = crate::il2cpp::initialize_and_verify(&ctx.game_dir) else {
            return;
        };

        let output_dir = resolve_output_dir(cfg_outcome.config.output_dir.as_deref(), &ctx.game_dir);
        logging::info(
            "pipeline",
            format!("Output directory: {}", output_dir.display()),
        );

        let pipeline = CapturePipeline::spawn(PipelineConfig {
            output_dir,
            enrich_trained_chara: cfg_outcome.config.modules.enrich_trained_chara,
        });
        let tx = pipeline.sender();
        let _ = PIPELINE.set(Mutex::new(Some(pipeline)));

        init_runtime(api, cfg_outcome.config.field_blacklist.clone(), tx);
        install_default_modules(&api, &cfg_outcome.config);
    }

    /// Minimal Loader-Lock-safe `DLL_PROCESS_ATTACH` handler.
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
            return true;
        }

        if !singleton::try_acquire() {
            return true;
        }

        let Some(game_dir) = exe_path.parent().map(PathBuf::from) else {
            return true;
        };
        let host_exe = exe_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_owned();

        let _ = BOOTSTRAP_CTX.set(BootstrapContext {
            game_dir,
            host_exe,
            is_version_proxy,
        });

        let _ = loader_watch::start(on_il2cpp_ready);
        true
    }

    pub fn on_process_detach(reserved: *mut c_void) {
        if reserved.is_null() {
            loader_watch::unregister();
            if let Some(lock) = PIPELINE.get()
                && let Ok(mut guard) = lock.try_lock()
                && let Some(mut pipeline) = guard.take()
            {
                pipeline.shutdown_and_join();
            }
        } else if let Some(lock) = PIPELINE.get()
            && let Ok(guard) = lock.try_lock()
            && let Some(ref pipeline) = *guard
        {
            pipeline.signal_shutdown_nonblocking();
        }
        logging::flush_global_nonblocking();
    }
}

#[cfg(windows)]
pub use windows_lifecycle::{on_process_attach, on_process_detach};

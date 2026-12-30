pub mod api;
pub mod metadata;
pub mod reader;
pub mod symbol_resolver;
pub mod symbols_list;

#[cfg(windows)]
pub fn initialize_and_verify(game_dir: &std::path::Path) -> Option<api::Il2CppApi> {
    use crate::logging;
    use std::time::Duration;
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    const MAX_ATTEMPTS: usize = 20;
    const RETRY_DELAY: Duration = Duration::from_millis(100);

    let handle = match unsafe { GetModuleHandleW(w!("GameAssembly.dll")) } {
        Ok(h) if !h.is_invalid() => h.0 as usize,
        _ => {
            logging::error("il2cpp", "GameAssembly.dll is not loaded");
            return None;
        }
    };

    let resolved = match symbol_resolver::resolve_for_game(game_dir, handle) {
        Ok(r) => r,
        Err(e) => {
            logging::error("il2cpp", format!("Symbol resolution failed: {e}"));
            return None;
        }
    };

    logging::info(
        "il2cpp",
        format!(
            "Resolved {} IL2CPP symbols via tier {}",
            symbols_list::SYMBOL_LIST.len(),
            resolved.tier().as_str()
        ),
    );

    let api = match api::Il2CppApi::from_module(handle, &resolved) {
        Ok(a) => a,
        Err(e) => {
            logging::error("il2cpp", format!("Il2CppApi initialization failed: {e}"));
            return None;
        }
    };

    let mut last_error: Option<String> = None;
    let mut last_total: usize = 0;

    for attempt in 1..=MAX_ATTEMPTS {
        let attachment = match api.attach_current_thread() {
            Ok(att) => att,
            Err(e) => {
                last_error = Some(format!("attach_current_thread: {e}"));
                std::thread::sleep(RETRY_DELAY);
                continue;
            }
        };

        match api.enumerate_assemblies() {
            Ok(assemblies) => {
                last_total = assemblies.len();
                if let Some((name, classes)) = assemblies.iter().find(|(n, _)| {
                    n.eq_ignore_ascii_case("umamusume.dll") || n.eq_ignore_ascii_case("umamusume")
                }) {
                    logging::info(
                        "il2cpp",
                        format!(
                            "Verified {last_total} loaded assemblies on attempt {attempt}; target '{name}' has {classes} classes"
                        ),
                    );
                    drop(attachment);
                    return Some(api);
                }
                last_error = None;
            }
            Err(e) => {
                last_error = Some(format!("enumerate_assemblies: {e}"));
            }
        }

        drop(attachment);
        std::thread::sleep(RETRY_DELAY);
    }

    if let Some(err) = last_error {
        logging::error(
            "il2cpp",
            format!("IL2CPP verification timed out after {MAX_ATTEMPTS} attempts ({err})"),
        );
    } else {
        logging::warn(
            "il2cpp",
            format!(
                "Enumerated {last_total} assemblies after {MAX_ATTEMPTS} attempts, but umamusume.dll was not found"
            ),
        );
    }

    None
}

pub mod api;
pub mod symbol_resolver;
pub mod symbols_list;

#[cfg(windows)]
pub fn initialize_and_verify(game_dir: &std::path::Path) {
    use crate::logging;
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    let handle = match unsafe { GetModuleHandleW(w!("GameAssembly.dll")) } {
        Ok(h) if !h.is_invalid() => h.0 as usize,
        _ => {
            logging::error("il2cpp", "GameAssembly.dll is not loaded");
            return;
        }
    };

    let resolved = match symbol_resolver::resolve_for_game(game_dir, handle) {
        Ok(r) => r,
        Err(e) => {
            logging::error("il2cpp", format!("Symbol resolution failed: {e}"));
            return;
        }
    };

    logging::info(
        "il2cpp",
        format!("Resolved IL2CPP symbols via tier {}", resolved.tier().as_str()),
    );

    let api = match api::Il2CppApi::from_module(handle, &resolved) {
        Ok(a) => a,
        Err(e) => {
            logging::error("il2cpp", format!("Il2CppApi initialization failed: {e}"));
            return;
        }
    };

    let _attachment = match api.attach_current_thread() {
        Ok(att) => att,
        Err(e) => {
            logging::error("il2cpp", format!("Failed to attach thread to IL2CPP: {e}"));
            return;
        }
    };

    match api.enumerate_assemblies() {
        Ok(assemblies) => {
            let total = assemblies.len();
            if let Some((name, classes)) = assemblies
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("umamusume.dll") || n.eq_ignore_ascii_case("umamusume"))
            {
                logging::info(
                    "il2cpp",
                    format!(
                        "Verified {total} loaded assemblies; target '{name}' has {classes} classes"
                    ),
                );
            } else {
                logging::warn(
                    "il2cpp",
                    format!("Enumerated {total} assemblies, but umamusume.dll was not found"),
                );
            }
        }
        Err(e) => {
            logging::error("il2cpp", format!("Assembly enumeration failed: {e}"));
        }
    }
}

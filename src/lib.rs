//! Howa — Read-only offline telemetry runtime for UmaHowa.

pub mod bootstrap;
pub mod config;
pub mod diagnostics;
pub mod hook;
pub mod il2cpp;
pub mod logging;
pub mod modules;
pub mod pipeline;

#[cfg(windows)]
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn DllMain(
    hmodule: windows::Win32::Foundation::HMODULE,
    call_reason: u32,
    reserved: *mut core::ffi::c_void,
) -> windows::core::BOOL {
    const DLL_PROCESS_ATTACH: u32 = 1;
    const DLL_PROCESS_DETACH: u32 = 0;

    let ok = match call_reason {
        DLL_PROCESS_ATTACH => bootstrap::on_process_attach(hmodule),
        DLL_PROCESS_DETACH => {
            bootstrap::on_process_detach(reserved);
            true
        }
        _ => true,
    };

    windows::core::BOOL::from(ok)
}

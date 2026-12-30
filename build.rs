fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let def_path = std::fs::canonicalize("assets/version_exports.def")
        .expect("assets/version_exports.def must exist");
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def_path.display());
    } else {
        println!("cargo:rustc-cdylib-link-arg={}", def_path.display());
    }
    println!("cargo:rerun-if-changed=assets/version_exports.def");

    let res = tauri_winres::WindowsResource::new();
    res.compile()
        .expect("failed to compile Windows version resource");
}

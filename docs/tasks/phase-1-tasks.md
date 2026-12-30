# Tasks: Phase 1 — Bootstrap, `version.dll` Proxy & IL2CPP Foundation

- **Plan Reference**: [phase-1-implementation-plan.md](../plans/phase-1-implementation-plan.md)
- **Target Branch**: `feature/phase-1-bootstrap-il2cpp`

---

## Task 1: Khởi tạo Nhánh Feature, Tài liệu SDD & Cấu hình Build `cdylib`
- **Commits**:
  1. `docs(phase-1): add Phase 1 spec, implementation plan, and task breakdown`
  2. `chore(repo): initialize notice and cdylib build configuration`
- **Công việc**:
  - [ ] Tạo nhánh `feature/phase-1-bootstrap-il2cpp` từ nhánh hiện tại và commit bộ tài liệu SDD Phase 1 (`docs/`).
  - [ ] Thêm tệp `NOTICE.md` (ghi nhận tham chiếu kỹ thuật từ `Hachimi-Edge`; tệp `LICENSE` GPLv3 sẽ do chủ repo tạo trên GitHub sau khi push).
  - [ ] Cập nhật `Cargo.toml` sang `[lib] name = "howa"`, `crate-type = ["cdylib", "rlib"]`, cấu hình release (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true`) và thêm dependencies tối giản (`serde`, `serde_json`, `chrono`, `pelite`, `widestring`, `windows`, `tauri-winres`).
  - [ ] Tạo `assets/version_exports.def` liệt kê đủ 17 hàm export chuẩn của `version.dll`.
  - [ ] Tạo `build.rs` liên kết `/DEF:assets/version_exports.def` và nhúng `tauri-winres` với `ProductName = "Howa"`.
  - [ ] Thay `src/main.rs` bằng khung `src/lib.rs` ban đầu.
- **Kiểm chứng**: `cargo check` biên dịch sạch.

## Task 2: Tầng Cấu hình Fail-Safe (`config`) & Ghi Log Xoay vòng (`logging`)
- **Commit**: `feat(core): add fail-safe config loader and rotating privacy-safe logger`
- **Công việc**:
  - [ ] Hiện thực `src/config.rs`: struct `HowaConfig`, `ModulesConfig`, mặc định `field_blacklist`, hàm `load_from_path(path)` & `default_config_path(game_dir)` (fail-safe: từ chối `schema_version != 1` hoặc `output_dir` đường dẫn tương đối, không xóa/ghi đè file gốc).
  - [ ] Hiện thực `src/logging.rs`: `Logger` thread-safe với kích thước tối đa 2 MB (xoay vòng sang `howa.log.1`), định dạng timestamp UTC/Local rõ ràng, không bao giờ panic khi lỗi I/O.
  - [ ] Viết `tests/config_tests.rs` và `tests/logging_tests.rs`.
- **Kiểm chứng**: `cargo test --test config_tests --test logging_tests` vượt qua 100%.

## Task 3: Host-Process Safety Guard, Anti-Cheat Canary & Singleton Lock
- **Commit**: `feat(bootstrap): add host process guard, anti-cheat canary, and singleton lock`
- **Công việc**:
  - [ ] Hiện thực `src/bootstrap/host_guard.rs`:
    - `is_supported_game_exe_name(file_name: &str) -> bool` (`umamusumeprettyderby.exe`, `umamusumeprettyderby.exe._`).
    - `detect_unexpected_anticheat_in_dir(game_dir: &Path) -> Option<String>` quét dấu hiệu anti-cheat mới lạ.
    - `detect_coexisting_mods()` kiểm tra sự hiện diện của `Hachimi` / `horseACT.dll` để log chẩn đoán & áp dụng settle delay.
  - [ ] Hiện thực `src/bootstrap/singleton.rs`: cờ `AtomicBool` + Named Mutex `Local\Howa_Runtime_Active_<PID>`.
  - [ ] Viết `tests/host_guard_tests.rs`.
- **Kiểm chứng**: `cargo test --test host_guard_tests` vượt qua 100%.

## Task 4: Proxy `version.dll` (17 Forwarders) & `LdrRegisterDllNotification` Watcher
- **Commit**: `feat(bootstrap): add version.dll proxy forwarders and LdrRegisterDllNotification watcher`
- **Công việc**:
  - [ ] Hiện thực `src/bootstrap/proxy_version.rs`: macro `proxy_proc!` dùng `AtomicUsize` + `core::arch::global_asm!`, nạp `System32\version.dll` qua `GetSystemDirectoryW` + `LoadLibraryW` và gán 17 con trỏ hàm gốc.
  - [ ] Hiện thực `src/bootstrap/loader_watch.rs`:
    - Kiểm tra Late-Attach (`GetModuleHandleW` cho `GameAssembly.dll` & `cri_ware_unity.dll`).
    - Đăng ký `ntdll!LdrRegisterDllNotification` chờ `cri_ware_unity.dll` (không hook `LoadLibraryW`), hủy đăng ký bằng `LdrUnregisterDllNotification` trên luồng worker hoặc khi `FreeLibrary` (`lpvReserved == null`).
- **Kiểm chứng**: `cargo check --target x86_64-pc-windows-msvc` không có cảnh báo Rust 2024.

## Task 5: Bộ giải mã Symbol IL2CPP 3 Tầng & Lớp bọc `Il2CppApi`
- **Commit**: `feat(il2cpp): implement 3-tier IL2CPP symbol resolver and safe API wrapper`
- **Công việc**:
  - [ ] Tạo `src/il2cpp/symbols_list.rs` chứa mảng hằng số 242 hàm `SYMBOL_LIST` chuẩn Unity `2022.3.x`.
  - [ ] Hiện thực `src/il2cpp/symbol_resolver.rs`:
    - Tầng 1: `DirectExport` (`GetProcAddress` trực tiếp).
    - Tầng 2: `KnownRva` (`START_RVA = 0x782c92`, stride `0x28` rồi `0x26`, ưu tiên `hachimi\UnityPlayer_orig.dll` nếu tồn tại >= 10 MB, có xác thực 5 anchor symbols).
    - Tầng 3: `PatternScan` quét `.text` của `UnityPlayer.dll` tìm chuỗi `48 8D 15 ?? ?? ?? ??` lặp 242 lần đối chiếu với PE Export Table của `GameAssembly.dll`.
  - [ ] Hiện thực `src/il2cpp/api.rs`: `Il2CppApi` (35 hàm C-API IL2CPP), RAII `ThreadAttachment`, và hàm `enumerate_assemblies()` với giới hạn an toàn.
  - [ ] Viết `tests/symbol_resolver_tests.rs` dựng buffer PE64 giả lập kiểm thử cả Tầng 2 (`KnownRva`) lẫn Tầng 3 (`PatternScan` khi dịch chuyển RVA).
- **Kiểm chứng**: `cargo test --test symbol_resolver_tests` vượt qua 100%.

## Task 6: Ghép nối Vòng đời `DllMain`, Kiểm chứng Build Release & PE Exports
- **Commit**: `feat(runtime): wire DllMain lifecycle and Phase 1 IL2CPP assembly verification`
- **Công việc**:
  - [ ] Hiện thực `src/bootstrap/mod.rs` và `src/il2cpp/mod.rs`: kết nối toàn bộ chuỗi `DllMain -> proxy_version -> host_guard -> singleton -> canary -> config -> loader_watch -> symbol_resolver -> Il2CppApi -> log umamusume.dll`.
  - [ ] Hoàn thiện `src/lib.rs` xuất `#[unsafe(no_mangle)] pub extern "system" fn DllMain(...)`.
  - [ ] Chạy toàn bộ kiểm chứng:
    - `cargo test`
    - `cargo clippy --all-targets`
    - `cargo build --release --target x86_64-pc-windows-msvc`
    - Kiểm tra tệp `howa.dll` release có đủ 17 exports của `version.dll` và `ProductName == "Howa"`.
- **Kiểm chứng**: Toàn bộ test, clippy, và kiểm tra PE Export/VersionInfo đạt 100%, sẵn sàng cho người dùng chạy Operator Smoke Test thực địa.

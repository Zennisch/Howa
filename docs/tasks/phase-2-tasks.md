# Tasks: Phase 2 — Capture Engine, `TrainedChara` Cache & Team Trials Pipeline

- **Plan Reference**: [phase-2-implementation-plan.md](../plans/phase-2-implementation-plan.md)
- **Target Branch**: `feature/phase-2-capture-engine-team-trials`

---

## Task 1: Khởi tạo Nhánh Phase 2, Commit Tài liệu SDD & Bổ sung Dependencies
- **Commits**:
  1. `docs(phase-2): add Phase 2 spec, implementation plan, and task breakdown`
  2. `chore(deps): add minhook, microseh, crossbeam-channel, and filesystem feature`
- **Công việc**:
  - [ ] Tạo nhánh `feature/phase-2-capture-engine-team-trials` từ nhánh hiện tại và commit bộ tài liệu SDD Phase 2 (`docs/`).
  - [ ] Cập nhật `Cargo.toml`: thêm `minhook = "0.5"`, `microseh = "1.1"`, `crossbeam-channel = "0.5"`, và thêm `"Win32_Storage_FileSystem"` vào features của `windows`.
- **Kiểm chứng**: `cargo check --lib` biên dịch sạch.

## Task 2: Tầng Pipeline Thuần Rust (Transform, PII Redaction, `AtomicFileSink` & Background Worker)
- **Commit**: `feat(pipeline): implement PII redaction, TrainedChara enrichment, atomic file sink, and background worker`
- **Công việc**:
  - [ ] Tạo `src/pipeline/transform.rs`:
    - `normalize_trained_chara_value(&mut Value)` (ánh xạ đầy đủ legacy root keys + `factorDataArray` + `camelCase`).
    - `enrich_team_trials_json(&mut Value, &HashMap<(i64, i32), Value>) -> (usize, usize)` (khớp theo `(viewer_id, trained_chara_id)` và fallback duy nhất khi `viewer_id == 0`).
    - `redact_pii_fields(&mut Value)` (xóa đệ quy `viewer_id`, `_viewerId`, `owner_viewer_id`, `_ownerViewerId`).
    - `attach_version_metadata(&mut Value)` (`horseACT_version = "1.1.7"`, `howa_version = CARGO_PKG_VERSION`).
  - [ ] Tạo `src/pipeline/atomic_file.rs`: `AtomicFileSink` ghi `.tmp` -> `flush` -> `sync_all` -> `MoveFileExW` / `ReplaceFileW` (kế thừa chuẩn `_UmaNoti`).
  - [ ] Tạo `src/pipeline/worker.rs` & `src/pipeline/mod.rs`: `CaptureEvent`, `resolve_output_dir()`, `CapturePipeline::spawn(...)` với `crossbeam_channel::bounded(64)` sở hữu `TrainedCharaCache`.
  - [ ] Viết bộ test: `tests/pii_redaction_tests.rs`, `tests/trained_chara_enrich_tests.rs`, `tests/atomic_file_tests.rs`, `tests/worker_pipeline_tests.rs`.
- **Kiểm chứng**: `cargo test` (toàn bộ test Phase 1 + 4 bộ test mới của pipeline) vượt qua 100%.

## Task 3: Tầng IL2CPP Metadata Discovery & `ValueReader`
- **Commit**: `feat(il2cpp): implement metadata discovery and read-only ValueReader`
- **Công việc**:
  - [ ] Tạo `src/il2cpp/metadata.rs`: `find_target_image`, `method_address`, `method_is_static`, `find_class`, `find_method_by_name`, `find_methods_by_param_type`.
  - [ ] Tạo `src/il2cpp/reader.rs`: `ValueReader` đọc đệ quy object/struct/array/UTF-16 string/Enum (có cache)/`Obscured*` XOR decryption với `MAX_OBJECT_DEPTH = 50`, `MAX_ARRAY_LENGTH = 2000`, cycle guard `HashSet<usize>`, `field_blacklist` + `keep_fields`, và helper `read_trained_chara_batch`.
  - [ ] Cập nhật `src/il2cpp/mod.rs` để tái xuất `metadata`, `reader` và trả về `Option<Il2CppApi>` sau khi verify thành công.
- **Kiểm chứng**: `cargo check --all-targets` & `cargo test` sạch không lỗi.

## Task 4: Safe `MinHook` Engine & Các Module `TrainedCharaCache` + `TeamTrials`
- **Commit**: `feat(hook): implement safe MinHook engine and capture modules for TrainedChara and TeamTrials`
- **Công việc**:
  - [ ] Tạo `src/hook/engine.rs` & `src/hook/mod.rs`: wrapper `install_hook(target, detour)` tuần tự hóa qua `Mutex` + `safe_capture_guard` bọc `microseh::try_seh` + `std::panic::catch_unwind`.
  - [ ] Tạo `src/modules/mod.rs`: trait `CaptureModule`, enum `ModuleStatus`, `ModuleRegistry`, `CaptureRuntime` (`OnceLock` chứa `Il2CppApi`, `field_blacklist`, `Sender<CaptureEvent>`).
  - [ ] Tạo `src/modules/trained_chara.rs`: `TrainedCharaCacheModule` hook `WorkTrainedCharaData.UpdateAll` (tự nhận diện static/instance ABI) và `Gallop.RaceUtil.SetTrainedCharaData`.
  - [ ] Tạo `src/modules/team_trials.rs`: `TeamTrialsModule` hook `TeamStadiumResult..ctor(CommonResponse)`, đọc dữ liệu với `keep_fields = ["viewer_id"]` và `try_send` sang worker.
- **Kiểm chứng**: `cargo check --all-targets` sạch không warning.

## Task 5: Ghép nối Runtime Phase 2, Tinh chỉnh Coexistence & Kiểm chứng Release Build
- **Commit**: `feat(runtime): wire Phase 2 capture modules into bootstrap lifecycle and verify release build`
- **Công việc**:
  - [ ] Cập nhật `src/bootstrap/mod.rs`:
    - Tăng settle delay khi `hachimi_present` lên `500ms` và re-check `detect_coexisting_mods()` sau khoảng nghỉ để log chính xác `horseACT=true/false`.
    - Khởi động `CapturePipeline`, cài đặt `ModuleRegistry` (`TrainedCharaCacheModule`, `TeamTrialsModule`), và ghi log bảng trạng thái từng module.
    - Xử lý gửi tín hiệu shutdown không chặn khi `on_process_detach`.
  - [ ] Cập nhật `src/lib.rs` xuất `pub mod hook`, `pub mod modules`, `pub mod pipeline`.
  - [ ] Chạy toàn bộ kiểm chứng:
    - `cargo test`
    - `cargo clippy --all-targets -- -D warnings`
    - `cargo build --release --target x86_64-pc-windows-msvc`
    - Kiểm chứng lại `dumpbin /EXPORTS` (17 hàm `version.dll`) và `VersionInfo` trên `howa.dll` release.
- **Kiểm chứng**: 100% tests, clippy và release build đạt chuẩn, sẵn sàng cho người dùng chạy Live Smoke Test Team Trials.

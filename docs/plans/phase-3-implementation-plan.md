# Implementation Plan: Phase 3 — Hardening, Diagnostics, Performance & CI/CD

- **Linked Spec**: [phase-3-hardening-diagnostics-and-ci.md](../specs/phase-3-hardening-diagnostics-and-ci.md)
- **Target Branch**: `feature/phase-3-hardening-diagnostics-ci`
- **Architecture Principle**: Không làm chậm Unity main thread; ghi `status.json` nguyên tử trên luồng nền; CI xác minh tự động 0 crate mạng và đủ 18 PE exports; mọi logic thuần đều có unit/integration test chạy độc lập.

---

## 1. Thiết kế Chi tiết Theo Thành phần

### 1.1. Tối ưu `WorkTrainedCharaData.UpdateAll` (`src/il2cpp/reader.rs` & `src/modules/trained_chara.rs`)
- Tạo cấu trúc thuần Rust `SeenTrainedCharaFilter` (đặt tại `src/pipeline/transform.rs` hoặc `src/modules/mod.rs` để dễ viết integration test mà không phụ thuộc `#[cfg(windows)]`):
  - Lưu `seen: HashSet<(i64, i32)>` đại diện cho cặp `(viewer_id, trained_chara_id)` đã reflect thành công trong phiên chạy.
  - Phương thức:
    - `should_skip(&self, viewer_id: i64, trained_chara_id: i32) -> bool`: trả về `true` nếu `trained_chara_id > 0 && self.seen.contains(&(viewer_id, trained_chara_id))`.
    - `mark_seen(&mut self, viewer_id: i64, trained_chara_id: i32)`: nếu `trained_chara_id > 0`, chèn vào `self.seen`.
- Trong `src/il2cpp/reader.rs`:
  - Mở rộng hàm `read_trained_chara_batch` nhận thêm `seen_filter: Option<&Mutex<SeenTrainedCharaFilter>>` và trả về `BatchReadResult { entries: Vec<RawTrainedChara>, skipped: usize }`.
  - Vì `read_trained_chara_batch` vốn đã đọc `trained_chara_id` và `viewer_id` trước khi gọi `convert_object_to_value`, chỉ cần kiểm tra `seen_filter` ngay trước bước reflect sâu -> nếu đã tồn tại thì tăng `skipped` và `continue`; nếu chưa thì reflect bình thường rồi `mark_seen`.
- Trong `src/modules/trained_chara.rs`:
  - `WorkTrainedCharaData.UpdateAll` truyền `Some(seen_filter)` -> lần đầu (login) đọc đủ 229 veteran, các lần `UpdateAll` sau chỉ đọc veteran mới train xong (`skipped` phần còn lại).
  - `Gallop.RaceUtil.SetTrainedCharaData` truyền `None` (mảng rất nhỏ, luôn phản ánh dữ liệu trận hiện tại).
- Trong `src/pipeline/mod.rs` & `src/pipeline/worker.rs`:
  - Thêm trường `skipped: usize` vào `CaptureEvent::TrainedCharaBatch` để log rõ `"Updated {upserted} trained chara entry(s) (skipped {skipped} unchanged) from {source}; cache size={total}"`.

### 1.2. Runtime Status Snapshot (`src/diagnostics.rs`)
- Tạo module `src/diagnostics.rs` (tái xuất trong `src/lib.rs` để test độc lập):
  - `pub const STATUS_SCHEMA_VERSION: u32 = 1;`
  - `pub enum RuntimeState { Initializing, Active, Degraded, Disabled, Aborted }` (serialize `snake_case`).
  - `pub struct CoexistenceStatus { pub hachimi: bool, pub horse_act: bool }`
  - `pub struct StatusSnapshot`:
    - `schema_version: u32`
    - `howa_version: String`
    - `state: RuntimeState`
    - `proxy_mode: bool`
    - `host_process: String`
    - `updated_at: String` (RFC3339 từ `chrono::Local::now().to_rfc3339_opts(...)`)
    - `symbol_tier: Option<String>`
    - `resolved_symbols: usize`
    - `coexistence: CoexistenceStatus`
    - `modules: BTreeMap<String, String>` (giữ thứ tự ổn định, lowercase `"active"` / `"disabled"` / `"missing"` / `"hook_rejected"` / `"degraded"`)
    - `captures_count: u64`
    - `last_capture_at: Option<String>`
    - `degraded_reason: Option<String>`
  - `default_status_path(game_dir: &Path) -> PathBuf` -> `<game_dir>/howa/status.json`.
  - `write_status_snapshot(path: &Path, snapshot: &StatusSnapshot) -> io::Result<()>`: dùng `AtomicFileSink` ghi JSON pretty.
  - `compute_runtime_state(modules: &BTreeMap<String, String>) -> (RuntimeState, Option<String>)`: suy diễn `Active` vs `Degraded` kèm `degraded_reason` từ trạng thái các module.
- Tích hợp vào `src/il2cpp/mod.rs`, `src/modules/mod.rs`, `src/pipeline/worker.rs`, và `src/bootstrap/mod.rs`:
  - `il2cpp::initialize_and_verify` trả về `Option<InitializedIl2Cpp>` gồm `{ api, tier_name, resolved_symbols }` (thay vì chỉ `Option<Il2CppApi>`).
  - `install_default_modules` trả về `BTreeMap<String, ModuleStatus>` để báo cáo chính xác vào `StatusSnapshot`.
  - `PipelineConfig` nhận thêm `status_path: Option<PathBuf>` (chỉ `Some(...)` khi `config.diagnostics == true`) và `initial_status: Option<StatusSnapshot>`.
  - `CapturePipeline` worker sở hữu `Option<StatusSnapshot>`: ghi `status.json` ngay sau khi khởi động (hoặc khi nhận `CaptureEvent::UpdateStatus`) và tự động cập nhật `captures_count += 1` + `last_capture_at` mỗi khi lưu thành công `TT-*.json`.
  - Với các nhánh thoát sớm trước khi spawn pipeline (`enabled: false`, `Anti-Cheat Canary`, hoặc `IL2CPP init failed`): ghi `status.json` trực tiếp trên luồng `howa-loader-worker` (đã ngoài `DllMain`) nếu `config.diagnostics == true`.

### 1.3. GitHub Actions CI/CD (`.github/workflows/`)
- `.github/workflows/ci.yml`:
  - `runs-on: windows-latest`, cài Rust toolchain với `rustfmt` & `clippy`, cache cargo (`Swatinem/rust-cache@v2`).
  - Steps: `cargo fmt --all -- --check` -> `cargo clippy --all-targets -- -D warnings` -> `cargo test --all-targets` -> Zero-Network-Crate PowerShell check trên `Cargo.lock` -> `cargo build --release` -> tìm `dumpbin.exe` qua `vswhere.exe` và xác minh đủ 18 exports (`DllMain` + 17 hàm `version.dll`).
- `.github/workflows/release.yml`:
  - Trigger `push: tags: ['v*.*.*']` và `workflow_dispatch`.
  - `permissions: contents: write`.
  - Chạy lại bộ kiểm tra (clippy, test, zero-network audit, release build, 18-export check).
  - Chuẩn bị `dist/version.dll`, `dist/howa.dll`, và `dist/SHA256SUMS.txt` (dùng `Get-FileHash -Algorithm SHA256`, xuất định dạng `<hash_lowercase>  <filename>` chuẩn `sha256sum`).
  - Dùng `softprops/action-gh-release@v2` tạo release với `generate_release_notes: true`.

### 1.4. Tài liệu & Quản trị Cộng đồng
- `README.md`: Tiếng Anh chuẩn open-source (cùng cấu trúc súc tích, rõ ràng, phù hợp cộng đồng Umamusume Global), bao gồm: Overview, Safety & Privacy Guarantees, Installation (Manual + Proton/Steam Deck), Configuration, Building from Source, Coexistence with Hachimi Edge, License (GPLv3) & Disclaimer.
- `SECURITY.md`: Chính sách bảo mật, cam kết Zero-PII, quy trình báo cáo lỗ hổng / thay đổi anti-cheat.
- `.github/ISSUE_TEMPLATE/`:
  - `config.yml` (`blank_issues_enabled: false`)
  - `bug_capture.yml`
  - `crash_compat.yml`
  - `game_update_drift.yml`

---

## 2. Thứ tự Triển khai & Chiến lược Commit (Atomic Commits)

Mọi thay đổi được thực hiện trên nhánh `feature/phase-3-hardening-diagnostics-ci`:
1. **Commit 1 (`docs`)**: Đưa Spec, Plan, Tasks Phase 3 lên nhánh `feature/phase-3-hardening-diagnostics-ci`.
2. **Commit 2 (`perf`)**: Hiện thực `SeenTrainedCharaFilter` & tối ưu `WorkTrainedCharaData.UpdateAll` kèm unit tests.
3. **Commit 3 (`feat`)**: Hiện thực `src/diagnostics.rs` (`status.json` atomic writer + PII-free schema), nối vào `il2cpp`, `modules`, `pipeline`, `bootstrap` kèm `tests/diagnostics_tests.rs`.
4. **Commit 4 (`ci`)**: Thêm `.github/workflows/ci.yml` và `.github/workflows/release.yml`.
5. **Commit 5 (`docs`)**: Thêm `README.md`, `SECURITY.md`, và `.github/ISSUE_TEMPLATE/*`.

---

## 3. Kế hoạch Kiểm chứng (Verification Plan)
1. Chạy `cargo fmt --all -- --check`
2. Chạy `cargo clippy --all-targets -- -D warnings`
3. Chạy `cargo test --all-targets` (tất cả test Phase 1 + Phase 2 + Phase 3 mới đều pass)
4. Chạy local Zero-Network-Crate audit trên `Cargo.lock`
5. Build `cargo build --release` và kiểm chứng `dumpbin /EXPORTS target\release\howa.dll` (đủ 18 exports)
6. Hướng dẫn người dùng kiểm thử thực tế trên game (Smoke Test Matrix `T01`, `T04`, `T05`, `T08`, `T09`) và xác nhận `howa/status.json` + log `skipped N unchanged`.

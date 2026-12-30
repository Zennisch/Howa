# Task List: Phase 3 — Hardening, Diagnostics, Performance & CI/CD

- **Linked Spec**: [phase-3-hardening-diagnostics-and-ci.md](../specs/phase-3-hardening-diagnostics-and-ci.md)
- **Linked Plan**: [phase-3-implementation-plan.md](../plans/phase-3-implementation-plan.md)
- **Target Branch**: `feature/phase-3-hardening-diagnostics-ci`

---

## Nhóm 1: Khởi tạo Nhánh & Tài liệu SDD
- [ ] **T3.1** Tạo nhánh `feature/phase-3-hardening-diagnostics-ci` từ `master` và commit bộ tài liệu SDD Phase 3 (`spec`, `plan`, `tasks`).

## Nhóm 2: Tối ưu `WorkTrainedCharaData.UpdateAll` (Performance)
- [ ] **T3.2** Thêm `SeenTrainedCharaFilter` (pure Rust, test được không cần Windows) để lọc `(viewer_id, trained_chara_id)` đã reflect trong phiên chạy.
- [ ] **T3.3** Cập nhật `read_trained_chara_batch` (`src/il2cpp/reader.rs`), `TrainedCharaCacheModule` (`src/modules/trained_chara.rs`), và `CaptureEvent::TrainedCharaBatch` (`src/pipeline/mod.rs`, `src/pipeline/worker.rs`) để bỏ qua veteran không đổi và ghi log `skipped N unchanged`.
- [ ] **T3.4** Bổ sung unit test cho `SeenTrainedCharaFilter` (kiểm tra lần 1 đọc mới, lần 2 skip, veteran ID mới vẫn đọc, ID <= 0 không bao giờ bị skip).

## Nhóm 3: Diagnostics Snapshot `howa/status.json`
- [ ] **T3.5** Hiện thực `src/diagnostics.rs` (`StatusSnapshot`, `RuntimeState`, `CoexistenceStatus`, `compute_runtime_state`, `default_status_path`, `write_status_snapshot` dùng `AtomicFileSink`) và tái xuất trong `src/lib.rs`.
- [ ] **T3.6** Cập nhật `il2cpp::initialize_and_verify` trả về metadata (`tier_name`, `resolved_symbols`), `install_default_modules` trả về `BTreeMap<String, ModuleStatus>`, và nối `StatusSnapshot` vào `CapturePipeline` + `bootstrap/mod.rs` (kể cả các nhánh `disabled`, `aborted`, `degraded` và cập nhật `captures_count` / `last_capture_at` sau mỗi trận Team Trials).
- [ ] **T3.7** Viết integration test `tests/diagnostics_tests.rs` kiểm chứng schema `status.json`, suy diễn `Active`/`Degraded`, ghi atomic, tôn trọng `diagnostics: false`, và 0% PII.

## Nhóm 4: GitHub Actions CI/CD
- [ ] **T3.8** Tạo `.github/workflows/ci.yml` (`fmt`, `clippy -D warnings`, `test`, Zero-Network-Crate audit trên `Cargo.lock`, `cargo build --release`, và `dumpbin /EXPORTS` 18 exports check).
- [ ] **T3.9** Tạo `.github/workflows/release.yml` (trigger tag `v*.*.*`, `permissions: contents: write`, build & kiểm chứng, xuất `version.dll`, `howa.dll`, `SHA256SUMS.txt` lên GitHub Release).

## Nhóm 5: Tài liệu & Quản trị Open-Source
- [ ] **T3.10** Viết `README.md` (giới thiệu, cam kết an toàn/offline/zero-PII, hướng dẫn cài đặt Windows & Proton/Steam Deck, cấu hình, build từ source, Disclaimer ToS & GPLv3).
- [ ] **T3.11** Viết `SECURITY.md` và bộ 4 tệp `.github/ISSUE_TEMPLATE/{config.yml,bug_capture.yml,crash_compat.yml,game_update_drift.yml}`.

## Nhóm 6: Kiểm chứng & Bàn giao Exit Gate 3
- [ ] **T3.12** Chạy toàn bộ cổng kiểm tra cục bộ: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, Zero-Network-Crate audit, `cargo build --release`, và kiểm tra `dumpbin /EXPORTS` (đủ 18 exports).
- [ ] **T3.13** Rà soát `git log` / `git diff` sạch sẽ theo chuẩn Conventional Commits, bàn giao danh sách Smoke Test Matrix (`T01`, `T04`, `T05`, `T08`, `T09`) để người dùng kiểm chứng thực tế trên game.

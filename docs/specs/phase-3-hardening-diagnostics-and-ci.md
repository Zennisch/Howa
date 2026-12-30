# Specification: Phase 3 — Hardening, Diagnostics, Performance & CI/CD

- **Status**: Approved
- **Target Repository**: `D:\05_Project\howa` (`https://github.com/Zennisch/Howa`)
- **Target Branch**: `feature/phase-3-hardening-diagnostics-ci`
- **Rust Edition / Target**: Rust `2024`, `x86_64-pc-windows-msvc`
- **Prerequisite**: Phase 2 Exit Gate Passed (`hachimi=true, horseACT=true`, 229 veterans cached, 15/15 player horses enriched, `TT-*.json` verified in Hakuraku).

---

## 1. Mục tiêu (Objective)

Đưa `Howa` từ trạng thái **MVP chạy được (Phase 2)** lên trạng thái **sẵn sàng phát hành cộng đồng (Production-Ready v0.1.0)** trước khi tích hợp 1-click vào `UmaHowa` Desktop (Phase 4):
1. **Tối ưu hiệu năng Unity Main Thread**: Loại bỏ việc reflect lặp lại toàn bộ danh sách Veteran (`WorkTrainedCharaData.UpdateAll`) đối với các `trained_chara_id` đã có sẵn trong bộ nhớ, giảm tối đa giật/khựng khi chuyển màn hình hoặc chạy song song `horseACT`.
2. **Tệp Trạng thái Chẩn đoán (`howa/status.json`)**: Ghi nguyên tử trạng thái runtime của `Howa` (phiên bản, chế độ proxy, tầng giải mã IL2CPP, trạng thái từng module, thời điểm xuất file gần nhất — **0% PII**) để `UmaHowa` Desktop đọc trực tiếp ở Phase 4 và hỗ trợ chẩn đoán nhanh khi game cập nhật (xử lý sự cố `I04`).
3. **Chuẩn hóa Kiểm thử & Tự động hóa CI/CD (GitHub Actions)**:
   - Tự động hóa kiểm tra chất lượng (`fmt`, `clippy -D warnings`, `test`, `release build`, xác minh 18 PE exports và xác minh **0 crate mạng** trong `Cargo.lock`) trên mỗi push/PR.
   - Tự động hóa quy trình phát hành GitHub Release (`howa.dll`, `version.dll`, `SHA256SUMS.txt`) khi gắn tag `v*.*.*`.
4. **Hoàn thiện Tài liệu & Quản trị Cộng đồng (Open-Source Governance)**: `README.md`, `SECURITY.md`, và bộ 3 GitHub Issue Templates YAML (khóa blank issue, nhắc nhở bảo vệ `viewer_id`/PII).
5. **Hoàn thành Ma trận Kiểm thử Thực địa (Smoke Test Matrix `T01`–`T10`)**.

---

## 2. Phạm vi & Phi phạm vi (Scope & Non-Goals)

### Trong phạm vi Phase 3 (In-Scope)
- **Tối ưu `TrainedCharaCacheModule` (`src/il2cpp/reader.rs`, `src/modules/trained_chara.rs`)**:
  - Thêm bộ lọc nhẹ (in-memory `HashSet<i64>` với `Mutex` chỉ dùng cho fast-path kiểm tra ID) ghi nhận các `trained_chara_id` đã được reflect thành công trong phiên chạy hiện tại.
  - Ở `WorkTrainedCharaData.UpdateAll`: chỉ đọc `trained_chara_id` (1 trường nguyên thủy / `ObscuredInt` cực nhanh) trước; nếu ID đã từng được reflect trong phiên này thì **bỏ qua reflect sâu** phần tử đó. Với veteran mới train xong (ID mới chưa có trong tập), reflect đầy đủ như bình thường.
  - Giữ nguyên hành vi reflect đầy đủ cho `RaceUtil.SetTrainedCharaData` (mảng rất nhỏ, chỉ 12–18 ngựa trong trận, đồng thời cập nhật dữ liệu mới nhất nếu cần).
- **Runtime Status Snapshot (`src/diagnostics.rs`)**:
  - Xuất tệp `<GameDir>\howa\status.json` bằng `AtomicFileSink` (khi `config.diagnostics == true`).
  - Schema cố định `schema_version: 1`, **tuyệt đối không chứa PII** (`viewer_id`, đường dẫn chứa tên người dùng chỉ hiển thị nếu cần hoặc chuẩn hóa rõ ràng; không ghi thông tin tài khoản).
  - Cập nhật tại các mốc sự kiện chính (không polling định kỳ):
    1. Sau khi khởi tạo xong (`Bootstrap` + `SymbolResolver` + `ModuleRegistry`).
    2. Sau khi xuất thành công một tệp `TT-*.json` (cập nhật `last_capture_at`, `captures_count`).
    3. Khi phát hiện Anti-Cheat Canary hoặc bị tắt bởi `config.enabled = false` (`state = "aborted"` / `"disabled"`).
- **Kiểm tra tuân thủ `config.diagnostics`**:
  - Khi `config.diagnostics == false`, không ghi `status.json` (vẫn giữ `howa.log` ở mức tối thiểu `WARN`/`ERROR` hoặc ghi 1 dòng khởi động ngắn gọn để dễ hỗ trợ).
- **GitHub Actions CI/CD (`.github/workflows/`)**:
  - `ci.yml`: chạy trên `windows-latest` cho mọi push/PR vào `master` và `feature/*`.
  - `release.yml`: chạy khi push tag `v*.*.*`, build `x86_64-pc-windows-msvc`, đóng gói `howa.dll` + `version.dll` + `SHA256SUMS.txt` và phát hành GitHub Release.
- **Tài liệu & Quản trị Repo**:
  - `README.md` (giới thiệu, cam kết Read-Only / Offline / Zero-PII, hướng dẫn cài đặt thủ công & Proton/Steam Deck `WINEDLLOVERRIDES`, hướng dẫn build từ source, miễn trừ trách nhiệm ToS/GPLv3).
  - `SECURITY.md` (chính sách bảo mật, báo cáo nghi vấn anti-cheat / PII leak).
  - `.github/ISSUE_TEMPLATE/{config.yml,bug_capture.yml,crash_compat.yml,game_update_drift.yml}`.
- **Unit & Integration Tests mới**:
  - Test schema & atomic write cho `status.json` (`tests/diagnostics_tests.rs`).
  - Test logic deduplication `trained_chara_id` (`tests/trained_chara_enrich_tests.rs` hoặc test module riêng).
  - Test xác nhận `status.json` không chứa PII.

### Ngoài phạm vi Phase 3 (Out-of-Scope — Dành cho Phase 4+)
- Chưa viết code tích hợp phía ứng dụng desktop `UmaHowa` (UI cài 1-click, SAC Pre-Flight Probe, Remote Kill-Switch).
- Chưa tích hợp ký số Authenticode (SignPath / Azure Artifact Signing) vào `release.yml` trong Phase này (sẽ thiết kế `release.yml` sạch sẽ để cắm bước ký số vào sau khi đăng ký SignPath thành công).
- Chưa thêm module thu thập game mode mới (Champions Meeting, Room Match, Career, TP/RP).

---

## 3. Đặc tả Yêu cầu Chi tiết (Functional & Technical Specifications)

### 3.1. Tối ưu `UpdateAll` Deduplication (`TrainedCharaCacheModule`)
- **Bối cảnh thực nghiệm từ Phase 2**: Mỗi lần `WorkTrainedCharaData.UpdateAll` được game gọi (khi đăng nhập, nhận quà, hoặc cập nhật danh sách Veteran), game truyền mảng toàn bộ Veteran (ví dụ 229 phần tử). Reflect sâu toàn bộ 229 object cùng cây `succession_chara_array` / `race_result_list` trên Unity main thread ở mỗi lần gọi lại là không cần thiết vì một Veteran đã train xong có `trained_chara_id` cố định và không thay đổi chỉ số/skill/factor.
- **Cơ chế tối ưu**:
  - Giữ một tập `SEEN_TRAINED_CHARA_IDS: Mutex<HashSet<i64>>` (khởi tạo rỗng mỗi phiên game).
  - Trong `read_trained_chara_batch_filtered(api, arr, blacklist, seen_ids)`:
    - Duyệt từng phần tử `elem` của mảng `TrainedChara[]`.
    - Đọc nhanh trường `trained_chara_id` của `elem` (hỗ trợ cả `i32`/`i64` nguyên thủy và `ObscuredInt`/`ObscuredLong`).
    - Nếu đọc được `id > 0` và `seen_ids.contains(&id)` -> **bỏ qua** (tăng bộ đếm `skipped`).
    - Nếu chưa có (hoặc không đọc được ID nhanh) -> reflect đầy đủ như hiện tại; nếu có `id > 0`, thêm vào `seen_ids`.
  - Log tóm tắt: `"Updated {new} trained chara entry(s) (skipped {skipped} unchanged) from WorkTrainedCharaData.UpdateAll; cache size={total}"`.
- **Ràng buộc an toàn**:
  - Nếu một phần tử không tìm thấy field `trained_chara_id` (game đổi tên field), hệ thống fallback về reflect bình thường (không bỏ sót dữ liệu).
  - Không thay đổi định dạng dữ liệu đầu ra hay hành vi làm giàu `TT-*.json`.

### 3.2. Hợp đồng Tệp Trạng thái `howa/status.json` (`src/diagnostics.rs`)
Đường dẫn: `<GameDir>\howa\status.json` (cùng thư mục với `howa.log` và `config.json`).

```json
{
  "schema_version": 1,
  "howa_version": "0.1.0",
  "state": "active",
  "proxy_mode": true,
  "host_process": "UmamusumePrettyDerby.exe",
  "updated_at": "2026-12-30T22:02:55.117+09:00",
  "symbol_tier": "DirectExport",
  "resolved_symbols": 234,
  "coexistence": {
    "hachimi": true,
    "horse_act": false
  },
  "modules": {
    "trained_chara_cache": "active",
    "team_trials": "active"
  },
  "captures_count": 1,
  "last_capture_at": "2026-12-30T22:02:55.101+09:00",
  "degraded_reason": null
}
```

- Các giá trị hợp lệ của `state`:
  - `"initializing"` — Đang đợi `GameAssembly.dll` / giải mã symbol.
  - `"active"` — Tất cả module được bật đều ở trạng thái `Active`.
  - `"degraded"` — Ít nhất 1 module được bật ở trạng thái `Missing` / `HookRejected` / `Degraded` (kèm `degraded_reason` ngắn gọn để `UmaHowa` hiển thị thông báo `I04`).
  - `"disabled"` — Người dùng đặt `enabled: false` trong `howa/config.json`.
  - `"aborted"` — Dừng an toàn do Anti-Cheat Canary hoặc lỗi khởi tạo không thể phục hồi.
- **Quy tắc ghi**:
  - Ghi bằng `AtomicFileSink` trên luồng nền (không ghi trên Unity main thread, không ghi trong `DllMain`).
  - Không bao giờ chứa `viewer_id` hay dữ liệu tài khoản.

### 3.3. Quy trình CI/CD trên GitHub Actions (`.github/workflows/`)

#### A. Continuous Integration (`ci.yml`)
- Trigger: `push` (nhánh `master`, `feature/**`, `bugfix/**`) và `pull_request` vào `master`.
- Runner: `windows-latest` (MSVC toolchain mặc định của Rust `stable`).
- Các bước kiểm tra bắt buộc (fail-fast nếu có bất kỳ lỗi nào):
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --all-targets -- -D warnings`
  3. `cargo test --all-targets`
  4. **Zero-Network-Crate Audit**: Script PowerShell quét `Cargo.lock` đảm bảo không có crate mạng (`reqwest`, `ureq`, `hyper`, `tokio`, `curl`, `tungstenite`, `socket2`, `rustls`, `native-tls`).
  5. `cargo build --release`
  6. **PE Export Verification**: Chạy `dumpbin /EXPORTS target\release\howa.dll` (qua Visual Studio Developer environment có sẵn trên `windows-latest`) và assert có đủ 18 exports (`DllMain` + 17 hàm chuẩn của `version.dll`).

#### B. Automated Release (`release.yml`)
- Trigger: `push` tag dạng `v*.*.*` (ví dụ `v0.1.0`) hoặc `workflow_dispatch`.
- `permissions: contents: write` (tuân thủ nguyên tắc quyền tối thiểu).
- Chạy đầy đủ kiểm tra (`test`, `clippy`, `zero-network audit`, `PE export check`).
- Đóng gói artifacts vào thư mục `dist/`:
  - `version.dll` (bản sao của `target/release/howa.dll` — dùng trực tiếp để thả vào thư mục game).
  - `howa.dll` (cùng nhị phân, dành cho kịch bản late-attach / test).
  - `SHA256SUMS.txt` (mã băm SHA-256 chuẩn cho cả hai tệp).
- Tự động tạo GitHub Release tương ứng với tag, đính kèm 3 tệp trên và tự sinh release notes (`generate_release_notes: true`).

### 3.4. Tài liệu & Quản trị Cộng đồng
1. **`README.md`**:
   - Giới thiệu ngắn gọn về `Howa`, mối quan hệ với `UmaHowa`, `Hachimi Edge`, `hakuraku`.
   - Bảng cam kết an toàn: **Read-Only**, **100% Offline**, **Zero PII**, **Coexistence with Hachimi Edge**, **GPLv3 Open Source**.
   - Hướng dẫn cài đặt thủ công (copy `version.dll` vào thư mục game, xác minh SHA-256) và hướng dẫn **Linux / Steam Deck (Proton)**: `WINEDLLOVERRIDES="version=n,b" %command%` (hoặc `WINEDLLOVERRIDES="winhttp,version=n,b" %command%` khi dùng cùng Hachimi).
   - Hướng dẫn cấu hình `howa/config.json` & đường dẫn xuất file mặc định `%LOCALAPPDATA%\UmaHowa\captures\Team trials\`.
   - Hướng dẫn build từ mã nguồn (`cargo build --release`).
   - Mục **Disclaimer & Terms of Service** rõ ràng (không liên kết Cygames, người dùng tự chịu trách nhiệm theo GPLv3).
2. **`SECURITY.md`**:
   - Chính sách không thu thập PII (`viewer_id`).
   - Hướng dẫn báo cáo sự cố bảo mật hoặc nghi vấn thay đổi anti-cheat từ bản cập nhật game.
3. **`.github/ISSUE_TEMPLATE/`**:
   - `config.yml`: `blank_issues_enabled: false`.
   - `bug_capture.yml`: Báo lỗi xuất dữ liệu / sai schema (có hộp cảnh báo cấm đính kèm `viewer_id` / ảnh lộ Trainer ID).
   - `crash_compat.yml`: Báo lỗi crash / xung đột phần mềm (AV, SAC, Hachimi, Overlay).
   - `game_update_drift.yml`: Báo game vừa cập nhật làm gãy hook (kèm trường Steam Build ID và `howa.log` / `status.json`).

---

## 4. Tiêu chí Nghiệm thu (Exit Gate 3)

Phase 3 được coi là hoàn thành khi đạt đủ 5 điều kiện:
1. **CI Xanh 100% trên GitHub**: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, Zero-Network-Crate Audit, và PE 18-export check đều pass trên `windows-latest`.
2. **Tối ưu `UpdateAll` được xác minh**: Unit test xác nhận lần `UpdateAll` thứ 2 bỏ qua các `trained_chara_id` đã cache và chỉ reflect veteran mới; log thực tế trên game hiển thị `skipped N unchanged`.
3. **Diagnostics `status.json` hoạt động chuẩn**: Sinh đúng `<GameDir>\howa\status.json` với đầy đủ thông tin module, `captures_count`, `last_capture_at`, và **0 kết quả khớp PII**.
4. **Hoàn thiện Repo Open-Source**: `README.md`, `SECURITY.md`, và `.github/ISSUE_TEMPLATE/*` đầy đủ, rõ ràng, nhất quán với `NOTICE.md` và `LICENSE` (GPLv3).
5. **Smoke Test Matrix Thực địa**: Vượt qua các kịch bản trọng yếu (`T01` Standalone không Hachimi, `T04` Full stack Hachimi + horseACT, `T05` See All Results, `T08` PII Audit trên cả `howa.log`, `status.json`, và `TT-*.json`, `T09` Config hỏng).

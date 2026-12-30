# Specification: Phase 2 — Capture Engine, `TrainedChara` Cache & Team Trials Pipeline

- **Status**: Approved
- **Target Repository**: `D:\05_Project\howa`
- **Target Branch**: `feature/phase-2-capture-engine-team-trials`
- **Rust Edition / Target**: Rust `2024`, `x86_64-pc-windows-msvc`
- **Prerequisite**: Phase 1 Exit Gate Passed (`DirectExport` 234 symbols, `umamusume.dll` 18,428 classes verified live alongside `Hachimi Edge`).

---

## 1. Mục tiêu (Objective)

Xây dựng hoàn chỉnh **động cơ thu thập dữ liệu chỉ đọc (Phase 2)** để `Howa` tự trích xuất trọn vẹn dữ liệu trận đấu **Team Trials** (`TT-YYYYMMDD_HHMMSS_mmm.json`) tương thích ngược 100% với `UmaHowa` / `hakuraku` mà không cần `horseACT`, đồng thời:
1. **Chạy hoàn toàn bất đồng bộ (Zero I/O trên Unity Main Thread)**: Hook chỉ đọc đồ thị đối tượng IL2CPP thành dữ liệu sở hữu (owned Rust data) trong lớp bọc chống sập kép (`microseh` + `catch_unwind`), sau đó đẩy qua kênh non-blocking sang luồng nền.
2. **Khắc phục lỗi hụt `trained_chara_data` của `horseACT`**: Nạp cache `TrainedChara` ngay từ `WorkTrainedCharaData.UpdateAll` (lúc đăng nhập/cập nhật Veteran) kết hợp `RaceUtil.SetTrainedCharaData`, đảm bảo ngựa đội nhà luôn có đủ Support Cards & Factors kể cả khi bấm *"See All Results"* bỏ qua xem trận 3D.
3. **Ghi đĩa nguyên tử & Sạch PII tuyệt đối**: Sử dụng `AtomicFileSink` (`.tmp` -> `flush`/`sync_all` -> `MoveFileExW`/`ReplaceFileW`) và xóa đệ quy toàn bộ trường `viewer_id` trước khi ghi file.
4. **Kiến trúc Module mở rộng (`CaptureModule` + `ModuleRegistry`)**: Chịu lỗi theo từng module (Degraded Mode) và sẵn sàng cắm thêm các module sau này (CM, Room Match, Career, Veterans, TP/RP).

---

## 2. Phạm vi & Phi phạm vi (Scope & Non-Goals)

### Trong phạm vi Phase 2 (In-Scope)
- Bổ sung dependencies tối giản trong `Cargo.toml`: `minhook`, `microseh`, `crossbeam-channel`, và thêm feature `Win32_Storage_FileSystem` của `windows`. *(Tuyệt đối không thêm bất kỳ crate mạng nào).*
- **Tầng Hook an toàn (`src/hook/engine.rs`)**: Wrapper quanh `MinHook` + `safe_capture_guard` (`microseh::try_seh` + `std::panic::catch_unwind`).
- **Tầng Metadata & Reflection IL2CPP (`src/il2cpp/metadata.rs`, `src/il2cpp/reader.rs`)**:
  - Tìm kiếm class/method trong `umamusume.dll` theo tên & kiểu tham số; lấy địa chỉ hàm gốc (`MethodInfo.methodPointer`).
  - `ValueReader` đọc đệ quy object, struct, array, `Il2CppString` UTF-16, Enum (có cache), và giải mã `ACTk` `Obscured*` (`ObscuredInt`/`Long`/`Bool`/`Float`/`Double`) thành `serde_json::Value`.
- **Tầng Module Nghiệp vụ (`src/modules/`)**:
  - `mod.rs`: `CaptureModule` trait, `ModuleStatus` (`Active`, `Disabled`, `Missing`, `HookRejected`, `Degraded`), `ModuleRegistry`.
  - `trained_chara.rs`: `TrainedCharaCacheModule` hook `WorkTrainedCharaData.UpdateAll` và `RaceUtil.SetTrainedCharaData`.
  - `team_trials.rs`: `TeamTrialsModule` hook `TeamStadiumResult..ctor(CommonResponse)`.
- **Tầng Xử lý Nền & Lưu trữ Nguyên tử (`src/pipeline/`)**:
  - `worker.rs`: Luồng nền độc lập sở hữu hoàn toàn `TrainedCharaCache` (không tranh chấp khóa với game thread!), thực hiện chuẩn hóa key, ghép `trained_chara_data`, xóa PII (`viewer_id`), gắn metadata phiên bản và ghi file.
  - `atomic_file.rs`: `AtomicFileSink` kế thừa từ `_UmaNoti`.
- **Tinh chỉnh Coexistence từ thực nghiệm Phase 1**: Tăng `settle delay` khi phát hiện `Hachimi` lên `500ms` và kiểm tra lại sự hiện diện của `horseACT.dll` *sau* khoảng chờ để log chẩn đoán chính xác.
- Bộ Unit & Integration Tests độc lập (`cargo test`) cho PII redaction, key normalization & enrichment, atomic file stress read, và pipeline worker FIFO.

### Ngoài phạm vi Phase 2 (Out-of-Scope — Dành cho Phase 3+)
- Chưa cài hook cho Champions Meeting (`RaceInfo`), Room Match, Practice, Career, xuất `veterans.json` độc lập hay TP/RP (`_UmaNoti`).
- Chưa xây dựng UI quản lý 1-click phía ứng dụng desktop `UmaHowa`.

---

## 3. Đặc tả Yêu cầu Chi tiết (Functional & Technical Specifications)

### 3.1. Safe Hook Engine (`src/hook/engine.rs`)
- Sử dụng `minhook::MinHook::create_hook` + `enable_hook` (được tuần tự hóa bằng `Mutex<()>` nội bộ để tránh tranh chấp khi cài nhiều hook).
- Cung cấp hàm bọc `safe_capture_guard<F: FnOnce() + UnwindSafe>(label: &str, f: F)`:
  - Bọc ngoài bằng `microseh::try_seh` (chặn Access Violation mức phần cứng x64) và bên trong bằng `std::panic::catch_unwind`.
  - Nếu xảy ra lỗi SEH hoặc panic, chỉ ghi tối đa 1 dòng cảnh báo (có giới hạn tần suất tránh spam log) và trả điều khiển sạch về game — **tuyệt đối không để panic/SEH xuyên qua ranh giới FFI**.
- **Quy tắc bất khả xâm phạm**:
  1. Mọi hook FFI phải gọi hàm gốc (trampoline) **trước tiên**, giữ nguyên toàn bộ tham số và giá trị trả về.
  2. Khi `DllMain` nhận `DLL_PROCESS_DETACH` với `reserved != null` (tắt game), **không gọi `MinHook::remove_hook`** để tránh đụng độ teardown với `Hachimi-Edge` / `horseACT`.

### 3.2. IL2CPP Metadata Discovery (`src/il2cpp/metadata.rs`)
- `find_target_image(api: &Il2CppApi) -> Option<*const Il2CppImage>`: tìm `umamusume.dll` (fallback `umamusume`, `Assembly-CSharp`, `Gallop`).
- `method_address(method: *const Il2CppMethod) -> Option<usize>`: đọc con trỏ đầu tiên (`*(method as *const usize)`), trả về `None` nếu bằng `0`.
- `method_is_static(api, method) -> bool`: kiểm tra cờ `METHOD_ATTRIBUTE_STATIC` (`0x0010`) qua `il2cpp_method_get_flags` để xác nhận chính xác ABI có hay không có tham số `this`!
- `find_methods_by_param_type(api, image, param_substr)`: duyệt các class trong `image` 1 lần khi khởi động để tìm các ứng viên:
  - **Team Trials**: `class_name.contains("TeamStadiumResult") && method_name == ".ctor"` nhận tham số chứa `"CommonResponse"`.
  - **Veteran UpdateAll**: `class_name.contains("WorkTrainedCharaData") && method_name.contains("UpdateAll")` nhận tham số chứa `"TrainedChara[]"`.
  - **RaceUtil SetTrainedCharaData**: tìm trực tiếp class `Gallop.RaceUtil` bằng `il2cpp_class_from_name` và method `SetTrainedCharaData` (1 tham số).

### 3.3. IL2CPP `ValueReader` (`src/il2cpp/reader.rs`)
- Chuyển đổi chỉ đọc từ con trỏ đối tượng IL2CPP sống (`*mut Il2CppObject`) sang `serde_json::Value` sở hữu hoàn toàn bởi Rust:
  - **Giới hạn an toàn**: `MAX_OBJECT_DEPTH = 50`, `MAX_ARRAY_LENGTH = 2000`, `visited: HashSet<usize>` chống vòng lặp tham chiếu (cycle).
  - **Kiểu nguyên thủy**: `0x02` (`bool`), `0x03..=0x09` (`i32` / số nguyên <= 32-bit), `0x0A..=0x0B` (`i64`), `0x0C` (`f32`), `0x0D` (`f64`).
  - **Chuỗi `String`**: đọc độ dài `i32` tại `+0x10` và buffer UTF-16 tại `+0x14` (kiểm tra `len >= 0 && len <= 1_000_000` trước khi `from_raw_parts`).
  - **Mảng (`*[]`)**: hỗ trợ `Int32[]`, `Single[]`, `Byte[]`, `Boolean[]`, mảng reference (con trỏ tại `+0x20`), và mảng struct/enum (tính stride bằng `il2cpp_class_value_size`).
  - **Struct (`0x11`)**:
    - Nếu tên class bắt đầu bằng `"Obscured"` (`ObscuredInt`, `ObscuredLong`, `ObscuredBool`, `ObscuredFloat`, `ObscuredDouble`): đọc `hiddenValue` & `currentCryptoKey` (offset unboxed `field_offset - 0x10`) và giải mã XOR.
    - Nếu là Enum (`il2cpp_class_is_enum`): tra cứu bảng cache tên Enum từ các static literal field.
    - Các struct khác: đọc đệ quy từng instance field tại `field_offset - 0x10`.
  - **Lọc trường (`field_blacklist` + `keep_fields`)**: Bỏ qua các trường nằm trong `config.field_blacklist`, trừ khi trường đó nằm trong `keep_fields` tạm thời (ví dụ giữ `"viewer_id"` trong RAM khi đọc `TeamTrials` hoặc `TrainedChara` để ghép cache, sau đó xóa sạch ở Background Worker).

### 3.4. Hệ thống Module & Luồng Xử lý Bất đồng bộ (`src/modules/` & `src/pipeline/`)

```mermaid
sequenceDiagram
    participant Game as Unity Main Thread (IL2CPP)
    participant Hook as Howa Hook (SEH + catch_unwind)
    participant Chan as Bounded Channel (cap=64)
    participant Worker as Background Worker (Owns Cache)
    participant Disk as AtomicFileSink (.tmp -> MoveFileExW)

    Game->>Hook: WorkTrainedCharaData.UpdateAll(TrainedChara[])
    Hook->>Game: Call original trampoline FIRST
    Hook->>Hook: ValueReader -> Vec<RawTrainedChara>
    Hook-->>Chan: try_send(TrainedCharaBatch) [Non-blocking]
    Chan->>Worker: Normalize keys & upsert (viewer_id, trained_chara_id)

    Game->>Hook: TeamStadiumResult..ctor(CommonResponse)
    Hook->>Game: Call original trampoline FIRST
    Hook->>Hook: ValueReader(keep=["viewer_id"]) -> Owned Value
    Hook-->>Chan: try_send(TeamTrials { captured_at, payload }) [Non-blocking]
    Chan->>Worker: Enrich horses from Cache -> Strip viewer_id -> Add versions
    Worker->>Disk: Write .TT-*.tmp -> sync_all -> MoveFileExW -> TT-*.json
```

- **Lợi ích của thiết kế Worker-Owned Cache**:
  - Luồng game **không bao giờ** phải chờ khóa `Mutex`/`RwLock` của `TrainedCharaCache`.
  - Thứ tự FIFO của kênh `crossbeam_channel` đảm bảo mọi sự kiện `UpdateAll` / `SetTrainedCharaData` xảy ra trước trận đấu đều đã được nạp vào cache trước khi sự kiện `TeamTrials` được làm giàu.
  - Nếu kênh đầy (trường hợp bất thường hiếm gặp), `try_send` hủy sự kiện an toàn và ghi 1 dòng cảnh báo, **tuyệt đối không chặn luồng game**.

### 3.5. Hợp đồng Chuẩn hóa, Xóa PII & Đường dẫn Xuất File
- **Đường dẫn gốc mặc định (khi `config.output_dir == null`)**:
  - Ưu tiên `%LOCALAPPDATA%\UmaHowa\captures` (fallback `%USERPROFILE%\AppData\Local\UmaHowa\captures`, cuối cùng `<GameDir>\howa\captures`).
- **Đường dẫn tệp Team Trials**:
  - `<output_dir>\Team trials\TT-YYYYMMDD_HHMMSS_mmm.json` (tương thích hoàn toàn với cấu trúc thư mục con `Team trials` và định dạng tên file của `horseACT`).
- **Chuẩn hóa `TrainedChara` (Tương thích 100% `horseACT` / `hakuraku`)**:
  - Ánh xạ các khóa gốc ở cấp root:
    - `trained_chara_id` -> `id`
    - `skill_array` -> `acquiredSkillArray`
    - `support_card_list` -> `supportCardArray`
    - `race_result_list` -> `singleModeRaceResultArray`
    - `succession_chara_array` -> `successionCharaList`
    - `succession_num` -> `successionCount`
    - `is_locked` -> `isLock`
    - `wins` -> `singleWinNum`
    - `nickname_id` -> `nickNameId`
    - `nickname_id_array` -> `nickNameIdArray`
  - Ở mọi cấp: `factor_info_array` -> `factorDataArray`; các khóa `snake_case` còn lại -> `camelCase`.
- **Ghép dữ liệu ngựa trong Team Trials**:
  - Duyệt đệ quy các object có đủ 3 khóa `trained_chara_id`, `card_id`, `skill_array` và chưa có `trained_chara_data`:
    - Tra cứu theo `(viewer_id, trained_chara_id)` nếu `viewer_id != 0`; nếu `viewer_id == 0`, tra cứu duy nhất theo `trained_chara_id` (chỉ ghép nếu duy nhất 1 bản ghi khớp trong cache để tránh ghép nhầm).
    - Ghi chèn khóa `"trained_chara_data"` vào object ngựa.
- **Xóa PII bắt buộc trước khi serialize**:
  - Xóa đệ quy các khóa `"viewer_id"`, `"_viewerId"`, `"owner_viewer_id"`, `"_ownerViewerId"` ở mọi cấp độ lồng nhau của JSON.
- **Khóa phiên bản ở cấp root của `TT-*.json`**:
  - `"horseACT_version": "1.1.7"` (giữ tương thích với `hasHorseActVersionKey` của `hakuraku` / `UmaHowa`).
  - `"howa_version": "<CARGO_PKG_VERSION>"`.
- **Ghi nguyên tử (`AtomicFileSink`)**:
  - Tạo file tạm ẩn `.{filename}.{pid}.{seq}.tmp` bằng `create_new(true)` trong cùng thư mục đích -> `write_all` -> `flush` -> `sync_all` -> `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` (hoặc `ReplaceFileW` nếu đích đã tồn tại). Xóa `.tmp` nếu có lỗi ở bất kỳ bước nào.

---

## 4. Tiêu chí Nghiệm thu Phase 2 (Acceptance Criteria / Exit Gate 2)

1. **Kiểm chứng Tự động (`cargo test` & `clippy`)**:
   - Toàn bộ 11 test của Phase 1 vẫn pass.
   - Các test mới của Phase 2 pass 100%:
     - `pii_redaction_tests`: xác nhận mọi biến thể `viewer_id` bị xóa sạch ở mọi tầng lồng nhau.
     - `trained_chara_enrich_tests`: xác nhận chuẩn hóa key (`supportCardArray`, `factorDataArray`, `successionCharaList`...), ghép đúng ngựa theo `(viewer_id, trained_chara_id)` và fallback duy nhất khi `viewer_id == 0`.
     - `atomic_file_tests`: stress reader đọc liên tục trong lúc ghi đè nguyên tử không bao giờ nhận JSON cụt/lỗi cú pháp.
     - `worker_pipeline_tests`: kiểm chứng luồng FIFO `TrainedCharaBatch` -> `TeamTrials` -> xuất `TT-*.json` sạch PII, đủ metadata phiên bản và đọc được bằng `serde_json`.
   - `cargo clippy --all-targets -- -D warnings` sạch 0 warning.
   - `cargo build --release --target x86_64-pc-windows-msvc` thành công.
2. **Kiểm chứng Thực địa (Operator Smoke Test)**:
   - Chép `howa.dll` (release) thành `version.dll` vào thư mục game (chạy song song với `Hachimi Edge` + `horseACT`).
   - Vào màn hình Home (kích hoạt `WorkTrainedCharaData.UpdateAll`), chơi 1 lượt **Team Trials** và bấm **"See All Results"** (bỏ qua 3D):
     - `howa.log` báo `TrainedCharaCache` và `TeamTrials` ở trạng thái `Active`, nhận diện chính xác `horseACT=true`, log nhận cache Veteran và `matched N/M` (`N > 0` cho các ngựa của đội nhà!).
     - Thư mục `%LOCALAPPDATA%\UmaHowa\captures\Team trials\` xuất hiện tệp `TT-*.json` hợp lệ có đủ 5 vòng đấu (`race_start_params_array`, `race_result_array` kèm `race_scenario`), có `trained_chara_data` trên ngựa đội nhà, và **0 kết quả** khi tìm kiếm `viewer_id` thật trong file.
     - Import thử tệp `TT-*.json` vào `UmaHowa` hoạt động bình thường 100%.
     - Tắt game thoát sạch không crash.

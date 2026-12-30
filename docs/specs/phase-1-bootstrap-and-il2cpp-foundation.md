# Specification: Phase 1 — Bootstrap, `version.dll` Proxy & IL2CPP Foundation

- **Status**: Approved
- **Target Repository**: `D:\05_Project\howa`
- **Target Branch**: `feature/phase-1-bootstrap-il2cpp`
- **Rust Edition / Target**: Rust `2024`, `x86_64-pc-windows-msvc`, `crate-type = ["cdylib", "rlib"]`
- **License**: GNU GPLv3

---

## 1. Mục tiêu (Objective)

Xây dựng hoàn chỉnh **tầng nền tảng (Phase 1)** cho `Howa` để thư viện `cdylib` có thể:
1. Nạp an toàn vào tiến trình **Umamusume: Pretty Derby (Global Steam)** thông qua **Proxy DLL (`version.dll`)** hoặc **Late-Attach (`howa.dll`)** mà **không** xung đột với `Hachimi Edge` (cả chế độ Cellar `.exe._` lẫn `winhttp.dll`).
2. Tự bảo vệ an toàn khi bị nạp bởi tiến trình không phải game (hỗ trợ `SAC Pre-Flight Probe` từ `UmaHowa`) hoặc khi phát hiện dấu hiệu anti-cheat mới lạ (*Anti-Cheat Canary*).
3. Phát hiện thời điểm IL2CPP sẵn sàng bằng **`ntdll!LdrRegisterDllNotification`** (tuyệt đối **không** hook `LoadLibraryW`).
4. Giải mã đầy đủ các hàm C-API bị obfuscate của `GameAssembly.dll` thông qua bộ phân giải **3 tầng** (`Direct Export` -> `UnityPlayer.dll RVA Fast-Path` -> `Dynamic Byte-Pattern Scanner`) và cung cấp lớp bọc an toàn `Il2CppApi` + RAII `ThreadAttachment`.
5. Khởi tạo cấu hình `howa/config.json` (fail-safe) và ghi log chẩn đoán xoay vòng `howa/howa.log` (0% PII) xác nhận tìm thấy assembly `umamusume.dll` của game.

---

## 2. Phạm vi & Phi phạm vi (Scope & Non-Goals)

### Trong phạm vi Phase 1 (In-Scope)
- Chuyển đổi dự án từ binary mẫu (`src/main.rs`) sang thư viện `cdylib` + `rlib` (`src/lib.rs`).
- Bổ sung `NOTICE.md` (ghi nhận tham chiếu kỹ thuật `Hachimi-Edge`), `assets/version_exports.def`, và `build.rs` (liên kết `/DEF:` + nhúng `tauri-winres` với `ProductName = "Howa"`). *(Tệp `LICENSE` GPLv3 sẽ được tạo trực tiếp trên GitHub sau khi push).*
- Module `config`: đọc & kiểm chứng `<GameDir>\howa\config.json` với fallback mặc định an toàn.
- Module `logging`: ghi log xoay vòng `<GameDir>\howa\howa.log` (tối đa 2 MB, giữ 1 bản `.log.1`).
- Module `bootstrap`:
  - `proxy_version`: 17 hàm forwarder hợp ngữ `global_asm!` về `C:\Windows\System32\version.dll`.
  - `host_guard`: kiểm tra tên tiến trình chủ (`UmamusumePrettyDerby.exe` / `UmamusumePrettyDerby.exe._`) & *Anti-Cheat Canary*.
  - `singleton`: chống khởi tạo kép trong cùng tiến trình (`AtomicBool` + Named Mutex `Local\Howa_Runtime_Active_<PID>`).
  - `loader_watch`: đăng ký `ntdll!LdrRegisterDllNotification` chờ `cri_ware_unity.dll` + nhánh Late-Attach nếu `GameAssembly.dll` và `cri_ware_unity.dll` đã nạp sẵn.
- Module `il2cpp`:
  - `symbol_resolver`: giải mã 242 symbol `SYMBOL_LIST` qua 3 tầng dự phòng (hỗ trợ tự fallback sang `hachimi\UnityPlayer_orig.dll`).
  - `api`: lớp bọc an toàn `Il2CppApi` và RAII `ThreadAttachment` cho toàn bộ tập hàm IL2CPP cần thiết cho Phase 1 & Phase 2.
- Bộ Unit Tests độc lập (`cargo test`) kiểm thử mọi thành phần không phụ thuộc tiến trình game thật.

### Ngoài phạm vi Phase 1 (Out-of-Scope — Dành cho Phase 2+)
- Chưa tích hợp `MinHook`, chưa cài hook lên `TeamStadiumResult..ctor`, `WorkTrainedCharaData.UpdateAll` hay `RaceUtil.SetTrainedCharaData`.
- Chưa có `ValueReader` (reflection đọc cây object IL2CPP), `TrainedCharaCache`, Background Worker hay `AtomicFileSink` xuất `TT-*.json`.
- Chưa có tích hợp UI 1-click phía ứng dụng desktop `UmaHowa`.

---

## 3. Đặc tả Yêu cầu Chi tiết (Functional & Technical Specifications)

### 3.1. Cấu hình Dự án, Build & PE Metadata (`Cargo.toml`, `build.rs`, `assets/version_exports.def`)
- `Cargo.toml`:
  - `edition = "2024"`, `[lib] name = "howa"`, `crate-type = ["cdylib", "rlib"]`.
  - Tuyệt đối **không** thêm bất kỳ crate mạng (`ureq`, `reqwest`, `hyper`,...) hay GUI nào.
  - Danh sách dependencies tối giản cho Phase 1: `serde`, `serde_json`, `chrono`, `pelite`, `widestring`, `windows` (chỉ bật các Win32 features cần thiết), `tauri-winres` (`build-dependencies`).
- `build.rs`:
  - Khi biên dịch target `windows` với `msvc`, truyền `cargo:rustc-cdylib-link-arg=/DEF:<absolute_path_to_version_exports.def>`.
  - Nhúng Windows Version Resource với `ProductName = "Howa"`, `FileDescription = "Read-only offline telemetry runtime for UmaHowa"`, `OriginalFilename = "version.dll"` để `UmaHowa` nhận diện chính xác DLL của mình.
- `assets/version_exports.def`:
  - Export chính xác 17 hàm chuẩn của `version.dll`:
    `GetFileVersionInfoA`, `GetFileVersionInfoByHandle`, `GetFileVersionInfoExA`, `GetFileVersionInfoExW`, `GetFileVersionInfoSizeA`, `GetFileVersionInfoSizeExA`, `GetFileVersionInfoSizeExW`, `GetFileVersionInfoSizeW`, `GetFileVersionInfoW`, `VerFindFileA`, `VerFindFileW`, `VerInstallFileA`, `VerInstallFileW`, `VerLanguageNameA`, `VerLanguageNameW`, `VerQueryValueA`, `VerQueryValueW`.

### 3.2. Cấu hình An toàn (`src/config.rs`)
- Đường dẫn tệp cấu hình: `<GameDir>\howa\config.json`.
- Schema phiên bản `1`:
  ```json
  {
    "schema_version": 1,
    "enabled": true,
    "output_dir": null,
    "modules": {
      "team_trials": true,
      "enrich_trained_chara": true,
      "veterans": false,
      "champions_meeting": false,
      "room_match": false,
      "career": false
    },
    "field_blacklist": [
      "_ownerViewerId",
      "_viewerId",
      "owner_viewer_id",
      "viewer_id",
      "<SimData>k__BackingField",
      "<SimReader>k__BackingField",
      "CreateTime",
      "succession_history_array"
    ],
    "diagnostics": true
  }
  ```
- **Quy tắc Fail-Safe**:
  - Nếu tệp chưa tồn tại: dùng `HowaConfig::default()`, không bắt buộc tạo file ngay nếu người dùng chỉ chạy thử.
  - Nếu tệp lỗi cú pháp JSON, `schema_version != 1`, hoặc `output_dir` là đường dẫn tương đối không hợp lệ: ghi 1 dòng cảnh báo vào log, **tuyệt đối không xóa/ghi đè file của người dùng**, và quay về `HowaConfig::default()`.
  - Nếu `enabled == false`: `Howa` vẫn chạy tầng proxy `version.dll` bình thường nhưng bỏ qua toàn bộ bước khởi tạo IL2CPP.

### 3.3. Ghi Log Chẩn đoán (`src/logging.rs`)
- Đường dẫn: `<GameDir>\howa\howa.log` (chỉ tạo thư mục `howa/` khi thực sự chạy trong tiến trình game và `diagnostics == true`).
- Cơ chế xoay vòng: Khi kích thước tệp vượt `2 * 1024 * 1024` bytes (2 MB), đổi tên sang `howa.log.1` (ghi đè bản cũ nếu có) và mở tệp mới.
- Định dạng mỗi dòng: `[YYYY-MM-DD HH:MM:SS.mmm] [LEVEL] [component] message`.
- **An toàn tuyệt đối**: Bọc mutex chống tranh chấp đa luồng; mọi lỗi I/O (ví dụ thư mục read-only) bị nuốt êm, tuyệt đối không `unwrap()` hay `panic!`. Không bao giờ ghi `viewer_id` hay dữ liệu tài khoản.

### 3.4. Bootstrap, Proxy & Bảo vệ Tiến trình (`src/bootstrap/`)
- **Luồng `DllMain(hmodule, DLL_PROCESS_ATTACH, _reserved)`**:
  1. Lưu `DLL_HMODULE`. Không làm I/O nặng hay chờ đợi bên trong `DllMain` (tránh Loader Lock deadlock của Windows!).
  2. Kiểm tra tên module hiện tại (`GetModuleFileNameW(Some(hmodule))`):
     - Nếu kết thúc bằng `version.dll` (không phân biệt hoa thường): gọi `proxy_version::init()` để nạp `C:\Windows\System32\version.dll` và điền địa chỉ 17 hàm gốc. Nếu thất bại, ghi lỗi tối thiểu và trả về `FALSE`.
     - Nếu tên khác (ví dụ `howa.dll`): bỏ qua `proxy_version::init()`.
  3. **Host-Process Safety Guard (`host_guard::is_supported_game_process`)**:
     - Lấy tên tệp thực thi chủ (`GetModuleFileNameW(None)`).
     - Chỉ tiếp tục khởi tạo `Howa` nếu tệp thực thi chủ là `umamusumeprettyderby.exe` hoặc `umamusumeprettyderby.exe._` (không phân biệt hoa thường).
     - Nếu tiến trình chủ là tiến trình khác (ví dụ `UmaHowa.exe` gọi `LoadLibraryExW` để chạy **SAC Pre-Flight Probe**): **dừng ngay và trả về `TRUE`** (không tạo thư mục `howa/`, không spawn thread, không chạm gì thêm).
  4. **Singleton Guard (`singleton::try_acquire`)**:
     - Kiểm tra `AtomicBool` nội bộ + tạo Named Mutex `Local\Howa_Runtime_Active_<PID>`. Nếu đã tồn tại (do bị nạp kép), dừng và trả về `TRUE`.
  5. **Anti-Cheat Canary (`host_guard::detect_unexpected_anticheat`)**:
     - Quét nhanh tên tệp cấp 1 trong `<GameDir>` tìm các dấu hiệu anti-cheat mới lạ (`easyanticheat`, `battleye`, `beservice`, `gameguard`, `nprotect`, `xhunter`, `ace-base`). Nếu phát hiện, ghi cảnh báo vào log và **ngủ đông hoàn toàn** (chỉ giữ proxy `version.dll` hoạt động).
  6. **Khởi động bộ theo dõi nạp DLL (`loader_watch::start`)**:
     - Đọc cấu hình `HowaConfig`. Nếu `!config.enabled`, dừng và trả về `TRUE`.
     - Kiểm tra xem `GameAssembly.dll` và `cri_ware_unity.dll` đã được nạp chưa (`GetModuleHandleW`).
       - Nếu **đã nạp** (Late-Attach): spawn luồng khởi tạo IL2CPP ngay.
       - Nếu **chưa nạp** (Early Boot qua `version.dll`): đăng ký callback qua `ntdll!LdrRegisterDllNotification`. Khi nhận sự kiện `LDR_DLL_NOTIFICATION_REASON_LOADED` của `cri_ware_unity.dll`, đánh dấu cờ nguyên tử để chỉ kích hoạt 1 lần duy nhất và spawn luồng khởi tạo IL2CPP (hủy đăng ký notification trên luồng worker đó bằng `LdrUnregisterDllNotification`, không gọi unregister bên trong chính callback của loader nếu có rủi ro lock).
- **Luồng `DllMain(..., DLL_PROCESS_DETACH, lpv_reserved)`**:
  - Nếu `lpv_reserved != null` (hệ điều hành đang thu hồi tiến trình lúc tắt game): chỉ flush log nếu lấy được `try_lock`, **không** chặn chờ thread và **không** gỡ hook.
  - Nếu `lpv_reserved == null` (`FreeLibrary` chủ động, ví dụ trong SAC Pre-Flight Probe): hủy đăng ký `LdrUnregisterDllNotification` nếu có và giải phóng sạch tài nguyên.

### 3.5. Bộ giải mã Symbol IL2CPP 3 Tầng (`src/il2cpp/symbol_resolver.rs`)
- Input: handle `GameAssembly.dll` (`HMODULE`) và đường dẫn `<GameDir>`.
- Danh sách chuẩn `SYMBOL_LIST`: 242 tên hàm IL2CPP theo đúng thứ tự của Unity `2022.3.x` (tham chiếu `Hachimi-Edge/src/windows/symbols_impl.rs`).
- **Tầng 1 — Direct Export**:
  - Gọi `GetProcAddress(hGameAssembly, "il2cpp_domain_get")`. Nếu khác 0 -> trả về chế độ `ResolutionTier::DirectExport` (mọi lookup sau đó dùng thẳng tên gốc).
- **Tầng 2 — Known RVA Fast-Path (`START_RVA = 0x782c92`)**:
  - Xác định tệp `UnityPlayer.dll` gốc: kiểm tra `<GameDir>\hachimi\UnityPlayer_orig.dll` trước (nếu tồn tại và lớn hơn 10 MB), ngược lại dùng `<GameDir>\UnityPlayer.dll`.
  - Dùng `pelite::pe64::PeFile` đọc bảng 242 toán hạng RIP-relative bắt đầu từ `0x782c92` với bước nhảy `0x28` (mục đầu) và `0x26` (241 mục kế tiếp).
  - **Xác thực bắt buộc**: Kiểm tra mẫu 5 symbol trọng yếu (`il2cpp_init`, `il2cpp_domain_get`, `il2cpp_class_from_name`, `il2cpp_class_get_methods`, `il2cpp_thread_attach`) đều giải tham chiếu ra tên chuỗi ASCII hợp lệ và `GetProcAddress(hGameAssembly, obfuscated_name) != 0`. Nếu khớp -> trả về `ResolutionTier::KnownRva`.
- **Tầng 3 — Dynamic Byte-Pattern Scanner**:
  - Nếu Tầng 2 thất bại (do Unity cập nhật làm lệch RVA), quét section `.text` của `UnityPlayer.dll` tìm chuỗi lệnh lặp của bảng `LookupSymbol`:
    - Tìm chuỗi lệnh `48 8D 15 ?? ?? ?? ??` (`lea rdx, [rip + disp32]`) lặp lại với khoảng cách cố định `0x20..=0x38` bytes liên tiếp cho ít nhất 200+ mục, trong đó mỗi `rdx` trỏ tới chuỗi ASCII NUL-terminated trong `.rdata` khớp với tên một hàm tồn tại trong PE Export Table của `GameAssembly.dll`.
    - Kiểm chứng đủ 242 mục và ánh xạ `SYMBOL_LIST[i] -> export_name[i]` -> trả về `ResolutionTier::PatternScan`.
- Nếu cả 3 tầng thất bại -> ghi log lỗi chi tiết (kèm kích thước & timestamp PE của `UnityPlayer.dll`) và dừng an toàn ở trạng thái *Degraded* (không panic, không crash game).

### 3.6. Lớp bọc `Il2CppApi` & RAII `ThreadAttachment` (`src/il2cpp/api.rs`)
- Resolve toàn bộ tập hàm cốt lõi cần cho Phase 1 & Phase 2 (35 hàm IL2CPP C-API bao gồm domain, assemblies, image, class, method, field, type, object, array, thread). Nếu thiếu bất kỳ hàm bắt buộc nào -> trả về `Err(ResolveError { symbol })`.
- `ThreadAttachment`:
  - Kiểm tra `il2cpp_thread_current()`. Nếu khác `NULL`, giữ guard không detach khi drop.
  - Nếu `NULL`, gọi `il2cpp_thread_attach(domain)` và tự động gọi `il2cpp_thread_detach(thread)` trong `Drop`.
- **Nhiệm vụ xác minh Phase 1 trên luồng khởi tạo**:
  - Sau khi `cri_ware_unity.dll` nạp xong (cộng khoảng chờ ngắn nếu phát hiện `Hachimi` / `horseACT` đang cùng nạp), luồng khởi tạo attach vào IL2CPP domain, duyệt `il2cpp_domain_get_assemblies` và ghi log:
    - Tầng giải mã symbol đã dùng (`DirectExport` / `KnownRva` / `PatternScan`).
    - Tổng số assembly đã nạp và xác nhận tìm thấy `umamusume.dll` (cùng số lượng class trong `umamusume.dll`).
    - Trạng thái phát hiện môi trường song song (`Hachimi` / `horseACT` có mặt hay không).

---

## 4. Tiêu chí Nghiệm thu Phase 1 (Acceptance Criteria / Exit Gate 1)

1. **Biên dịch sạch trên Windows x64**:
   - `cargo test` vượt qua 100% các unit test (config parsing & fail-safe, log rotation, host-process filter, anti-cheat canary, symbol resolver Tier 2 & Tier 3 trên fixture PE giả lập).
   - `cargo build --release --target x86_64-pc-windows-msvc` không có warning/error, tạo ra `target\x86_64-pc-windows-msvc\release\howa.dll`.
2. **Kiểm chứng PE Exports & Metadata**:
   - Export Table của `howa.dll` chứa đầy đủ và chính xác 17 hàm của `version.dll`.
   - PE `VersionInfo` chứa `ProductName = "Howa"`.
3. **Kiểm chứng Thực địa (Operator Smoke Test)**:
   - **Test 1 (Standalone)**: Chép `howa.dll` thành `<GameDir>\version.dll` -> mở game vào màn hình Home mượt mà, `<GameDir>\howa\howa.log` ghi nhận giải mã thành công IL2CPP symbols và tìm thấy `umamusume.dll` với số lượng class > 0.
   - **Test 2 (Song song với Hachimi Edge)**: Chạy cùng `Hachimi Edge` (Cellar stub hiện tại) + `horseACT.dll` + `umanoti_plugin.dll` -> cả Hachimi lẫn Howa đều khởi chạy bình thường, không xung đột `LoadLibraryW`, tắt game không crash.
   - **Test 3 (Non-game Host / SAC Probe)**: Nạp `howa.dll` từ một tiến trình ngoài game -> `DllMain` trả về `TRUE` tức thì, không tạo thư mục `howa/` hay spawn luồng nền.

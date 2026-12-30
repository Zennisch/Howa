# Implementation Plan: Phase 1 — Bootstrap, `version.dll` Proxy & IL2CPP Foundation

- **Spec Reference**: [phase-1-bootstrap-and-il2cpp-foundation.md](../specs/phase-1-bootstrap-and-il2cpp-foundation.md)
- **Target Branch**: `feature/phase-1-bootstrap-il2cpp`
- **Rust Edition / Target**: Rust `2024`, `x86_64-pc-windows-msvc`

---

## 1. Kiến trúc Module & Bố cục Thư mục Phase 1

Mục tiêu của thiết kế phân tầng là tách **100% logic thuần (pure Rust)** khỏi **tầng Windows FFI (`#[cfg(windows)]`)**, giúp toàn bộ thuật toán cốt lõi (config, logging rotation, host-process filter, anti-cheat canary, bộ quét PE symbol 3 tầng, hợp đồng `Il2CppApi`) đều kiểm thử tự động được bằng `cargo test` mà không cần mở game.

```text
D:\05_Project\howa\
├── Cargo.toml                         # [lib] crate-type = ["cdylib", "rlib"], edition = "2024"
├── build.rs                           # /DEF:assets/version_exports.def + tauri-winres ("Howa")
├── NOTICE.md                          # Ghi nhận tham chiếu kỹ thuật từ Hachimi-Edge (GPLv3)
├── assets/
│   └── version_exports.def            # 17 hàm export chuẩn của Windows version.dll
├── docs/
│   ├── specs/phase-1-bootstrap-and-il2cpp-foundation.md
│   ├── plans/phase-1-implementation-plan.md
│   └── tasks/phase-1-tasks.md
├── src/
│   ├── lib.rs                         # Module exports + #[cfg(windows)] DllMain entrypoint
│   ├── config.rs                      # HowaConfig (schema_version=1) + fail-safe loader
│   ├── logging.rs                     # Rotating file logger (2 MB, 0% PII, panic-free)
│   ├── bootstrap/
│   │   ├── mod.rs                     # Điều phối attach/detach & phân nhánh Proxy/Late-Attach
│   │   ├── host_guard.rs              # Nhận diện game exe + Anti-Cheat Canary scanner
│   │   ├── singleton.rs               # AtomicBool + Named Mutex Local\Howa_Runtime_Active_<PID>
│   │   ├── proxy_version.rs           # 17 global_asm! jmp forwarders -> System32\version.dll
│   │   └── loader_watch.rs            # ntdll!LdrRegisterDllNotification + Late-Attach + settle delay
│   └── il2cpp/
│       ├── mod.rs                     # Điều phối khởi tạo & chẩn đoán umamusume.dll
│       ├── symbols_list.rs            # Hằng số 242 tên hàm IL2CPP (Unity 2022.3.x)
│       ├── symbol_resolver.rs         # 3-Tier Resolver (Direct -> KnownRVA -> PatternScan)
│       └── api.rs                     # Il2CppApi (35 hàm C-API) + RAII ThreadAttachment
└── tests/
    ├── config_tests.rs                # Parse hợp lệ, schema sai, JSON lỗi, path tương đối
    ├── logging_tests.rs               # Ghi log, xoay vòng > 2 MB, không ghi đè lỗi
    ├── host_guard_tests.rs            # Khớp tên exe game/non-game & phát hiện anti-cheat canary
    └── symbol_resolver_tests.rs       # Kiểm thử Tier 2 (RVA) & Tier 3 (Pattern Scan) trên PE64 giả lập
```

*(Lưu ý: Xóa tệp mẫu `src/main.rs` khi chuyển sang `src/lib.rs` để crate chỉ build `cdylib` + `rlib`.)*

---

## 2. Quyết định Kỹ thuật Chi tiết cho Rust 2024 & Windows x64

### 2.1. Tuân thủ Rust Edition 2024 (Zero Warnings)
- Sử dụng `#[unsafe(no_mangle)]` cho `DllMain` và các biến địa chỉ gốc của proxy.
- Dùng `AtomicUsize` (thay cho `static mut`) cho toàn bộ 17 con trỏ hàm gốc trong `proxy_version.rs` và trạng thái toàn cục trong `bootstrap/`, loại bỏ hoàn toàn cảnh báo `static_mut_refs` của Rust 2024.
- Mọi khối `extern "system"` / `extern "C"` khai báo tường minh `unsafe extern "system"`.

### 2.2. Thiết kế `proxy_version.rs` (17 Forwarders)
- Macro `proxy_proc!($export_name, $orig_sym)` khai báo:
  ```rust
  static $orig_sym: AtomicUsize = AtomicUsize::new(0);
  core::arch::global_asm!(
      concat!(".globl ", stringify!($export_name)),
      concat!(stringify!($export_name), ":"),
      "    jmp qword ptr [rip + {orig}]",
      orig = sym $orig_sym,
  );
  ```
- Trong `proxy_version::init()`:
  1. Gọi `GetSystemDirectoryW` để lấy đường dẫn `System32` tuyệt đối (chống đệ quy nạp lại chính `<GameDir>\version.dll`).
  2. Gọi `LoadLibraryW("<System32>\\version.dll")`.
  3. Nạp địa chỉ 17 hàm bằng `GetProcAddress` và `store(addr, Ordering::Release)` vào từng `AtomicUsize`.
  4. Không giữ bất kỳ khóa hay thực hiện I/O đĩa nào trong bước này (an toàn tuyệt đối trong Windows Loader Lock).

### 2.3. Thiết kế `loader_watch.rs` với `ntdll!LdrRegisterDllNotification`
- Định nghĩa đúng layout ABI Windows x64 cho `UNICODE_STRING`, `LDR_DLL_LOADED_NOTIFICATION_DATA`, `LDR_DLL_NOTIFICATION_DATA` và callback:
  `unsafe extern "system" fn(notification_reason: u32, notification_data: *const LdrDllNotificationData, context: *mut c_void)`.
- **Quy tắc an toàn bên trong Loader Notification Callback**:
  - Callback chạy khi `ntdll` đang giữ Loader Lock, do đó bên trong callback **chỉ làm 3 việc cực nhẹ**:
    1. Kiểm tra `notification_reason == LDR_DLL_NOTIFICATION_REASON_LOADED (1)`.
    2. Đọc `BaseDllName` (UTF-16 slice) và so sánh không phân biệt hoa thường với `"cri_ware_unity.dll"`.
    3. Nếu khớp và `TRIGGERED.swap(true, Ordering::AcqRel) == false`: gọi `std::thread::spawn` (hoặc đánh thức luồng khởi tạo đã tạo sẵn? **Quan trọng**: trên Windows, gọi `CreateThread` / `std::thread::spawn` bên trong Loader Lock không deadlock nhưng luồng mới sẽ chỉ bắt đầu chạy sau khi Loader Lock được thả — hoàn toàn an toàn!). Sau đó, **chính luồng worker mới** sẽ gọi `LdrUnregisterDllNotification(cookie)` (sau khi Loader Lock đã thả) để gỡ callback sạch sẽ!
- **Nhánh Late-Attach**:
  - Nếu ngay lúc `DllMain` phát hiện cả `GameAssembly.dll` và `cri_ware_unity.dll` đã có mặt qua `GetModuleHandleW`, bỏ qua `LdrRegisterDllNotification` và spawn luồng khởi tạo ngay.
- **Nhận diện môi trường song song (`Hachimi` / `horseACT`)**:
  - Trước khi chạy `il2cpp::initialize`, kiểm tra `GetModuleHandleW` cho `horseACT.dll`, `winhttp.dll` (kiểm tra đường dẫn nằm trong `<GameDir>`), hoặc `hachimi.dll`. Nếu phát hiện có mặt, ghi log và đợi ngắn `300ms` để đảm bảo quá trình bootstrap của Hachimi hoàn tất ổn định trước.

### 2.4. Thiết kế Thuật toán Giải mã Symbol 3 Tầng (`symbol_resolver.rs`)
Tách hàm thuần `extract_symbol_table_from_pe(unity_player_bytes: &[u8], game_assembly_exports: &HashSet<String>) -> Result<ResolvedTable, SymbolResolveError>` để dễ dàng viết unit test trên byte PE64 giả lập!

1. **Tầng 1 (`DirectExport`)**:
   - Kiểm tra `GetProcAddress(game_assembly, "il2cpp_domain_get") != 0`.
2. **Tầng 2 (`KnownRva`)**:
   - Chọn nguồn `UnityPlayer.dll`: ưu tiên `<GameDir>\hachimi\UnityPlayer_orig.dll` nếu tồn tại và kích thước `>= 10 MB`; ngược lại đọc `<GameDir>\UnityPlayer.dll`.
   - Đọc tại `START_RVA = 0x782c92` với bước nhảy `0x28` (entry 0) và `0x26` (entries 1..241).
   - Xác thực 5 symbol mỏ neo (`il2cpp_init`, `il2cpp_domain_get`, `il2cpp_class_from_name`, `il2cpp_class_get_methods`, `il2cpp_thread_attach`) đều đọc ra chuỗi ASCII hợp lệ và tồn tại trong bảng Export của `GameAssembly.dll`.
3. **Tầng 3 (`PatternScan`)**:
   - Đọc toàn bộ tên export của `GameAssembly.dll` (qua `pelite::pe64::PeView` ngay từ vùng nhớ đã ánh xạ của `hGameAssembly` hoặc đọc tệp `GameAssembly.dll`) vào `HashSet<&str>` (O(1) lookup).
   - Duyệt section `.text` của `UnityPlayer.dll` tìm chuỗi lệnh `48 8D 15 ?? ?? ?? ??` (`lea rdx, [rip + disp32]`).
   - Khi thấy một ứng viên có `disp32` trỏ tới chuỗi ASCII khớp với 1 export trong `GameAssembly.dll`, kiểm tra xem có tồn tại bước nhảy cố định `stride` trong dải `0x20..=0x38` (lưu ý mục đầu có thể chênh `+2` bytes như `0x28` vs `0x26` do lệnh khởi tạo thanh ghi đầu tiên!) tạo thành chuỗi liên tiếp đủ `SYMBOL_LIST.len()` (242) mục mà mọi mục đều trỏ tới export hợp lệ của `GameAssembly.dll`.
   - Nếu khớp đủ 242 mục -> trả về bản đồ `HashMap<&'static str, CString>` với `ResolutionTier::PatternScan`.

### 2.5. Thiết kế `Il2CppApi` & `ThreadAttachment` (`src/il2cpp/api.rs`)
- Resolve đúng 35 hàm C-API IL2CPP (đủ cho Phase 1 xác minh `umamusume.dll` và sẵn sàng cho Phase 2 reflection & hook).
- `Il2CppApi::enumerate_assemblies(&self)` trả về `Vec<(String, usize)>` (tên assembly + số lượng class) kèm các giới hạn chặn trên (`MAX_ASSEMBLIES = 4_096`, `MAX_CLASSES_PER_IMAGE = 1_000_000`) kế thừa trực tiếp từ `_UmaNoti` để không bao giờ đọc tràn bộ nhớ.

---

## 3. Chiến lược Git & Atomic Commits

Làm việc hoàn toàn trên nhánh mới **`feature/phase-1-bootstrap-il2cpp`** (tạo từ nhánh hiện tại của `D:\05_Project\howa`), chia thành **6 atomic commits** theo chuẩn Conventional Commits, tuyệt đối không `git merge` hay `git push`:

1. `docs(phase-1): add Phase 1 spec, implementation plan, and task breakdown`
2. `chore(repo): initialize notice and cdylib build configuration`
3. `feat(core): add fail-safe config loader and rotating privacy-safe logger`
4. `feat(bootstrap): add host process guard, anti-cheat canary, and singleton lock`
5. `feat(bootstrap): add version.dll proxy forwarders and LdrRegisterDllNotification watcher`
6. `feat(il2cpp): implement 3-tier IL2CPP symbol resolver and safe API wrapper`
7. `feat(runtime): wire DllMain lifecycle and Phase 1 IL2CPP assembly verification`

---

## 4. Kế hoạch Kiểm chứng (Verification Plan)

1. **Automated Unit Tests**: `cargo test` trên toàn bộ `tests/*.rs` và unit tests nội bộ.
2. **Static Analysis**: `cargo clippy --all-targets` không có warning ở mức deny/error.
3. **Release Build Verification**: `cargo build --release --target x86_64-pc-windows-msvc` -> dùng PowerShell / `pelite` (hoặc `dumpbin` nếu có) kiểm chứng tệp `howa.dll` có đúng 17 export của `version.dll` và `ProductName == "Howa"`.
4. **Live Smoke Test (Operator)**: Người dùng tự chép `howa.dll` thành `version.dll` vào `D:\06_Game\Valve.Steam\steamapps\common\UmamusumePrettyDerby` và kiểm tra `howa/howa.log` theo 3 kịch bản trong Spec mục 4.

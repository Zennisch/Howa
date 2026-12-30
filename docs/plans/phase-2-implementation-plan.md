# Implementation Plan: Phase 2 — Capture Engine, `TrainedChara` Cache & Team Trials Pipeline

- **Spec Reference**: [phase-2-capture-engine-and-team-trials.md](../specs/phase-2-capture-engine-and-team-trials.md)
- **Target Branch**: `feature/phase-2-capture-engine-team-trials`
- **Rust Edition / Target**: Rust `2024`, `x86_64-pc-windows-msvc`

---

## 1. Kiến trúc Module & Bố cục Thư mục Bổ sung Phase 2

Tương tự Phase 1, toàn bộ logic xử lý JSON (chuẩn hóa key `TrainedChara`, ghép `trained_chara_data`, xóa PII đệ quy, `AtomicFileSink`, vòng lặp `CaptureWorker` FIFO) được viết bằng **pure Rust** tách biệt khỏi tầng `unsafe` FFI/IL2CPP để kiểm thử toàn diện bằng `cargo test`.

```text
D:\05_Project\howa\
├── Cargo.toml                         # Thêm minhook, microseh, crossbeam-channel, Win32_Storage_FileSystem
├── src/
│   ├── lib.rs                         # Xuất thêm pub mod hook, modules, pipeline
│   ├── bootstrap/
│   │   └── mod.rs                     # Nâng settle delay lên 500ms, re-check horseACT, chuyển config sang runtime
│   ├── hook/
│   │   ├── mod.rs
│   │   └── engine.rs                  # MinHook wrapper (serialized) + safe_capture_guard (microseh + catch_unwind)
│   ├── il2cpp/
│   │   ├── mod.rs                     # Trả về Il2CppApi đã verify để bootstrap kích hoạt ModuleRegistry
│   │   ├── metadata.rs                # Tìm image umamusume.dll, class, method_address, method_is_static, scan by param
│   │   └── reader.rs                  # ValueReader: Object/Struct/Array/String/Enum/Obscured* -> Owned Value
│   ├── modules/
│   │   ├── mod.rs                     # Trait CaptureModule, ModuleStatus, ModuleRegistry, RuntimeContext
│   │   ├── trained_chara.rs           # TrainedCharaCacheModule (UpdateAll + SetTrainedCharaData)
│   │   └── team_trials.rs             # TeamTrialsModule (TeamStadiumResult..ctor)
│   └── pipeline/
│       ├── mod.rs                     # CaptureEvent, CaptureChannel, resolve_default_output_dir
│       ├── transform.rs               # Chuẩn hóa TrainedChara, enrich TT JSON, xóa đệ quy PII (viewer_id)
│       ├── atomic_file.rs             # AtomicFileSink (.tmp -> flush/sync_all -> MoveFileExW/ReplaceFileW)
│       └── worker.rs                  # Background Worker thread sở hữu TrainedCharaCache + AtomicFileSink
└── tests/
    ├── pii_redaction_tests.rs         # Xóa đệ quy viewer_id/_viewerId/owner_viewer_id/_ownerViewerId
    ├── trained_chara_enrich_tests.rs  # Chuẩn hóa camelCase/legacy keys + ghép ngựa theo (viewer_id, id) & fallback
    ├── atomic_file_tests.rs           # Stress reader đọc đồng thời trong lúc ghi nguyên tử (0 JSON lỗi)
    └── worker_pipeline_tests.rs       # Kiểm thử luồng FIFO TrainedCharaBatch -> TeamTrials -> TT-*.json
```

---

## 2. Quyết định Kỹ thuật Chi tiết

### 2.1. Safe Hook Engine (`src/hook/engine.rs`)
- `HookEngine` giữ `Mutex<()>` toàn cục khi gọi `MinHook::create_hook(orig, detour)` + `MinHook::enable_hook(orig)` để đảm bảo an toàn luồng khi cài tuần tự các module.
- `safe_capture_guard(label: &'static str, f: impl FnOnce() + UnwindSafe)`:
  - Bọc `microseh::try_seh(|| std::panic::catch_unwind(AssertUnwindSafe(f)))`.
  - Đếm lỗi qua `AtomicUsize` (chỉ log tối đa 5 lần đầu tiên để không spam đĩa nếu gặp cấu trúc lạ).
- Không bao giờ gọi `MinHook::remove_hook` khi `DLL_PROCESS_DETACH` có `reserved != null`.

### 2.2. IL2CPP Metadata & ABI Signature Safety (`src/il2cpp/metadata.rs`)
- Kiểm tra tĩnh/động (`method_is_static`) trước khi gán detour function cho từng hook:
  - `TeamStadiumResult..ctor(CommonResponse)`: luôn là **instance method** -> ABI x64:
    `unsafe extern "C" fn(this: *mut Il2CppObject, response: *mut Il2CppObject, method: *const Il2CppMethod)`.
  - `WorkTrainedCharaData::UpdateAll(TrainedChara[])`: kiểm tra `method_is_static`:
    - Nếu instance (`!is_static`): `unsafe extern "C" fn(this: *mut Il2CppObject, arr: *mut Il2CppObject, method: *const Il2CppMethod)`.
    - Nếu static (`is_static`): `unsafe extern "C" fn(arr: *mut Il2CppObject, method: *const Il2CppMethod)`.
    Hỗ trợ **cả hai** biến thể detour dựa trên flag thực tế của IL2CPP metadata -> không bao giờ bị lệch thanh ghi `rcx`/`rdx`!
  - `Gallop.RaceUtil::SetTrainedCharaData(TrainedChara[])`: kiểm tra `method_is_static` tương tự (mặc định là static 1 tham số: `(arr, method)`).

### 2.3. `ValueReader` (`src/il2cpp/reader.rs`)
- Nhận `&Il2CppApi`, `&[String]` (`field_blacklist`), và `&[&str]` (`keep_fields`).
- Hỗ trợ đầy đủ:
  - `MAX_OBJECT_DEPTH = 50`, `MAX_ARRAY_LENGTH = 2_000`, `MAX_STRING_LEN = 1_000_000`.
  - Cycle guard `visited: HashSet<usize>` (insert trước khi duyệt con, remove khi thoát nhánh).
  - Cache tên Enum qua `Mutex<HashMap<String, Vec<(i32, String)>>>` (chỉ quét static literal fields 1 lần cho mỗi kiểu Enum).
  - Giải mã `ACTk` `ObscuredInt` / `ObscuredLong` / `ObscuredBool` / `ObscuredFloat` / `ObscuredDouble` (đọc `hiddenValue` & `currentCryptoKey` tại `field_offset - 0x10`).
  - Đọc `TrainedChara[]` bằng helper chuyên dụng `read_trained_chara_batch(api, array_ptr, blacklist)` trích xuất `(viewer_id, trained_chara_id, raw_value)` mà vẫn giữ `succession_history_array` bị lọc hoặc giữ theo `keep_fields` tương thích `horseACT`.

### 2.4. Pipeline Bất đồng bộ & Worker-Owned Cache (`src/pipeline/`)
- Kênh `crossbeam_channel::bounded::<CaptureEvent>(64)`:
  ```rust
  pub enum CaptureEvent {
      TrainedCharaBatch {
          source: &'static str,
          entries: Vec<RawTrainedChara>,
      },
      TeamTrials {
          captured_at: DateTime<Local>,
          payload: Value,
      },
      Shutdown,
  }
  ```
- **Worker Thread (`src/pipeline/worker.rs`)**:
  - Sở hữu `HashMap<(i64, i32), Value>` (`trained_chara_cache`) — không cần lock, không giới hạn hết hạn 30 phút trong cùng phiên chơi.
  - Khi nhận `TrainedCharaBatch`: gọi `transform::normalize_trained_chara_value(&mut entry.value)` rồi upsert vào cache; ghi log số lượng cập nhật (không log `viewer_id`).
  - Khi nhận `TeamTrials { captured_at, mut payload }`:
    1. Nếu `enrich_trained_chara` bật: gọi `transform::enrich_team_trials_json(&mut payload, &cache)` -> log `matched X/Y horse records`.
    2. Gọi `transform::redact_pii_fields(&mut payload)` (xóa đệ quy `viewer_id`, `_viewerId`, `owner_viewer_id`, `_ownerViewerId`).
    3. Chèn `"horseACT_version": "1.1.7"` và `"howa_version": env!("CARGO_PKG_VERSION")`.
    4. Serialize `serde_json::to_vec_pretty(&payload)` và ghi bằng `AtomicFileSink` tới `<output_dir>\Team trials\TT-YYYYMMDD_HHMMSS_mmm.json`.
- **Thư mục xuất mặc định (`resolve_output_dir`)**:
  - Nếu `config.output_dir` là `Some(path)` -> dùng `path`.
  - Nếu `None` -> `%LOCALAPPDATA%\UmaHowa\captures` (fallback `%USERPROFILE%\AppData\Local\UmaHowa\captures`, cuối cùng `<game_dir>\howa\captures`).

### 2.5. Coexistence & Graceful Teardown
- Trong `bootstrap/mod.rs`:
  - Khi phát hiện `hachimi_present`: chờ `500ms` settle delay, sau đó gọi lại `detect_coexisting_mods()` để ghi nhận chính xác `horseACT=true/false` trước khi cài `MinHook`.
  - Khi `DLL_PROCESS_DETACH` với `reserved.is_null()` (`FreeLibrary`): gửi `CaptureEvent::Shutdown` (non-blocking) và join worker có timeout; khi `reserved != null` (tắt game): gửi `try_send(CaptureEvent::Shutdown)` và flush log nhanh mà không block Loader Lock hay gọi `MinHook::remove_hook`.

---

## 3. Chiến lược Git & Atomic Commits

Tạo nhánh **`feature/phase-2-capture-engine-team-trials`** từ nhánh hiện tại, chia thành **6 atomic commits** theo chuẩn Conventional Commits (không `git merge` / `git push`):

1. `docs(phase-2): add Phase 2 spec, implementation plan, and task breakdown`
2. `chore(deps): add minhook, microseh, crossbeam-channel, and filesystem feature`
3. `feat(pipeline): implement PII redaction, TrainedChara enrichment, atomic file sink, and background worker`
4. `feat(il2cpp): implement metadata discovery and read-only ValueReader`
5. `feat(hook): implement safe MinHook engine and capture modules for TrainedChara and TeamTrials`
6. `feat(runtime): wire Phase 2 capture modules into bootstrap lifecycle and verify release build`

# Howa

**Howa** is a lightweight, **read-only**, **100% offline** Rust DLL telemetry runtime for *Umamusume: Pretty Derby* (Global Steam), built to capture Team Trials match data (`TT-*.json`) for [UmaHowa](https://github.com/Zennisch/Howa) and compatible analyzers such as `hakuraku`.

---

## Safety & Privacy Guarantees

- **Read-Only Memory Access**: Reads IL2CPP objects passively after calling original game methods. Never modifies game files, memory values, gameplay logic, or network packets.
- **100% Offline**: Zero network crates (`reqwest`, `hyper`, `tokio`, etc. are forbidden and audited in CI). `Howa` never opens sockets or phones home.
- **Zero PII**: Account-identifying fields (`viewer_id`, `owner_viewer_id`, and variants) are stripped recursively before writing `TT-*.json` and are never written to `howa.log` or `status.json`.
- **Non-Blocking & Atomic I/O**: Hook callbacks copy data into owned Rust structures under SEH (`microseh`) + `catch_unwind` guards and offload JSON serialization and atomic file writes (`.tmp` -> `sync_all` -> `MoveFileExW`) to a background worker thread.
- **Hachimi Edge Coexistence**: Uses `ntdll!LdrRegisterDllNotification` instead of hooking `LoadLibraryW`, and forwards all 17 Windows `version.dll` exports cleanly alongside `Hachimi Edge` (both Cellar `.exe` stub and `winhttp.dll` proxy modes).
- **Fail-Closed & Anti-Cheat Canary**: Automatically hibernates if unexpected anti-cheat modules are detected in the game directory, and degrades per module on game updates without crashing the game.

---

## Installation (Manual)

1. Download `version.dll` and `SHA256SUMS.txt` from the [Releases](https://github.com/Zennisch/Howa/releases) page.
2. Verify the SHA-256 checksum in PowerShell:
   ```powershell
   Get-FileHash .\version.dll -Algorithm SHA256
   ```
3. Copy `version.dll` into your game installation folder (next to `UmamusumePrettyDerby.exe`), for example:
   ```text
   <SteamLibrary>\steamapps\common\UmamusumePrettyDerby\version.dll
   ```
4. Launch the game normally and play a Team Trials match. Captured files are saved to:
   ```text
   %LOCALAPPDATA%\UmaHowa\captures\Team trials\TT-YYYYMMDD_HHMMSS_mmm.json
   ```

> **Important:** Do not overwrite an existing `version.dll` from another mod loader unless you intend to replace it. `Hachimi Edge` uses `winhttp.dll` or Cellar and does not conflict with `version.dll`.

### Linux / Steam Deck (Proton / Wine)

Wine/Proton defaults to its built-in `version.dll`. Add the following Steam Launch Option for *Umamusume: Pretty Derby*:

- **Howa standalone**:
  ```text
  WINEDLLOVERRIDES="version=n,b" %command%
  ```
- **Howa + Hachimi Edge (`winhttp.dll`)**:
  ```text
  WINEDLLOVERRIDES="winhttp,version=n,b" %command%
  ```

---

## Configuration (`howa/config.json`)

`Howa` runs cleanly with zero configuration. To customize behavior, create `<GameDir>\howa\config.json`:

```json
{
  "schema_version": 1,
  "enabled": true,
  "output_dir": null,
  "modules": {
    "team_trials": true,
    "enrich_trained_chara": true
  },
  "diagnostics": true
}
```

- `output_dir`: Must be `null` (defaults to `%LOCALAPPDATA%\UmaHowa\captures`) or an **absolute path**.
- `diagnostics`: When `true`, writes `<GameDir>\howa\status.json` and `<GameDir>\howa\howa.log` (both PII-free).
- Invalid `config.json` never crashes the game or deletes your file; `Howa` logs a warning and falls back to safe defaults.

---

## Building from Source

### Prerequisites
- Rust toolchain (`x86_64-pc-windows-msvc`, Rust 2024 edition)
- Visual Studio Build Tools (MSVC linker + Windows SDK)

### Commands
```powershell
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo build --release
```

The compiled DLL is output to `target\release\howa.dll` (rename/copy to `version.dll` for proxy loading).

---

## License & Credits

- Licensed under the **GNU General Public License v3.0 (GPLv3)** — see [LICENSE](LICENSE).
- See [NOTICE.md](NOTICE.md) for architectural references and acknowledgments to `Hachimi-Edge`, `horseACT`, and `_UmaNoti`.

## Disclaimer

`Howa` is an independent open-source project and is **not affiliated with, endorsed by, or associated with Cygames, Inc.**
Although `Howa` only reads match data passively in memory for personal offline analysis, loading any third-party DLL into a game process may technically violate the game's Terms of Service. This software is provided *"AS IS"* under GNU GPLv3 without warranty of any kind; you use it at your own discretion and responsibility.

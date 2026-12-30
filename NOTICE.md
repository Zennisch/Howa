# Third-Party Notices and Technical Attributions

`Howa` is an independent, read-only, offline runtime telemetry library licensed under the GNU General Public License v3.0 (GPLv3).

## Technical References

- **Hachimi Edge** (`GPLv3`):
  - The Windows `version.dll` assembly forwarder pattern (`global_asm!` jump stubs) and the technique for resolving obfuscated IL2CPP C-API export names from `UnityPlayer.dll` (`START_RVA` / RIP-relative table layout) are derived from `Hachimi-Edge` (`src/windows/proxy/` and `src/windows/symbols_impl.rs`).
- **UmaNoti**:
  - The fail-closed IL2CPP API wrapper design, RAII `ThreadAttachment` guard, and non-game host safety principles are informed by `_UmaNoti`.

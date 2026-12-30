# Security & Privacy Policy

## Privacy & Zero-PII Commitment

`Howa` is designed as a **100% offline, read-only** telemetry library for *Umamusume: Pretty Derby* (Global Steam):

- **No Network Activity**: `Howa` contains zero networking, telemetry, or auto-update code. Every build is verified in CI against the resolved Windows dependency tree (`cargo tree`) to ensure no network crates are linked.
- **Zero PII in Outputs and Logs**: Account-identifying fields (`viewer_id`, `owner_viewer_id`, and their variants) are stripped recursively before writing `TT-*.json` and are never written to `howa.log` or `status.json`.

## Reporting Issues Safely

When opening an issue on GitHub:
1. **Do not** upload screenshots displaying your Trainer ID or raw dumps from third-party tools containing `viewer_id`.
2. Attach `<GameDir>\howa\howa.log` and `<GameDir>\howa\status.json` — both are PII-free by design.

## Reporting Security or Anti-Cheat Concerns

If you discover:
- Any case where PII (`viewer_id`) leaks into `howa.log`, `status.json`, or `TT-*.json`, or
- A game update introducing new anti-cheat or integrity checks that `Howa`'s canary guard does not yet recognize,

please **do not** disclose exploit details publicly; instead open a private security advisory via GitHub's **Security -> Advisories -> Report a vulnerability** tab.

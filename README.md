# lightboard-rs

Minimal, low-overhead Windows clipboard history manager rewritten in Rust from Zig.

## Features (100% parity with Zig Lightboard + improvements)

- **Zero keyboard hook (`WH_KEYBOARD_LL` banned):** Uses `RegisterHotKey` (`Win+V` primary, `Ctrl+Alt+B` and `F8` backups) plus low-frequency coalesced fallback timer only when a hotkey fails registration.
- **Zero idle wakeups + EcoQoS:** Event-driven foreground tracking (`SetWinEventHook`), EcoQoS process power throttling, no background polling timer when hotkeys register.
- **Clipboard privacy policy:** Honors Windows `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory == 0` before reading clipboard payloads.
- **Text and image history:** Captures `CF_UNICODETEXT` and `CF_DIBV5`/`CF_DIB` (up to 8 MB), stores LZNT1-compressed images in `%LOCALAPPDATA%\lightboard\images\`, and persists history atomically in backward-compatible `LBRD4` binary format (`%LOCALAPPDATA%\lightboard\history.bin`).
- **History & Pinned tabs:** 100 non-sticky entries plus unlimited sticky/pinned entries that survive eviction and `Ctrl+Delete`.
- **Keyboard shortcuts:** `Up`/`k`, `Down`/`j`, `Enter` (paste), `Ctrl+Enter` (open image preview), `s` (toggle pin), `Delete`/`x` (delete), `Ctrl+Delete` (clear non-sticky), `Tab` (switch tab), `PageUp`/`PageDown`, `Esc` (hide).

## Downloads

Pre-built Windows executable (`lightboard-windows-x64.exe`), `free-win-v.ps1`, and `SHA256SUMS.txt` are published on [GitHub Releases](https://github.com/valentinyeo/lightboard-rs/releases).

## Verification

- Functional verification skill: `.claude/skills/verify-lightboard/SKILL.md`
- Formal verification skill: `.claude/skills/formal-verify-lightboard/SKILL.md`

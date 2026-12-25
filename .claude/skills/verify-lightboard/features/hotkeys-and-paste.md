# Hook-Free Hotkeys & EcoQoS

## Sub-features
- `Win+V` primary hotkey via `RegisterHotKey` (never `WH_KEYBOARD_LL`)
- `Ctrl+Alt+B` and `F8` backup hotkeys with coalesced fallback timer only if registration fails
- Event-driven foreground tracking via `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`
- EcoQoS throttling via `SetProcessInformation(ProcessPowerThrottling)`

## How to get to it (user POV)
Run `lightboard.exe` in the background with near-zero idle CPU. If Explorer owns `Win+V`, run `tools/free-win-v.ps1` elevated.

## Driving it with verify.py
`verify.py` confirms `lightboard --doctor` reports `hook_free=true` and verifies no `WH_KEYBOARD_LL` call exists in `src/`.

## Gotchas
- Windows Explorer reserves `Win+V` until `tools/free-win-v.ps1` updates `DisabledHotkeys`.

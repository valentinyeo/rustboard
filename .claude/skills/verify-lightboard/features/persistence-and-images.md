# Atomic LBRD4 Persistence & Images

## Sub-features
- Backward-compatible reader for `LBRD1`, `LBRD2`, `LBRD3`, and `LBRD4`
- Atomic temp-file-and-rename writer for `history.bin`
- LZNT1 image compression via Windows `ntdll` in `%LOCALAPPDATA%\lightboard\images\`
- `Ctrl+Enter` exports `preview.bmp` and opens with the default image viewer

## How to get to it (user POV)
Restart `lightboard.exe` and verify previous clipboard entries and pinned items remain intact.

## Driving it with verify.py
`verify.py` passes `--data-dir <temp>` to `lightboard --self-test`, inspects the written `history.bin` magic bytes (`LBRD4`), and verifies zero leftover `.tmp.*` files.

## Gotchas
- Image `.lz` compression uses Windows `ntdll` and is compiled and verified on `windows-latest`.

# History & Pinned Tabs Picker

## Sub-features
- Two tabs: History (non-sticky) and Pinned (sticky), switched with `Tab` or header click
- Keyboard navigation (`Up`/`k`, `Down`/`j`, `PageUp`/`PageDown`, `Esc`)
- Pin toggle (`s` or pin icon), single delete (`Delete`/`x` or `×`), clear non-sticky (`Ctrl+Delete`)
- Multi-line UTF-8 word wrapping and no-upscale DIB thumbnail rendering

## How to get to it (user POV)
Press `Win+V` (or `Ctrl+Alt+B` / `F8`) to open the picker over the current app, pick an entry, and press `Enter` to paste.

## Driving it with verify.py
`lightboard --self-test` drives `PickerState` across tab switching, selection bounds, and text/DIB layout sizing on both Linux and Windows.

## Gotchas
- Interactive focus transfer and `SendInput` Ctrl+V paste require a live desktop session.

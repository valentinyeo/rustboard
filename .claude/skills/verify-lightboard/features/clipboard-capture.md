# Clipboard Capture & Privacy Policy

## Sub-features
- Captures `CF_UNICODETEXT` up to 20 KB with UTF-8 safe truncation
- Captures `CF_DIBV5` and `CF_DIB` up to 8 MB
- Honors `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory == 0`
- Suppresses consecutive duplicate text or image captures

## How to get to it (user POV)
Copy text or an image from any Windows application; password managers setting exclusion formats are skipped automatically.

## Driving it with verify.py
Run `verify.py` and `cargo test` to exercise `should_record`, consecutive duplicate suppression, and UTF-8 safe truncation.

## Gotchas
- Live OS clipboard events require an interactive Windows desktop session.

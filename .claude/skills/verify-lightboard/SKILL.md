---
name: verify-lightboard
description: Drive the compiled lightboard binary through doctor and isolated persistence/privacy/picker self-tests, capturing verifiable evidence on Linux and Windows CI runners.
---

# Verify lightboard-rs

## Launch

Build the release binary on GitHub Actions (`ubuntu-latest` or `windows-latest`):

```sh
cargo build --release
```

Do not build locally on shared VPS hosts.

## Doctor

```sh
target/release/lightboard --doctor
```

Expected: exit code `0`, stdout containing `ok version=` and `hook_free=true`.

## Drive

Run the bundled verification harness:

```sh
python3 .claude/skills/verify-lightboard/scripts/verify.py --bin target/release/lightboard
```

The harness verifies `--version`, `--help`, `--doctor`, and `--self-test --data-dir <isolated-dir>`, inspecting the persisted `LBRD4` binary `history.bin` file directly on disk and verifying zero leftover temp files and zero `WH_KEYBOARD_LL` references in source.

## Evidence

Proof report is saved to `artifacts/verify-evidence/verify-report.json` with command transcripts, `history.bin` magic header verification (`LBRD4`), and binary size in bytes.

## Cleanup

Scratch directories are deleted in a `finally` block; `artifacts/verify-evidence/verify-report.json` survives teardown.

## Helpers

- `.claude/skills/verify-lightboard/scripts/verify.py`
- `.claude/skills/verify-lightboard/features/README.md`

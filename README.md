# AVA v2 — Agnaa Voice Agent

**Super-light, super-minimal 100% offline local voice-to-text & read-aloud built in pure Rust.**

## Install on Windows (Offline Single-File Installer)
Double-click **[ava/version 2/AVA-Setup.exe](ava/version%202/AVA-Setup.exe)** (self-contained offline Windows installer — includes AVA + 99-language Whisper model, zero API keys needed).

## Controls
- **Hold `Ctrl + Win`** (anywhere): Speak naturally (from quick commands to multi-minute essays) — release to paste clean, formatted text instantly (~0.4s for typical phrases on `Small HD` / ~0.12s on `Base 99`).
- **Press `Ctrl + Space`** (anywhere with text selected, or click **`Read`**): Reads highlighted text aloud offline via Windows `ISpVoice` (press **`Ctrl + Space`** or click **`Stop Reading`** to stop).
- **Minimal Benchmark UI**: Compares **Total Words** vs **Time Saved** (`20 WPM typing` vs `70–100 WPM voice`), lets you switch **`Mic`** + **`Sens`** + **`Test Mic 2s`**, switch **`Small HD` / `Base 99` / `Turbo HD`** & **`EN` / `Auto 99` / `-> EN`**, and click **`Export .md`** to download your complete conversation log to **Downloads**.

## Support
- **UPI**: `8826214348` (one-click **Copy UPI** button inside both AVA and **AVA-Setup.exe**)

## Folder Layout
- `ava/version 2/AVA-Setup.exe` — Self-contained AVA v2 offline Windows installer
- `ava/version 1/` — Archived Version 1 files & legacy builds
- `v3-rust/` — Rust source for AVA v2 (`src/`) and installer (`setup/`)
- `AVA Logo/` — Official brand assets & icons

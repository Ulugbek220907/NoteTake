# MindHabit

Offline-first **Habit Tracker**, **Quantified-Self Notes**, and **Lightweight On-Device AI Brain** built with **Rust**, **Tauri v2**, and **Svelte 5** — targeted at Android (`aarch64`, tested for Redmi Note 10 Pro).

## Architecture

- [`crates/core`](crates/core): SQLite (`WAL` + `FTS5`) persistence for boolean, numeric, and timestamp-timer habits, schedules, streaks, 91-day heatmaps, daily mood/energy check-ins, Markdown notes, and 1-tap JSON/Markdown export & import.
- [`crates/brain`](crates/brain):
  - **Zero-heat baseline (0 MB download):** Pure-Rust 384-dim trigram/token feature-hashing embedder + FTS5 hybrid search + deterministic mood/energy correlation & streak-risk analytics.
  - **Optional Neural Embeddings (`neural` feature):** Pure-Rust Candle `all-MiniLM-L6-v2` (~23 MB, mmap weights).
  - **Optional On-Demand Tiny GGUF LLM (`llm` feature):** `llama-cpp-2` runner tuned for mobile (`n_ctx = 2048`, 4 threads) that loads a 360M–0.5B `Q4_K_M` GGUF model only for a query and unloads immediately afterward.
- [`src-tauri`](src-tauri): Tauri v2 backend commands, Android `content://` streaming file import, and optional Wi-Fi model downloader (`ureq` + `rustls`).
- [`src`](src): Mobile-first 5-tab Svelte 5 + TypeScript UI (`Today`, `Habits`, `Notes`, `Brain`, `Settings`).

## Building the Android APK via GitHub Actions

Push this repository to GitHub on `main` (or tag `v0.1.0`). The workflow at [`.github/workflows/android-apk.yml`](.github/workflows/android-apk.yml) will:
1. Run `npm run check`, `npm run build`, and `cargo test --workspace`.
2. Initialize Android via Tauri v2 and build an `aarch64` release `.apk`.
3. Sign the APK (`MindHabit-arm64-signed.apk`) and upload it as a workflow artifact (and as a Release asset on `v*` tags).

### Optional Release Keystore Secrets
By default, if no secrets are configured, the workflow signs with an ephemeral sideload keystore so the first APK installs right away. For consistent upgrades without reinstalling, add these 4 GitHub Repository Secrets:
- `ANDROID_KEYSTORE_BASE64` (`base64 -w 0 your.keystore`)
- `ANDROID_KEYSTORE_PASSWORD`
- `ANDROID_KEY_ALIAS`
- `ANDROID_KEY_PASSWORD`

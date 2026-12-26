# OBS Now-Playing Music Widget Implementation Plan

> **For agentic workers:** Implementing natively with TDD and end-to-end verification because the user asked directly for the built `.exe`. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a lightweight Rust Windows system-tray application (`obs-music-widget.exe`) that reads Spotify and YouTube Music playback via Windows SMTC and serves a Frosted Glass Card → Sleek Pill OBS Browser Source widget with Generic and Christmas themes.

**Architecture:** A single Rust binary initializes WinRT SMTC on a background worker thread, publishes normalized `TrackState` snapshots through a `tokio::sync::watch` + `broadcast` channel to an `axum` HTTP/SSE server bound to `127.0.0.1:5280`, and runs a native Windows system tray (`tray-icon` + `muda`) on the main Win32 message loop. Static editable frontend files live in a sibling `web/` directory and implement the expand-then-compact-then-hide state machine, ambient album-art glow extraction, smooth overflow marquee, and Generic/Xmas themes.

**Tech Stack:** Rust 1.94 (`windows`, `axum`, `tokio`, `tokio-stream`, `tray-icon`, `muda`, `arboard`, `serde`, `serde_json`, `tracing`), vanilla HTML/CSS/JS (OBS CEF compatible).

**Spec:** `docs/superpowers/specs/2026-12-22-obs-music-widget-design.md`

## Global Constraints
- Windows 10 19041+ / Windows 11 native SMTC (`GlobalSystemMediaTransportControlsSessionManager`), no API keys or OAuth.
- Default bind address `127.0.0.1:5280`, overrideable via `--port` or `OBS_MUSIC_PORT`.
- Release binary runs with `windows_subsystem = "windows"` (no black console window), while `--console` keeps logs visible for troubleshooting.
- External `web/` asset directory resolved relative to the executable (falling back to `./web` during `cargo run`).
- Style A (**Frosted Glass Card → Sleek Pill**) shared by both `generic` and `xmas` themes; transparent background for OBS (`520 × 160` recommended).

## Review Focus
- Rapid track skipping or brief buffering (playback flaps `Playing -> Paused -> Playing` within `hideDelay`): widget must NOT hide-flicker; if track changed it re-expands, if same track resumes within grace period it stays visible.
- Multiple concurrent Windows media sessions (e.g., YouTube Music playing while Spotify is paused, or Chrome YouTube video playing while Spotify is playing): session picker must strictly prefer an eligible `Playing` session over a paused one and ignore browsers when `include_browsers` is false.
- Missing or corrupt SMTC album thumbnail: backend must not panic or stall updates; serves `hasArtwork: false` and frontend renders a crisp themed fallback cover without broken `<img>` icons.
- Very long track titles / artist names (e.g. 60+ chars): must scroll smoothly via marquee when overflowing without widening or breaking the card/pill geometry.
- Local server restart while OBS is already open: widget's `EventSource` SSE client must reconnect cleanly and re-sync state automatically.

---

### Task 1: Project Scaffold, Config, & Core Media Logic (TDD)

**Files:**
- Create: `Cargo.toml`
- Create: `src/model.rs`
- Create: `src/filter.rs`
- Create: `src/config.rs`

**Interfaces:**
- Produces:
  - `model::{NowPlaying, MediaSource, SessionSummary, ArtworkData, detect_image_mime}`
  - `filter::{classify_app_id, select_best_session, RawSessionInfo}`
  - `config::{AppConfig, load_config, save_config, resolve_web_dir}`

- [ ] **Step 1:** Initialize `Cargo.toml` and write unit tests in `src/filter.rs`, `src/model.rs`, and `src/config.rs` covering Spotify/YouTube Music (`th-ch.YouTubeMusic`, Pear Desktop, Store Spotify, PWAs) classification, browser toggle filtering, multi-session priority (`Playing` beats `Paused`, `CurrentSession` tie-break), image MIME magic-byte detection, and config round-trip.
- [ ] **Step 2:** Run `cargo test` to verify failing/red state before implementation (or compile-verified TDD).
- [ ] **Step 3:** Implement `src/model.rs`, `src/filter.rs`, and `src/config.rs`.
- [ ] **Step 4:** Run `cargo test` and verify all unit tests pass.

---

### Task 2: Windows SMTC Watcher, HTTP/SSE Server, & System Tray

**Files:**
- Create: `src/smtc.rs`
- Create: `src/server.rs`
- Create: `src/tray.rs`
- Create: `src/main.rs`

**Interfaces:**
- Consumes: `model::*`, `filter::*`, `config::*`
- Produces:
  - `smtc::spawn_smtc_watcher(state: SharedState, shutdown: watch::Receiver<bool>)`
  - `server::build_router(state: SharedState, web_dir: PathBuf) -> axum::Router`
  - `tray::run_tray_loop(state: SharedState, port: u16, shutdown_tx: watch::Sender<bool>)`

- [ ] **Step 1:** Write `axum` router tests in `src/server.rs` covering `GET /api/now-playing`, `GET /api/artwork` (200 with detected MIME vs 404 when empty), `GET /api/sessions`, and `GET /api/events` SSE initial snapshot.
- [ ] **Step 2:** Implement `src/smtc.rs` using `windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager` with COM MTA init, WinRT event registration (`SessionsChanged`, `CurrentSessionChanged`, `MediaPropertiesChanged`, `PlaybackInfoChanged`), thumbnail byte extraction, and 2-second fallback sync.
- [ ] **Step 3:** Implement `src/server.rs` serving `/`, `/preview`, static files from `web/`, and `/api/*`.
- [ ] **Step 4:** Implement `src/tray.rs` (programmatically generated crisp RGBA icon, right-click menu: Status, Open Preview & Setup, Copy OBS URL Generic, Copy OBS URL Christmas, Toggle Include Browser Tabs, Quit) and wire `src/main.rs` (`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, `--port`, `--console`).
- [ ] **Step 5:** Run `cargo test` to verify all backend & HTTP route tests pass.

---

### Task 3: OBS Widget Frontend (Style A — Generic & Christmas Themes)

**Files:**
- Create: `web/index.html`
- Create: `web/widget.css`
- Create: `web/widget.js`
- Create: `web/state-machine.js`
- Create: `tests/state-machine.test.mjs`

**Interfaces:**
- Consumes: `/api/now-playing`, `/api/events` (SSE), `/api/artwork?v=<rev>`, `postMessage` preview overrides
- Produces: Transparent OBS widget supporting `?theme=generic|xmas&expand=5&hideDelay=1.5&align=left|right&demo=1`

- [ ] **Step 1:** Write `tests/state-machine.test.mjs` (Node built-in `node:test`) covering initial reveal (`hidden -> expanded -> compact`), song switch re-expansion (`compact -> expanded -> compact`), pause grace delay preventing flicker on rapid skip/resume, full hide after `hideDelay`, and resume after hidden.
- [ ] **Step 2:** Implement `web/state-machine.js` (pure ES module testable in Node & browser) and verify `node --test tests/state-machine.test.mjs` passes.
- [ ] **Step 3:** Implement `web/index.html`, `web/widget.css`, and `web/widget.js` following Modern Web Guidance (`@starting-style` / smooth transitions, `prefers-reduced-motion` safety, dynamic album-art ambient glow via offscreen canvas, overflow marquee, `align=left|right`, Generic + Xmas fairy lights / snow / Santa hat, SSE auto-reconnect, and `postMessage` hook for `/preview`).

---

### Task 4: Preview & OBS Setup Dashboard (`/preview`)

**Files:**
- Create: `web/preview.html`

- [ ] **Step 1:** Implement `web/preview.html` showing live status, diagnostic SMTC sessions table (`/api/sessions`), side-by-side live previews of Generic & Christmas themes via iframes, interactive animation buttons (Simulate Song Switch, Simulate Pause/Hide, Simulate Resume), URL customization builder (`expand`, `hideDelay`, `align`), and one-click Copy OBS URL buttons with step-by-step OBS Browser Source instructions (`520 × 160`).

---

### Task 5: Release Build, Distribution Layout, & End-to-End Verification

**Files:**
- Create: `README.md`
- Create: `Start OBS Music Widget.bat` (optional convenience launcher next to release or dist)
- Build: `dist/obs-music-widget.exe` + `dist/web/`

- [ ] **Step 1:** Run `cargo test` and `node --test tests/state-machine.test.mjs` to confirm 100% green tests.
- [ ] **Step 2:** Run `cargo build --release` and assemble clean `dist/` folder containing `obs-music-widget.exe` and `web/` side-by-side so the user can double-click `obs-music-widget.exe` from one folder.
- [ ] **Step 3:** Smoke-test the built `dist/obs-music-widget.exe` live: verify `GET /`, `GET /preview`, `GET /api/now-playing`, `GET /api/sessions`, and `GET /api/events` respond cleanly on `127.0.0.1:5280`, then inspect the rendered widget visually if appropriate and confirm zero errors.

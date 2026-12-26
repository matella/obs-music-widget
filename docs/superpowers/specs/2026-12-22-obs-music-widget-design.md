# OBS Now-Playing Music Widget — Design Document

**Date:** 2026-12-22  
**Project Directory:** `C:\Users\matth\.gemini\antigravity\scratch\obs-music-widget`

---

## 1. Intent & Why

Build a lightweight, stream-ready OBS Browser Source widget on Windows that automatically displays the currently playing track from **Spotify** or **YouTube Music**—with zero API keys, OAuth flows, or browser extensions.

When a new song starts or switches, the widget grabs viewer attention by expanding into a larger **Hero card** for a few seconds before smoothly morphing into a compact **Sleek Pill** that stays out of the way of gameplay/content. When playback pauses or stops, the widget fades out completely so no stale song sits on screen. Two themes—**Generic** and **Christmas (`xmas`)**—let the streamer switch seamlessly for holiday streams and year-round use.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Zero-config media detection on Windows:** Read track title, artist, album, album artwork, playback state, and source app natively via Windows System Media Transport Controls (SMTC).
- **Spotify + YouTube Music support:** Work seamlessly with Spotify (Windows desktop / Store app) and YouTube Music (`th-ch.YouTubeMusic` desktop app, plus optional browser-tab toggle for Chrome/Edge/Firefox).
- **Style A ("Frosted Glass Card → Sleek Pill"):** Rounded translucent glass card with dynamic album-art ambient glow during the hero intro, smoothly morphing into a compact pill with a circular album cover.
- **Two complete themes:**
  - `generic`: Clean modern dark frosted glass with dynamic album-art color glow and source accent.
  - `xmas`: Festive frosted midnight-crimson/pine glass, warm gold rim, twinkling fairy lights, soft falling snow particles, and a Santa hat accent on the album cover.
- **Smooth state transitions:**
  - New song / song switch → pop into **Expanded Hero** for 5 seconds (configurable via URL) → smoothly morph into **Compact Pill**.
  - Pause / stop / closed player → wait through a ~1.5s grace period (configurable) → smoothly fade/slide out to **Hidden**.
- **Low stream overhead:** Single lightweight Rust executable running silently in the Windows system tray (~5–10 MB RAM, no open console window).
- **Easy OBS setup & testing:** Local `/preview` page with live status, copyable OBS URLs, and interactive animation/theme simulator buttons.

### Non-Goals
- No Spotify Developer API keys, OAuth tokens, or cloud services.
- No playback controls (play/pause/skip) inside OBS.
- No cross-platform (macOS/Linux) support—Windows 10/11 only.
- No audio-reactive FFT spectrum visualizer (lightweight CSS equalizer bars are sufficient).

### Anti-Goals (Failure Conditions)
- Flickering out and back in when skipping between songs or briefly buffering.
- Showing unrelated media (random YouTube videos, Discord voice/media, Twitch tabs) by default.
- Leaving an open terminal window on the desktop while streaming.
- Requiring a Rust recompile just to tweak CSS colors, fonts, or animations.
- Clipped or unreadable long track titles.

---

## 3. Constraints

- **OS:** Windows 11 (Windows 10 19041+ compatible) using native WinRT SMTC (`GlobalSystemMediaTransportControlsSessionManager`).
- **Toolchain available locally:** Rust `1.94.0` (`x86_64-pc-windows-msvc`) with Visual Studio Build Tools.
- **OBS Browser Source compatibility:** Must render cleanly on a fully transparent background inside OBS's embedded Chromium (CEF) browser source, auto-reconnecting if the local server restarts.
- **Editable web assets:** HTML, CSS, and JS files live in a sibling `web/` folder next to the executable (with automatic lookup for `./web` during `cargo run`), so themes can be tweaked without recompiling.
- **Localhost only:** HTTP/SSE server binds strictly to `127.0.0.1` (default port `5280`, overrideable via `--port` or `OBS_MUSIC_PORT`).

---

## 4. Approaches Considered

| Approach | Summary | Trade-offs | Verdict |
|---|---|---|---|
| **1. Rust Windows tray app + plain HTML/CSS/JS widget** | Native WinRT `windows` crate + `axum` HTTP/SSE server + `tray-icon`/`muda` tray menu serving static web assets. | Tiny single `.exe` (~3–5 MB), ~5–10 MB idle RAM, zero console window, instant event-driven SMTC updates. Longer first build (~30–45s) and slightly more verbose WinRT glue. | **Selected** — best fit for an always-on streaming helper alongside OBS & games. |
| **2. .NET 10 (C#) tray app + plain HTML/CSS/JS widget** | C# WinRT + ASP.NET Core minimal server + WinForms `NotifyIcon`. | Faster incremental compiles (2–3s) and concise WinRT code, but higher idle RAM (~40–60 MB) and runtime dependency / large self-contained binary. | Rejected in favor of Rust's lower footprint. |
| **3. Python (`winrt`) helper + web widget** | Python 3.15 + `winrt-Windows.Media.Control` + local HTTP server. | No compile step, but requires virtualenv + pip packages and lacks clean tray UI / single-exe distribution. | Rejected. |
| **4. Browser extension / Spotify Web API** | Chrome extension + Spotify OAuth polling. | Misses desktop apps or requires OAuth/API keys and rate-limited polling. | Dropped early. |

---

## 5. Architecture & Detailed Design

### 5.1 System Overview

```
Spotify / YouTube Music (Windows SMTC)
        │  (WinRT session + property + playback events)
        ▼
[ Rust Helper App (obs-music-widget.exe) ]
  ├── SMTC Watcher Thread (MTA/WinRT events -> tokio broadcast channel)
  ├── Local HTTP + SSE Server (axum on 127.0.0.1:5280)
  │     ├── GET /                -> OBS Widget (index.html)
  │     ├── GET /preview         -> Setup & Animation Test Page
  │     ├── GET /api/now-playing -> JSON current track snapshot
  │     ├── GET /api/events      -> SSE live updates + keepalive
  │     ├── GET /api/artwork     -> Current cover art bytes (?v=<rev>)
  │     └── GET /api/sessions    -> Active SMTC sessions (for diagnostics)
  └── Windows System Tray (tray-icon + muda + Win32 message loop)
        ├── Status item (current song or Idle)
        ├── Open Preview & Setup
        ├── Copy OBS URL (Generic)
        ├── Copy OBS URL (Christmas)
        ├── Toggle: Include Browser Tabs (default: OFF)
        └── Quit
        │
        ▼  (HTTP + EventSource SSE)
[ OBS Browser Source ] -> http://127.0.0.1:5280/?theme=generic (or ?theme=xmas)
```

### 5.2 Windows SMTC Filtering & Multi-Session Selection

- **Eligible music apps (default mode — `include_browsers = false`):**
  Match `SourceAppUserModelId` (case-insensitive substring) against known identifiers:
  - **Spotify (`source: "spotify"`):** `spotify` (covers `Spotify.exe`, Store `SpotifyAB.SpotifyMusic_*!Spotify`, and Spotify PWAs)
  - **YouTube Music (`source: "youtube_music"`):** `youtube-music`, `youtube music`, `ytmusic`, `ytmdesktop`, `pear-desktop`, `pear desktop`, `music.youtube.com` (covers `th-ch.YouTubeMusic` / Pear Desktop, YTMDesktop, and YouTube Music PWAs)
- **Optional browser mode (`include_browsers = true`, toggled from tray menu and persisted in a small JSON config next to the exe):**
  Also accepts browser SMTC sessions (`chrome`, `msedge`, `firefox`, `brave`, `opera`, `vivaldi`, `arc`), tagging them as `source: "browser"` (or `youtube_music` / `spotify` if identifiable).
- **Session priority when multiple apps are open:**
  1. Windows' `CurrentSession` if it passes the filter and has status `Playing`.
  2. Any other filtered session with status `Playing`.
  3. Otherwise, the most recently active filtered session with `playing: false` (so the widget hides cleanly).
- **Event-driven updates + lightweight fallback sync:**
  Subscribe to `SessionsChanged`, `CurrentSessionChanged`, `MediaPropertiesChanged`, and `PlaybackInfoChanged` on active sessions, with a low-frequency fallback re-check (e.g., every 2 seconds) to guard against rare WinRT missed thumbnail/property callbacks.
- **Album art handling:**
  Read SMTC `Thumbnail` via `IRandomAccessStreamReference` into memory bytes, detect image MIME type (`image/png`, `image/jpeg`, `image/webp`) from magic bytes, store in shared state with a monotonic `artwork_rev`, and serve at `/api/artwork?v=<rev>`. If no thumbnail is provided, `hasArtwork: false` and the widget renders a clean themed music-note fallback icon.

### 5.3 Widget Visual Design & Animation State Machine

- **URL Parameters (for OBS Browser Source):**
  - `theme`: `generic` (default) | `xmas`
  - `expand`: hero duration in seconds (default `5`, clamped `1..30`)
  - `hideDelay`: pause/stop grace delay in seconds before hiding (default `1.5`, clamped `0..10`)
  - `align`: `left` (default) | `right` — anchors expansion direction and layout for left- or right-side OBS placement
  - `demo`: `1` (optional) — runs a self-contained demo loop without needing music playing
- **Recommended OBS Browser Source canvas:** `520 × 160` px (transparent background, enough breathing room for drop shadow, ambient glow, and the Xmas Santa hat accent without clipping).
- **State Machine:**
  - Track identity key: normalized `source + "|" + title + "|" + artist`.
  - **`hidden` → `expanded`:** Triggered when `playing === true` with a non-empty title. Widget slides & fades in smoothly at full Hero size (`~82px` album art, source pill + animated EQ bars, larger title & artist, ambient glow). Starts `expand` countdown timer.
  - **`expanded` → `compact`:** When the `expand` timer completes and playback is still active, widget smoothly morphs (`~600ms cubic-bezier(0.22, 1, 0.36, 1)`) into a compact rounded pill (`~44px` circular cover, top badge row collapses, concise title + artist).
  - **Song switch (while `expanded` or `compact`):** Track key changes while `playing === true` → cancels pending timers, triggers artwork crossfade + subtle vertical text-pop swap animation, ensures `expanded` Hero state, and restarts the `expand` timer.
  - **Pause / stop (`playing === false`):** Starts `hideDelay` grace timer (default `1.5s`). If playback resumes on the same track before the timer expires, cancels the timer with zero flicker. If the timer expires, transitions to `hidden` (smooth fade + downward drift + subtle blur to `opacity: 0`).
- **Overflow / Marquee handling:**
  If title or artist text exceeds the container width (in either expanded or compact mode), apply a smooth, gentle marquee scroll with fade masks at the edges; otherwise keep text cleanly static.
- **Themes (both using Style A — Frosted Glass Card → Sleek Pill):**
  - **Generic (`?theme=generic`):** Dark frosted glass (`backdrop-filter: blur(18px)`), subtle crisp 1px rim, dynamic ambient glow color extracted from the album art via a tiny offscreen `<canvas>` (with smooth color transition and fallback to Spotify green `#1db954` / YouTube Music crimson `#ff2d55`).
  - **Christmas (`?theme=xmas`):** Deep crimson-and-pine frosted glass gradient, warm gold border highlight, twinkling colored fairy-light bulbs along the top edge, subtle falling snow particles clipped inside the card, and a clean SVG Santa hat perched on the album art corner (scales down neatly in compact mode).

### 5.4 Preview & Setup Page (`/preview`)

A lightweight local web page opened from the tray icon ("Open Preview & Setup"):
- Displays live connection status and currently detected song (or Idle).
- Displays a diagnostic table of currently active Windows media sessions (`App ID`, `Status`, `Matched?`) so troubleshooting any player is effortless.
- Embeds live previews of both **Generic** and **Christmas** themes with interactive test buttons (**Simulate Song Switch**, **Simulate Pause/Hide**, **Simulate Resume**) that control the preview iframe via `postMessage` without affecting live OBS sources.
- Shows copyable OBS Browser Source URLs + recommended dimensions (`520 × 160`) and setup steps.

---

## 6. Decisions Made vs. Left to the Builder

### Decided by User
- Style **A** (Frosted Glass Card → Sleek Pill)
- Two themes: **Generic** and **Christmas (`xmas`)**
- Expand bigger for the first few seconds on song start/change, then shrink smaller
- Auto-hide when no music is playing
- Works for **Spotify** and **YouTube Music** (with `th-ch.YouTubeMusic` already installed)
- **Rust** implementation

### Defaults Proposed & Accepted (or Builder Calls)
- Default port `5280`, default hero expand `5s`, default pause grace delay `1.5s`, default alignment `left` (all customizable via URL query parameters).
- Project location: `C:\Users\matth\.gemini\antigravity\scratch\obs-music-widget`.
- System tray app (`windows_subsystem = "windows"`) with clipboard copy actions, preview launcher, browser-tab filter toggle, and clean exit.
- External `web/` asset folder so visual tweaks require no recompilation.

### Left to the Builder
- Exact Rust crate versions (`windows`, `axum`, `tokio`, `tray-icon`, `muda`, `arboard`, `serde`, etc.) compatible with Rust 1.94.
- Exact Win32 event loop wiring between `tray-icon` and background `tokio` runtime + COM/WinRT thread initialization.
- Internal module layout, CSS custom property naming, offscreen canvas dominant-color extraction algorithm, and marquee animation math.
- Unit tests for session filtering/priority logic, MIME detection, config persistence, and frontend state machine verification.

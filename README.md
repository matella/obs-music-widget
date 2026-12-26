# OBS Now-Playing Music Widget (Spotify + YouTube Music)

A lightweight Windows system-tray app written in **Rust** that reads what is playing on **Spotify** or **YouTube Music** directly through Windows Media Controls (SMTC)—zero API keys, OAuth logins, or browser extensions—and serves an animated **OBS Browser Source** widget.

## Features
- **Works out of the box** with Spotify (Desktop / Store) and YouTube Music (`th-ch.YouTubeMusic` / Pear Desktop / PWA), plus an optional **"Include Browser Tabs"** toggle in the tray icon.
- **Big-to-Small Song Switch Animation:** Pops out as a Frosted Glass Hero card for the first 5 seconds whenever a song starts or changes, then smoothly morphs into a compact sleek pill.
- **Auto-Hide on Pause/Stop:** Waits through a 1.5s grace period (so skipping tracks never flickers) and then fades out cleanly.
- **Six Built-in Themes:**
  - **Generic** (`?theme=generic`): Obsidian frosted glass with dynamic album-art ambient glow
  - **Christmas** (`?theme=xmas`): Draped fairy-light garland, soft bokeh snowfall, shaded Santa hat
  - **New Year** (`?theme=newyear`): Midnight champagne glass, sweeping gold shimmer, rising bubbles
  - **Lunar New Year** (`?theme=lunar`): Imperial crimson lacquer, swaying lantern charm, gold cloud filigree
  - **Halloween** (`?theme=halloween`): Twilight violet-obsidian glass, corner cobweb filigree, rising embers
  - **Spring Sakura** (`?theme=sakura`): Twilight-plum glass, rose-gold glow, drifting cherry blossom petals
- **Optional Spinning Vinyl Disc:** Append `&vinyl=1` to any theme URL for an animated vinyl disc peeking behind the album cover in expanded mode.
- **Editable Frontend:** All HTML, CSS, and JS files live in the `web/` folder next to the `.exe`, so you can customize colors, fonts, or animations without recompiling.

## Quick Start
1. Double-click `dist\obs-music-widget.exe` (a small music-note icon appears in your Windows system tray near the clock).
2. Right-click the tray icon and choose **Open Preview & OBS Setup** (or open `http://127.0.0.1:5280/preview`) to test animations and copy your OBS URLs.
3. In **OBS Studio**, add a **Browser** source:
   - **URL:** `http://127.0.0.1:5280/?theme=generic` (or any seasonal theme)
   - **Width:** `520`
   - **Height:** `160`

## URL Customization Options
Combine any of these query parameters in your OBS Browser Source URL:
- `theme=generic|xmas|newyear|lunar|halloween|sakura`
- `vinyl=1` — show a spinning vinyl record behind the album art in expanded card mode
- `expand=5` — seconds to stay big on song start/switch (`1`–`30`)
- `hideDelay=1.5` — seconds to wait after pausing before hiding (`0`–`10`)
- `align=left` or `align=right` — anchor side for left or right OBS placement

Example: `http://127.0.0.1:5280/?theme=lunar&vinyl=1&expand=6&align=right`

## Development & Building
```powershell
cargo test
node --test tests/state-machine.test.mjs
cargo build --release
```

use crate::state::SharedState;
use arboard::Clipboard;
use std::process::Command;
use std::sync::Arc;
use tokio::sync::watch;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, KillTimer, SetTimer, TranslateMessage, MSG,
};

pub fn run_tray_loop(
    state: Arc<SharedState>,
    port: u16,
    shutdown_tx: watch::Sender<bool>,
) -> Result<(), Box<dyn std::error::Error>> {
    let status_item = MenuItem::new("Idle — Waiting for music...", false, None);
    let open_preview = MenuItem::new("Open Preview & OBS Setup", true, None);
    let copy_generic = MenuItem::new("Copy OBS URL (Generic)", true, None);
    let copy_xmas = MenuItem::new("Copy OBS URL (Christmas)", true, None);
    let copy_newyear = MenuItem::new("Copy OBS URL (New Year)", true, None);
    let copy_lunar = MenuItem::new("Copy OBS URL (Lunar New Year)", true, None);
    let copy_halloween = MenuItem::new("Copy OBS URL (Halloween)", true, None);
    let copy_sakura = MenuItem::new("Copy OBS URL (Spring Sakura)", true, None);
    let include_browsers = CheckMenuItem::new(
        "Include Browser Tabs (Chrome / Edge / Firefox)",
        true,
        state.include_browsers(),
        None,
    );
    let quit_item = MenuItem::new("Quit", true, None);

    let menu = Menu::new();
    menu.append(&status_item)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&open_preview)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&copy_generic)?;
    menu.append(&copy_xmas)?;
    menu.append(&copy_newyear)?;
    menu.append(&copy_lunar)?;
    menu.append(&copy_halloween)?;
    menu.append(&copy_sakura)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&include_browsers)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit_item)?;

    let icon = build_tray_icon()?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!("OBS Music Widget (localhost:{port})"))
        .with_icon(icon)
        .build()?;

    let mut last_status_text = String::new();
    let timer_id = unsafe { SetTimer(None, 0, 200, None) };
    let mut msg = MSG::default();

    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);

            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id == open_preview.id() {
                    open_url(&format!("http://127.0.0.1:{port}/preview"));
                } else if event.id == copy_generic.id() {
                    copy_to_clipboard(&format!("http://127.0.0.1:{port}/?theme=generic"));
                } else if event.id == copy_xmas.id() {
                    copy_to_clipboard(&format!("http://127.0.0.1:{port}/?theme=xmas"));
                } else if event.id == copy_newyear.id() {
                    copy_to_clipboard(&format!("http://127.0.0.1:{port}/?theme=newyear"));
                } else if event.id == copy_lunar.id() {
                    copy_to_clipboard(&format!("http://127.0.0.1:{port}/?theme=lunar"));
                } else if event.id == copy_halloween.id() {
                    copy_to_clipboard(&format!("http://127.0.0.1:{port}/?theme=halloween"));
                } else if event.id == copy_sakura.id() {
                    copy_to_clipboard(&format!("http://127.0.0.1:{port}/?theme=sakura"));
                } else if event.id == include_browsers.id() {
                    let checked = include_browsers.is_checked();
                    state.set_include_browsers(checked);
                } else if event.id == quit_item.id() {
                    let _ = shutdown_tx.send(true);
                    if timer_id != 0 {
                        let _ = KillTimer(None, timer_id);
                    }
                    drop(tray);
                    return Ok(());
                }
            }

            // Refresh tray status text when track changes
            let np = state.current_now_playing();
            let next_text = if np.playing && !np.title.is_empty() {
                let text = if np.artist.is_empty() {
                    format!("Playing ({}): {}", np.source_label, np.title)
                } else {
                    format!("Playing ({}): {} — {}", np.source_label, np.title, np.artist)
                };
                truncate_chars(&text, 56)
            } else {
                "Idle — No music playing".to_string()
            };

            if next_text != last_status_text {
                status_item.set_text(&next_text);
                let _ = tray.set_tooltip(Some(format!("OBS Music Widget • {next_text}")));
                last_status_text = next_text;
            }
        }

        if timer_id != 0 {
            let _ = KillTimer(None, timer_id);
        }
    }

    let _ = shutdown_tx.send(true);
    drop(tray);
    Ok(())
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn copy_to_clipboard(text: &str) {
    if let Ok(mut cb) = Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

fn open_url(url: &str) {
    let _ = Command::new("explorer.exe").arg(url).spawn();
}

/// Generates a clean 32x32 RGBA rounded music-note icon at runtime (no external .ico asset needed).
fn build_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 - 15.5;
            let fy = y as f32 - 15.5;
            let dist = (fx * fx + fy * fy).sqrt();
            let idx = (y * SIZE + x) * 4;

            if dist <= 14.5 {
                // Soft teal-to-indigo circle gradient
                let t = (x as f32 + y as f32) / 62.0;
                let r = (24.0 + t * 26.0) as u8;
                let g = (185.0 - t * 65.0) as u8;
                let b = (129.0 + t * 115.0) as u8;
                let alpha = if dist > 13.5 {
                    ((14.5 - dist) * 255.0).clamp(0.0, 255.0) as u8
                } else {
                    255
                };
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = alpha;
            }
        }
    }

    // Draw a crisp white music note glyph inside the circle
    let mut paint = |x: usize, y: usize| {
        if x < SIZE && y < SIZE {
            let idx = (y * SIZE + x) * 4;
            rgba[idx] = 255;
            rgba[idx + 1] = 255;
            rgba[idx + 2] = 255;
            rgba[idx + 3] = 255;
        }
    };

    // Note stems
    for y in 9..22 {
        paint(13, y);
        paint(14, y);
        paint(21, y - 2);
        paint(22, y - 2);
    }
    // Top beam connecting both notes
    for x in 13..=22 {
        let slope = ((22 - x) as f32 * 0.22) as usize;
        paint(x, 7 + slope);
        paint(x, 8 + slope);
        paint(x, 9 + slope);
    }
    // Note heads (two small circles)
    for &(cx, cy) in &[(11.5_f32, 22.0_f32), (19.5_f32, 20.0_f32)] {
        for y in 16..27 {
            for x in 7..25 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                if dx * dx + dy * dy <= 7.2 {
                    paint(x, y);
                }
            }
        }
    }

    Ok(Icon::from_rgba(rgba, SIZE as u32, SIZE as u32)?)
}

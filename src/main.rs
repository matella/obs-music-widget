#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod filter;
mod model;
mod server;
mod smtc;
mod state;
mod tray;

use crate::config::{config_path_near, load_config, resolve_web_dir};
use crate::state::SharedState;
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::sync::watch;

struct CliOptions {
    port_override: Option<u16>,
    headless: bool,
    open_preview: bool,
}

fn parse_args() -> CliOptions {
    let mut args = std::env::args().skip(1);
    let mut port_override = std::env::var("OBS_MUSIC_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok());
    let mut headless = false;
    let mut open_preview = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                if let Some(val) = args.next() {
                    if let Ok(p) = val.parse::<u16>() {
                        port_override = Some(p);
                    }
                }
            }
            "--headless" => headless = true,
            "--open-preview" => open_preview = true,
            _ => {}
        }
    }

    CliOptions {
        port_override,
        headless,
        open_preview,
    }
}

fn exe_directory() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn main() {
    let cli = parse_args();
    let exe_dir = exe_directory();
    let cfg_path = config_path_near(&exe_dir);
    let mut cfg = load_config(&cfg_path);
    if let Some(port) = cli.port_override {
        cfg.port = port;
    }
    let port = cfg.port;
    let web_dir = resolve_web_dir(&exe_dir);

    let shared = SharedState::new(cfg, cfg_path);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    // Start Windows SMTC event watcher thread
    let smtc_handle = smtc::spawn_smtc_watcher(shared.clone(), shutdown_rx.clone());

    // Start Axum HTTP/SSE server on background Tokio runtime
    let server_state = shared.clone();
    let mut server_shutdown = shutdown_rx.clone();
    let server_thread = std::thread::Builder::new()
        .name("http-server".to_string())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("build tokio runtime");

            rt.block_on(async move {
                let router = server::build_router(server_state, web_dir);
                let addr = SocketAddr::from(([127, 0, 0, 1], port));
                let listener = match tokio::net::TcpListener::bind(addr).await {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("[server] failed to bind {addr}: {e}");
                        return;
                    }
                };
                println!("[server] listening on http://{addr}");
                let _ = axum::serve(listener, router)
                    .with_graceful_shutdown(async move {
                        let _ = server_shutdown.changed().await;
                    })
                    .await;
            });
        })
        .expect("spawn http server thread");

    if cli.open_preview {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("http://127.0.0.1:{port}/preview"))
            .spawn();
    }

    if cli.headless {
        // Headless mode (useful for automated verification or console debugging)
        let mut rx = shutdown_rx.clone();
        while !*rx.borrow() {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if rx.has_changed().unwrap_or(false) {
                let _ = rx.borrow_and_update();
            }
        }
    } else if let Err(e) = tray::run_tray_loop(shared.clone(), port, shutdown_tx.clone()) {
        eprintln!("[tray] failed: {e}");
        let _ = shutdown_tx.send(true);
    }

    let _ = shutdown_tx.send(true);
    let _ = smtc_handle.join();
    let _ = server_thread.join();
}

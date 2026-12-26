use crate::state::SharedState;
use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{once, Stream, StreamExt};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

#[derive(Clone)]
struct ServerCtx {
    shared: Arc<SharedState>,
    web_dir: PathBuf,
}

pub fn build_router(shared: Arc<SharedState>, web_dir: PathBuf) -> Router {
    let ctx = ServerCtx {
        shared,
        web_dir: web_dir.clone(),
    };

    Router::new()
        .route("/", get(serve_widget))
        .route("/preview", get(serve_preview))
        .route("/api/now-playing", get(get_now_playing))
        .route("/api/sessions", get(get_sessions))
        .route("/api/artwork", get(get_artwork))
        .route("/api/events", get(sse_events))
        .route("/api/config", get(get_config))
        .nest_service("/assets", ServeDir::new(web_dir))
        .layer(CorsLayer::permissive())
        .with_state(ctx)
}

async fn serve_widget(State(ctx): State<ServerCtx>) -> Response {
    serve_html_file(&ctx.web_dir.join("index.html"))
}

async fn serve_preview(State(ctx): State<ServerCtx>) -> Response {
    serve_html_file(&ctx.web_dir.join("preview.html"))
}

fn serve_html_file(path: &PathBuf) -> Response {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            let mut resp = Html(content).into_response();
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache, no-store, must-revalidate"),
            );
            resp
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            format!(
                "Widget web files not found at {}. Keep the 'web' folder next to obs-music-widget.exe.",
                path.display()
            ),
        )
            .into_response(),
    }
}

async fn get_now_playing(State(ctx): State<ServerCtx>) -> impl IntoResponse {
    let snapshot = ctx.shared.current_now_playing();
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(snapshot),
    )
}

async fn get_sessions(State(ctx): State<ServerCtx>) -> impl IntoResponse {
    let sessions = ctx.shared.current_sessions();
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(sessions),
    )
}

async fn get_config(State(ctx): State<ServerCtx>) -> impl IntoResponse {
    let cfg = ctx.shared.config.read().unwrap().clone();
    ([(header::CACHE_CONTROL, "no-store")], Json(cfg))
}

async fn get_artwork(State(ctx): State<ServerCtx>) -> Response {
    match ctx.shared.current_artwork() {
        Some(art) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, art.mime),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            art.bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn sse_events(
    State(ctx): State<ServerCtx>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let initial = ctx.shared.current_now_playing();
    let rx = ctx.shared.events_tx.subscribe();

    let init_event = serde_json::to_string(&initial).unwrap_or_else(|_| "{}".to_string());
    let initial_stream = once(Ok::<Event, Infallible>(
        Event::default().event("track").data(init_event),
    ));

    let updates_stream = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(snapshot) => {
            let data = serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".to_string());
            Some(Ok::<Event, Infallible>(
                Event::default().event("track").data(data),
            ))
        }
        Err(_) => None,
    });

    Sse::new(initial_stream.chain(updates_stream))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::model::{ArtworkData, MediaSource, NowPlaying};
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_state() -> Arc<SharedState> {
        SharedState::new(
            AppConfig::default(),
            std::env::temp_dir().join("obs-music-widget-srv-test.json"),
        )
    }

    #[tokio::test]
    async fn now_playing_endpoint_returns_current_track_json() {
        let state = test_state();
        state.publish_now_playing(NowPlaying {
            playing: true,
            source: MediaSource::Spotify,
            source_label: "Spotify".to_string(),
            app_id: "Spotify.exe".to_string(),
            title: "Midnight City".to_string(),
            artist: "M83".to_string(),
            album: "Hurry Up".to_string(),
            track_id: "Spotify|midnight city|m83".to_string(),
            has_artwork: false,
            artwork_url: None,
            artwork_rev: 0,
        });

        let app = build_router(state, PathBuf::from("web"));
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/now-playing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let parsed: NowPlaying = serde_json::from_slice(&bytes).unwrap();
        assert!(parsed.playing);
        assert_eq!(parsed.title, "Midnight City");
        assert_eq!(parsed.source, MediaSource::Spotify);
    }

    #[tokio::test]
    async fn artwork_endpoint_returns_404_when_empty_and_png_when_set() {
        let state = test_state();
        let app = build_router(state.clone(), PathBuf::from("web"));

        let resp_empty = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/artwork")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_empty.status(), StatusCode::NOT_FOUND);

        let png_bytes = b"\x89PNG\r\n\x1a\nfake".to_vec();
        state.set_artwork(Some(ArtworkData {
            bytes: png_bytes.clone(),
            mime: "image/png",
            rev: 1,
            fingerprint: 42,
        }));

        let resp_ok = app
            .oneshot(
                Request::builder()
                    .uri("/api/artwork?v=1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_ok.status(), StatusCode::OK);
        assert_eq!(resp_ok.headers().get(header::CONTENT_TYPE).unwrap(), "image/png");
        let body = resp_ok.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], &png_bytes[..]);
    }
}

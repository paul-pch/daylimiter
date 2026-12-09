use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

/// Fichiers servis sous `/assets/`, embarqués dans le binaire.
const ASSETS: &[(&str, &str, &[u8])] = &[
    (
        "fonts/inter.woff2",
        "font/woff2",
        include_bytes!("../assets/fonts/inter.woff2"),
    ),
    (
        "fonts/jetbrains-mono.woff2",
        "font/woff2",
        include_bytes!("../assets/fonts/jetbrains-mono.woff2"),
    ),
    (
        "fonts/Inter-OFL.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../assets/fonts/Inter-OFL.txt"),
    ),
    (
        "fonts/JetBrainsMono-OFL.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../assets/fonts/JetBrainsMono-OFL.txt"),
    ),
    (
        "app.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../assets/app.js"),
    ),
    (
        "style.css",
        "text/css; charset=utf-8",
        include_bytes!("../assets/style.css"),
    ),
];

const INDEX: &str = include_str!("../assets/index.html");

pub async fn index() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        INDEX,
    )
        .into_response()
}

pub async fn asset(Path(path): Path<String>) -> Response {
    match ASSETS.iter().find(|(name, _, _)| *name == path) {
        Some((_, mime, bytes)) => (
            [
                (header::CONTENT_TYPE, *mime),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            *bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

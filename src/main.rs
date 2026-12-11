mod agents;
mod auth;
mod blocks;
mod cli;
mod comments;
mod config;
mod highlight;
mod media;
mod pages;
mod pdf;
mod render;
mod service;
mod store;

use auth::{Authed, Token};
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Json, Router,
};
use axum_extra::extract::cookie::{Cookie, SameSite};
use base64::Engine as _;
use bytes::Bytes;
use clap::Parser;
use render::{render_document, view_kind, Kind, Rendered, View};
use serde::Deserialize;
use std::{
    collections::{HashMap, VecDeque},
    io::{ErrorKind, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};
use store::{
    content_type_from_filename, guess_content_type, guess_title, Store, StoreError, DEFAULT_PROJECT,
};
use time::{format_description::well_known::Rfc3339, Duration, OffsetDateTime};
use tokio::net::TcpListener;
use tower_http::{limit::RequestBodyLimitLayer, trace::TraceLayer};
use tracing::{info, warn};

const DEFAULT_MAX_BYTES: usize = 8 * 1024 * 1024;
const PREVIEW_MEDIA_MAX_BYTES: usize = 16 * 1024 * 1024;
const PREVIEW_CSP: &str = "sandbox allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox; frame-ancestors 'self'";
const COOKIE_MAX_AGE: Duration = Duration::days(400);
const LOGIN_WINDOW: std::time::Duration = std::time::Duration::from_secs(300);
const LOGIN_MAX_PER_KEY: usize = 10;
const LOGIN_MAX_GLOBAL: usize = 30;

#[derive(Default)]
struct LoginLimiter {
    per_key: HashMap<String, VecDeque<Instant>>,
    global: VecDeque<Instant>,
}

impl LoginLimiter {
    fn prune(&mut self, now: Instant) {
        while self
            .global
            .front()
            .is_some_and(|t| now.duration_since(*t) > LOGIN_WINDOW)
        {
            self.global.pop_front();
        }
        self.per_key.retain(|_, q| {
            while q
                .front()
                .is_some_and(|t| now.duration_since(*t) > LOGIN_WINDOW)
            {
                q.pop_front();
            }
            !q.is_empty()
        });
    }

    fn is_limited(&mut self, key: &str, now: Instant) -> bool {
        self.prune(now);
        if self.global.len() >= LOGIN_MAX_GLOBAL {
            return true;
        }
        self.per_key
            .get(key)
            .is_some_and(|q| q.len() >= LOGIN_MAX_PER_KEY)
    }

    fn record_failure(&mut self, key: &str, now: Instant) {
        self.prune(now);
        self.global.push_back(now);
        self.per_key
            .entry(key.to_string())
            .or_default()
            .push_back(now);
    }

    fn clear_key(&mut self, key: &str) {
        self.per_key.remove(key);
    }
}

#[derive(Clone)]
struct App {
    store: Store,
    token: Token,
    max_bytes: usize,
    public_base: Option<String>,
    login_limiter: Arc<Mutex<LoginLimiter>>,
}

impl axum::extract::FromRef<App> for Token {
    fn from_ref(app: &App) -> Token {
        app.token.clone()
    }
}

#[tokio::main]
async fn main() {
    let cli = cli::Cli::parse();
    match cli.command {
        cli::Command::Serve { yes } => serve(yes).await,
        cmd => {
            if let Err(e) = cli::run(cmd) {
                eprintln!("gist: {e}");
                std::process::exit(1);
            }
        }
    }
}

async fn serve(assume_yes: bool) {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "gist=info,tower_http=info".into()),
        )
        .init();

    let bind: SocketAddr = std::env::var("GIST_BIND")
        .unwrap_or_else(|_| config::DEFAULT_BIND.into())
        .parse()
        .expect("GIST_BIND must be host:port");

    let data = PathBuf::from(std::env::var("GIST_DATA").unwrap_or_else(|_| "data".into()));
    std::fs::create_dir_all(&data).expect("create data dir");

    let max_bytes = std::env::var("GIST_MAX_BYTES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_MAX_BYTES);

    let token = load_or_create_token(&data);
    let public_base = std::env::var("GIST_PUBLIC_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let existing = config::load_file(&config::path()).unwrap_or_default();
    if let Some(target) = config::client_clash(&existing, &token) {
        if !confirm_client_overwrite(&target, assume_yes) {
            std::process::exit(1);
        }
    }
    let agent_cfg =
        config::apply_listen(existing, &bind.to_string(), public_base.as_deref(), &token);
    match config::save(&agent_cfg) {
        Ok(path) => info!("agent credentials written to {}", path.display()),
        Err(e) => warn!("could not write {}: {e}", config::path().display()),
    }
    let agent_url = agent_cfg.env_url().to_string();
    let cli_url = agent_cfg.cli_url().to_string();

    let app = App {
        store: Store::new(data.clone()),
        token: Token(token.clone()),
        max_bytes,
        public_base,
        login_limiter: Arc::new(Mutex::new(LoginLimiter::default())),
    };

    let router = router(app.clone());

    info!("listening on http://{bind}");
    info!("data dir {}", data.display());
    info!("agents: gist put FILE   or   GET {agent_url}/agent");
    eprintln!();
    eprintln!("  browse:  {cli_url}");
    eprintln!("  drop:    gist put notes.md");
    eprintln!("  env:     gist env");
    if cli_url != agent_url {
        eprintln!("  remote:  {agent_url}");
    }
    eprintln!();

    let listener = TcpListener::bind(bind).await.expect("bind");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await
        .expect("server");
}

fn router(app: App) -> Router {
    let limit = app.max_bytes;
    Router::new()
        .route("/health", get(health))
        .route("/agent", get(agent_card))
        .route("/agent.md", get(agent_markdown))
        .route("/", get(home))
        .route("/login", get(login_get).post(login_post))
        .route("/logout", post(logout))
        .route("/new", get(new_get))
        .route("/static/doc.js", get(doc_js))
        .route("/static/theme.js", get(theme_js))
        .route("/static/mermaid.min.js", get(mermaid_js))
        .route("/static/fonts/{name}", get(static_font))
        .route("/d", post(create_multipart))
        .route("/d/{slug}", get(view_doc).put(put_doc))
        .route("/d/{slug}/raw", get(raw_doc))
        .route("/d/{slug}/preview", get(preview_doc))
        .route("/d/{slug}/pdf", get(pdf_doc))
        .route("/d/{slug}/delete", post(delete_doc))
        .route("/d/{project}/{slug}", get(view_doc_p).put(put_doc_p))
        .route("/d/{project}/{slug}/raw", get(raw_doc_p))
        .route("/d/{project}/{slug}/preview", get(preview_doc_p))
        .route("/d/{project}/{slug}/pdf", get(pdf_doc_p))
        .route("/d/{project}/{slug}/delete", post(delete_doc_p))
        .route(
            "/d/{project}/{slug}/comments",
            get(comments_get).post(comments_post),
        )
        .route(
            "/d/{project}/{slug}/comments/{id}",
            post(comments_reply).delete(comments_delete),
        )
        .route(
            "/d/{project}/{slug}/comments/{id}/resolve",
            post(comments_resolve),
        )
        .route(
            "/d/{project}/{slug}/comments/{id}/reopen",
            post(comments_reopen),
        )
        .route("/d/{project}/{slug}/media", get(list_media))
        .route(
            "/d/{project}/{slug}/media/{*path}",
            get(get_media).put(put_media).delete(delete_media),
        )
        .route("/api/comments", get(api_comments))
        .route("/api/docs", get(api_list).post(api_create))
        .route(
            "/api/docs/{slug}",
            get(api_get).put(put_doc).delete(delete_doc_api),
        )
        .route(
            "/api/docs/{project}/{slug}",
            get(api_get_p).put(put_doc_p).delete(delete_doc_api_p),
        )
        .layer(middleware::from_fn(security_headers))
        .layer(DefaultBodyLimit::max(limit))
        .layer(RequestBodyLimitLayer::new(limit))
        .layer(TraceLayer::new_for_http())
        .with_state(app)
}

async fn security_headers(req: Request<Body>, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("SAMEORIGIN"),
    );
    h.insert(
        header::HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    h.entry(header::HeaderName::from_static("content-security-policy"))
        .or_insert_with(|| {
            HeaderValue::from_static(
                "default-src 'self'; img-src 'self' data: https:; style-src 'unsafe-inline'; script-src 'self' 'wasm-unsafe-eval'; object-src 'self'; base-uri 'none'; frame-ancestors 'none'",
            )
        });
    h.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    res
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("shutting down");
}

/// `serve` rewrites the config file that `gist put` reads. When that file is
/// already a client for another server, say so before replacing its token.
fn confirm_client_overwrite(target: &str, assume_yes: bool) -> bool {
    use std::io::{BufRead, IsTerminal};

    let path = config::path();
    eprintln!("gist: {} is a client for {target}", path.display());
    eprintln!("gist: starting a server here replaces that token; `gist put` and `gist list` will stop working against {target}");

    if assume_yes || std::env::var("GIST_ASSUME_YES").is_ok() {
        eprintln!("gist: continuing (--yes)");
        return true;
    }
    if !std::io::stdin().is_terminal() {
        eprintln!("gist: refusing to overwrite it without a terminal to ask. Pass --yes, set GIST_ASSUME_YES=1, or point GIST_CONFIG somewhere else.");
        return false;
    }
    eprint!("Replace the token in {}? [y/N] ", path.display());
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn load_or_create_token(data: &std::path::Path) -> String {
    if let Ok(t) = std::env::var("GIST_TOKEN") {
        let t = t.trim().to_string();
        if t.len() < 16 {
            panic!("GIST_TOKEN must be at least 16 characters");
        }
        return t;
    }
    if let Some(cfg) = config::load_file(&config::path()) {
        if cfg.token.len() >= 16 {
            info!("using token from {}", config::path().display());
            return cfg.token;
        }
    }
    let path = data.join(".token");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let t = existing.trim().to_string();
        if !t.is_empty() {
            info!("using token from {}", path.display());
            return t;
        }
    }
    let generated = format!("gst_{}", nanoid::nanoid!(32));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path);
    match f.as_mut() {
        Ok(file) => {
            writeln!(file, "{generated}").expect("write token");
            eprintln!("generated GIST_TOKEN (also written to {}):", path.display());
            eprintln!("  {generated}");
            eprintln!("set GIST_TOKEN in the environment to keep a stable token.");
            generated
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => std::fs::read_to_string(&path)
            .expect("read token")
            .trim()
            .to_string(),
        Err(e) => panic!("could not write {}: {e}", path.display()),
    }
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, "ok\n")
}

fn js_file(body: &'static str) -> impl IntoResponse {
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/javascript; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
        ],
        body,
    )
}

async fn doc_js() -> impl IntoResponse {
    js_file(include_str!("../static/doc.js"))
}

async fn theme_js() -> impl IntoResponse {
    js_file(include_str!("../static/theme.js"))
}

async fn mermaid_js() -> impl IntoResponse {
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/javascript; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=86400"),
            ),
        ],
        include_str!("../static/mermaid.min.js"),
    )
}

async fn static_font(Path(name): Path<String>) -> Response {
    if name == "OFL.txt" {
        return (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/plain; charset=utf-8"),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=86400"),
                ),
            ],
            pages::font_license(),
        )
            .into_response();
    }
    let Some(body) = pages::font(&name) else {
        return (StatusCode::NOT_FOUND, "not found\n").into_response();
    };
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("font/woff2")),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
        ],
        body,
    )
        .into_response()
}

async fn agent_card(State(app): State<App>, headers: HeaderMap) -> impl IntoResponse {
    let base = origin(&app, &headers);
    Json(serde_json::json!({
        "name": "gist",
        "base": base,
        "auth": {
            "type": "bearer",
            "header": "Authorization",
            "scheme": "Bearer",
            "alt_header": "X-Gist-Token",
            "env": ["GIST_URL", "GIST_TOKEN"],
            "config": "~/.config/gist/config",
            "cli": "gist put FILE"
        },
        "put": {
            "method": "PUT",
            "path": "/d/{project}/{slug}",
            "headers": ["Content-Type", "X-Title", "X-Project", "X-Gist-Media", "X-Gist-Html"],
            "default_project": DEFAULT_PROJECT,
            "overwrite": true
        },
        "raw": { "method": "GET", "path": "/d/{project}/{slug}/raw" },
        "preview": {
            "method": "GET",
            "path": "/d/{project}/{slug}/preview",
            "note": "original HTML rendered in a sandboxed opaque origin (send X-Gist-Html: raw on PUT to make it the default view)"
        },
        "pdf": { "method": "GET", "path": "/d/{project}/{slug}/pdf" },
        "delete": { "method": "DELETE", "path": "/api/docs/{project}/{slug}" },
        "media": {
            "put": { "method": "PUT", "path": "/d/{project}/{slug}/media/{path}" },
            "list": { "method": "GET", "path": "/d/{project}/{slug}/media" },
            "delete": { "method": "DELETE", "path": "/d/{project}/{slug}/media/{path}" },
            "method": "PUT",
            "path": "/d/{project}/{slug}/media/{path}",
            "note": "image, audio, or video referenced by an exact relative path in the page"
        },
        "comments": {
            "list": { "method": "GET", "path": "/d/{project}/{slug}/comments" },
            "inbox": { "method": "GET", "path": "/api/comments" },
            "create": { "method": "POST", "path": "/d/{project}/{slug}/comments" },
            "reply": { "method": "POST", "path": "/d/{project}/{slug}/comments/{id}" },
            "resolve": { "method": "POST", "path": "/d/{project}/{slug}/comments/{id}/resolve" },
            "reopen": { "method": "POST", "path": "/d/{project}/{slug}/comments/{id}/reopen" },
            "delete": { "method": "DELETE", "path": "/d/{project}/{slug}/comments/{id}" },
            "cli": "gist comments"
        },
        "list": { "method": "GET", "path": "/api/docs" },
        "docs": "/agent.md"
    }))
}

async fn agent_markdown(State(app): State<App>, headers: HeaderMap) -> impl IntoResponse {
    let base = origin(&app, &headers);
    let body = format!(
        "Base URL for this server: {base}\n\n{}",
        include_str!("../AGENT.md")
    );
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/markdown; charset=utf-8"),
        )],
        body,
    )
}

#[derive(Debug, Default, Deserialize)]
struct BrowseQuery {
    q: Option<String>,
    kind: Option<String>,
    project: Option<String>,
    comments: Option<String>,
}

async fn home(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<BrowseQuery>,
) -> Response {
    if !authed(&app, &headers) {
        return redirect_to_login("/");
    }
    match app.store.list().await {
        Ok(all) => {
            let q = query.q.as_deref().unwrap_or("").trim();
            let kind = query.kind.as_deref().and_then(Kind::from_filter);
            let project = query
                .project
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let open_only = query.comments.as_deref() == Some("open");
            let q_lower = q.to_ascii_lowercase();

            let all_counts = comments::open_counts(&app.store, &all).await;
            let total_open_comments: usize = all_counts.iter().sum();

            let mut project_counts: Vec<(String, usize)> = Vec::new();
            let mut present_kinds: Vec<Kind> = Vec::new();
            for d in &all {
                if let Some((_, n)) = project_counts.iter_mut().find(|(p, _)| p == &d.project) {
                    *n += 1;
                } else {
                    project_counts.push((d.project.clone(), 1));
                }
                let k = view_kind(&d.content_type, &d.slug);
                if !present_kinds.contains(&k) {
                    present_kinds.push(k);
                }
            }
            project_counts.sort_by(|a, b| a.0.cmp(&b.0));
            present_kinds.sort_by_key(|k| {
                Kind::FILTERS
                    .iter()
                    .position(|x| x == k)
                    .unwrap_or(usize::MAX)
            });

            let mut shown = Vec::new();
            let mut shown_counts = Vec::new();
            for (d, open) in all.iter().zip(all_counts.iter().copied()) {
                if project.is_some_and(|want| d.project != want) {
                    continue;
                }
                let k = view_kind(&d.content_type, &d.slug);
                if kind.is_some_and(|want| k != want) {
                    continue;
                }
                if open_only && open == 0 {
                    continue;
                }
                if !q_lower.is_empty()
                    && !d.title.to_ascii_lowercase().contains(&q_lower)
                    && !d.slug.to_ascii_lowercase().contains(&q_lower)
                    && !d.project.to_ascii_lowercase().contains(&q_lower)
                {
                    continue;
                }
                shown.push(d.clone());
                shown_counts.push(open);
            }

            Html(pages::index(&pages::IndexView {
                docs: &shown,
                q,
                kind,
                project,
                projects: &project_counts,
                kinds: &present_kinds,
                total: all.len(),
                open_comments: &shown_counts,
                total_open_comments,
                open_only,
            }))
            .into_response()
        }
        Err(e) => {
            warn!("list failed: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "store error").into_response()
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct LoginQuery {
    next: Option<String>,
}

async fn login_get(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<LoginQuery>,
) -> Response {
    let next = safe_next(query.next.as_deref());
    if authed(&app, &headers) {
        return Redirect::to(&next).into_response();
    }
    Html(pages::login(None, Some(next.as_str()))).into_response()
}

#[derive(Deserialize)]
struct LoginForm {
    token: String,
    next: Option<String>,
}

async fn login_post(
    State(app): State<App>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    let next = safe_next(form.next.as_deref());
    let key = login_client_key(&headers);
    let now = Instant::now();
    {
        let mut limiter = app.login_limiter.lock().unwrap_or_else(|e| e.into_inner());
        if limiter.is_limited(&key, now) {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Html(pages::login(
                    Some("Too many failed attempts. Wait a few minutes and try again."),
                    Some(next.as_str()),
                )),
            )
                .into_response();
        }
    }
    if !app.token.matches(form.token.trim()) {
        let mut limiter = app.login_limiter.lock().unwrap_or_else(|e| e.into_inner());
        limiter.record_failure(&key, now);
        return (
            StatusCode::UNAUTHORIZED,
            Html(pages::login(
                Some("That token is not accepted."),
                Some(next.as_str()),
            )),
        )
            .into_response();
    }
    {
        let mut limiter = app.login_limiter.lock().unwrap_or_else(|e| e.into_inner());
        limiter.clear_key(&key);
    }
    set_cookie_and_redirect(&app, &headers, &next)
}

fn login_client_key(headers: &HeaderMap) -> String {
    if let Some(ip) = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return ip.to_string();
    }
    if let Some(ip) = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return ip.to_string();
    }
    "direct".to_string()
}

fn is_https(app: &App, headers: &HeaderMap) -> bool {
    app.public_base
        .as_deref()
        .is_some_and(|u| u.starts_with("https://"))
        || headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("https"))
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Response {
    let mut cookie = Cookie::new(Token::cookie_name(), "");
    cookie.set_path("/");
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_max_age(Duration::ZERO);
    if is_https(&app, &headers) {
        cookie.set_secure(true);
    }
    let mut res = Redirect::to("/login").into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie.to_string()).expect("cookie"),
    );
    res
}

async fn new_get(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authed(&app, &headers) {
        return redirect_to_login("/new");
    }
    Html(pages::drop_form()).into_response()
}

async fn put_doc(
    State(app): State<App>,
    Authed: Authed,
    Path(slug): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    save_doc(app, project_from_headers(&headers), slug, headers, body).await
}

async fn put_doc_p(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    save_doc(app, project, slug, headers, body).await
}

async fn save_doc(
    app: App,
    project: String,
    slug: String,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if body.len() > app.max_bytes {
        return (StatusCode::PAYLOAD_TOO_LARGE, "too large").into_response();
    }
    if Store::validate_project(&project).is_err() {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    }
    let raw_slug = slug;
    let Some(slug) = Store::normalize_slug(&raw_slug) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    let header_ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    let content_type = guess_content_type(&raw_slug, header_ct);
    let title = headers
        .get("x-title")
        .and_then(header_text)
        .unwrap_or_else(|| guess_title(&raw_slug, &content_type, &body));
    let replace_media = headers
        .get("x-gist-media")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("replace"));
    let is_html = view_kind(&content_type, &slug) == Kind::Html;
    let raw_html = is_html
        && headers
            .get("x-gist-html")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("raw"));

    match app
        .store
        .put_with_raw(&project, &slug, title, content_type, &body, raw_html)
        .await
    {
        Ok(meta) => {
            if replace_media {
                if let Err(e) = app.store.clear_media(&project, &slug).await {
                    return store_error(e);
                }
            }
            let comments = match anchors_after_put(&app, &meta, &body).await {
                Ok(comments) => comments,
                Err(e) => return comment_error(e),
            };
            let url = public_doc_url(&app, &headers, &meta);
            let mut payload = serde_json::json!({
                "project": meta.project,
                "slug": meta.slug,
                "title": meta.title,
                "content_type": meta.content_type,
                "bytes": meta.bytes,
                "url": url,
                "raw_url": format!("{url}/raw"),
                "updated": meta.updated.format(&Rfc3339).unwrap_or_default(),
                "comments": comments,
            });
            if is_html {
                if let Some(obj) = payload.as_object_mut() {
                    obj.insert("raw_html".into(), serde_json::json!(meta.raw_html));
                    obj.insert(
                        "preview_url".into(),
                        serde_json::json!(format!("{url}/preview")),
                    );
                }
            }
            (StatusCode::CREATED, Json(payload)).into_response()
        }
        Err(e) => store_error(e),
    }
}

async fn anchors_after_put(
    app: &App,
    meta: &store::Meta,
    body: &[u8],
) -> Result<Vec<serde_json::Value>, comments::CommentError> {
    let kind = view_kind(&meta.content_type, &meta.slug);
    if !comments::commentable(kind) {
        return Ok(Vec::new());
    }
    let media = format!("{}/media", meta.href());
    let page = comments::prepare(
        &app.store,
        &meta.project,
        &meta.slug,
        kind,
        body,
        Some(&media),
    )
    .await?;
    Ok(page
        .comments
        .iter()
        .map(|c| serde_json::json!({ "id": c.id, "anchor": c.anchor }))
        .collect())
}

async fn api_create(
    State(app): State<App>,
    Authed: Authed,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let slug = headers
        .get("x-slug")
        .and_then(header_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(new_slug);
    let project = project_from_headers(&headers);
    save_doc(app, project, slug, headers, body).await
}

async fn create_multipart(
    State(app): State<App>,
    Authed: Authed,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let mut slug: Option<String> = None;
    let mut project: Option<String> = None;
    let mut title: Option<String> = None;
    let mut filename: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut body: Option<Bytes> = None;
    let mut media_parts: Vec<(String, Bytes)> = Vec::new();
    let mut want_raw_html = false;

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "project" => {
                if let Ok(v) = field.text().await {
                    if !v.trim().is_empty() {
                        project = Some(v.trim().to_string());
                    }
                }
            }
            "slug" => {
                if let Ok(v) = field.text().await {
                    if !v.trim().is_empty() {
                        slug = Some(v.trim().to_string());
                    }
                }
            }
            "title" => {
                if let Ok(v) = field.text().await {
                    if !v.trim().is_empty() {
                        title = Some(v.trim().to_string());
                    }
                }
            }
            "raw_html" => {
                if let Ok(v) = field.text().await {
                    let v = v.trim();
                    want_raw_html = v == "1"
                        || v.eq_ignore_ascii_case("true")
                        || v.eq_ignore_ascii_case("on")
                        || v.eq_ignore_ascii_case("yes")
                        || v.eq_ignore_ascii_case("raw");
                }
            }
            "file" => {
                filename = field.file_name().map(|s| s.to_string());
                content_type = field.content_type().map(|s| s.to_string());
                match field.bytes().await {
                    Ok(b) => body = Some(b),
                    Err(e) => {
                        return (StatusCode::BAD_REQUEST, format!("upload failed: {e}"))
                            .into_response();
                    }
                }
            }
            "media" => {
                let fname = field.file_name().unwrap_or("").to_string();
                if fname.trim().is_empty() {
                    return (StatusCode::BAD_REQUEST, "media file needs a filename")
                        .into_response();
                }
                match field.bytes().await {
                    Ok(b) => media_parts.push((fname, b)),
                    Err(e) => {
                        return (StatusCode::BAD_REQUEST, format!("upload failed: {e}"))
                            .into_response();
                    }
                }
            }
            _ => {}
        }
    }

    let Some(body) = body else {
        return (StatusCode::BAD_REQUEST, "missing file").into_response();
    };
    if body.len() > app.max_bytes {
        return (StatusCode::PAYLOAD_TOO_LARGE, "too large").into_response();
    }

    let raw_name = slug
        .clone()
        .or_else(|| filename.clone())
        .unwrap_or_default();
    let slug = slug
        .or_else(|| filename.as_deref().and_then(safe_filename))
        .unwrap_or_else(new_slug);
    let slug = Store::normalize_slug(&slug).unwrap_or_else(new_slug);

    let project = project
        .or_else(|| {
            let h = project_from_headers(&headers);
            if h == DEFAULT_PROJECT {
                None
            } else {
                Some(h)
            }
        })
        .unwrap_or_else(|| DEFAULT_PROJECT.to_string());

    if Store::validate_project(&project).is_err() || Store::validate_slug(&slug).is_err() {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    }

    let type_name = if raw_name.is_empty() {
        slug.as_str()
    } else {
        raw_name.as_str()
    };
    let ct = guess_content_type(type_name, content_type.as_deref());
    let title = title.unwrap_or_else(|| guess_title(type_name, &ct, &body));
    if media_parts.len() > media::MAX_MEDIA_FILES {
        return (
            StatusCode::BAD_REQUEST,
            format!("too many media files (max {})", media::MAX_MEDIA_FILES),
        )
            .into_response();
    }
    let mut clean_media = Vec::with_capacity(media_parts.len());
    for (name, bytes) in media_parts {
        if bytes.len() > app.max_bytes {
            return (StatusCode::PAYLOAD_TOO_LARGE, "too large").into_response();
        }
        let Some(rel) = media::normalize_media_rel(&name) else {
            return (
                StatusCode::BAD_REQUEST,
                format!("invalid media path '{name}'"),
            )
                .into_response();
        };
        clean_media.push((rel, bytes));
    }
    let is_html = view_kind(&ct, &slug) == Kind::Html;
    let raw_html = is_html && want_raw_html;
    match app
        .store
        .put_with_raw(&project, &slug, title, ct, &body, raw_html)
        .await
    {
        Ok(meta) => {
            for (rel, bytes) in &clean_media {
                if let Err(e) = app.store.put_media(&project, &slug, rel, bytes).await {
                    return store_error(e);
                }
            }
            let comments = match anchors_after_put(&app, &meta, &body).await {
                Ok(comments) => comments,
                Err(e) => return comment_error(e),
            };
            if wants_html(&headers) {
                Redirect::to(&meta.href()).into_response()
            } else {
                let url = public_doc_url(&app, &headers, &meta);
                let mut payload = serde_json::json!({
                    "project": meta.project,
                    "slug": meta.slug,
                    "title": meta.title,
                    "url": url,
                    "comments": comments,
                });
                if is_html {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("raw_html".into(), serde_json::json!(meta.raw_html));
                        obj.insert(
                            "preview_url".into(),
                            serde_json::json!(format!("{url}/preview")),
                        );
                    }
                }
                (StatusCode::CREATED, Json(payload)).into_response()
            }
        }
        Err(e) => store_error(e),
    }
}

#[derive(Debug, Default, Deserialize)]
struct DocViewQuery {
    view: Option<String>,
}

async fn view_doc(
    State(app): State<App>,
    Path(slug): Path<String>,
    Query(query): Query<DocViewQuery>,
    headers: HeaderMap,
) -> Response {
    show_doc(app, DEFAULT_PROJECT.to_string(), slug, query, headers).await
}

async fn view_doc_p(
    State(app): State<App>,
    Path((project, slug)): Path<(String, String)>,
    Query(query): Query<DocViewQuery>,
    headers: HeaderMap,
) -> Response {
    show_doc(app, project, slug, query, headers).await
}

async fn show_doc(
    app: App,
    project: String,
    slug: String,
    query: DocViewQuery,
    headers: HeaderMap,
) -> Response {
    if !authed(&app, &headers) {
        let mut path = if project == DEFAULT_PROJECT {
            format!("/d/{slug}")
        } else {
            format!("/d/{project}/{slug}")
        };
        if let Some(view) = query.view.as_deref() {
            if matches!(view, "preview" | "sanitized") {
                path.push_str("?view=");
                path.push_str(view);
            }
        }
        return redirect_to_login(&path);
    }
    let meta = match app.store.get_meta(&project, &slug).await {
        Ok(m) => m,
        Err(StoreError::NotFound | StoreError::BadSlug) => {
            return (StatusCode::NOT_FOUND, Html(pages::not_found())).into_response();
        }
        Err(e) => return store_error(e),
    };
    let body = match app.store.get_content(&project, &slug).await {
        Ok(b) => b,
        Err(e) => return store_error(e),
    };
    let kind = view_kind(&meta.content_type, &meta.slug);
    let html_preview = kind == Kind::Html
        && match query.view.as_deref().map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case("preview") => true,
            Some(v) if v.eq_ignore_ascii_case("sanitized") => false,
            _ => meta.raw_html,
        };
    let media_prefix = format!("{}/media", meta.href());
    let notes_json;
    let notes_open;
    let rendered = if html_preview {
        notes_open = comments::open_count(&app.store, &project, &slug).await;
        notes_json = String::new();
        Rendered::default()
    } else if comments::commentable(kind) {
        match comments::prepare(
            &app.store,
            &project,
            &slug,
            kind,
            &body,
            Some(&media_prefix),
        )
        .await
        {
            Ok(page) => {
                notes_open = page.comments.iter().filter(|c| !c.resolved).count();
                notes_json = comments::script_json(&serde_json::json!({
                    "comments": page.comments
                }));
                page.rendered
            }
            Err(e) => return comment_error(e),
        }
    } else {
        notes_open = 0;
        notes_json = String::new();
        match render_document(kind, &body, Some(&media_prefix)) {
            View::Html(html) => html,
            View::Binary => Rendered::default(),
        }
    };
    let notes = if !html_preview && comments::commentable(kind) {
        Some(pages::NotesEmbed {
            json: &notes_json,
            open: notes_open,
        })
    } else {
        None
    };
    let docs = app.store.list().await.unwrap_or_default();
    let same: Vec<_> = docs
        .into_iter()
        .filter(|d| d.project == meta.project)
        .collect();
    let idx = same
        .iter()
        .position(|d| d.slug == meta.slug && d.project == meta.project);
    let newer = idx.and_then(|i| i.checked_sub(1).and_then(|j| same.get(j)));
    let older = idx.and_then(|i| same.get(i + 1));
    Html(pages::document(
        &meta,
        kind,
        &rendered,
        newer,
        older,
        notes,
        html_preview,
        notes_open,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct CommentBody {
    #[serde(default)]
    quote: String,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    suffix: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    block: Option<String>,
    #[serde(default)]
    by: Option<String>,
}

#[derive(Deserialize)]
struct ReplyBody {
    #[serde(default)]
    body: String,
    #[serde(default)]
    by: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct CommentListQuery {
    status: Option<String>,
}

async fn comments_get(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let (meta, body) = match load_for_comment(&app, &project, &slug).await {
        Ok(pair) => pair,
        Err(e) => return store_error(e),
    };
    match comments::list_doc(&app.store, &meta, &body, &origin(&app, &headers)).await {
        Ok(list) => Json(serde_json::json!({ "comments": list })).into_response(),
        Err(e) => comment_error(e),
    }
}

async fn comments_post(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
    headers: HeaderMap,
    Json(form): Json<CommentBody>,
) -> Response {
    let (meta, body) = match load_for_comment(&app, &project, &slug).await {
        Ok(pair) => pair,
        Err(e) => return store_error(e),
    };
    let by = author_from(&headers, form.by.as_deref());
    let note = comments::NewNote {
        quote: form.quote,
        prefix: form.prefix,
        suffix: form.suffix,
        body: form.body,
        by,
        block: form.block,
    };
    match comments::create(&app.store, &meta, &body, note, &origin(&app, &headers)).await {
        Ok(comment) => (StatusCode::CREATED, Json(comment)).into_response(),
        Err(e) => comment_error(e),
    }
}

async fn comments_reply(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, id)): Path<(String, String, String)>,
    headers: HeaderMap,
    Json(form): Json<ReplyBody>,
) -> Response {
    let meta = match load_meta_for_comment(&app, &project, &slug).await {
        Ok(meta) => meta,
        Err(e) => return store_error(e),
    };
    let by = author_from(&headers, form.by.as_deref());
    match comments::reply(
        &app.store,
        &meta,
        &id,
        &form.body,
        &by,
        &origin(&app, &headers),
    )
    .await
    {
        Ok(comment) => Json(comment).into_response(),
        Err(e) => comment_error(e),
    }
}

async fn comments_resolve(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    set_comment_resolved(app, project, slug, id, true, headers).await
}

async fn comments_reopen(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    set_comment_resolved(app, project, slug, id, false, headers).await
}

async fn set_comment_resolved(
    app: App,
    project: String,
    slug: String,
    id: String,
    resolved: bool,
    headers: HeaderMap,
) -> Response {
    let meta = match load_meta_for_comment(&app, &project, &slug).await {
        Ok(meta) => meta,
        Err(e) => return store_error(e),
    };
    match comments::set_resolved(&app.store, &meta, &id, resolved, &origin(&app, &headers)).await {
        Ok(comment) => Json(comment).into_response(),
        Err(e) => comment_error(e),
    }
}

async fn comments_delete(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, id)): Path<(String, String, String)>,
) -> Response {
    let meta = match load_meta_for_comment(&app, &project, &slug).await {
        Ok(meta) => meta,
        Err(e) => return store_error(e),
    };
    match comments::delete_comment(&app.store, &meta, &id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => comment_error(e),
    }
}

async fn api_comments(
    State(app): State<App>,
    Authed: Authed,
    headers: HeaderMap,
    Query(query): Query<CommentListQuery>,
) -> Response {
    let open_only = query.status.as_deref().unwrap_or("open") != "all";
    match comments::list_inbox(&app.store, &origin(&app, &headers), open_only).await {
        Ok(list) => Json(serde_json::json!({ "comments": list })).into_response(),
        Err(e) => comment_error(e),
    }
}

async fn load_meta_for_comment(
    app: &App,
    project: &str,
    slug: &str,
) -> Result<store::Meta, StoreError> {
    let project = checked_project(project).ok_or(StoreError::BadSlug)?;
    let slug = checked_slug(slug).ok_or(StoreError::BadSlug)?;
    app.store.get_meta(&project, &slug).await
}

async fn load_for_comment(
    app: &App,
    project: &str,
    slug: &str,
) -> Result<(store::Meta, Vec<u8>), StoreError> {
    let meta = load_meta_for_comment(app, project, slug).await?;
    let body = app.store.get_content(&meta.project, &meta.slug).await?;
    Ok((meta, body))
}

fn author_from(headers: &HeaderMap, body_by: Option<&str>) -> String {
    let header = headers.get("x-gist-author").and_then(header_text);
    comments::clean_author(header.as_deref().or(body_by))
}

fn comment_error(e: comments::CommentError) -> Response {
    match e {
        comments::CommentError::NotFound => StatusCode::NOT_FOUND.into_response(),
        comments::CommentError::Bad(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
        comments::CommentError::Store(e) => store_error(e),
    }
}

async fn raw_doc(State(app): State<App>, Authed: Authed, Path(slug): Path<String>) -> Response {
    raw_body(app, DEFAULT_PROJECT.to_string(), slug).await
}

async fn preview_doc(
    State(app): State<App>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Response {
    show_preview(app, DEFAULT_PROJECT.to_string(), slug, headers).await
}

async fn preview_doc_p(
    State(app): State<App>,
    Path((project, slug)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    show_preview(app, project, slug, headers).await
}

async fn show_preview(app: App, project: String, slug: String, headers: HeaderMap) -> Response {
    if !authed(&app, &headers) {
        if wants_html(&headers) {
            let path = if project == DEFAULT_PROJECT {
                format!("/d/{slug}/preview")
            } else {
                format!("/d/{project}/{slug}/preview")
            };
            return redirect_to_login(&path);
        }
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let meta = match app.store.get_meta(&project, &slug).await {
        Ok(m) => m,
        Err(StoreError::NotFound | StoreError::BadSlug) => {
            return StatusCode::NOT_FOUND.into_response();
        }
        Err(e) => return store_error(e),
    };
    if view_kind(&meta.content_type, &meta.slug) != Kind::Html {
        return StatusCode::NOT_FOUND.into_response();
    }
    let body = match app.store.get_content(&project, &slug).await {
        Ok(b) => b,
        Err(e) => return store_error(e),
    };

    // Because `/preview` runs in a sandboxed opaque origin (no `allow-same-origin`),
    // subresource fetches do not carry `SameSite=Lax` cookies. Inline any attached
    // relative media as `data:` URIs so multi-file HTML mockups render intact.
    let out_body: Vec<u8> = if let Ok(text) = std::str::from_utf8(&body) {
        let refs = media::referenced_media(text);
        if refs.is_empty() {
            body
        } else {
            let mut replacements = HashMap::new();
            let mut budget = PREVIEW_MEDIA_MAX_BYTES;
            for rel in refs {
                if let Ok((clean_rel, bytes)) = app.store.get_media(&project, &slug, &rel).await {
                    if bytes.len() <= budget {
                        budget -= bytes.len();
                        let mime = content_type_from_filename(&clean_rel);
                        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        replacements.insert(clean_rel, format!("data:{mime};base64,{encoded}"));
                    }
                }
            }
            if replacements.is_empty() {
                body
            } else {
                media::rewrite_preview_media(text, &replacements).into_bytes()
            }
        }
    } else {
        body
    };

    let mut res = Response::new(Body::from(out_body));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    res.headers_mut().insert(
        header::HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(PREVIEW_CSP),
    );
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

async fn pdf_doc(State(app): State<App>, Path(slug): Path<String>, headers: HeaderMap) -> Response {
    export_pdf(app, DEFAULT_PROJECT.to_string(), slug, headers).await
}

async fn pdf_doc_p(
    State(app): State<App>,
    Path((project, slug)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    export_pdf(app, project, slug, headers).await
}

async fn export_pdf(app: App, project: String, slug: String, headers: HeaderMap) -> Response {
    if !authed(&app, &headers) {
        let path = if project == DEFAULT_PROJECT {
            format!("/d/{slug}/pdf")
        } else {
            format!("/d/{project}/{slug}/pdf")
        };
        return redirect_to_login(&path);
    }
    let meta = match app.store.get_meta(&project, &slug).await {
        Ok(m) => m,
        Err(StoreError::NotFound | StoreError::BadSlug) => {
            return (StatusCode::NOT_FOUND, Html(pages::not_found())).into_response();
        }
        Err(e) => return store_error(e),
    };
    let body = match app.store.get_content(&project, &slug).await {
        Ok(b) => b,
        Err(e) => return store_error(e),
    };
    let kind = view_kind(&meta.content_type, &meta.slug);
    let title = meta.title.clone();
    let slug_owned = meta.slug.clone();
    let media_root = app.store.media_dir(&project, &slug).await;
    let rendered = match tokio::task::spawn_blocking(move || {
        pdf::render_with_media(kind, &title, &slug_owned, &body, media_root.as_deref())
    })
    .await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            warn!("pdf export failed: {e}");
            return (StatusCode::BAD_REQUEST, e).into_response();
        }
        Err(e) => {
            warn!("pdf export join failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "pdf export failed").into_response();
        }
    };
    let filename = pdf::filename(&meta.slug);
    let mut res = Response::new(Body::from(rendered));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"{}\"",
            filename.replace('"', "")
        ))
        .unwrap_or(HeaderValue::from_static(
            "attachment; filename=\"document.pdf\"",
        )),
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

async fn raw_doc_p(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
) -> Response {
    raw_body(app, project, slug).await
}

async fn raw_body(app: App, project: String, slug: String) -> Response {
    let meta = match app.store.get_meta(&project, &slug).await {
        Ok(m) => m,
        Err(StoreError::NotFound | StoreError::BadSlug) => {
            return StatusCode::NOT_FOUND.into_response();
        }
        Err(e) => return store_error(e),
    };
    let body = match app.store.get_content(&project, &slug).await {
        Ok(b) => b,
        Err(e) => return store_error(e),
    };
    let mut res = Response::new(Body::from(body));
    let raw_base = meta
        .content_type
        .split(';')
        .next()
        .unwrap_or(&meta.content_type)
        .trim();
    if raw_base.eq_ignore_ascii_case("image/svg+xml") {
        // Keep SVG renderable in <img> previews while isolating standalone tabs.
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("image/svg+xml"),
        );
        res.headers_mut().insert(
            header::HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static(
                "sandbox; default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'; frame-ancestors 'none'",
            ),
        );
    } else {
        let ct = sanitize_content_type(&meta.content_type);
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_str(&ct)
                .unwrap_or(HeaderValue::from_static("application/octet-stream")),
        );
    }
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"{}\"",
            meta.slug.replace('"', "")
        ))
        .unwrap_or(HeaderValue::from_static("inline")),
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

fn checked_project(project: &str) -> Option<String> {
    if Store::validate_project(project).is_ok() {
        Some(project.to_string())
    } else {
        None
    }
}

fn checked_slug(slug: &str) -> Option<String> {
    Store::normalize_slug(slug)
}

async fn list_media(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
) -> Response {
    let Some(project) = checked_project(&project) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    let Some(slug) = checked_slug(&slug) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    match app.store.list_media(&project, &slug).await {
        Ok(files) => Json(serde_json::json!({ "files": files })).into_response(),
        Err(e) => store_error(e),
    }
}

async fn put_media(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, path)): Path<(String, String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if body.len() > app.max_bytes {
        return (StatusCode::PAYLOAD_TOO_LARGE, "too large").into_response();
    }
    let Some(project) = checked_project(&project) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    let Some(slug) = checked_slug(&slug) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    match app.store.put_media(&project, &slug, &path, &body).await {
        Ok(rel) => {
            let meta = match app.store.get_meta(&project, &slug).await {
                Ok(meta) => meta,
                Err(e) => return store_error(e),
            };
            let page = public_doc_url(&app, &headers, &meta);
            let url = format!("{page}/media/{}", media::encode_rel(&rel));
            (
                StatusCode::CREATED,
                Json(serde_json::json!({
                    "path": rel,
                    "bytes": body.len(),
                    "url": url,
                })),
            )
                .into_response()
        }
        Err(e) => store_error(e),
    }
}

async fn get_media(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, path)): Path<(String, String, String)>,
) -> Response {
    let Some(project) = checked_project(&project) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    let Some(slug) = checked_slug(&slug) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    let Some(rel) = media::normalize_media_rel(&path) else {
        return (StatusCode::BAD_REQUEST, "invalid media path").into_response();
    };
    match app.store.get_media(&project, &slug, &rel).await {
        Ok((rel, bytes)) => media_response(&rel, bytes),
        Err(e) => store_error(e),
    }
}

async fn delete_media(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug, path)): Path<(String, String, String)>,
) -> Response {
    let Some(project) = checked_project(&project) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    let Some(slug) = checked_slug(&slug) else {
        return (StatusCode::BAD_REQUEST, "invalid project or slug").into_response();
    };
    match app.store.delete_media(&project, &slug, &path).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => store_error(e),
    }
}

fn media_response(rel: &str, bytes: Vec<u8>) -> Response {
    // SVG stays an image so <img> can draw it. Sandbox CSP blocks all scripts
    // and places standalone openings into an opaque origin.
    let ct = content_type_from_filename(rel);
    let name = rel
        .rsplit('/')
        .next()
        .unwrap_or(rel)
        .replace(['"', '\n', '\r'], "");
    let mut res = Response::new(Body::from(bytes));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&ct).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("inline; filename=\"{name}\""))
            .unwrap_or(HeaderValue::from_static("inline")),
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res.headers_mut().insert(
        header::HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "sandbox; default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'none'",
        ),
    );
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    res
}

async fn delete_doc(State(app): State<App>, Authed: Authed, Path(slug): Path<String>) -> Response {
    delete_and_redirect(app, DEFAULT_PROJECT, &slug).await
}

async fn delete_doc_p(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
) -> Response {
    delete_and_redirect(app, &project, &slug).await
}

async fn delete_and_redirect(app: App, project: &str, slug: &str) -> Response {
    match app.store.delete(project, slug).await {
        Ok(()) => Redirect::to(&format!("/?project={project}")).into_response(),
        Err(StoreError::NotFound | StoreError::BadSlug) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => store_error(e),
    }
}

async fn delete_doc_api(
    State(app): State<App>,
    Authed: Authed,
    Path(slug): Path<String>,
) -> Response {
    delete_no_content(app, DEFAULT_PROJECT, &slug).await
}

async fn delete_doc_api_p(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
) -> Response {
    delete_no_content(app, &project, &slug).await
}

async fn delete_no_content(app: App, project: &str, slug: &str) -> Response {
    match app.store.delete(project, slug).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(StoreError::NotFound | StoreError::BadSlug) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => store_error(e),
    }
}

async fn api_list(State(app): State<App>, Authed: Authed) -> Response {
    match app.store.list().await {
        Ok(docs) => Json(docs).into_response(),
        Err(e) => store_error(e),
    }
}

async fn api_get(State(app): State<App>, Authed: Authed, Path(slug): Path<String>) -> Response {
    json_meta(app, DEFAULT_PROJECT, &slug).await
}

async fn api_get_p(
    State(app): State<App>,
    Authed: Authed,
    Path((project, slug)): Path<(String, String)>,
) -> Response {
    json_meta(app, &project, &slug).await
}

async fn json_meta(app: App, project: &str, slug: &str) -> Response {
    match app.store.get_meta(project, slug).await {
        Ok(meta) => Json(meta).into_response(),
        Err(StoreError::NotFound | StoreError::BadSlug) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => store_error(e),
    }
}

fn authed(app: &App, headers: &HeaderMap) -> bool {
    app.token.matches_headers(headers)
}

fn redirect_to_login(next: &str) -> Response {
    let next = safe_next(Some(next));
    if next == "/" {
        return Redirect::to("/login").into_response();
    }
    Redirect::to(&format!("/login?next={}", urlenc(&next))).into_response()
}

fn safe_next(next: Option<&str>) -> String {
    let Some(s) = next.map(str::trim).filter(|s| !s.is_empty()) else {
        return "/".into();
    };
    if !s.starts_with('/')
        || s.starts_with("//")
        || s.contains('\\')
        || s.contains('\n')
        || s.contains('\r')
    {
        return "/".into();
    }
    if s == "/login" || s.starts_with("/login?") {
        return "/".into();
    }
    s.to_string()
}

fn urlenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            c => out.push_str(&format!("%{c:02X}")),
        }
    }
    out
}

fn set_cookie_and_redirect(app: &App, headers: &HeaderMap, to: &str) -> Response {
    let mut cookie = Cookie::new(Token::cookie_name(), app.token.cookie_value());
    cookie.set_path("/");
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_max_age(COOKIE_MAX_AGE);
    cookie.set_expires(OffsetDateTime::now_utc() + COOKIE_MAX_AGE);
    if is_https(app, headers) {
        cookie.set_secure(true);
    }
    let mut res = Redirect::to(to).into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie.to_string()).expect("cookie"),
    );
    res
}

fn origin(app: &App, headers: &HeaderMap) -> String {
    if let Some(base) = &app.public_base {
        return base.trim_end_matches('/').to_string();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|h| is_safe_host(h))
        .unwrap_or("localhost");
    let proto = match headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    {
        Some(p) if p.eq_ignore_ascii_case("https") => "https",
        _ => "http",
    };
    format!("{proto}://{host}")
}

fn is_safe_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 255
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'))
}

fn public_doc_url(app: &App, headers: &HeaderMap, meta: &store::Meta) -> String {
    format!("{}{}", origin(app, headers), meta.href())
}

fn project_from_headers(headers: &HeaderMap) -> String {
    headers
        .get("x-project")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_PROJECT)
        .to_string()
}

fn store_error(e: StoreError) -> Response {
    match e {
        StoreError::BadSlug => (StatusCode::BAD_REQUEST, "invalid slug").into_response(),
        StoreError::NotFound => StatusCode::NOT_FOUND.into_response(),
        StoreError::Io(err) => {
            warn!("store io: {err}");
            (StatusCode::INTERNAL_SERVER_ERROR, "store error").into_response()
        }
        StoreError::Meta(err) => {
            warn!("store meta: {err}");
            (StatusCode::INTERNAL_SERVER_ERROR, "store error").into_response()
        }
    }
}

fn header_text(value: &HeaderValue) -> Option<String> {
    let raw = value
        .to_str()
        .ok()
        .map(str::to_string)
        .or_else(|| String::from_utf8(value.as_bytes().to_vec()).ok())?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let text = percent_decode_utf8(raw).unwrap_or_else(|| raw.to_string());
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// Decode `%XX` only when every percent sign is a valid escape.
/// `100% done` is left alone; `Ti%E1%BA%BFng` becomes `Tiếng`.
fn percent_decode_utf8(s: &str) -> Option<String> {
    if !s.contains('%') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn new_slug() -> String {
    let date = OffsetDateTime::now_utc()
        .date()
        .to_string()
        .replace('-', "");
    format!("{date}-{}", nanoid::nanoid!(8))
}

fn safe_filename(name: &str) -> Option<String> {
    let base = std::path::Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())?;
    Store::normalize_slug(base)
}

fn wants_html(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|a| a.contains("text/html"))
}

fn sanitize_content_type(ct: &str) -> String {
    let base = ct.split(';').next().unwrap_or(ct).trim();
    if base.eq_ignore_ascii_case("text/html")
        || base.eq_ignore_ascii_case("image/svg+xml")
        || base.eq_ignore_ascii_case("text/javascript")
        || base.eq_ignore_ascii_case("application/javascript")
    {
        return "text/plain; charset=utf-8".into();
    }
    if base.starts_with("text/") && !base.contains("charset") {
        return format!("{base}; charset=utf-8");
    }
    base.to_string()
}

// unix-only OpenOptions::mode
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

#[cfg(not(unix))]
trait ModeExt {
    fn mode(&mut self, _: u32) -> &mut Self {
        self
    }
}
#[cfg(not(unix))]
impl ModeExt for std::fs::OpenOptions {}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_app(dir: PathBuf) -> Router {
        router(App {
            store: Store::new(dir),
            token: Token("test-token-16chars".into()),
            max_bytes: 64 * 1024,
            public_base: Some("http://gist.test".into()),
            login_limiter: Arc::new(Mutex::new(LoginLimiter::default())),
        })
    }

    async fn body_string(res: Response) -> String {
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[tokio::test]
    async fn agent_card_is_public() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/agent")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let json = body_string(res).await;
        assert!(json.contains("GIST_TOKEN"));
        assert!(json.contains("/d/{project}/{slug}"));
        assert!(!json.contains("test-token-16chars"));
    }

    #[tokio::test]
    async fn basic_auth_put() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        use base64::Engine;
        let basic = base64::engine::general_purpose::STANDARD.encode("gist:test-token-16chars");
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/via-basic.md")
                    .header("authorization", format!("Basic {basic}"))
                    .header("content-type", "text/markdown")
                    .body(Body::from("# via basic"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn login_page_is_a_form_not_a_basic_prompt() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(res.headers().get(header::WWW_AUTHENTICATE).is_none());
        let html = body_string(res).await;
        assert!(html.contains("method=\"post\""));
        assert!(html.contains("name=\"token\""));
        assert!(html.contains("Sign in"));
        assert!(html.contains("/static/theme.js"));
        assert!(html.contains("id=\"color-scheme\""));
    }

    #[tokio::test]
    async fn doc_js_zooms_mermaid() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/static/doc.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let js = body_string(res).await;
        assert!(js.contains("enhanceMermaid"));
        assert!(js.contains("mermaid-viewport"));
        assert!(js.contains("is-expanded"));
        assert!(js.contains("is-controls-visible"));
        assert!(js.contains("showDiagramControls"));
        assert!(js.contains("hideDiagramControls"));
        assert!(js.contains("wireMermaidZoom"));
        assert!(js.contains("wireImageZoom"));
        assert!(js.contains("img-stage"));
        assert!(js.contains("is-zoomed"));
        assert!(js.contains("gist-width"));
        assert!(js.contains("data-width"));
        assert!(js.contains("wirePageWidth"));
        assert!(js.contains("wireComments"));
        assert!(js.contains("gist-comments"));
        assert!(js.contains("data-block"));
        assert!(js.contains("KeyM"));
    }

    #[tokio::test]
    async fn theme_js_is_public() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/static/theme.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let js = body_string(res).await;
        assert!(js.contains("gist-theme"));
        assert!(js.contains("data-theme"));
        assert!(js.contains("gist-font"));
        assert!(js.contains("data-font"));
        assert!(js.contains("time[datetime]"));
        assert!(js.contains("localTimeLabel"));
        assert!(js.contains("yesterday"));
    }

    #[tokio::test]
    async fn vietnamese_font_is_served() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/static/fonts/bevietnampro-400-vi.woff2")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers().get(header::CONTENT_TYPE).unwrap(),
            "font/woff2"
        );
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(bytes.starts_with(b"wOF2"));
    }

    #[tokio::test]
    async fn unauth_browser_is_sent_to_login() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(res.status().is_redirection());
        assert!(res.headers().get(header::WWW_AUTHENTICATE).is_none());
        let loc = res
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(loc, "/login");
    }

    #[tokio::test]
    async fn login_sets_cookie_and_honors_next() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/login")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("token=test-token-16chars&next=/d/notes.md"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(res.status().is_redirection());
        let loc = res
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(loc, "/d/notes.md");
        let cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(cookie.contains("gist_token="));
        assert!(cookie.contains("HttpOnly"));
    }

    #[tokio::test]
    async fn login_rejects_open_redirect() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/login")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(
                        "token=test-token-16chars&next=https://evil.example/",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let loc = res
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(loc, "/");
    }

    #[tokio::test]
    async fn unauth_put_rejected() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/notes.md")
                    .header("content-type", "text/markdown")
                    .body(Body::from("# hi"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn put_and_list() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/notes.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .header("content-type", "text/markdown")
                    .body(Body::from("# Standup\n\nhello **world**"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let json = body_string(res).await;
        assert!(json.contains("standup.md") || json.contains("notes.md"));
        assert!(json.contains("/d/inbox/notes.md"));

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/notes.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let html = body_string(res).await;
        assert!(html.contains("<strong>world</strong>") || html.contains("<p>hello"));
        assert!(html.contains("Standup"));
        assert!(html.contains("/d/inbox/notes.md/pdf"));

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/docs")
                    .header("authorization", "Bearer test-token-16chars")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn vietnamese_title_is_stored_under_an_ascii_slug() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/Ti%E1%BA%BFng%20Vi%E1%BB%87t.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .header("content-type", "text/markdown")
                    .header("x-title", "Ti%E1%BA%BFng Vi%E1%BB%87t")
                    .body(Body::from("hello"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let json = body_string(res).await;
        assert!(json.contains("\"slug\":\"tieng-viet.md\""), "{json}");
        assert!(json.contains("\"title\":\"Tiếng Việt\""), "{json}");
        assert!(json.contains("/d/inbox/tieng-viet.md"), "{json}");

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/tieng-viet.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let html = body_string(res).await;
        assert!(html.contains("Tiếng Việt"), "{html}");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn export_markdown_pdf() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/design.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .header("content-type", "text/markdown")
                    .body(Body::from("# Design\n\nHello.\n\n## Plan\n\nWorld.\n"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/design.md/pdf")
                    .header("authorization", "Bearer test-token-16chars")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/pdf")
        );
        let disp = res
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(disp.contains("design.pdf"));
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        assert!(bytes.starts_with(b"%PDF"));
        assert!(bytes.len() > 500);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn put_into_project() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/gist/design.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .header("content-type", "text/markdown")
                    .body(Body::from("# Design\n\nin a project"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let json = body_string(res).await;
        assert!(json.contains("\"project\":\"gist\""));
        assert!(json.contains("/d/gist/design.md"));

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/gist/design.md")
                    .header("authorization", "Bearer test-token-16chars")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let html = body_string(res).await;
        assert!(html.contains("in a project"));
        assert!(html.contains("gist"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn path_traversal_rejected() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/..%2Fetc")
                    .header("authorization", "Bearer test-token-16chars")
                    .body(Body::from("nope"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            res.status() == StatusCode::BAD_REQUEST || res.status() == StatusCode::NOT_FOUND,
            "{}",
            res.status()
        );
    }

    #[tokio::test]
    async fn markdown_page_serves_its_images() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .header("content-type", "text/markdown")
                    .body(Body::from(
                        "# Notes\n\n![Hero](images/hero.png)\n\n[design](design.md)\n",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md/media/images/hero.png")
                    .header("authorization", auth)
                    .header("content-type", "image/png")
                    .body(Body::from("png-bytes"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let json = body_string(res).await;
        assert!(
            json.contains("/d/inbox/notes.md/media/images/hero.png"),
            "{json}"
        );

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let html = body_string(res).await;
        assert!(
            html.contains("src=\"/d/inbox/notes.md/media/images/hero.png\""),
            "{html}"
        );
        assert!(html.contains("href=\"design.md\""), "{html}");

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md/media/images/hero.png")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes.as_ref(), b"png-bytes");

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md/media/images/hero.png")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md/media/%2e%2e%2fsecret.png")
                    .header("authorization", auth)
                    .body(Body::from("nope"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .header("content-type", "text/markdown")
                    .header("x-gist-media", "replace")
                    .body(Body::from("# Notes\n\nno image\n"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md/media/images/hero.png")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn comments_follow_a_rewritten_passage() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let put = |app: Router, body: &'static str| {
            app.oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .header("content-type", "text/markdown")
                    .body(Body::from(body))
                    .unwrap(),
            )
        };
        let res = put(
            app.clone(),
            "# Notes\n\nThe screenshots are 1600×1000.\n\nShip it Friday.\n",
        )
        .await
        .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let created = body_string(res).await;
        assert!(created.contains("\"comments\""));

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/d/inbox/notes.md/comments")
                    .header("authorization", auth)
                    .header("content-type", "application/json")
                    .header("x-gist-author", "ada")
                    .body(Body::from(
                        r#"{"quote":"1600×1000","prefix":"are ","suffix":".","body":"These look stale."}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let posted = body_string(res).await;
        assert!(posted.contains("\"anchor\":\"matched\""), "{posted}");
        assert!(posted.contains("ada"), "{posted}");
        let id = posted
            .split("\"id\":\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap()
            .to_string();

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let html = body_string(res).await;
        assert!(html.contains("data-block="));
        assert!(html.contains("id=\"doc-comments\""));
        assert!(html.contains("1600×1000"));
        assert!(html.contains(&id));

        let res = put(
            app.clone(),
            "# Notes\n\nThe screenshots are 1920×1080.\n\nShip it Friday.\n",
        )
        .await
        .unwrap();
        let rewritten = body_string(res).await;
        assert!(rewritten.contains("\"anchor\":\"changed\""), "{rewritten}");

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/d/inbox/notes.md/comments/{id}"))
                    .header("authorization", auth)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"body":"Updated the size."}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let replied = body_string(res).await;
        assert!(replied.contains("Updated the size."));

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/d/inbox/notes.md/comments/{id}/resolve"))
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(body_string(res).await.contains("\"resolved\":true"));

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/comments")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let open = body_string(res).await;
        assert!(!open.contains(&id), "{open}");

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/d/inbox/notes.md/comments/{id}/reopen"))
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let res = put(app.clone(), "# Notes\n\nNothing about pictures.\n")
            .await
            .unwrap();
        let lost = body_string(res).await;
        assert!(lost.contains("\"anchor\":\"lost\""), "{lost}");

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let inbox = body_string(res).await;
        assert!(inbox.contains("open-comments"), "{inbox}");

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/d/inbox/notes.md/comments")
                    .header("authorization", auth)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"quote":"not in the document","body":"nope"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn svg_media_has_sandbox_csp_and_main_csp_pins_mermaid() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .header("content-type", "text/markdown")
                    .body(Body::from("# SVG test"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let main_csp = res
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            main_csp.contains("script-src 'self' 'wasm-unsafe-eval'"),
            "{main_csp}"
        );
        assert!(!main_csp.contains("jsdelivr"), "{main_csp}");

        let mermaid_res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/static/mermaid.min.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mermaid_res.status(), StatusCode::OK);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md/media/pic.svg")
                    .header("authorization", auth)
                    .header("content-type", "image/svg+xml")
                    .body(Body::from("<svg xmlns='http://www.w3.org/2000/svg'/>"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md/media/pic.svg")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let csp = res
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(csp.contains("sandbox"), "{csp}");
        assert!(csp.contains("default-src 'none'"), "{csp}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn standalone_svg_raw_is_image_with_sandbox_csp() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/arch.svg")
                    .header("authorization", auth)
                    .header("content-type", "image/svg+xml")
                    .body(Body::from(
                        "<svg viewBox='0 0 200 100' xmlns='http://www.w3.org/2000/svg'/>",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/arch.svg")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let view_html = body_string(res).await;
        assert!(
            view_html.contains(r#"<img class="preview" src="/d/inbox/arch.svg/raw""#),
            "{view_html}"
        );

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/arch.svg/raw")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let ct = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(ct, "image/svg+xml");
        let csp = res
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(csp.contains("sandbox"), "{csp}");
        assert!(csp.contains("default-src 'none'"), "{csp}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn inline_svg_diagram_supports_comments_and_survives_rewrite() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let doc = "# Design\n\n<svg viewBox=\"0 0 960 480\" role=\"img\"><title>Core Architecture</title><rect width=\"100\" height=\"60\"/></svg>\n";
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/design.md")
                    .header("authorization", auth)
                    .header("content-type", "text/markdown")
                    .body(Body::from(doc))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/d/inbox/design.md/comments")
                    .header("authorization", auth)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"quote":"Core Architecture","body":"Add Redis cache node"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let created = body_string(res).await;
        assert!(created.contains("\"anchor\":\"matched\""), "{created}");

        // View rendered HTML and verify diagram wrapper + data-block stamping.
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/design.md")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let page = body_string(res).await;
        let article = page.split("<article class=\"doc\"").nth(1).unwrap_or("");
        assert!(article.contains("diagram-wrap"), "{article}");
        assert!(!article.contains("mermaid-wrap"), "{article}");
        assert!(
            article.contains("data-diagram-title=\"Core Architecture\""),
            "{article}"
        );
        assert!(article.contains("data-block=\"b2\""), "{article}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn login_cookie_is_derived_and_rate_limited_and_logout_is_post() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        // Login returns a derived cookie (not the raw token) that authenticates requests.
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/login")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("token=test-token-16chars"))
                    .unwrap(),
            )
            .await
            .unwrap();
        let set_cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert!(set_cookie.contains("gist_token="));
        assert!(!set_cookie.contains("test-token-16chars"), "{set_cookie}");
        let pair = set_cookie.split(';').next().unwrap();

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/")
                    .header(header::COOKIE, pair)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // GET /logout is rejected; POST /logout works.
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/logout")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/logout")
                    .header("x-forwarded-proto", "https")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(res.status().is_redirection());
        let cleared = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(cleared.contains("Secure"), "{cleared}");

        // Repeated failed logins trigger 429.
        for _ in 0..LOGIN_MAX_PER_KEY {
            let res = app
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/login")
                        .header("x-real-ip", "203.0.113.9")
                        .header("content-type", "application/x-www-form-urlencoded")
                        .body(Body::from("token=wrong-token-value"))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        }
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/login")
                    .header("x-real-ip", "203.0.113.9")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("token=test-token-16chars"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn origin_rejects_spoofed_proto_and_host() {
        let app = App {
            store: Store::new(PathBuf::from("data")),
            token: Token("test-token-16chars".into()),
            max_bytes: 1024,
            public_base: None,
            login_limiter: Arc::new(Mutex::new(LoginLimiter::default())),
        };
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("evil.com/path"));
        headers.insert("x-forwarded-proto", HeaderValue::from_static("javascript"));
        assert_eq!(origin(&app, &headers), "http://localhost");
    }

    #[tokio::test]
    async fn raw_html_put_preview_and_sandbox_csp() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let mockup = "<!doctype html><html><head><style>.hero{color:#9a3f15}</style></head><body><h1 class=\"hero\">Pricing UI</h1><script>window.__ok = 1;</script></body></html>";

        // Upload with X-Gist-Html: raw
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/ui/mockup.html")
                    .header("authorization", auth)
                    .header("content-type", "text/html")
                    .header("x-gist-html", "raw")
                    .body(Body::from(mockup))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let put_json: serde_json::Value = serde_json::from_str(&body_string(res).await).unwrap();
        assert_eq!(put_json["raw_html"], true);
        assert_eq!(
            put_json["preview_url"],
            "http://gist.test/d/ui/mockup.html/preview"
        );

        // Default document view opens in sandboxed iframe preview
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/mockup.html")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let view_html = body_string(res).await;
        assert!(view_html.contains("class=\"preview-frame\""), "{view_html}");
        assert!(
            view_html.contains("src=\"/d/ui/mockup.html/preview\""),
            "{view_html}"
        );
        assert!(!view_html.contains("allow-same-origin"), "{view_html}");
        assert!(!view_html.contains("window.__ok"), "{view_html}");

        // ?view=sanitized switches back to ammonia-sanitized HTML
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/mockup.html?view=sanitized")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let san_html = body_string(res).await;
        assert!(san_html.contains("Pricing UI"), "{san_html}");
        assert!(!san_html.contains("window.__ok"), "{san_html}");
        assert!(!san_html.contains("class=\"preview-frame\""), "{san_html}");

        // /preview serves original HTML under an opaque-origin sandbox CSP
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/mockup.html/preview")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let ct = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(ct, "text/html; charset=utf-8");
        let csp = res
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(csp.contains("sandbox"), "{csp}");
        assert!(csp.contains("allow-scripts"), "{csp}");
        assert!(csp.contains("frame-ancestors 'self'"), "{csp}");
        assert!(!csp.contains("allow-same-origin"), "{csp}");
        assert!(!csp.contains("allow-top-navigation"), "{csp}");
        let preview_body = body_string(res).await;
        assert!(preview_body.contains("<style>.hero{color:#9a3f15}</style>"));
        assert!(preview_body.contains("<script>window.__ok = 1;</script>"));

        // /raw continues to serve HTML source as text/plain
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/mockup.html/raw")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let raw_ct = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(raw_ct, "text/plain; charset=utf-8");

        // Unauthenticated /preview is blocked (401 for API, login redirect for browser)
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/mockup.html/preview")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/mockup.html/preview")
                    .header(header::ACCEPT, "text/html")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(res.status().is_redirection());
        assert_eq!(
            res.headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok()),
            Some("/login?next=/d/ui/mockup.html/preview")
        );

        // Non-HTML doc has no /preview
        let _ = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/notes.md")
                    .header("authorization", auth)
                    .header("content-type", "text/markdown")
                    .body(Body::from("# Hello"))
                    .unwrap(),
            )
            .await
            .unwrap();
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/notes.md/preview")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn raw_html_preview_inlines_attached_media() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";
        let html = r#"<!doctype html><html><body><img src="images/logo.png"><script>const x = 'images/logo.png';</script></body></html>"#;

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/ui/landing.html")
                    .header("authorization", auth)
                    .header("content-type", "text/html")
                    .header("x-gist-html", "raw")
                    .body(Body::from(html))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let png_bytes = b"\x89PNG\r\n\x1a\nfake";
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/ui/landing.html/media/images/logo.png")
                    .header("authorization", auth)
                    .header("content-type", "image/png")
                    .body(Body::from(&png_bytes[..]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/landing.html/preview")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_string(res).await;
        let expected_b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
        assert!(
            body.contains(&format!(
                r#"<img src="data:image/png;base64,{expected_b64}">"#
            )),
            "{body}"
        );
        assert!(body.contains("const x = 'images/logo.png';"), "{body}");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn sanitized_html_stays_default_and_multipart_supports_raw_html() {
        let dir = std::env::temp_dir().join(format!("gist-test-{}", nanoid::nanoid!(6)));
        let app = test_app(dir.clone());
        let auth = "Bearer test-token-16chars";

        // Regular HTML upload stays sanitized by default, with Preview link available.
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("PUT")
                    .uri("/d/inbox/report.html")
                    .header("authorization", auth)
                    .header("content-type", "text/html")
                    .body(Body::from("<h1>Report</h1><script>alert(1)</script>"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let json: serde_json::Value = serde_json::from_str(&body_string(res).await).unwrap();
        assert_eq!(json["raw_html"], false);

        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/inbox/report.html")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let html = body_string(res).await;
        assert!(html.contains("<article class=\"doc\""), "{html}");
        assert!(!html.contains("alert(1)"), "{html}");
        assert!(
            html.contains("href=\"/d/inbox/report.html?view=preview\""),
            "{html}"
        );

        // Multipart upload with raw_html=1 defaults to preview mode.
        let boundary = "----gistbound";
        let form_body = format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"project\"\r\n\r\nui\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"raw_html\"\r\n\r\n1\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"card.html\"\r\nContent-Type: text/html\r\n\r\n<style>body{{margin:0}}</style><div>Mockup</div>\r\n\
             --{b}--\r\n",
            b = boundary
        );
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/d")
                    .header("authorization", auth)
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(form_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let form_json: serde_json::Value = serde_json::from_str(&body_string(res).await).unwrap();
        assert_eq!(form_json["raw_html"], true);

        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/d/ui/card.html")
                    .header("authorization", auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let card_page = body_string(res).await;
        assert!(
            card_page.contains("src=\"/d/ui/card.html/preview\""),
            "{card_page}"
        );

        let _ = std::fs::remove_dir_all(dir);
    }
}

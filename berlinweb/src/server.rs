//! Web server module for BerlinRC.
//!
//! Provides the HTTPS UI, session-based authentication with Argon2id + TOTP,
//! CSRF and WebSocket Origin protection, security headers, and a TLS-encrypted
//! TCP listener for authenticated agents.
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, atomic::AtomicU64},
    time::{Duration, Instant},
};

use axum::{
    Form, Json, Router,
    extract::{
        ConnectInfo, Path, Request, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::extract::{
    CookieJar,
    cookie::{Cookie, SameSite},
};
use axum_server::tls_rustls::RustlsConfig;
use base64::{Engine as _, engine::general_purpose};
use berlinproto::{
    handshake::{AgentInfo, read_handshake},
    otp::MyOtp,
};
use constant_time_eq::constant_time_eq;
use futures_util::{SinkExt, StreamExt};
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{RwLock, Semaphore, mpsc},
    time::timeout,
};
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use crate::{
    config::CONFIG,
    html::{INDEX_PAGE, LOGIN_PAGE, setup_2fa},
};

const SESSION_COOKIE_NAME: &str = "berlinrc_session";
const SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
const LOGIN_WINDOW: Duration = Duration::from_secs(60);
const MAX_LOGIN_ATTEMPTS: usize = 5;
const MAX_CONCURRENT_AGENTS: usize = 100;
const CHANNEL_CAPACITY: usize = 256;
const HISTORY_LIMIT_BYTES: usize = 10_000;
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

const XTERM_CSS: &str = include_str!("../assets/xterm.css");
const XTERM_JS: &str = include_str!("../assets/xterm.js");
const ADDON_FIT_JS: &str = include_str!("../assets/addon-fit.js");
const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

/// Represents a terminal session for an agent.
pub(crate) struct ShellSession {
    /// Bounded sender for input data to the agent.
    pub(crate) stdin_tx: mpsc::Sender<Vec<u8>>,
    /// Bounded sender for output data to WebSocket clients.
    pub(crate) stdout_ws_tx: RwLock<Option<mpsc::Sender<Vec<u8>>>>,
    /// Agent metadata (never contains auth tokens).
    pub(crate) agent_info: AgentInfo,
    /// Rolling output history buffer.
    pub(crate) output_history: RwLock<Vec<u8>>,
    /// Token to force-close the agent session.
    pub(crate) cancel_token: CancellationToken,
}

/// Authenticated browser session state.
#[derive(Clone)]
struct AuthSession {
    expires_at: Instant,
    csrf_token: String,
}

/// Application state containing active shell sessions, auth sessions, and rate limits.
pub(crate) struct AppState {
    pub(crate) sessions: RwLock<HashMap<String, Arc<ShellSession>>>,
    auth_sessions: RwLock<HashMap<String, AuthSession>>,
    login_attempts: RwLock<HashMap<IpAddr, Vec<Instant>>>,
    last_totp_step: AtomicU64,
    agent_semaphore: Arc<Semaphore>,
}

impl AppState {
    fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            auth_sessions: RwLock::new(HashMap::new()),
            login_attempts: RwLock::new(HashMap::new()),
            last_totp_step: AtomicU64::new(0),
            agent_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_AGENTS)),
        }
    }

    async fn get_valid_session(&self, token: &str) -> Option<AuthSession> {
        let now = Instant::now();
        let session = {
            let guard = self.auth_sessions.read().await;
            guard.get(token).cloned()
        };
        match session {
            Some(s) if s.expires_at > now => Some(s),
            Some(_) => {
                self.auth_sessions.write().await.remove(token);
                None
            }
            None => None,
        }
    }

    async fn is_rate_limited(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let mut attempts = self.login_attempts.write().await;
        let entry = attempts.entry(ip).or_default();
        entry.retain(|t| now.duration_since(*t) < LOGIN_WINDOW);
        if entry.len() >= MAX_LOGIN_ATTEMPTS {
            true
        } else {
            entry.push(now);
            false
        }
    }
}

fn generate_random_id() -> String {
    let bytes: [u8; 32] = rand::random();
    general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn build_hub_tls_acceptor(cert_pem: &str, key_pem: &str) -> Result<TlsAcceptor, String> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to parse TLS certificate PEM: {}", e))?;
    if certs.is_empty() {
        return Err("No certificates found in BERLINRC_CERT".to_string());
    }

    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes())
        .map_err(|e| format!("Failed to parse TLS private key PEM: {}", e))?;

    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server_config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("Failed to configure TLS protocol versions: {}", e))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("Failed to build rustls ServerConfig: {}", e))?;

    Ok(TlsAcceptor::from(Arc::new(server_config)))
}

/// Start the web server with TLS agent listener and HTTPS UI.
pub async fn run() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    // Force eager validation of required configuration at startup.
    let _ = &*CONFIG;

    let state = Arc::new(AppState::new());

    let tls_acceptor = build_hub_tls_acceptor(&CONFIG.cert, &CONFIG.key)
        .expect("Failed to initialize TLS acceptor for Hub");

    let tcp_state = Arc::clone(&state);
    tokio::spawn(async move {
        let addr = format!("0.0.0.0:{}", CONFIG.hub_port);
        let listener = TcpListener::bind(&addr)
            .await
            .unwrap_or_else(|e| panic!("Failed to bind Hub TLS listener on {}: {}", addr, e));
        println!("🚀 Hub TLS listening for agents on port {}", CONFIG.hub_port);

        loop {
            match listener.accept().await {
                Ok((socket, peer_addr)) => {
                    let permit = match Arc::clone(&tcp_state.agent_semaphore).try_acquire_owned() {
                        Ok(p) => p,
                        Err(_) => {
                            eprintln!("⚠️ Max concurrent agents reached; rejecting {}", peer_addr);
                            drop(socket);
                            continue;
                        }
                    };
                    let id = peer_addr.to_string().replace(['.', ':'], "_");
                    let acceptor = tls_acceptor.clone();
                    let st = Arc::clone(&tcp_state);
                    tokio::spawn(async move {
                        let _permit = permit;
                        handle_tcp_agent(socket, acceptor, id, st).await;
                    });
                }
                Err(e) => {
                    eprintln!("⚠️ Hub TCP accept error: {}", e);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    });

    let rustls_config = RustlsConfig::from_pem(
        CONFIG.cert.as_bytes().to_vec(),
        CONFIG.key.as_bytes().to_vec(),
    )
    .await
    .expect("Failed to load HTTPS TLS certificate/key");

    let protected_routes = Router::new()
        .route("/", get(index_page))
        .route("/api/csrf", get(csrf_token_handler))
        .route("/api/agents", get(list_agents))
        .route("/api/agent/{id}", get(info_agent).delete(kill_agent))
        .route("/ws/{id}", get(ws_handler))
        .route("/logout", post(logout_handler))
        .route("/setup-2fa", get(setup_2fa_handler))
        .layer(axum::middleware::from_fn_with_state(
            Arc::clone(&state),
            auth_middleware,
        ));

    let app = Router::new()
        .merge(protected_routes)
        .route("/login", post(login_handler).get(show_login_page))
        .route("/assets/xterm.css", get(serve_xterm_css))
        .route("/assets/xterm.js", get(serve_xterm_js))
        .route("/assets/addon-fit.js", get(serve_addon_fit_js))
        .route("/assets/logo.png", get(serve_logo_png))
        .layer(axum::middleware::from_fn(security_headers_middleware))
        .with_state(state);

    println!("🌐 Web Server UI at https://localhost:{}", CONFIG.web_port);

    let addr: SocketAddr = format!("0.0.0.0:{}", CONFIG.web_port)
        .parse()
        .expect("Invalid BERLINRC_WEB_PORT");

    axum_server::bind_rustls(addr, rustls_config)
        .serve(app.into_make_service_with_connect_info::<SocketAddr>())
        .await
        .expect("HTTPS server terminated unexpectedly");
}

async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' wss:; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
        ),
    );
    res
}

async fn serve_xterm_css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        XTERM_CSS,
    )
}

async fn serve_xterm_js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        XTERM_JS,
    )
}

async fn serve_addon_fit_js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        ADDON_FIT_JS,
    )
}

async fn serve_logo_png() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        LOGO_PNG,
    )
}

#[derive(Serialize)]
struct CsrfResponse {
    csrf_token: String,
}

async fn csrf_token_handler(
    jar: CookieJar,
    State(state): State<Arc<AppState>>,
) -> Result<Json<CsrfResponse>, StatusCode> {
    let token = jar
        .get(SESSION_COOKIE_NAME)
        .map(|c| c.value())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let session = state
        .get_valid_session(token)
        .await
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Json(CsrfResponse {
        csrf_token: session.csrf_token,
    }))
}

async fn verify_csrf(jar: &CookieJar, headers: &HeaderMap, state: &AppState) -> bool {
    let Some(cookie_val) = jar.get(SESSION_COOKIE_NAME).map(|c| c.value()) else {
        return false;
    };
    let Some(session) = state.get_valid_session(cookie_val).await else {
        return false;
    };
    let Some(header_val) = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    constant_time_eq(session.csrf_token.as_bytes(), header_val.as_bytes())
}

/// Get list of connected agent IDs.
async fn list_agents(State(state): State<Arc<AppState>>) -> Json<Vec<String>> {
    let sessions = state.sessions.read().await;
    Json(sessions.keys().cloned().collect())
}

/// Get metadata for a specific connected agent.
pub async fn info_agent(
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<AgentInfo>, StatusCode> {
    let sessions = state.sessions.read().await;
    let agent = sessions.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(agent.agent_info.clone()))
}

/// Force-close a connected agent session (CSRF-protected).
pub(crate) async fn kill_agent(
    jar: CookieJar,
    headers: HeaderMap,
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> StatusCode {
    if !verify_csrf(&jar, &headers, &state).await {
        return StatusCode::FORBIDDEN;
    }

    let mut sessions = state.sessions.write().await;
    if let Some(session) = sessions.remove(&id) {
        println!("💀 Killing agent session: {}", id);
        session.cancel_token.cancel();
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

/// Validate that the WebSocket Origin header matches the request Host header.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let expected = format!("https://{}", host);
    origin.eq_ignore_ascii_case(&expected)
}

/// WebSocket handler for browser client to agent communication.
async fn ws_handler(
    jar: CookieJar,
    headers: HeaderMap,
    Path(id): Path<String>,
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> Response {
    let session_valid = match jar.get(SESSION_COOKIE_NAME) {
        Some(c) => state.get_valid_session(c.value()).await.is_some(),
        None => false,
    };

    if !session_valid {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }

    if !is_same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "Invalid WebSocket Origin").into_response();
    }

    ws.on_upgrade(move |socket| handle_ws(socket, id, state))
}

/// Handle incoming TLS-encrypted agent connection with token authentication.
async fn handle_tcp_agent(
    socket: TcpStream,
    acceptor: TlsAcceptor,
    id: String,
    state: Arc<AppState>,
) {
    let mut tls_stream = match timeout(TLS_HANDSHAKE_TIMEOUT, acceptor.accept(socket)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            eprintln!("⚠️ Agent {} TLS handshake failed: {}", id, e);
            return;
        }
        Err(_) => {
            eprintln!("⚠️ Agent {} TLS handshake timed out", id);
            return;
        }
    };

    let handshake = match read_handshake(&mut tls_stream).await {
        Ok(h) => h,
        Err(e) => {
            eprintln!("⚠️ Agent {} invalid handshake: {}", id, e);
            return;
        }
    };

    if !constant_time_eq(
        handshake.token.as_bytes(),
        CONFIG.agent_token.as_bytes(),
    ) {
        eprintln!("🚫 Agent {} rejected: invalid authentication token", id);
        let _ = tls_stream.write_all(&[0]).await;
        return;
    }

    let info = handshake.info;
    println!("🚀 New Authenticated Agent Connected ({}):", id);
    println!("   💻 OS: {} ({})", info.os, info.arch);
    println!("   🏠 Hostname: {}", info.hostname);

    let (stdin_tx, mut stdin_rx) = mpsc::channel::<Vec<u8>>(CHANNEL_CAPACITY);
    let token = CancellationToken::new();
    let session = Arc::new(ShellSession {
        stdin_tx,
        stdout_ws_tx: RwLock::new(None),
        agent_info: info,
        output_history: RwLock::new(Vec::new()),
        cancel_token: token.clone(),
    });

    state
        .sessions
        .write()
        .await
        .insert(id.clone(), Arc::clone(&session));

    if tls_stream.write_all(&[1]).await.is_err() {
        state.sessions.write().await.remove(&id);
        return;
    }

    let (mut reader, mut writer) = tokio::io::split(tls_stream);
    let mut buf = [0u8; 4096];

    loop {
        tokio::select! {
            _ = token.cancelled() => {
                println!("🛑 Cancellation token received. Closing TLS stream: {}", id);
                break;
            }
            res = reader.read(&mut buf) => {
                match res {
                    Ok(0) => {
                        println!("❌ Agent disconnected: {}", id);
                        break;
                    }
                    Ok(n) => {
                        let data = buf[..n].to_vec();
                        {
                            let mut history = session.output_history.write().await;
                            history.extend_from_slice(&data);
                            let len = history.len();
                            if len > HISTORY_LIMIT_BYTES {
                                history.drain(0..len - HISTORY_LIMIT_BYTES);
                            }
                        }

                        let ws_tx_opt = session.stdout_ws_tx.read().await.clone();
                        if let Some(ws_tx) = ws_tx_opt {
                            match ws_tx.try_send(data) {
                                Ok(_) => {}
                                Err(mpsc::error::TrySendError::Closed(_)) => {
                                    *session.stdout_ws_tx.write().await = None;
                                }
                                Err(mpsc::error::TrySendError::Full(_)) => {
                                    // Drop frame if browser client cannot keep up to prevent OOM
                                }
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("❌ Agent read error ({}): {}", id, e);
                        break;
                    }
                }
            }
            Some(data) = stdin_rx.recv() => {
                if writer.write_all(&data).await.is_err() {
                    break;
                }
            }
        }
    }

    state.sessions.write().await.remove(&id);
    println!("❌ Agent session terminated: {}", id);
}

/// Bridge communication between WebSocket and TLS agent.
async fn handle_ws(socket: WebSocket, id: String, state: Arc<AppState>) {
    let session = {
        let s = state.sessions.read().await;
        s.get(&id).cloned()
    };

    let Some(session) = session else {
        return;
    };

    let (ws_tx, mut ws_rx) = mpsc::channel::<Vec<u8>>(CHANNEL_CAPACITY);

    {
        let mut ws_tx_guard = session.stdout_ws_tx.write().await;
        *ws_tx_guard = Some(ws_tx);
    }

    let (mut ws_sender, mut ws_receiver) = socket.split();

    {
        let history = session.output_history.read().await;
        if !history.is_empty()
            && ws_sender
                .send(Message::Binary(history.clone().into()))
                .await
                .is_err()
        {
            return;
        }
    }

    let session_input = Arc::clone(&session);
    let mut task_web_to_agent = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_receiver.next().await {
            if session_input
                .stdin_tx
                .send(msg.into_data().to_vec())
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let mut task_agent_to_web = tokio::spawn(async move {
        while let Some(data) = ws_rx.recv().await {
            if ws_sender.send(Message::Binary(data.into())).await.is_err() {
                break;
            }
        }
    });

    tokio::select! {
        _ = (&mut task_web_to_agent) => task_agent_to_web.abort(),
        _ = (&mut task_agent_to_web) => task_web_to_agent.abort(),
    }

    if let Some(s) = state.sessions.read().await.get(&id) {
        let mut ws_tx_guard = s.stdout_ws_tx.write().await;
        *ws_tx_guard = None;
    }
}

/// Form data for login authentication.
#[derive(Deserialize)]
struct LoginRequest {
    pub password: String,
    pub otp_code: String,
}

/// Handle user login with rate limiting, Argon2id password check, and anti-replay TOTP.
async fn login_handler(
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    jar: CookieJar,
    State(state): State<Arc<AppState>>,
    Form(payload): Form<LoginRequest>,
) -> Response {
    if state.is_rate_limited(peer_addr.ip()).await {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many login attempts. Please wait a minute.",
        )
            .into_response();
    }

    let Ok(otp) = MyOtp::new(CONFIG.otp_secret.as_str()) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "2FA misconfigured").into_response();
    };

    let password_ok = CONFIG.verify_password(&payload.password);
    let otp_ok = password_ok && otp.verify_no_replay(payload.otp_code.trim(), &state.last_totp_step);

    if password_ok && otp_ok {
        let session_id = generate_random_id();
        let csrf_token = generate_random_id();
        state.auth_sessions.write().await.insert(
            session_id.clone(),
            AuthSession {
                expires_at: Instant::now() + SESSION_TTL,
                csrf_token,
            },
        );

        let cookie = Cookie::build((SESSION_COOKIE_NAME, session_id))
            .path("/")
            .http_only(true)
            .secure(true)
            .same_site(SameSite::Strict)
            .max_age(time::Duration::hours(8))
            .build();

        (jar.add(cookie), Redirect::to("/")).into_response()
    } else {
        (jar, Redirect::to("/login?error=1")).into_response()
    }
}

/// Invalidate current session and clear cookie (CSRF-protected).
async fn logout_handler(
    jar: CookieJar,
    headers: HeaderMap,
    State(state): State<Arc<AppState>>,
) -> Response {
    if !verify_csrf(&jar, &headers, &state).await {
        return StatusCode::FORBIDDEN.into_response();
    }

    if let Some(c) = jar.get(SESSION_COOKIE_NAME) {
        state.auth_sessions.write().await.remove(c.value());
    }

    let removal = Cookie::build((SESSION_COOKIE_NAME, ""))
        .path("/")
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Strict)
        .max_age(time::Duration::ZERO)
        .build();

    (jar.add(removal), StatusCode::OK).into_response()
}

/// Middleware to enforce server-side session authentication on protected routes.
async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    req: Request,
    next: Next,
) -> Result<Response, Response> {
    let is_authenticated = match jar.get(SESSION_COOKIE_NAME) {
        Some(c) => state.get_valid_session(c.value()).await.is_some(),
        None => false,
    };

    if is_authenticated {
        Ok(next.run(req).await)
    } else if req.uri().path().starts_with("/api/") || req.uri().path().starts_with("/ws/") {
        Err((StatusCode::UNAUTHORIZED, "Unauthorized").into_response())
    } else {
        Err(Redirect::to("/login").into_response())
    }
}

/// Generate and display 2FA setup page (requires authentication AND explicit opt-in).
async fn setup_2fa_handler() -> Response {
    if !CONFIG.enable_2fa_setup {
        return (
            StatusCode::FORBIDDEN,
            "2FA setup page is disabled. Set BERLINRC_ENABLE_2FA_SETUP=true to enable.",
        )
            .into_response();
    }

    let otp_secret = CONFIG.otp_secret.as_str();
    let Ok(otp) = MyOtp::new(otp_secret) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Invalid OTP configuration").into_response();
    };
    let Ok(qr_png) = otp.get_qr_png() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to generate QR code").into_response();
    };
    let qr_png_b64 = general_purpose::STANDARD.encode(&qr_png);

    Html(setup_2fa(qr_png_b64.as_str(), otp_secret).await).into_response()
}

/// Display login page.
async fn show_login_page() -> Html<&'static str> {
    Html(LOGIN_PAGE)
}

/// Display main dashboard page.
async fn index_page() -> Html<&'static str> {
    Html(INDEX_PAGE)
}

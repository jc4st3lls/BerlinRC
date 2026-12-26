# 🛰️ BerlinRC — Rust Terminal Hub & Agent

BerlinRC is a lightweight Rust project that provides a single HTTPS web UI to
manage multiple remote terminal sessions. It includes a hub (`berlinweb`),
an agent (`berlinpty`), and a shared protocol crate (`berlinproto`).

![Architecture](./assets/arch.png)

**Highlights**
- HTTPS Web UI with locally bundled `@xterm/xterm` (no external CDN) and WebSocket terminal proxying
- End-to-end TLS (`tokio-rustls`) + token authentication between agents and hub
- Server-side session tokens (`HttpOnly`, `Secure`, `SameSite=Strict`), CSRF protection, WebSocket `Origin` validation, and per-IP login rate limiting
- Argon2id password verification and TOTP (2FA) with anti-replay protection

## Repository layout

- `berlinweb/` — Hub server (Axum + Tokio + Rustls). Manages authenticated TLS agents, serves the web UI and embedded xterm assets, and provides session-authenticated API/WebSocket endpoints.
- `berlinpty/` — Agent binary. Connects to the hub over TLS with a shared token, spawns a local PTY (PowerShell on Windows, bash on Unix), and bridges I/O.
- `berlinproto/` — Shared crate with length-prefixed `AgentHandshake` framing and TOTP helpers.

## Environment variables

Configuration is loaded from environment variables (or `*_FILE` variants for Docker Secrets). **There are no hardcoded default passwords or TLS keys.**

### `berlinweb`
- `BERLINRC_PASSWORD_HASH` (or `BERLINRC_PASSWORD_HASH_FILE`) — Argon2id PHC password hash (**recommended**).
- `BERLINRC_PASSWORD` (or `BERLINRC_PASSWORD_FILE`) — Plaintext password hashed with Argon2id at startup (used if `BERLINRC_PASSWORD_HASH` is not set).
- `BERLINRC_OTP_SECRET` (or `BERLINRC_OTP_SECRET_FILE`) — Base32 TOTP secret. If omitted, a random secret is generated and logged at startup.
- `BERLINRC_AGENT_TOKEN` (or `BERLINRC_AGENT_TOKEN_FILE`) — Shared secret token required from connecting agents. If omitted, a random token is generated and logged at startup.
- `BERLINRC_CERT` / `BERLINRC_CERT_FILE` — TLS certificate PEM (or base64-encoded PEM). **Required.**
- `BERLINRC_KEY` / `BERLINRC_KEY_FILE` — TLS private key PEM (or base64-encoded PEM). **Required.**
- `BERLINRC_WEB_PORT` — HTTPS listen port (default: `8443`).
- `BERLINRC_HUB_PORT` — Agent TLS listen port (default: `8080`).
- `BERLINRC_ENABLE_2FA_SETUP` — Set `true` to enable the authenticated `/setup-2fa` QR page (default: `false`).

### `berlinpty`
- `BERLINRC_AGENT_TOKEN` (or `BERLINRC_AGENT_TOKEN_FILE`) — Must match the hub's `BERLINRC_AGENT_TOKEN`. **Required.**
- `BERLINRC_HUB_ADDR` — Hub address `host:port` (overridden by CLI arg; default: `127.0.0.1:8080`).
- `BERLINRC_CA_CERT` / `BERLINRC_CA_CERT_FILE` — Optional CA certificate PEM (or base64) to trust self-signed or private-PKI hub certificates.
- `BERLINRC_TLS_SERVER_NAME` — Optional SNI hostname override when connecting via IP or Docker service name.

## Quick start (development)

Copy `.env.example` to `.env`, provide a TLS certificate/key, password, and agent token, then:

```bash
# Terminal 1: start the hub
cargo run -p berlinweb

# Terminal 2: start an agent
BERLINRC_AGENT_TOKEN="<same-token>" \
BERLINRC_CA_CERT_FILE="./your-ca-or-cert.pem" \
BERLINRC_TLS_SERVER_NAME="localhost" \
cargo run -p berlinpty -- 127.0.0.1:8080
```

## Development tips

- Run `cargo fmt`, `cargo clippy`, and `cargo test` across the workspace.
- Run `cargo audit` regularly to check dependencies against RustSec advisories.

## License

This repository is provided for educational/internal use.

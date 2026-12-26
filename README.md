<p align="center">
  <img src="./assets/logo.png" alt="BerlinRC Logo" width="220" />
</p>

<h1 align="center">BerlinRC</h1>

<p align="center">
  <strong>Secure Rust Remote Terminal Hub &amp; Agent (C2C) Platform</strong>
</p>

<p align="center">
  <a href="./README.md"><strong>🇬🇧 English</strong></a> &nbsp;|&nbsp;
  <a href="./README.ca.md">Català</a> &nbsp;|&nbsp;
  <a href="./README.es.md">Español</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024%20Edition-orange?logo=rust" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/TLS-Rustls%20%2B%20AWS--LC--RS-00d4ff" alt="TLS Rustls" />
  <img src="https://img.shields.io/badge/Auth-Argon2id%20%2B%20TOTP%202FA-00c853" alt="Auth" />
  <img src="https://img.shields.io/github/license/jc4st3lls/BerlinRC" alt="License" />
</p>

---

## Overview

**BerlinRC** is a lightweight, security-hardened **Command & Control (C2C) remote terminal hub and agent** written in Rust. It allows administrators to centrally manage multiple remote Linux, macOS, and Windows shells from a single HTTPS web dashboard.

### Key Features

- **End-to-End TLS Transport:** Both browser-to-hub (`HTTPS`/`WSS`) and agent-to-hub (`TLS over TCP`) channels are encrypted with `rustls` powered by `aws-lc-rs` (with modern TLS 1.3 and post-quantum key exchange support).
- **Strong Multi-Factor Authentication:**
  - **Argon2id** password hashing (`BERLINRC_PASSWORD_HASH` or startup hashing of `BERLINRC_PASSWORD`).
  - **TOTP 2FA** (`totp-rs` v6) with step-exact **anti-replay protection**.
  - **Per-IP login rate limiting** (5 attempts/minute sliding window).
- **Hardened Web Session & UI:**
  - 256-bit random server-side session tokens (`HttpOnly`, `Secure`, `SameSite=Strict`, 8-hour TTL) with explicit `/logout`.
  - **CSRF protection** (`X-CSRF-Token`) on all state-changing endpoints and strict **WebSocket `Origin` validation**.
  - **Zero external CDNs:** `@xterm/xterm` v6 and `@xterm/addon-fit` are embedded directly into the `berlinweb` binary and served locally under a strict `Content-Security-Policy`.
  - Safe DOM rendering (`textContent`) to prevent Stored XSS from agent metadata.
- **Authenticated, Resilient Agents:**
  - Length-prefixed JSON handshake with timeout and size limits (`4096 B`), authenticated via constant-time comparison of `BERLINRC_AGENT_TOKEN`.
  - Automatic reconnection loop, bounded backpressure channels (`mpsc::channel(256)`), and concurrent agent limit (`Semaphore`).
  - Cross-platform PTY support (`bash` on Unix/macOS, `powershell.exe` on Windows).

---

## Architecture

```mermaid
flowchart LR
    Browser["Browser Admin UI<br/>(@xterm/xterm v6)"]
    Hub["berlinweb (Hub)<br/>HTTPS :8443 | Agent TLS :8080"]
    Agent1["berlinpty Agent<br/>Linux / macOS (bash)"]
    Agent2["berlinpty Agent<br/>Windows (PowerShell)"]

    Browser -- "HTTPS + WSS<br/>Session Cookie + CSRF + Origin" --> Hub
    Agent1 -- "TLS + BERLINRC_AGENT_TOKEN<br/>Length-prefixed Handshake" --> Hub
    Agent2 -- "TLS + BERLINRC_AGENT_TOKEN<br/>Length-prefixed Handshake" --> Hub
```

### Workspace Structure

| Crate | Purpose |
| :--- | :--- |
| **`berlinweb/`** | HTTPS Web UI & TLS Agent Hub (Axum, Tokio, Rustls, Argon2id). Manages sessions, auth, WebSockets, and connected agents. |
| **`berlinpty/`** | Lightweight remote agent binary. Connects over TLS, authenticates via token, spawns a native PTY, and bridges I/O. |
| **`berlinproto/`** | Shared protocol library: `AgentHandshake` / `AgentInfo` length-prefixed framing and `MyOtp` TOTP utilities. |

---

## Prerequisites

- **Rust toolchain** (1.85+ / 2024 edition; tested with `rustc 1.101.0`) or **Docker & Docker Compose**.
- A **TLS certificate and private key** (PEM format) for `berlinweb`.
- An authenticator app (Google Authenticator, Authy, 1Password, Microsoft Authenticator) for 2FA.

---

## Configuration Reference

All configuration is supplied via environment variables or `*_FILE` variants (recommended for Docker Secrets / Kubernetes Secrets). **No default passwords or TLS private keys are embedded in the binaries.**

### `berlinweb` (Hub)

| Variable | File Variant | Required | Default | Description |
| :--- | :--- | :---: | :---: | :--- |
| `BERLINRC_PASSWORD_HASH` | `BERLINRC_PASSWORD_HASH_FILE` | Yes* | — | Argon2id PHC password hash (**recommended for production**). |
| `BERLINRC_PASSWORD` | `BERLINRC_PASSWORD_FILE` | Yes* | — | Plaintext password hashed with Argon2id on startup (used if `*_HASH` is unset). |
| `BERLINRC_CERT` | `BERLINRC_CERT_FILE` | **Yes** | — | TLS certificate (raw PEM or Base64-encoded PEM). |
| `BERLINRC_KEY` | `BERLINRC_KEY_FILE` | **Yes** | — | TLS private key (raw PEM or Base64-encoded PEM). |
| `BERLINRC_OTP_SECRET` | `BERLINRC_OTP_SECRET_FILE` | No | *Random* | Base32 TOTP secret. Auto-generated and logged on startup if omitted. |
| `BERLINRC_AGENT_TOKEN` | `BERLINRC_AGENT_TOKEN_FILE` | No | *Random* | Shared secret token required by agents. Auto-generated and logged if omitted. |
| `BERLINRC_WEB_PORT` | — | No | `8443` | HTTPS listen port for the Web UI. |
| `BERLINRC_HUB_PORT` | — | No | `8080` | TLS-TCP listen port for connecting agents. |
| `BERLINRC_ENABLE_2FA_SETUP` | — | No | `false` | Set to `true` temporarily to enable the authenticated `/setup-2fa` QR page. |

*\*At least one of `BERLINRC_PASSWORD_HASH` or `BERLINRC_PASSWORD` must be provided.*

### `berlinpty` (Agent)

| Variable | File Variant | Required | Default | Description |
| :--- | :--- | :---: | :---: | :--- |
| `BERLINRC_AGENT_TOKEN` | `BERLINRC_AGENT_TOKEN_FILE` | **Yes** | — | Must match the hub's `BERLINRC_AGENT_TOKEN`. |
| `BERLINRC_HUB_ADDR` | — | No | `127.0.0.1:8080` | Hub `host:port` (overridden by the first CLI argument). |
| `BERLINRC_CA_CERT` | `BERLINRC_CA_CERT_FILE` | No | *System / WebPKI* | Custom CA or self-signed hub certificate (PEM or Base64) to trust. |
| `BERLINRC_TLS_SERVER_NAME` | — | No | *Host from addr* | Optional TLS SNI hostname override (useful when connecting via IP or Docker service name). |

---

## Usage Examples

### 1. Generate Development TLS Certificates & Secrets

```bash
# Generate a self-signed certificate valid for localhost (365 days)
openssl req -x509 -newkey rsa:4096 -sha256 -days 365 -nodes \
  -keyout hub.key -out hub.cert \
  -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1"

# Generate a strong random 32-byte agent token
export BERLINRC_AGENT_TOKEN="$(openssl rand -base64 32)"
echo "Agent token: $BERLINRC_AGENT_TOKEN"
```

*(Optional — Recommended for production)* Generate an Argon2id password hash using the `argon2` CLI:

```bash
echo -n "MyVeryStrongPassphrase!" | argon2 "$(openssl rand -hex 16)" -id -e
# Output: $argon2id$v=19$m=4096,t=3,p=1$...
```

### 2. Run Locally (Cargo)

**Terminal 1 — Start the Hub (`berlinweb`):**

```bash
export BERLINRC_PASSWORD="MyVeryStrongPassphrase!"
export BERLINRC_AGENT_TOKEN="$BERLINRC_AGENT_TOKEN"
export BERLINRC_CERT_FILE="./hub.cert"
export BERLINRC_KEY_FILE="./hub.key"
export BERLINRC_ENABLE_2FA_SETUP="true"   # Only for initial 2FA enrollment

cargo run --release -p berlinweb
```

Note the generated `BERLINRC_OTP_SECRET` printed in the startup logs (or set your own Base32 secret). Open `https://localhost:8443`, log in with your password + 6-digit TOTP code, and visit `https://localhost:8443/setup-2fa` if you want to scan the QR code. Afterward, set `BERLINRC_ENABLE_2FA_SETUP=false`.

**Terminal 2 — Start an Agent (`berlinpty`):**

```bash
BERLINRC_AGENT_TOKEN="$BERLINRC_AGENT_TOKEN" \
BERLINRC_CA_CERT_FILE="./hub.cert" \
BERLINRC_TLS_SERVER_NAME="localhost" \
cargo run --release -p berlinpty -- 127.0.0.1:8080
```

The agent will appear automatically in the **Online Agents** sidebar of the web dashboard.

### 3. Run with Docker Compose

1. Copy the template and fill in your credentials and Base64-encoded PEM certificates:

```bash
cp .env.example .env
# Encode cert and key as single-line base64 for .env
echo "BERLINRC_CERT=$(base64 < hub.cert | tr -d '\n')" >> .env
echo "BERLINRC_KEY=$(base64 < hub.key | tr -d '\n')" >> .env
echo "BERLINRC_CA_CERT=$(base64 < hub.cert | tr -d '\n')" >> .env
```

2. Build and launch both containers (both run as non-root `appuser` UID `10001`):

```bash
docker compose up --build -d
```

3. Access the dashboard at **`https://localhost:8443`**.

### 4. Remote Endpoint Agent Deployment (Linux / macOS / Windows)

Build a release binary for your target OS and run it with a public CA certificate (e.g., Let's Encrypt) or your internal PKI CA:

```bash
# Linux / macOS
BERLINRC_AGENT_TOKEN_FILE="/etc/berlinrc/agent.token" \
./berlinpty hub.example.com:8080
```

```powershell
# Windows (PowerShell)
$env:BERLINRC_AGENT_TOKEN = "<your-agent-token>"
.\berlinpty.exe hub.example.com:8080
```

---

## HTTP & WebSocket API Reference

| Method | Endpoint | Auth | CSRF | Description |
| :--- | :--- | :---: | :---: | :--- |
| `GET` | `/login` | Public | — | Renders the login page. |
| `POST` | `/login` | Public | — | Authenticates with `password` + `otp_code` (rate-limited: 5/min per IP). |
| `POST` | `/logout` | Session | **Yes** | Invalidates the server-side session and clears the cookie. |
| `GET` | `/` | Session | — | Main terminal dashboard UI. |
| `GET` | `/api/csrf` | Session | — | Returns `{"csrf_token": "..."}` for the active session. |
| `GET` | `/api/agents` | Session | — | Returns JSON array of connected agent IDs. |
| `GET` | `/api/agent/{id}` | Session | — | Returns `AgentInfo` (`os`, `arch`, `hostname`) or `404`. |
| `DELETE` | `/api/agent/{id}` | Session | **Yes** | Force-disconnects the agent's TLS session. |
| `GET` | `/ws/{id}` | Session | *Origin* | Upgrades to WebSocket terminal bridge (requires matching `Origin` header). |
| `GET` | `/setup-2fa` | Session | — | Displays 2FA QR code (only when `BERLINRC_ENABLE_2FA_SETUP=true`). |

---

## Screenshots

| Login | 2FA Setup |
| :---: | :---: |
| ![Login](./assets/login.png) | ![2FA](./assets/2fa.png) |

| Linux Agent | macOS Agent | Windows Agent |
| :---: | :---: | :---: |
| ![Linux](./assets/linux.png) | ![macOS](./assets/mac.png) | ![Windows](./assets/windows.png) |

---

## Development & Security Checks

```bash
# Run unit tests
cargo test --workspace

# Run strict linter
cargo clippy --workspace --all-targets -- -D warnings

# Audit dependencies against RustSec (requires cargo-audit)
cargo audit
```

## License

Licensed under the Apache-2.0 License. See [LICENSE](./LICENSE) for details.

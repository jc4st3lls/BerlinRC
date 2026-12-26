<p align="center">
  <img src="./assets/logo.png" alt="Logo de BerlinRC" width="220" />
</p>

<h1 align="center">BerlinRC</h1>

<p align="center">
  <strong>Plataforma segura en Rust de Hub i Agent de Terminal Remot (C2C)</strong>
</p>

<p align="center">
  <a href="./README.md">English</a> &nbsp;|&nbsp;
  <a href="./README.ca.md"><strong>Català</strong></a> &nbsp;|&nbsp;
  <a href="./README.es.md">Español</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Edició%202024-orange?logo=rust" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/TLS-Rustls%20%2B%20AWS--LC--RS-00d4ff" alt="TLS Rustls" />
  <img src="https://img.shields.io/badge/Auth-Argon2id%20%2B%20TOTP%202FA-00c853" alt="Auth" />
  <img src="https://img.shields.io/github/license/jc4st3lls/BerlinRC" alt="Llicència" />
</p>

---

## Visió general

**BerlinRC** és una plataforma lleugera i endurida de **Command & Control (C2C) per a gestió centralitzada de terminals remots**, escrita íntegrament en Rust. Permet als administradors controlar múltiples sessions de consola en equips Linux, macOS i Windows des d'un únic panell web HTTPS.

### Característiques principals

- **Xifrat TLS extrem a extrem:** Tant la comunicació navegador–hub (`HTTPS`/`WSS`) com el canal agent–hub (`TLS sobre TCP`) utilitzen `rustls` amb `aws-lc-rs` (TLS 1.3 i suport d'intercanvi de claus post-quàntic).
- **Autenticació multifactor robusta:**
  - Contrasenyes protegides amb **Argon2id** (`BERLINRC_PASSWORD_HASH` o hashing automàtic a l'arrencada).
  - **2FA basat en TOTP** (`totp-rs` v6) amb **protecció anti-replay** exacta per finestra de temps.
  - **Limitació d'intents per IP** (màxim 5 intents per minut a `/login`).
- **Sessions web i interfície endurides:**
  - Tokens de sessió aleatoris de 256 bits gestionats al servidor (`HttpOnly`, `Secure`, `SameSite=Strict`, expiració de 8 h) amb tancament de sessió (`/logout`).
  - **Protecció CSRF** (`X-CSRF-Token`) en operacions mutadores i **validació estricta de la capçalera `Origin`** als WebSockets.
  - **Sense CDNs externs:** `@xterm/xterm` v6 i `@xterm/addon-fit` s'incrusten dins el binari de `berlinweb` i se serveixen localment sota una política estricta `Content-Security-Policy`.
  - Renderitzat segur del DOM (`textContent`) per evitar atacs XSS emmagatzemats des de les metadades dels agents.
- **Agents autenticats i resilients:**
  - Handshake JSON prefixat per longitud amb límit de mida (`4096 B`) i timeout, autenticat mitjançant comparació en temps constant de `BERLINRC_AGENT_TOKEN`.
  - Reconnexió automàtica, canals acotats contra consum excessiu de memòria (`mpsc::channel(256)`) i límit d'agents concurrents (`Semaphore`).
  - Suport PTY multiplataforma (`bash` en Unix/macOS, `powershell.exe` en Windows).

---

## Arquitectura

```mermaid
flowchart LR
    Browser["Navegador Web Admin<br/>(@xterm/xterm v6)"]
    Hub["berlinweb (Hub)<br/>HTTPS :8443 | Agent TLS :8080"]
    Agent1["Agent berlinpty<br/>Linux / macOS (bash)"]
    Agent2["Agent berlinpty<br/>Windows (PowerShell)"]

    Browser -- "HTTPS + WSS<br/>Cookie de Sessió + CSRF + Origin" --> Hub
    Agent1 -- "TLS + BERLINRC_AGENT_TOKEN<br/>Handshake amb longitud prefixada" --> Hub
    Agent2 -- "TLS + BERLINRC_AGENT_TOKEN<br/>Handshake amb longitud prefixada" --> Hub
```

### Estructura del workspace

| Crate | Funció |
| :--- | :--- |
| **`berlinweb/`** | Servidor web HTTPS i Hub TLS per a agents (Axum, Tokio, Rustls, Argon2id). Gestiona sessions, autenticació, WebSockets i agents connectats. |
| **`berlinpty/`** | Binari d'agent remot. Es connecta per TLS, s'autentica amb token, inicia un PTY natiu i fa de pont d'E/S. |
| **`berlinproto/`** | Llibreria compartida de protocol: framing `AgentHandshake` / `AgentInfo` i utilitats TOTP (`MyOtp`). |

---

## Requisits previs

- **Toolchain de Rust** (1.85+ / edició 2024; verificat amb `rustc 1.101.0`) o **Docker i Docker Compose**.
- Un **certificat TLS i clau privada** en format PEM per a `berlinweb`.
- Una aplicació autenticadora (Google Authenticator, Authy, 1Password, Microsoft Authenticator) per al 2FA.

---

## Referència de configuració

Tota la configuració es carrega mitjançant variables d'entorn o variants `*_FILE` (recomanat per a Docker Secrets / Kubernetes Secrets). **No hi ha contrasenyes ni claus privades TLS hardcodejades als binaris.**

### `berlinweb` (Hub)

| Variable | Variant fitxer | Obligatòria | Per defecte | Descripció |
| :--- | :--- | :---: | :---: | :--- |
| `BERLINRC_PASSWORD_HASH` | `BERLINRC_PASSWORD_HASH_FILE` | Sí* | — | Hash PHC Argon2id de la contrasenya (**recomanat en producció**). |
| `BERLINRC_PASSWORD` | `BERLINRC_PASSWORD_FILE` | Sí* | — | Contrasenya en text pla hashejada amb Argon2id en arrencar (si no s'indica `*_HASH`). |
| `BERLINRC_CERT` | `BERLINRC_CERT_FILE` | **Sí** | — | Certificat TLS (PEM pla o PEM codificat en Base64). |
| `BERLINRC_KEY` | `BERLINRC_KEY_FILE` | **Sí** | — | Clau privada TLS (PEM pla o PEM codificat en Base64). |
| `BERLINRC_OTP_SECRET` | `BERLINRC_OTP_SECRET_FILE` | No | *Aleatori* | Secret TOTP en Base32. Si s'omet, es genera i es mostra per consola en arrencar. |
| `BERLINRC_AGENT_TOKEN` | `BERLINRC_AGENT_TOKEN_FILE` | No | *Aleatori* | Token secret compartit requerit als agents. Es genera automàticament si s'omet. |
| `BERLINRC_WEB_PORT` | — | No | `8443` | Port d'escolta HTTPS per a la interfície web. |
| `BERLINRC_HUB_PORT` | — | No | `8080` | Port d'escolta TLS-TCP per als agents. |
| `BERLINRC_ENABLE_2FA_SETUP` | — | No | `false` | Posar a `true` temporalment per habilitar la pàgina autenticada `/setup-2fa`. |

*\*Cal definir com a mínim `BERLINRC_PASSWORD_HASH` o `BERLINRC_PASSWORD`.*

### `berlinpty` (Agent)

| Variable | Variant fitxer | Obligatòria | Per defecte | Descripció |
| :--- | :--- | :---: | :---: | :--- |
| `BERLINRC_AGENT_TOKEN` | `BERLINRC_AGENT_TOKEN_FILE` | **Sí** | — | Ha de coincidir amb el `BERLINRC_AGENT_TOKEN` del hub. |
| `BERLINRC_HUB_ADDR` | — | No | `127.0.0.1:8080` | Adreça `host:port` del hub (sobreescrita pel primer argument CLI). |
| `BERLINRC_CA_CERT` | `BERLINRC_CA_CERT_FILE` | No | *Sistema / WebPKI* | Certificat CA personalitzat o autosignat (PEM o Base64) en què confiar. |
| `BERLINRC_TLS_SERVER_NAME` | — | No | *Host de l'adreça* | Nom SNI opcional per validar TLS (útil en connectar per IP o nom de servei Docker). |

---

## Exemples d'ús

### 1. Generar certificats TLS de desenvolupament i secrets

```bash
# Generar un certificat autosignat vàlid per a localhost (365 dies)
openssl req -x509 -newkey rsa:4096 -sha256 -days 365 -nodes \
  -keyout hub.key -out hub.cert \
  -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1"

# Generar un token aleatori segur de 32 bytes per als agents
export BERLINRC_AGENT_TOKEN="$(openssl rand -base64 32)"
echo "Token d'agent: $BERLINRC_AGENT_TOKEN"
```

*(Opcional — Recomanat per a producció)* Generar un hash Argon2id amb la CLI `argon2`:

```bash
echo -n "LaMevaContrasenyaRobusta!" | argon2 "$(openssl rand -hex 16)" -id -e
# Sortida: $argon2id$v=19$m=4096,t=3,p=1$...
```

### 2. Execució local amb Cargo

**Terminal 1 — Iniciar el Hub (`berlinweb`):**

```bash
export BERLINRC_PASSWORD="LaMevaContrasenyaRobusta!"
export BERLINRC_AGENT_TOKEN="$BERLINRC_AGENT_TOKEN"
export BERLINRC_CERT_FILE="./hub.cert"
export BERLINRC_KEY_FILE="./hub.key"
export BERLINRC_ENABLE_2FA_SETUP="true"   # Només per configurar el 2FA inicialment

cargo run --release -p berlinweb
```

Apunta el `BERLINRC_OTP_SECRET` mostrat als logs d'arrencada (o configura'n un de propi en Base32). Obre `https://localhost:8443`, inicia sessió amb contrasenya + codi TOTP de 6 dígits, i visita `https://localhost:8443/setup-2fa` si vols escanejar el codi QR. Un cop configurat, torna a posar `BERLINRC_ENABLE_2FA_SETUP=false`.

**Terminal 2 — Iniciar un Agent (`berlinpty`):**

```bash
BERLINRC_AGENT_TOKEN="$BERLINRC_AGENT_TOKEN" \
BERLINRC_CA_CERT_FILE="./hub.cert" \
BERLINRC_TLS_SERVER_NAME="localhost" \
cargo run --release -p berlinpty -- 127.0.0.1:8080
```

L'agent apareixerà automàticament a la barra lateral **Online Agents** del panell web.

### 3. Execució amb Docker Compose

1. Copia la plantilla i omple les credencials i els certificats PEM codificats en Base64:

```bash
cp .env.example .env
echo "BERLINRC_CERT=$(base64 < hub.cert | tr -d '\n')" >> .env
echo "BERLINRC_KEY=$(base64 < hub.key | tr -d '\n')" >> .env
echo "BERLINRC_CA_CERT=$(base64 < hub.cert | tr -d '\n')" >> .env
```

2. Construeix i aixeca els contenidors (tots dos s'executen com a usuari no privilegiat `appuser` UID `10001`):

```bash
docker compose up --build -d
```

3. Accedeix al panell web a **`https://localhost:8443`**.

### 4. Desplegament d'agents en equips remots (Linux / macOS / Windows)

```bash
# Linux / macOS
BERLINRC_AGENT_TOKEN_FILE="/etc/berlinrc/agent.token" \
./berlinpty hub.exemple.cat:8080
```

```powershell
# Windows (PowerShell)
$env:BERLINRC_AGENT_TOKEN = "<el-teu-token-d-agent>"
.\berlinpty.exe hub.exemple.cat:8080
```

---

## Referència de l'API HTTP i WebSocket

| Mètode | Endpoint | Auth | CSRF | Descripció |
| :--- | :--- | :---: | :---: | :--- |
| `GET` | `/login` | Públic | — | Mostra la pàgina d'inici de sessió. |
| `POST` | `/login` | Públic | — | Autentica amb `password` + `otp_code` (límit: 5 intents/min per IP). |
| `POST` | `/logout` | Sessió | **Sí** | Invalida la sessió al servidor i esborra la cookie. |
| `GET` | `/` | Sessió | — | Interfície principal del panell de terminals. |
| `GET` | `/api/csrf` | Sessió | — | Retorna `{"csrf_token": "..."}` per a la sessió activa. |
| `GET` | `/api/agents` | Sessió | — | Retorna la llista JSON d'IDs d'agents connectats. |
| `GET` | `/api/agent/{id}` | Sessió | — | Retorna `AgentInfo` (`os`, `arch`, `hostname`) o `404`. |
| `DELETE` | `/api/agent/{id}` | Sessió | **Sí** | Tanca forçadament la sessió TLS de l'agent. |
| `GET` | `/ws/{id}` | Sessió | *Origin* | Obre el pont WebSocket de terminal (valida `Origin`). |
| `GET` | `/setup-2fa` | Sessió | — | Mostra el QR de 2FA (només si `BERLINRC_ENABLE_2FA_SETUP=true`). |

---

## Captures de pantalla

| Inici de sessió | Configuració 2FA |
| :---: | :---: |
| ![Login](./assets/login.png) | ![2FA](./assets/2fa.png) |

| Agent Linux | Agent macOS | Agent Windows |
| :---: | :---: | :---: |
| ![Linux](./assets/linux.png) | ![macOS](./assets/mac.png) | ![Windows](./assets/windows.png) |

---

## Desenvolupament i verificació de seguretat

```bash
# Executar tests unitaris
cargo test --workspace

# Executar linter estricte
cargo clippy --workspace --all-targets -- -D warnings

# Auditar dependències contra RustSec (requereix cargo-audit)
cargo audit
```

## Llicència

Distribuït sota llicència Apache-2.0. Consulta [LICENSE](./LICENSE) per a més detalls.

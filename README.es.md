<p align="center">
  <img src="./assets/logo.png" alt="Logo de BerlinRC" width="220" />
</p>

<h1 align="center">BerlinRC</h1>

<p align="center">
  <strong>Plataforma segura en Rust de Hub y Agente de Terminal Remoto (C2C)</strong>
</p>

<p align="center">
  <a href="./README.md">English</a> &nbsp;|&nbsp;
  <a href="./README.ca.md">Català</a> &nbsp;|&nbsp;
  <a href="./README.es.md"><strong>Español</strong></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Edición%202024-orange?logo=rust" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/TLS-Rustls%20%2B%20AWS--LC--RS-00d4ff" alt="TLS Rustls" />
  <img src="https://img.shields.io/badge/Auth-Argon2id%20%2B%20TOTP%202FA-00c853" alt="Auth" />
  <img src="https://img.shields.io/github/license/jc4st3lls/BerlinRC" alt="Licencia" />
</p>

---

## Visión general

**BerlinRC** es una plataforma ligera y endurecida de **Command & Control (C2C) para gestión centralizada de terminales remotos**, escrita íntegramente en Rust. Permite a los administradores controlar múltiples sesiones de consola en equipos Linux, macOS y Windows desde un único panel web HTTPS.

### Características principales

- **Cifrado TLS extremo a extremo:** Tanto la comunicación navegador–hub (`HTTPS`/`WSS`) como el canal agente–hub (`TLS sobre TCP`) utilizan `rustls` con `aws-lc-rs` (TLS 1.3 y soporte de intercambio de claves poscuántico).
- **Autenticación multifactor robusta:**
  - Contraseñas protegidas con **Argon2id** (`BERLINRC_PASSWORD_HASH` o hashing automático al arrancar).
  - **2FA basado en TOTP** (`totp-rs` v6) con **protección anti-replay** exacta por ventana de tiempo.
  - **Limitación de intentos por IP** (máximo 5 intentos por minuto en `/login`).
- **Sesiones web e interfaz endurecidas:**
  - Tokens de sesión aleatorios de 256 bits gestionados en el servidor (`HttpOnly`, `Secure`, `SameSite=Strict`, expiración de 8 h) con cierre de sesión explícito (`/logout`).
  - **Protección CSRF** (`X-CSRF-Token`) en operaciones mutadoras y **validación estricta de la cabecera `Origin`** en WebSockets.
  - **Sin CDNs externos:** `@xterm/xterm` v6 y `@xterm/addon-fit` se incrustan dentro del binario `berlinweb` y se sirven localmente bajo una política estricta `Content-Security-Policy`.
  - Renderizado seguro del DOM (`textContent`) para prevenir ataques XSS almacenados desde los metadatos de los agentes.
- **Agentes autenticados y resilientes:**
  - Handshake JSON prefijado por longitud con límite de tamaño (`4096 B`) y timeout, autenticado mediante comparación en tiempo constante de `BERLINRC_AGENT_TOKEN`.
  - Reconexión automática, canales acotados contra consumo ilimitado de memoria (`mpsc::channel(256)`) y límite de agentes concurrentes (`Semaphore`).
  - Soporte PTY multiplataforma (`bash` en Unix/macOS, `powershell.exe` en Windows).

---

## Arquitectura

```mermaid
flowchart LR
    Browser["Navegador Web Admin<br/>(@xterm/xterm v6)"]
    Hub["berlinweb (Hub)<br/>HTTPS :8443 | Agent TLS :8080"]
    Agent1["Agente berlinpty<br/>Linux / macOS (bash)"]
    Agent2["Agente berlinpty<br/>Windows (PowerShell)"]

    Browser -- "HTTPS + WSS<br/>Cookie de Sesión + CSRF + Origin" --> Hub
    Agent1 -- "TLS + BERLINRC_AGENT_TOKEN<br/>Handshake con longitud prefijada" --> Hub
    Agent2 -- "TLS + BERLINRC_AGENT_TOKEN<br/>Handshake con longitud prefijada" --> Hub
```

### Estructura del workspace

| Crate | Función |
| :--- | :--- |
| **`berlinweb/`** | Servidor web HTTPS y Hub TLS para agentes (Axum, Tokio, Rustls, Argon2id). Gestiona sesiones, autenticación, WebSockets y agentes conectados. |
| **`berlinpty/`** | Binario de agente remoto. Se conecta por TLS, se autentica con token, inicia un PTY nativo y enlaza la E/S. |
| **`berlinproto/`** | Librería compartida de protocolo: framing `AgentHandshake` / `AgentInfo` y utilidades TOTP (`MyOtp`). |

---

## Requisitos previos

- **Toolchain de Rust** (1.85+ / edición 2024; verificado con `rustc 1.101.0`) o **Docker y Docker Compose**.
- Un **certificado TLS y clave privada** en formato PEM para `berlinweb`.
- Una aplicación autenticadora (Google Authenticator, Authy, 1Password, Microsoft Authenticator) para el 2FA.

---

## Referencia de configuración

Toda la configuración se proporciona mediante variables de entorno o variantes `*_FILE` (recomendado para Docker Secrets / Kubernetes Secrets). **No hay contraseñas ni claves privadas TLS hardcodeadas en los binarios.**

### `berlinweb` (Hub)

| Variable | Variante archivo | Obligatoria | Por defecto | Descripción |
| :--- | :--- | :---: | :---: | :--- |
| `BERLINRC_PASSWORD_HASH` | `BERLINRC_PASSWORD_HASH_FILE` | Sí* | — | Hash PHC Argon2id de la contraseña (**recomendado en producción**). |
| `BERLINRC_PASSWORD` | `BERLINRC_PASSWORD_FILE` | Sí* | — | Contraseña en texto plano hasheada con Argon2id al iniciar (si no se define `*_HASH`). |
| `BERLINRC_CERT` | `BERLINRC_CERT_FILE` | **Sí** | — | Certificado TLS (PEM plano o PEM codificado en Base64). |
| `BERLINRC_KEY` | `BERLINRC_KEY_FILE` | **Sí** | — | Clave privada TLS (PEM plano o PEM codificado en Base64). |
| `BERLINRC_OTP_SECRET` | `BERLINRC_OTP_SECRET_FILE` | No | *Aleatorio* | Secreto TOTP en Base32. Si se omite, se genera y se muestra por consola al iniciar. |
| `BERLINRC_AGENT_TOKEN` | `BERLINRC_AGENT_TOKEN_FILE` | No | *Aleatorio* | Token secreto compartido exigido a los agentes. Se genera automáticamente si se omite. |
| `BERLINRC_WEB_PORT` | — | No | `8443` | Puerto de escucha HTTPS para la interfaz web. |
| `BERLINRC_HUB_PORT` | — | No | `8080` | Puerto de escucha TLS-TCP para los agentes. |
| `BERLINRC_ENABLE_2FA_SETUP` | — | No | `false` | Establecer en `true` temporalmente para habilitar la página autenticada `/setup-2fa`. |

*\*Debe definirse al menos `BERLINRC_PASSWORD_HASH` o `BERLINRC_PASSWORD`.*

### `berlinpty` (Agente)

| Variable | Variante archivo | Obligatoria | Por defecto | Descripción |
| :--- | :--- | :---: | :---: | :--- |
| `BERLINRC_AGENT_TOKEN` | `BERLINRC_AGENT_TOKEN_FILE` | **Sí** | — | Debe coincidir con el `BERLINRC_AGENT_TOKEN` del hub. |
| `BERLINRC_HUB_ADDR` | — | No | `127.0.0.1:8080` | Dirección `host:puerto` del hub (sobrescrita por el primer argumento CLI). |
| `BERLINRC_CA_CERT` | `BERLINRC_CA_CERT_FILE` | No | *Sistema / WebPKI* | Certificado CA personalizado o autofirmado (PEM o Base64) en el que confiar. |
| `BERLINRC_TLS_SERVER_NAME` | — | No | *Host de la dir.* | Nombre SNI opcional para validar TLS (útil al conectar por IP o nombre de servicio Docker). |

---

## Ejemplos de uso

### 1. Generar certificados TLS de desarrollo y secretos

```bash
# Generar un certificado autofirmado válido para localhost (365 días)
openssl req -x509 -newkey rsa:4096 -sha256 -days 365 -nodes \
  -keyout hub.key -out hub.cert \
  -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1"

# Generar un token aleatorio seguro de 32 bytes para los agentes
export BERLINRC_AGENT_TOKEN="$(openssl rand -base64 32)"
echo "Token de agente: $BERLINRC_AGENT_TOKEN"
```

*(Opcional — Recomendado para producción)* Generar un hash Argon2id con la CLI `argon2`:

```bash
echo -n "MiContrasenaMuyRobusta!" | argon2 "$(openssl rand -hex 16)" -id -e
# Salida: $argon2id$v=19$m=4096,t=3,p=1$...
```

### 2. Ejecución local con Cargo

**Terminal 1 — Iniciar el Hub (`berlinweb`):**

```bash
export BERLINRC_PASSWORD="MiContrasenaMuyRobusta!"
export BERLINRC_AGENT_TOKEN="$BERLINRC_AGENT_TOKEN"
export BERLINRC_CERT_FILE="./hub.cert"
export BERLINRC_KEY_FILE="./hub.key"
export BERLINRC_ENABLE_2FA_SETUP="true"   # Solo para enrolamiento inicial de 2FA

cargo run --release -p berlinweb
```

Anota el `BERLINRC_OTP_SECRET` mostrado en los logs de arranque (o configura uno propio en Base32). Abre `https://localhost:8443`, inicia sesión con tu contraseña + código TOTP de 6 dígitos, y visita `https://localhost:8443/setup-2fa` si deseas escanear el código QR. Después, vuelve a establecer `BERLINRC_ENABLE_2FA_SETUP=false`.

**Terminal 2 — Iniciar un Agente (`berlinpty`):**

```bash
BERLINRC_AGENT_TOKEN="$BERLINRC_AGENT_TOKEN" \
BERLINRC_CA_CERT_FILE="./hub.cert" \
BERLINRC_TLS_SERVER_NAME="localhost" \
cargo run --release -p berlinpty -- 127.0.0.1:8080
```

El agente aparecerá automáticamente en la barra lateral **Online Agents** del panel web.

### 3. Ejecución con Docker Compose

1. Copia la plantilla y rellena tus credenciales y certificados PEM codificados en Base64:

```bash
cp .env.example .env
echo "BERLINRC_CERT=$(base64 < hub.cert | tr -d '\n')" >> .env
echo "BERLINRC_KEY=$(base64 < hub.key | tr -d '\n')" >> .env
echo "BERLINRC_CA_CERT=$(base64 < hub.cert | tr -d '\n')" >> .env
```

2. Construye y levanta ambos contenedores (se ejecutan como usuario no privilegiado `appuser` UID `10001`):

```bash
docker compose up --build -d
```

3. Accede al panel web en **`https://localhost:8443`**.

### 4. Despliegue de agentes en equipos remotos (Linux / macOS / Windows)

```bash
# Linux / macOS
BERLINRC_AGENT_TOKEN_FILE="/etc/berlinrc/agent.token" \
./berlinpty hub.ejemplo.com:8080
```

```powershell
# Windows (PowerShell)
$env:BERLINRC_AGENT_TOKEN = "<tu-token-de-agente>"
.\berlinpty.exe hub.ejemplo.com:8080
```

---

## Referencia de la API HTTP y WebSocket

| Método | Endpoint | Auth | CSRF | Descripción |
| :--- | :--- | :---: | :---: | :--- |
| `GET` | `/login` | Público | — | Muestra la página de inicio de sesión. |
| `POST` | `/login` | Público | — | Autentica con `password` + `otp_code` (límite: 5 intentos/min por IP). |
| `POST` | `/logout` | Sesión | **Sí** | Invalida la sesión en el servidor y elimina la cookie. |
| `GET` | `/` | Sesión | — | Interfaz principal del panel de terminales. |
| `GET` | `/api/csrf` | Sesión | — | Devuelve `{"csrf_token": "..."}` para la sesión activa. |
| `GET` | `/api/agents` | Sesión | — | Devuelve el array JSON de IDs de agentes conectados. |
| `GET` | `/api/agent/{id}` | Sesión | — | Devuelve `AgentInfo` (`os`, `arch`, `hostname`) o `404`. |
| `DELETE` | `/api/agent/{id}` | Sesión | **Sí** | Cierra forzadamente la sesión TLS del agente. |
| `GET` | `/ws/{id}` | Sesión | *Origin* | Abre el puente WebSocket de terminal (valida `Origin`). |
| `GET` | `/setup-2fa` | Sesión | — | Muestra el QR de 2FA (solo si `BERLINRC_ENABLE_2FA_SETUP=true`). |

---

## Capturas de pantalla

| Inicio de sesión | Configuración 2FA |
| :---: | :---: |
| ![Login](./assets/login.png) | ![2FA](./assets/2fa.png) |

| Agente Linux | Agente macOS | Agente Windows |
| :---: | :---: | :---: |
| ![Linux](./assets/linux.png) | ![macOS](./assets/mac.png) | ![Windows](./assets/windows.png) |

---

## Desarrollo y verificación de seguridad

```bash
# Ejecutar tests unitarios
cargo test --workspace

# Ejecutar linter estricto
cargo clippy --workspace --all-targets -- -D warnings

# Auditar dependencias contra RustSec (requiere cargo-audit)
cargo audit
```

## Licencia

Distribuido bajo licencia Apache-2.0. Consulta [LICENSE](./LICENSE) para más detalles.

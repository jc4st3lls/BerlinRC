//! PTY agent runtime helpers.
//!
//! Connects to the hub over TLS, performs an authenticated length-prefixed
//! handshake, spawns a local pseudo-terminal (PowerShell on Windows, bash on
//! Unix), and bridges I/O over the TLS channel using bounded queues.
use std::env;
use std::error::Error;
use std::fs;
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose};
use berlinproto::handshake::{AgentHandshake, AgentInfo, write_handshake};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use rustls::RootCertStore;
use rustls_pki_types::{CertificateDer, ServerName, pem::PemObject};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

const CHANNEL_CAPACITY: usize = 256;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

fn decode_maybe_b64(val: String) -> String {
    let trimmed = val.trim();
    if trimmed.contains("-----BEGIN ") {
        return trimmed.to_string();
    }
    general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .filter(|s| s.contains("-----BEGIN "))
        .unwrap_or(val)
}

fn load_optional_ca_cert() -> Result<Option<String>, Box<dyn Error>> {
    if let Ok(path) = env::var("BERLINRC_CA_CERT_FILE") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return Ok(Some(decode_maybe_b64(fs::read_to_string(trimmed)?)));
        }
    }
    if let Ok(val) = env::var("BERLINRC_CA_CERT")
        && !val.trim().is_empty()
    {
        return Ok(Some(decode_maybe_b64(val)));
    }
    Ok(None)
}

fn build_tls_connector() -> Result<TlsConnector, Box<dyn Error>> {
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(ca_pem) = load_optional_ca_cert()? {
        for cert in CertificateDer::pem_slice_iter(ca_pem.as_bytes()) {
            root_store.add(cert?)?;
        }
    }

    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(root_store)
        .with_no_client_auth();

    Ok(TlsConnector::from(Arc::new(config)))
}

fn extract_server_name(addr: &str) -> Result<ServerName<'static>, Box<dyn Error>> {
    if let Ok(override_name) = env::var("BERLINRC_TLS_SERVER_NAME") {
        let trimmed = override_name.trim();
        if !trimmed.is_empty() {
            return Ok(ServerName::try_from(trimmed.to_string())?);
        }
    }

    // Handle bracketed IPv6 "[::1]:8080" or standard "host:port"
    let host = if let Some(rest) = addr.strip_prefix('[') {
        rest.split(']').next().unwrap_or(addr)
    } else {
        addr.rsplit_once(':').map(|(h, _)| h).unwrap_or(addr)
    };

    Ok(ServerName::try_from(host.to_string())?)
}

/// Connect to hub server over TLS and establish an authenticated PTY shell session.
pub async fn run(servidor_addr: String, agent_token: String) -> Result<(), Box<dyn Error>> {
    let connector = build_tls_connector()?;
    let server_name = extract_server_name(&servidor_addr)?;

    let tcp_stream = timeout(CONNECT_TIMEOUT, TcpStream::connect(&servidor_addr))
        .await
        .map_err(|_| "TCP connect timed out")??;

    let mut tls_stream = timeout(CONNECT_TIMEOUT, connector.connect(server_name, tcp_stream))
        .await
        .map_err(|_| "TLS handshake timed out")??;

    send_handshake(&mut tls_stream, agent_token).await?;

    let (mut tcp_read, mut tcp_write) = tokio::io::split(tls_stream);
    println!("✅ Agent authenticated and connected to Hub over TLS.");

    // Initialize pseudo-terminal with standard shell size
    let pty_system = native_pty_system();
    let pair = pty_system.openpty(PtySize {
        rows: 35,
        cols: 132,
        ..Default::default()
    })?;
    println!("✅ Native pty system.");

    // Spawn appropriate shell based on OS (PowerShell on Windows, Bash on Unix)
    let cmd = if cfg!(windows) {
        let mut c = CommandBuilder::new("powershell.exe");
        c.args([
            "-NoExit",
            "-NoLogo",
            "-Command",
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8",
        ]);
        c
    } else {
        let mut c = CommandBuilder::new("bash");
        c.env("TERM", "xterm-256color");
        c.env("LANG", "es_ES.UTF-8");
        c
    };
    let mut child = pair.slave.spawn_command(cmd)?;
    println!("✅ PTY process spawned.");
    drop(pair.slave);

    // Bounded channel for PTY output to prevent unbounded memory growth
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(CHANNEL_CAPACITY);
    let mut pty_reader = pair.master.try_clone_reader()?;

    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = pty_reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            if tx.blocking_send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
        println!("Read thread PTY finalized.");
    });

    let tcp_writer_task = tokio::spawn(async move {
        while let Some(data) = rx.recv().await {
            if tcp_write.write_all(&data).await.is_err() {
                break;
            }
        }
    });

    let mut pty_writer = pair.master.take_writer()?;
    let tcp_reader_task = tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        loop {
            match tcp_read.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    if pty_writer.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    tokio::select! {
        _ = tcp_writer_task => println!("Out: Error writing to server."),
        _ = tcp_reader_task => println!("Out: Network connection closed."),
    }

    println!("🛑 Closing PTY process...");
    let _ = child.kill();

    #[cfg(windows)]
    tokio::time::sleep(Duration::from_millis(100)).await;

    Ok(())
}

async fn send_handshake<S>(stream: &mut S, token: String) -> Result<(), Box<dyn Error>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let handshake = AgentHandshake {
        token,
        info: AgentInfo {
            os: env::consts::OS.to_string(),
            arch: env::consts::ARCH.to_string(),
            hostname: hostname::get()?.to_string_lossy().into_owned(),
        },
    };

    write_handshake(stream, &handshake)
        .await
        .map_err(|e| format!("Failed to send handshake: {}", e))?;

    let mut ack = [0u8; 1];
    timeout(CONNECT_TIMEOUT, stream.read_exact(&mut ack))
        .await
        .map_err(|_| "Timed out waiting for Hub ACK")??;

    if ack[0] != 1 {
        return Err("Hub rejected agent authentication token".into());
    }

    Ok(())
}

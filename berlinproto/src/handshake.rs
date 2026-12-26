use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

/// Maximum allowed serialized handshake payload size in bytes.
pub const MAX_HANDSHAKE_SIZE: usize = 4096;

/// Timeout in seconds for reading or writing a handshake frame.
pub const HANDSHAKE_TIMEOUT_SECS: u64 = 10;

/// Information sent by an agent during the initial handshake.
///
/// This struct is serialized and transmitted from the agent to the hub to
/// identify the connecting machine. Fields convey the agent's operating
/// system, CPU architecture, and hostname which are displayed in the web UI.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AgentInfo {
    /// Operating system string (e.g., "windows", "linux", "macos").
    pub os: String,
    /// CPU architecture (e.g., "x86_64", "aarch64").
    pub arch: String,
    /// Hostname of the agent machine.
    pub hostname: String,
}

/// Authenticated handshake envelope sent by an agent over TLS.
///
/// Keeps the authentication token separate from `AgentInfo` so the token
/// is never serialized into web UI API responses.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AgentHandshake {
    /// Shared secret token authenticating the agent to the hub.
    pub token: String,
    /// Machine metadata displayed in the dashboard.
    pub info: AgentInfo,
}

/// Serialize and write a length-prefixed `AgentHandshake` frame.
pub async fn write_handshake<W: AsyncWrite + Unpin>(
    writer: &mut W,
    handshake: &AgentHandshake,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let payload = serde_json::to_vec(handshake)?;
    if payload.is_empty() || payload.len() > MAX_HANDSHAKE_SIZE {
        return Err(format!("Handshake payload size invalid: {} bytes", payload.len()).into());
    }
    let len = u32::try_from(payload.len())?;
    let dur = Duration::from_secs(HANDSHAKE_TIMEOUT_SECS);

    timeout(dur, async {
        writer.write_all(&len.to_be_bytes()).await?;
        writer.write_all(&payload).await?;
        writer.flush().await
    })
    .await
    .map_err(|_| "Handshake write timed out")??;

    Ok(())
}

/// Read and deserialize a length-prefixed `AgentHandshake` frame with timeout and size limit.
pub async fn read_handshake<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<AgentHandshake, Box<dyn std::error::Error + Send + Sync>> {
    let dur = Duration::from_secs(HANDSHAKE_TIMEOUT_SECS);

    let payload = timeout(dur, async {
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf).await?;
        let len = u32::from_be_bytes(len_buf) as usize;
        if len == 0 || len > MAX_HANDSHAKE_SIZE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid handshake length: {}", len),
            ));
        }
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).await?;
        Ok::<Vec<u8>, std::io::Error>(buf)
    })
    .await
    .map_err(|_| "Handshake read timed out")??;

    let handshake: AgentHandshake = serde_json::from_slice(&payload)?;
    Ok(handshake)
}

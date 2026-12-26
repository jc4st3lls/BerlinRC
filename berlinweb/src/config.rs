//! Configuration loader for the berlinweb server.
//!
//! Exposes a lazily-initialized `CONFIG` (using `std::sync::LazyLock`) which
//! reads required authentication and TLS settings from environment variables
//! (or secret files). No insecure default passwords or private keys are
//! embedded in the binary.
use std::env;
use std::fs;
use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use base64::{Engine as _, engine::general_purpose};
use berlinproto::otp::generate_otp_secret;

const DEFAULT_WEB_PORT: u16 = 8443;
const DEFAULT_HUB_PORT: u16 = 8080;

/// Application configuration containing authentication and TLS settings.
pub struct Config {
    /// Argon2id PHC password hash for web UI authentication.
    pub password_hash: String,
    /// Base32 One-Time Password secret for 2FA.
    pub otp_secret: String,
    /// Shared secret token required from agents over TLS.
    pub agent_token: String,
    /// SSL/TLS certificate PEM content.
    pub cert: String,
    /// SSL/TLS private key PEM content.
    pub key: String,
    /// Web HTTPS listen port (default: 8443).
    pub web_port: u16,
    /// Hub TLS-TCP listen port for agents (default: 8080).
    pub hub_port: u16,
    /// Whether `/setup-2fa` is enabled (requires authentication; default: false).
    pub enable_2fa_setup: bool,
}

impl Config {
    /// Verify a plaintext password against the stored Argon2id hash in constant time.
    pub fn verify_password(&self, candidate: &str) -> bool {
        let Ok(parsed_hash) = PasswordHash::new(&self.password_hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(candidate.as_bytes(), &parsed_hash)
            .is_ok()
    }
}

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

fn load_env_or_file(var_name: &str, file_var_name: &str) -> Result<String, String> {
    if let Ok(path) = env::var(file_var_name) {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return fs::read_to_string(trimmed)
                .map_err(|e| format!("Failed to read {} ({}): {}", file_var_name, trimmed, e));
        }
    }
    env::var(var_name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| format!("Missing required configuration: set {} or {}", var_name, file_var_name))
}

fn load_password_hash() -> String {
    if let Ok(hash) = load_env_or_file("BERLINRC_PASSWORD_HASH", "BERLINRC_PASSWORD_HASH_FILE") {
        let hash = hash.trim().to_string();
        PasswordHash::new(&hash)
            .expect("BERLINRC_PASSWORD_HASH is not a valid PHC Argon2 hash string");
        return hash;
    }

    if let Ok(plain) = load_env_or_file("BERLINRC_PASSWORD", "BERLINRC_PASSWORD_FILE") {
        let plain = plain.trim();
        if plain.len() < 12 {
            eprintln!("⚠️ WARNING: BERLINRC_PASSWORD is shorter than 12 characters. Consider using a stronger password or BERLINRC_PASSWORD_HASH.");
        }
        let salt_bytes: [u8; 16] = rand::random();
        let salt = SaltString::encode_b64(&salt_bytes)
            .expect("Failed to encode random Argon2 salt");
        return Argon2::default()
            .hash_password(plain.as_bytes(), &salt)
            .expect("Failed to hash BERLINRC_PASSWORD with Argon2id")
            .to_string();
    }

    panic!(
        "Missing required password configuration. Set BERLINRC_PASSWORD_HASH (recommended) or BERLINRC_PASSWORD."
    );
}

fn generate_random_token() -> String {
    let bytes: [u8; 32] = rand::random();
    general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Global application configuration instance, lazily initialized.
pub static CONFIG: LazyLock<Config> = LazyLock::new(|| {
    let password_hash = load_password_hash();

    let otp_secret = match load_env_or_file("BERLINRC_OTP_SECRET", "BERLINRC_OTP_SECRET_FILE") {
        Ok(s) => s.trim().to_string(),
        Err(_) => {
            let generated = generate_otp_secret();
            eprintln!(
                "🔐 Generated ephemeral BERLINRC_OTP_SECRET (save this for production): {}",
                generated
            );
            generated
        }
    };

    let agent_token = match load_env_or_file("BERLINRC_AGENT_TOKEN", "BERLINRC_AGENT_TOKEN_FILE") {
        Ok(s) => s.trim().to_string(),
        Err(_) => {
            let generated = generate_random_token();
            eprintln!(
                "🔑 Generated ephemeral BERLINRC_AGENT_TOKEN (pass to berlinpty agents): {}",
                generated
            );
            generated
        }
    };

    let cert = decode_maybe_b64(
        load_env_or_file("BERLINRC_CERT", "BERLINRC_CERT_FILE")
            .expect("Missing TLS certificate: set BERLINRC_CERT or BERLINRC_CERT_FILE"),
    );

    let key = decode_maybe_b64(
        load_env_or_file("BERLINRC_KEY", "BERLINRC_KEY_FILE")
            .expect("Missing TLS private key: set BERLINRC_KEY or BERLINRC_KEY_FILE"),
    );

    let web_port = env::var("BERLINRC_WEB_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_WEB_PORT);

    let hub_port = env::var("BERLINRC_HUB_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_HUB_PORT);

    let enable_2fa_setup = env::var("BERLINRC_ENABLE_2FA_SETUP")
        .ok()
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);

    Config {
        password_hash,
        otp_secret,
        agent_token,
        cert,
        key,
        web_port,
        hub_port,
        enable_2fa_setup,
    }
});

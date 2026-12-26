//! OTP (TOTP) utilities used for two-factor authentication in BerlinRC.
//!
//! Provides `MyOtp` — a small wrapper around `totp_rs::Totp` (v6) for generating
//! and verifying 6-digit time-based codes with step-exact replay protection, plus
//! helpers to emit QR codes and generate new shared secrets.
use std::sync::atomic::{AtomicU64, Ordering};

use totp_rs::{Algorithm, Builder, Secret, Totp};

/// TOTP time period in seconds.
const TOTP_STEP_SECS: u64 = 30;

/// Time-based One-Time Password (TOTP) manager for 2FA.
pub struct MyOtp {
    /// TOTP instance for code generation and verification.
    totp: Totp,
}

impl MyOtp {
    /// Create a new OTP manager with a Base32-encoded shared secret.
    pub fn new(shared_secret: &str) -> Result<Self, String> {
        let secret = Secret::try_from_base32(shared_secret)
            .map_err(|e| format!("Invalid Base32 OTP secret: {}", e))?;
        let totp = Builder::new()
            .with_algorithm(Algorithm::SHA1)
            .with_digits(6)
            .with_skew(1)
            .with_step_duration(TOTP_STEP_SECS)
            .with_secret(secret)
            .with_issuer(Some("BerlinRC"))
            .with_account_name("admin")
            .build()
            .map_err(|e| format!("Failed to initialize TOTP: {}", e))?;
        Ok(Self { totp })
    }

    /// Generate current 6-digit OTP code.
    pub fn generate_current(&self) -> Result<String, String> {
        Ok(self.totp.generate_current().to_string())
    }

    /// Verify OTP code with time tolerance.
    pub fn verify(&self, code: &str) -> bool {
        self.totp.check_current(code).is_some()
    }

    /// Verify OTP code and prevent reuse of the same (or older) TOTP step.
    pub fn verify_no_replay(&self, code: &str, last_used_step: &AtomicU64) -> bool {
        let Some(matched_step) = self.totp.check_current(code) else {
            return false;
        };

        loop {
            let prev = last_used_step.load(Ordering::Acquire);
            if matched_step <= prev {
                return false;
            }
            if last_used_step
                .compare_exchange(prev, matched_step, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return true;
            }
        }
    }

    /// Get QR code as base64-encoded string.
    pub fn get_qr_base64(&self) -> Result<String, String> {
        self.totp
            .to_qr_base64()
            .map_err(|e| format!("Failed to render QR base64: {}", e))
    }

    /// Get QR code as PNG bytes.
    pub fn get_qr_png(&self) -> Result<Vec<u8>, String> {
        self.totp
            .to_qr_png()
            .map_err(|e| format!("Failed to render QR PNG: {}", e))
    }
}

/// Generate a new random OTP secret in Base32 format.
pub fn generate_otp_secret() -> String {
    let random_bytes: [u8; 20] = rand::random();
    Secret::new_stack(random_bytes).to_base32()
}

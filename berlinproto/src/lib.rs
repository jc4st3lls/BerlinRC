//! BerlinRC protocol utilities crate.
//!
//! This crate contains shared helpers used by the BerlinRC agent and web
//! components: TOTP-based 2FA helpers (`otp`), authenticated length-prefixed
//! handshake framing (`handshake`), and the deprecated `xor` module.

/// Deprecated XOR obfuscation module (replaced by TLS)
pub mod xor;
/// One-Time Password generation and verification module
pub mod otp;
/// Authenticated Handshake Info and Framing
pub mod handshake;

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU64;

    use crate::handshake::{AgentHandshake, AgentInfo, read_handshake, write_handshake};
    use crate::otp::MyOtp;

    /// Test OTP generation, verification, and anti-replay protection
    #[test]
    fn otp_works_with_anti_replay() {
        let shared_secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let otp_manager = MyOtp::new(shared_secret).expect("valid secret");
        let current = otp_manager.generate_current().expect("generate current");
        assert!(otp_manager.verify(&current));

        let last_step = AtomicU64::new(0);
        assert!(otp_manager.verify_no_replay(&current, &last_step));
        // Second use in the same 30s window must be rejected
        assert!(!otp_manager.verify_no_replay(&current, &last_step));
    }

    /// Test length-prefixed handshake framing roundtrip
    #[tokio::test]
    async fn handshake_framing_roundtrip() {
        let original = AgentHandshake {
            token: "secret-agent-token".to_string(),
            info: AgentInfo {
                os: "linux".to_string(),
                arch: "x86_64".to_string(),
                hostname: "test-host".to_string(),
            },
        };

        let mut buf = Vec::new();
        write_handshake(&mut buf, &original)
            .await
            .expect("write handshake");

        let mut cursor = std::io::Cursor::new(buf);
        let decoded = read_handshake(&mut cursor)
            .await
            .expect("read handshake");

        assert_eq!(decoded.token, original.token);
        assert_eq!(decoded.info, original.info);
    }

    /// Test oversized handshake is rejected
    #[tokio::test]
    async fn handshake_rejects_oversized() {
        let mut fake = Vec::new();
        fake.extend_from_slice(&(100_000u32).to_be_bytes());
        let mut cursor = std::io::Cursor::new(fake);
        assert!(read_handshake(&mut cursor).await.is_err());
    }
}

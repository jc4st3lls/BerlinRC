#![windows_subsystem = "windows"]

//! PTY (Pseudo-Terminal) Agent for remote shell access.
//!
//! Connects to the BerlinRC Hub over TLS with token authentication and
//! spawns a local pseudo-terminal session.
mod pty;

use std::env;
use std::fs;

use tokio::time::{Duration, sleep};

fn load_agent_token() -> String {
    if let Ok(path) = env::var("BERLINRC_AGENT_TOKEN_FILE") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return fs::read_to_string(trimmed)
                .unwrap_or_else(|e| panic!("Failed to read BERLINRC_AGENT_TOKEN_FILE ({}): {}", trimmed, e))
                .trim()
                .to_string();
        }
    }
    env::var("BERLINRC_AGENT_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .expect("Missing required BERLINRC_AGENT_TOKEN (or BERLINRC_AGENT_TOKEN_FILE)")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let args: Vec<String> = env::args().collect();
    let servidor_addr = if args.len() >= 2 {
        args[1].clone()
    } else {
        env::var("BERLINRC_HUB_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string())
    };

    let agent_token = load_agent_token();

    println!("🚀 Agent started (TLS) to: {}", servidor_addr);

    let mut attempts = 0u64;

    loop {
        attempts += 1;
        println!("🔄 Connecting.. #{}...", attempts);
        match pty::run(servidor_addr.clone(), agent_token.clone()).await {
            Ok(_) => {
                println!("✅ Connection closed.");
            }
            Err(e) => {
                eprintln!("⚠️ Connection Error: {}", e);
            }
        }

        println!("⏳ Reconnect in 10 seconds...");
        sleep(Duration::from_secs(10)).await;
    }
}

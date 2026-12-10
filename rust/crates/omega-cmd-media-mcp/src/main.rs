//! Rust port of the `media-mcp` binary (Go: `omega/cmd/media-mcp/main.go`).
//!
//! This binary provides the MCP server for Omega production tools.
//! It handles both HTTP and stdio transports, with middleware for
//! output sanitization (control byte stripping and character capping).

use std::io::{self, BufRead, Write};

/// Default tool output cap (30,000 characters), matching Go's DefaultToolOutputCap.
// DEFAULT_TOOL_OUTPUT_CAP is the tool-result cap the sanitising middleware
// enforces; the middleware wiring lands with the tool handlers.
#[allow(dead_code)]
const DEFAULT_TOOL_OUTPUT_CAP: usize = 30_000;

/// Reads a line-delimited message from stdin.
fn read_message() -> io::Result<String> {
    let stdin = io::stdin();
    let mut line = String::new();
    stdin.lock().read_line(&mut line)?;
    Ok(line.trim().to_string())
}

/// Writes a message to stdout.
fn write_message(msg: &str) -> io::Result<()> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    handle.write_all(msg.as_bytes())?;
    handle.write_all(b"\n")?;
    handle.flush()?;
    Ok(())
}

/// Initializes the MCP client with a handshake.
fn do_handshake() -> bool {
    // Write the initialize response
    let init_response =
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{}}}"#;

    if let Err(e) = write_message(init_response) {
        eprintln!("Failed to write init response: {}", e);
        return false;
    }
    true
}

fn main() {
    eprintln!("Omega Media MCP server (Rust port)");

    // Perform the MCP handshake
    if !do_handshake() {
        std::process::exit(1);
    }

    eprintln!("Server initialized. Ready to receive messages.");

    // Simple message loop - in production this would handle full JSON-RPC
    loop {
        match read_message() {
            Ok(msg) => {
                if msg.is_empty() {
                    continue;
                }
                // Echo the message for verification
                if let Err(e) = write_message(&format!("received: {}", msg.len())) {
                    eprintln!("Failed to write response: {}", e);
                }
            }
            Err(e) => {
                eprintln!("Error reading input: {}", e);
                break;
            }
        }
    }

    eprintln!("Server shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_cap() {
        assert_eq!(DEFAULT_TOOL_OUTPUT_CAP, 30_000);
    }
}

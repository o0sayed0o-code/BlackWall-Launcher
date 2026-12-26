//! Optional Discord Rich Presence over the local Windows Discord IPC named
//! pipe (`\\.\pipe\discord-ipc-0..9`). Zero external dependencies; completely
//! inactive unless the user explicitly enables `discordRpc` in Launcher
//! settings (default: off).

use std::io;
#[cfg(windows)]
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

/// Default Discord application ID for Black Wall Rich Presence; users may
/// override it with `BLACKWALL_DISCORD_APP_ID`.
const DEFAULT_CLIENT_ID: &str = "1364702418915164201";

#[cfg(windows)]
fn client_id() -> String {
    std::env::var("BLACKWALL_DISCORD_APP_ID")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_else(|| DEFAULT_CLIENT_ID.to_owned())
}

pub(crate) fn encode_frame(opcode: u32, payload: &Value) -> Vec<u8> {
    let body = payload.to_string();
    let bytes = body.as_bytes();
    let mut frame = Vec::with_capacity(8 + bytes.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(bytes);
    frame
}

#[cfg(test)]
pub(crate) fn decode_frame(bytes: &[u8]) -> io::Result<(u32, Value)> {
    if bytes.len() < 8 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short IPC header"));
    }
    let opcode = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    if bytes.len() < 8 + len {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short IPC body"));
    }
    let value = serde_json::from_slice(&bytes[8..8 + len])
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok((opcode, value))
}

pub(crate) fn handshake_payload(client_id: &str) -> Value {
    json!({
        "v": 1,
        "client_id": client_id,
    })
}

pub(crate) fn set_activity_payload(
    pid: u32,
    version: &str,
    started_unix: u64,
    nonce: &str,
) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": {
                "details": format!("Black Wall v{version}"),
                "state": "In-Game",
                "timestamps": {
                    "start": started_unix,
                },
            },
        },
        "nonce": nonce,
    })
}

pub(crate) fn clear_activity_payload(pid: u32, nonce: &str) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": Value::Null,
        },
        "nonce": nonce,
    })
}

#[cfg(windows)]
fn read_ipc_response<R: Read>(reader: &mut R) -> io::Result<()> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let len = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    if len > 256 * 1024 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "oversized IPC frame"));
    }
    let mut discard = vec![0u8; len];
    reader.read_exact(&mut discard)?;
    Ok(())
}

#[cfg(windows)]
fn connect_pipe() -> Option<std::fs::File> {
    for index in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{index}");
        if let Ok(pipe) = OpenOptions::new().read(true).write(true).open(&path) {
            return Some(pipe);
        }
    }
    None
}

/// Active Rich Presence session while the game is running. Dropping the session
/// clears the Discord activity and closes the local IPC pipe cleanly.
pub(crate) struct Session {
    #[cfg(windows)]
    stop: Option<mpsc::Sender<()>>,
    #[cfg(windows)]
    worker: Option<JoinHandle<()>>,
}

impl Session {
    /// Starts a Rich Presence session only when `enabled` is `true`.
    /// When `false` (the default), no thread is spawned and no IPC pipe is touched.
    pub(crate) fn maybe_start(enabled: bool, version: &'static str) -> Option<Self> {
        if !enabled {
            return None;
        }
        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::channel();
            let pid = std::process::id();
            let started = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let app_id = client_id();
            let worker = thread::Builder::new()
                .name("blackwall-discord-rpc".into())
                .spawn(move || run_worker(rx, pid, version, started, &app_id))
                .ok();
            Some(Self { stop: Some(tx), worker })
        }
        #[cfg(not(windows))]
        {
            let _ = version;
            None
        }
    }
}

#[cfg(windows)]
fn run_worker(
    rx: mpsc::Receiver<()>,
    pid: u32,
    version: &str,
    started_unix: u64,
    app_id: &str,
) {
    let Some(mut pipe) = connect_pipe() else {
        return;
    };
    let handshake = encode_frame(OP_HANDSHAKE, &handshake_payload(app_id));
    if pipe.write_all(&handshake).is_err() || pipe.flush().is_err() {
        return;
    }
    if read_ipc_response(&mut pipe).is_err() {
        return;
    }
    let set_frame = encode_frame(
        OP_FRAME,
        &set_activity_payload(pid, version, started_unix, &format!("bw-{pid}-start")),
    );
    if pipe.write_all(&set_frame).is_err() || pipe.flush().is_err() {
        return;
    }
    // Wait until the game exits (or periodic wakeups to detect dropped sender).
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => continue,
        }
    }
    let clear_frame = encode_frame(
        OP_FRAME,
        &clear_activity_payload(pid, &format!("bw-{pid}-clear")),
    );
    let _ = pipe.write_all(&clear_frame);
    let close_frame = encode_frame(OP_CLOSE, &json!({}));
    let _ = pipe.write_all(&close_frame);
    let _ = pipe.flush();
}

impl Drop for Session {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            if let Some(tx) = self.stop.take() {
                let _ = tx.send(());
            }
            if let Some(worker) = self.worker.take() {
                // Avoid stalling launcher exit if Discord itself is unresponsive.
                let deadline = std::time::Instant::now() + Duration::from_millis(150);
                while !worker.is_finished() && std::time::Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(10));
                }
                if worker.is_finished() {
                    let _ = worker.join();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_ipc_frames_little_endian() {
        let payload = handshake_payload("1234567890");
        let encoded = encode_frame(OP_HANDSHAKE, &payload);
        assert_eq!(&encoded[0..4], &OP_HANDSHAKE.to_le_bytes());
        let expected_len = payload.to_string().len() as u32;
        assert_eq!(&encoded[4..8], &expected_len.to_le_bytes());
        let (op, decoded) = decode_frame(&encoded).unwrap();
        assert_eq!(op, OP_HANDSHAKE);
        assert_eq!(decoded, payload);
    }

    #[test]
    fn builds_set_and_clear_activity_payloads_with_black_wall_branding() {
        let set = set_activity_payload(4242, "1.2.0", 1_700_000_000, "bw-4242-start");
        assert_eq!(set["cmd"], "SET_ACTIVITY");
        assert_eq!(set["args"]["pid"], 4242);
        assert_eq!(set["args"]["activity"]["details"], "Black Wall v1.2.0");
        assert_eq!(set["args"]["activity"]["state"], "In-Game");
        assert_eq!(set["args"]["activity"]["timestamps"]["start"], 1_700_000_000);

        let clear = clear_activity_payload(4242, "bw-4242-clear");
        assert_eq!(clear["cmd"], "SET_ACTIVITY");
        assert!(clear["args"]["activity"].is_null());
    }

    #[test]
    fn disabled_session_never_starts_or_touches_ipc() {
        assert!(Session::maybe_start(false, "1.2.0").is_none());
    }
}

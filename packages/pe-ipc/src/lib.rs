#![forbid(unsafe_code)]

use std::fmt;
use std::hint::black_box;

use serde::{Deserialize, Serialize};

pub const IPC_TOKEN_BYTES: usize = 32;
pub const IPC_TOKEN_HEX_LEN: usize = IPC_TOKEN_BYTES * 2;
pub const MAX_IPC_LINE_BYTES: usize = 16 * 1024;

#[derive(Clone)]
pub struct IpcAuthToken(String);

impl IpcAuthToken {
    pub fn generate() -> Result<Self, String> {
        let mut bytes = [0u8; IPC_TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|e| format!("CSPRNG error: {e}"))?;
        Ok(Self(hex_encode(&bytes)))
    }

    pub fn from_hex(raw: &str) -> Result<Self, String> {
        if raw.len() != IPC_TOKEN_HEX_LEN || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("IPC auth token must be 64 hexadecimal characters".to_string());
        }
        Ok(Self(raw.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn verify(&self, candidate: &str) -> bool {
        let expected = self.0.as_bytes();
        if expected.is_empty() {
            return false;
        }
        let actual = candidate.as_bytes();
        let mut diff: u8 = u8::from(expected.len() != actual.len());
        for (idx, &eb) in expected.iter().enumerate() {
            let ab = actual.get(idx).copied().unwrap_or(0);
            diff |= eb ^ ab;
        }
        black_box(diff) == 0
    }
}

impl fmt::Debug for IpcAuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IpcAuthToken([REDACTED])")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub id: u64,
    pub token: String,
    pub command: IpcCommand,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcCommand {
    Ping,
    GetStatus,
    Play,
    Pause,
    TogglePause,
    Stop,
    SeekMs { position_ms: u64 },
    SeekRelativeMs { delta_ms: i64 },
    SetVolume { percent: u8 },
    NextItem,
    PrevItem,
    SetTheme { mode: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcPlayerStatus {
    pub version: String,
    pub playing: bool,
    pub paused: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: u8,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcResponse {
    pub id: u64,
    pub ok: bool,
    pub status: Option<IpcPlayerStatus>,
    pub error: Option<String>,
}

impl IpcResponse {
    pub fn ok(id: u64) -> Self {
        Self {
            id,
            ok: true,
            status: None,
            error: None,
        }
    }

    pub fn ok_status(id: u64, status: IpcPlayerStatus) -> Self {
        Self {
            id,
            ok: true,
            status: Some(status),
            error: None,
        }
    }

    pub fn error(id: u64, message: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            status: None,
            error: Some(message.into()),
        }
    }
}

#[derive(Deserialize)]
struct AuthEnvelope {
    #[serde(default)]
    id: u64,
    token: Option<String>,
}

pub fn parse_and_auth_request(
    raw_line: &str,
    expected: &IpcAuthToken,
) -> Result<IpcRequest, IpcResponse> {
    if raw_line.len() > MAX_IPC_LINE_BYTES {
        return Err(IpcResponse::error(0, "IPC request exceeds 16 KiB limit"));
    }
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return Err(IpcResponse::error(0, "empty IPC request"));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(IpcResponse::error(
            0,
            "IPC request must be a single JSON line",
        ));
    }

    let envelope: AuthEnvelope = serde_json::from_str(trimmed)
        .map_err(|e| IpcResponse::error(0, format!("invalid IPC request JSON: {e}")))?;

    let Some(candidate) = envelope.token.as_deref() else {
        return Err(IpcResponse::error(
            envelope.id,
            "unauthorized: missing IPC token",
        ));
    };
    if !expected.verify(candidate) {
        return Err(IpcResponse::error(
            envelope.id,
            "unauthorized: invalid IPC token",
        ));
    }

    let req: IpcRequest = serde_json::from_str(trimmed)
        .map_err(|e| IpcResponse::error(envelope.id, format!("invalid IPC request: {e}")))?;

    if !expected.verify(&req.token) {
        return Err(IpcResponse::error(
            req.id,
            "unauthorized: invalid IPC token",
        ));
    }

    Ok(req)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamError {
    InvalidUrl(String),
    UnsupportedScheme(String),
    SsrfBlocked(String),
    TooManyRedirects(u8),
    DnsResolutionFailed(String),
    Network(String),
    Tls(String),
    HttpStatus { status: u16, reason: String },
    RangeIgnored,
    RangeNotSatisfiable,
    MalformedContentRange(String),
    ValidatorChanged,
    NonSeekableResource,
    IntegerOverflow,
    Cancelled,
    HeaderLimitExceeded,
    BridgeUnauthorized,
    InvalidRequest(String),
    Internal(String),
}

impl StreamError {
    pub fn is_retryable(&self) -> bool {
        match self {
            StreamError::Network(_) => true,
            StreamError::HttpStatus { status, .. } => {
                matches!(*status, 408 | 429 | 500 | 502 | 503 | 504)
            }
            _ => false,
        }
    }
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StreamError::InvalidUrl(msg) => write!(f, "invalid URL: {msg}"),
            StreamError::UnsupportedScheme(s) => write!(f, "unsupported URL scheme: {s}"),
            StreamError::SsrfBlocked(msg) => {
                write!(f, "destination blocked by security policy: {msg}")
            }
            StreamError::TooManyRedirects(n) => write!(f, "exceeded maximum redirect limit ({n})"),
            StreamError::DnsResolutionFailed(msg) => write!(f, "DNS resolution failed: {msg}"),
            StreamError::Network(msg) => write!(f, "network error: {msg}"),
            StreamError::Tls(msg) => write!(f, "TLS error: {msg}"),
            StreamError::HttpStatus { status, reason } => write!(f, "HTTP {status}: {reason}"),
            StreamError::RangeIgnored => {
                write!(f, "server ignored Range header and returned 200 OK")
            }
            StreamError::RangeNotSatisfiable => {
                write!(f, "requested byte range not satisfiable (416)")
            }
            StreamError::MalformedContentRange(msg) => write!(f, "malformed Content-Range: {msg}"),
            StreamError::ValidatorChanged => write!(
                f,
                "remote resource changed mid-stream (ETag/Last-Modified mismatch)"
            ),
            StreamError::NonSeekableResource => {
                write!(f, "server does not support byte-range seeking")
            }
            StreamError::IntegerOverflow => write!(f, "64-bit offset/length arithmetic overflow"),
            StreamError::Cancelled => write!(f, "stream operation cancelled"),
            StreamError::HeaderLimitExceeded => write!(f, "header size or count limit exceeded"),
            StreamError::BridgeUnauthorized => write!(f, "unauthorized local bridge access"),
            StreamError::InvalidRequest(msg) => write!(f, "invalid request: {msg}"),
            StreamError::Internal(msg) => write!(f, "internal error: {msg}"),
        }
    }
}

impl std::error::Error for StreamError {}

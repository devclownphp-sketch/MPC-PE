use http::{Method, StatusCode};
use serde::Serialize;
use tokio::sync::watch;
use url::Url;

use crate::error::StreamError;
use crate::metrics::StreamMetrics;
use crate::range::ContentRange;
use crate::retry::RetryPolicy;
use crate::transport::{CustomHeader, HttpTransport};
use crate::url_policy::same_origin;

#[derive(Debug, Clone, Serialize)]
pub struct ResourceMetadata {
    pub final_url_redacted: String,
    pub content_length: Option<u64>,
    pub content_type: Option<String>,
    pub accept_ranges_bytes: bool,
    pub range_verified: bool,
    pub is_seekable: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub container_format: Option<String>,
    pub duration_seconds: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
    pub movie_title: Option<String>,
    pub display_filename: Option<String>,
    pub audio_tracks: Vec<String>,
    pub subtitle_tracks: Vec<String>,
    #[serde(skip_serializing)]
    pub final_url: Url,
    #[serde(skip_serializing)]
    pub allow_sensitive_headers: bool,
}

pub async fn probe_resource(
    transport: &HttpTransport,
    url: &Url,
    custom_headers: &[CustomHeader],
    retry_policy: &RetryPolicy,
    metrics: &StreamMetrics,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<ResourceMetadata, StreamError> {
    let head_resp = transport
        .execute_with_redirects(
            Method::HEAD,
            url,
            None,
            None,
            custom_headers,
            true,
            false,
            metrics,
            cancel_rx,
        )
        .await;

    let mut head_ok = false;
    let mut head_accept_ranges_none = false;
    let mut head_content_length: Option<u64> = None;
    let mut head_content_type: Option<String> = None;
    let mut head_etag: Option<String> = None;
    let mut head_last_modified: Option<String> = None;
    let mut head_display_filename: Option<String> = None;
    let mut effective_url = url.clone();
    let mut allow_sensitive = true;

    match head_resp {
        Ok(resp) => {
            effective_url = resp.final_url.clone();
            allow_sensitive = same_origin(url, &effective_url);
            if resp.status.is_success() {
                head_ok = true;
                head_accept_ranges_none = header_string(&resp.headers, http::header::ACCEPT_RANGES)
                    .is_some_and(|v| v.eq_ignore_ascii_case("none"));
                head_content_length = parse_content_length(&resp.headers);
                head_content_type = header_string(&resp.headers, http::header::CONTENT_TYPE);
                head_etag = header_string(&resp.headers, http::header::ETAG);
                head_last_modified = header_string(&resp.headers, http::header::LAST_MODIFIED);
                head_display_filename = parse_content_disposition_filename(&resp.headers);
            } else if matches!(
                resp.status,
                StatusCode::UNAUTHORIZED
                    | StatusCode::FORBIDDEN
                    | StatusCode::NOT_FOUND
                    | StatusCode::GONE
            ) {
                return Err(StreamError::HttpStatus {
                    status: resp.status.as_u16(),
                    reason: resp
                        .status
                        .canonical_reason()
                        .unwrap_or("error")
                        .to_string(),
                });
            }
        }
        Err(e @ StreamError::SsrfBlocked(_))
        | Err(e @ StreamError::UnsupportedScheme(_))
        | Err(e @ StreamError::InvalidUrl(_))
        | Err(e @ StreamError::TooManyRedirects(_))
        | Err(e @ StreamError::Tls(_))
        | Err(e @ StreamError::Cancelled) => return Err(e),
        Err(_) => {}
    }

    let mut attempt: u32 = 0;
    let range_resp = loop {
        if *cancel_rx.borrow() {
            return Err(StreamError::Cancelled);
        }
        let res = transport
            .execute_with_redirects(
                Method::GET,
                &effective_url,
                Some("bytes=0-0"),
                None,
                custom_headers,
                allow_sensitive,
                true,
                metrics,
                cancel_rx,
            )
            .await;

        match res {
            Ok(resp) if matches!(resp.status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504) => {
                if attempt >= retry_policy.max_attempts {
                    break resp;
                }
                let retry_after = resp
                    .headers
                    .get(http::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok());
                metrics.inc_retry();
                let delay = retry_policy.delay_for_attempt(attempt, retry_after);
                attempt = attempt.saturating_add(1);
                let mut cancel_watch = cancel_rx.clone();
                tokio::select! {
                    _ = tokio::time::sleep(delay) => {}
                    _ = cancel_watch.changed() => return Err(StreamError::Cancelled),
                }
            }
            Ok(resp) => break resp,
            Err(err) if err.is_retryable() && attempt < retry_policy.max_attempts => {
                metrics.inc_retry();
                let delay = retry_policy.delay_for_attempt(attempt, None);
                attempt = attempt.saturating_add(1);
                let mut cancel_watch = cancel_rx.clone();
                tokio::select! {
                    _ = tokio::time::sleep(delay) => {}
                    _ = cancel_watch.changed() => return Err(StreamError::Cancelled),
                }
            }
            Err(err) => return Err(err),
        }
    };

    effective_url = range_resp.final_url.clone();
    allow_sensitive &= same_origin(url, &effective_url);

    if range_resp.status == StatusCode::PARTIAL_CONTENT {
        let cr_str =
            header_string(&range_resp.headers, http::header::CONTENT_RANGE).ok_or_else(|| {
                StreamError::MalformedContentRange("missing Content-Range on 206".to_string())
            })?;
        let parsed_cr = ContentRange::parse(&cr_str)?;
        let (start, end, total) = match parsed_cr {
            ContentRange::Satisfied { start, end, total } => (start, end, total),
            ContentRange::Unsatisfied { .. } => {
                return Err(StreamError::MalformedContentRange(
                    "unsatisfied range on 206".to_string(),
                ));
            }
        };
        if start != 0 || end != 0 || range_resp.body.len() != 1 {
            return Err(StreamError::MalformedContentRange(
                "206 probe payload does not match bytes=0-0".to_string(),
            ));
        }

        let content_length = total.or(head_content_length);
        let content_type =
            header_string(&range_resp.headers, http::header::CONTENT_TYPE).or(head_content_type);
        let etag = header_string(&range_resp.headers, http::header::ETAG).or(head_etag);
        let last_modified =
            header_string(&range_resp.headers, http::header::LAST_MODIFIED).or(head_last_modified);

        return Ok(ResourceMetadata {
            final_url_redacted: crate::url_policy::redact_url(&effective_url),
            content_length,
            content_type,
            accept_ranges_bytes: true,
            range_verified: true,
            is_seekable: content_length.is_some(),
            etag,
            last_modified,
            container_format: None,
            duration_seconds: None,
            video_codec: None,
            audio_codec: None,
            video_width: None,
            video_height: None,
            movie_title: None,
            display_filename: parse_content_disposition_filename(&range_resp.headers)
                .or(head_display_filename.clone()),
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            final_url: effective_url,
            allow_sensitive_headers: allow_sensitive,
        });
    }

    if range_resp.status == StatusCode::OK {
        let content_length = parse_content_length(&range_resp.headers).or(head_content_length);
        let content_type =
            header_string(&range_resp.headers, http::header::CONTENT_TYPE).or(head_content_type);
        let etag = header_string(&range_resp.headers, http::header::ETAG).or(head_etag);
        let last_modified =
            header_string(&range_resp.headers, http::header::LAST_MODIFIED).or(head_last_modified);

        return Ok(ResourceMetadata {
            final_url_redacted: crate::url_policy::redact_url(&effective_url),
            content_length,
            content_type,
            accept_ranges_bytes: false,
            range_verified: false,
            is_seekable: false,
            etag,
            last_modified,
            container_format: None,
            duration_seconds: None,
            video_codec: None,
            audio_codec: None,
            video_width: None,
            video_height: None,
            movie_title: None,
            display_filename: parse_content_disposition_filename(&range_resp.headers)
                .or(head_display_filename.clone()),
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            final_url: effective_url,
            allow_sensitive_headers: allow_sensitive,
        });
    }

    if range_resp.status == StatusCode::RANGE_NOT_SATISFIABLE {
        if head_content_length == Some(0) {
            return Ok(ResourceMetadata {
                final_url_redacted: crate::url_policy::redact_url(&effective_url),
                content_length: Some(0),
                content_type: head_content_type,
                accept_ranges_bytes: accepts_byte_ranges(&range_resp.headers),
                range_verified: true,
                is_seekable: false,
                etag: head_etag,
                last_modified: head_last_modified,
                container_format: None,
                duration_seconds: None,
                video_codec: None,
                audio_codec: None,
                video_width: None,
                video_height: None,
                movie_title: None,
                display_filename: None,
                audio_tracks: Vec::new(),
                subtitle_tracks: Vec::new(),
                final_url: effective_url,
                allow_sensitive_headers: allow_sensitive,
            });
        }
        return Err(StreamError::RangeNotSatisfiable);
    }

    if matches!(
        range_resp.status,
        StatusCode::BAD_REQUEST | StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED
    ) {
        if head_ok && head_accept_ranges_none {
            return Ok(ResourceMetadata {
                final_url_redacted: crate::url_policy::redact_url(&effective_url),
                content_length: head_content_length,
                content_type: head_content_type,
                accept_ranges_bytes: false,
                range_verified: false,
                is_seekable: false,
                etag: head_etag,
                last_modified: head_last_modified,
                container_format: None,
                duration_seconds: None,
                video_codec: None,
                audio_codec: None,
                video_width: None,
                video_height: None,
                movie_title: None,
                display_filename: head_display_filename.clone(),
                audio_tracks: Vec::new(),
                subtitle_tracks: Vec::new(),
                final_url: effective_url,
                allow_sensitive_headers: allow_sensitive,
            });
        }
        if let Ok(plain_resp) = transport
            .open_stream_with_redirects(
                &effective_url,
                None,
                custom_headers,
                allow_sensitive,
                metrics,
                cancel_rx,
            )
            .await
        {
            if plain_resp.status == StatusCode::OK {
                let plain_url = plain_resp.final_url.clone();
                let plain_allow = allow_sensitive && same_origin(url, &plain_url);
                let content_length =
                    parse_content_length(&plain_resp.headers).or(head_content_length);
                let content_type = header_string(&plain_resp.headers, http::header::CONTENT_TYPE)
                    .or(head_content_type);
                let etag = header_string(&plain_resp.headers, http::header::ETAG).or(head_etag);
                let last_modified = header_string(&plain_resp.headers, http::header::LAST_MODIFIED)
                    .or(head_last_modified);
                let disp_name = parse_content_disposition_filename(&plain_resp.headers)
                    .or(head_display_filename.clone());
                return Ok(ResourceMetadata {
                    final_url_redacted: crate::url_policy::redact_url(&plain_url),
                    content_length,
                    content_type,
                    accept_ranges_bytes: false,
                    range_verified: false,
                    is_seekable: false,
                    etag,
                    last_modified,
                    container_format: None,
                    duration_seconds: None,
                    video_codec: None,
                    audio_codec: None,
                    video_width: None,
                    video_height: None,
                    movie_title: None,
                    display_filename: disp_name,
                    audio_tracks: Vec::new(),
                    subtitle_tracks: Vec::new(),
                    final_url: plain_url,
                    allow_sensitive_headers: plain_allow,
                });
            }
        }
    }

    Err(StreamError::HttpStatus {
        status: range_resp.status.as_u16(),
        reason: range_resp
            .status
            .canonical_reason()
            .unwrap_or("probe failed")
            .to_string(),
    })
}

pub fn parse_content_length(headers: &http::HeaderMap) -> Option<u64> {
    let val = headers.get(http::header::CONTENT_LENGTH)?;
    let s = val.to_str().ok()?.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

pub fn header_string(headers: &http::HeaderMap, name: http::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn parse_content_disposition_filename(headers: &http::HeaderMap) -> Option<String> {
    let raw = header_string(headers, http::header::CONTENT_DISPOSITION)?;
    for part in raw.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed.strip_prefix("filename*=") {
            let val = rest
                .split("''")
                .nth(1)
                .unwrap_or(rest)
                .trim()
                .trim_matches('"');
            let clean = val.replace("%20", " ").replace("%2B", "+");
            if !clean.is_empty() {
                return Some(clean);
            }
        } else if let Some(rest) = trimmed.strip_prefix("filename=") {
            let val = rest.trim().trim_matches('"');
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn accepts_byte_ranges(headers: &http::HeaderMap) -> bool {
    headers
        .get(http::header::ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("bytes"))
        })
        .unwrap_or(false)
}

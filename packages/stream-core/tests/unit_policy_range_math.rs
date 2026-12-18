use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use bytes::Bytes;
use stream_core::buffer::BoundedChunkCache;
use stream_core::error::StreamError;
use stream_core::metrics::{avg_bitrate_mbps, avg_throughput_mb_s};
use stream_core::range::{ByteRange, ContentRange, parse_http_range_header};
use stream_core::url_policy::{
    is_forbidden_ip, redact_bridge_path, redact_url, same_origin, validate_url,
};

#[test]
fn url_validation_allows_http_and_https_and_rejects_unsafe_schemes() {
    assert!(validate_url("https://cdn.example.com/movie.mkv").is_ok());
    assert!(validate_url("http://cdn.example.com:8080/movie.mkv?sig=abc").is_ok());

    assert!(matches!(
        validate_url("file:///C:/Windows/win.ini"),
        Err(StreamError::UnsupportedScheme(_))
    ));
    assert!(matches!(
        validate_url("ftp://example.com/a.mkv"),
        Err(StreamError::UnsupportedScheme(_))
    ));
    assert!(matches!(
        validate_url("javascript:alert(1)"),
        Err(StreamError::UnsupportedScheme(_))
    ));
    assert!(validate_url("https://example.com/bad url.mkv").is_err());
    assert!(validate_url("").is_err());
}

#[test]
fn ssrf_blocks_loopback_private_link_local_multicast_and_mapped_ipv6() {
    let blocked: Vec<IpAddr> = vec![
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
        IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
        IpAddr::V4(Ipv4Addr::new(172, 16, 5, 4)),
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
        IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)),
        IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1)),
        IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
        IpAddr::V4(Ipv4Addr::new(224, 0, 0, 1)),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V6("fe80::1".parse().expect("valid ipv6")),
        IpAddr::V6("fc00::1".parse().expect("valid ipv6")),
        IpAddr::V6("::ffff:127.0.0.1".parse().expect("valid ipv6")),
        IpAddr::V6("::ffff:169.254.169.254".parse().expect("valid ipv6")),
    ];

    for ip in blocked {
        assert!(is_forbidden_ip(ip, false), "expected {ip} to be blocked");
    }

    let public_v4 = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34));
    let public_v6: IpAddr = "2606:2800:220:1:248:1893:25c8:1946".parse().expect("valid");
    assert!(!is_forbidden_ip(public_v4, false));
    assert!(!is_forbidden_ip(public_v6, false));
}

#[test]
fn redaction_strips_credentials_queries_fragments_and_bridge_tokens() {
    let u = validate_url("https://alice:s3cr3t@cdn.example.com/a.mkv?token=xyz#frag")
        .expect("valid url");
    let redacted = redact_url(&u);
    assert!(!redacted.contains("alice"));
    assert!(!redacted.contains("s3cr3t"));
    assert!(!redacted.contains("xyz"));
    assert!(!redacted.contains("frag"));
    assert!(redacted.contains("REDACTED"));

    assert_eq!(
        redact_bridge_path("/s/deadbeef0123/movie.mkv"),
        "/s/<REDACTED>/movie.mkv"
    );
}

#[test]
fn same_origin_checks_scheme_host_and_default_port() {
    let a = validate_url("https://CDN.Example.com/one").expect("ok");
    let b = validate_url("https://cdn.example.com:443/two").expect("ok");
    let c = validate_url("https://cdn.example.com:8443/two").expect("ok");
    let d = validate_url("http://cdn.example.com/two").expect("ok");

    assert!(same_origin(&a, &b));
    assert!(!same_origin(&a, &c));
    assert!(!same_origin(&a, &d));
}

#[test]
fn content_range_and_http_range_handle_64_bit_large_files() {
    let total_150gb: u64 = 150_000_000_000;
    let parsed = ContentRange::parse("bytes 120000000000-120000524287/150000000000")
        .expect("valid 64-bit Content-Range");
    assert_eq!(
        parsed,
        ContentRange::Satisfied {
            start: 120_000_000_000,
            end: 120_000_524_287,
            total: Some(total_150gb),
        }
    );

    assert!(ContentRange::parse("bytes 10-5/100").is_err());
    assert!(ContentRange::parse("bytes 0-100/100").is_err());
    assert!(ContentRange::parse("items 0-5/10").is_err());

    let open_end = parse_http_range_header("bytes=149999999000-", Some(total_150gb))
        .expect("valid")
        .expect("some");
    assert_eq!(
        open_end,
        ByteRange {
            start: 149_999_999_000,
            end: 149_999_999_999
        }
    );

    let suffix = parse_http_range_header("bytes=-1000", Some(total_150gb))
        .expect("valid")
        .expect("some");
    assert_eq!(
        suffix,
        ByteRange {
            start: 149_999_999_000,
            end: 149_999_999_999
        }
    );

    assert!(matches!(
        parse_http_range_header("bytes=150000000000-", Some(total_150gb)),
        Err(StreamError::RangeNotSatisfiable)
    ));
}

#[test]
fn bounded_chunk_cache_evicts_lru_within_byte_limit() {
    let chunk = 64 * 1024u64;
    let mut cache = BoundedChunkCache::new(chunk, chunk * 2);
    cache.insert_chunk(0, Bytes::from(vec![1u8; chunk as usize]));
    cache.insert_chunk(1, Bytes::from(vec![2u8; chunk as usize]));
    assert!(cache.get_chunk(0).is_some());
    cache.insert_chunk(2, Bytes::from(vec![3u8; chunk as usize]));

    assert!(cache.current_bytes() <= chunk * 2);
    assert!(cache.contains_chunk(0));
    assert!(!cache.contains_chunk(1));
    assert!(cache.contains_chunk(2));
}

#[test]
fn throughput_math_matches_decimal_standard() {
    let t_2h = 7200u64;
    let mbps_120 = avg_bitrate_mbps(120_000_000_000, t_2h).expect("non-zero");
    let mbs_120 = avg_throughput_mb_s(120_000_000_000, t_2h).expect("non-zero");
    assert!((mbps_120 - 133.3333333).abs() < 0.01);
    assert!((mbs_120 - 16.6666666).abs() < 0.01);
    assert!(avg_bitrate_mbps(5_000_000_000, 0).is_none());
}

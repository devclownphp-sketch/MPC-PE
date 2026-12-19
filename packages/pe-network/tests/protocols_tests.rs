use pe_network::{
    NetworkScheme, RouteBackend, classify_network_url, parse_ftp_list_line, parse_srt_params,
    smb_url_to_unc,
};

#[test]
fn smb_rtsp_srt_ftp_sftp_classify_and_redact_credentials() {
    let smb = classify_network_url("smb://nas.local/Movies/My%20Film.mkv");
    assert_eq!(smb.scheme, NetworkScheme::Smb);
    assert_eq!(smb.backend, RouteBackend::NativeWindowsUnc);
    assert_eq!(
        smb.unc_target.as_deref(),
        Some("\\\\nas.local\\Movies\\My Film.mkv")
    );
    assert_eq!(
        smb_url_to_unc("smb://nas.local/Movies/../../Windows/System32"),
        None
    );

    let rtsp = classify_network_url("rtsp://admin:supersecret@192.168.1.20:554/live/ch1");
    assert_eq!(rtsp.scheme, NetworkScheme::Rtsp);
    assert_eq!(rtsp.backend, RouteBackend::NativeDirectShowLive);
    assert!(rtsp.is_live_stream);
    assert!(rtsp.has_embedded_credentials);
    assert!(!rtsp.redacted_display.contains("supersecret"));
    assert!(!rtsp.redacted_display.contains("admin"));

    let srt = classify_network_url(
        "srt://live.example.com:9000?mode=caller&latency=120&passphrase=hidden",
    );
    assert_eq!(srt.scheme, NetworkScheme::Srt);
    assert!(srt.is_live_stream);
    assert!(!srt.redacted_display.contains("hidden"));
    let srt_p =
        parse_srt_params("srt://live.example.com:9000?mode=caller&latency=120&passphrase=hidden")
            .unwrap();
    assert_eq!(srt_p.mode, "caller");
    assert_eq!(srt_p.latency_ms, Some(120));
    assert!(srt_p.encrypted_passphrase_set);

    let sftp = classify_network_url("sftp://user:pw123@files.home/media/ep01.mkv");
    assert_eq!(sftp.scheme, NetworkScheme::Sftp);
    assert!(!sftp.redacted_display.contains("pw123"));

    let bad = classify_network_url("javascript:alert(1)");
    assert_eq!(bad.scheme, NetworkScheme::Unsupported);
    assert_eq!(bad.backend, RouteBackend::Unsupported);
}

#[test]
fn ftp_unix_and_dos_list_parsers_work() {
    let u = parse_ftp_list_line(
        "ftp://nas.local/Movies",
        "-rw-r--r-- 1 media staff 1234567890 Dec 19 14:30 Big Movie 4K.mkv",
    )
    .unwrap();
    assert!(!u.is_dir);
    assert_eq!(u.size_bytes, Some(1_234_567_890));
    assert_eq!(u.name, "Big Movie 4K.mkv");

    let d = parse_ftp_list_line(
        "ftp://nas.local/",
        "12-19-26  04:00PM       <DIR>          Anime",
    )
    .unwrap();
    assert!(d.is_dir);
    assert_eq!(d.name, "Anime");
}

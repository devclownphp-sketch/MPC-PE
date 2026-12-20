use pe_ipc::{
    IPC_TOKEN_HEX_LEN, IpcAuthToken, IpcCommand, IpcPlayerStatus, IpcRequest, IpcResponse,
    MAX_IPC_LINE_BYTES, parse_and_auth_request,
};

#[test]
fn token_generation_and_redacted_debug() {
    let t1 = IpcAuthToken::generate().expect("generate token 1");
    let t2 = IpcAuthToken::generate().expect("generate token 2");

    assert_eq!(t1.as_str().len(), IPC_TOKEN_HEX_LEN);
    assert!(
        t1.as_str()
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_ne!(t1.as_str(), t2.as_str());
    assert!(t1.verify(t1.as_str()));
    assert!(!t1.verify(t2.as_str()));

    let dbg = format!("{t1:?}");
    assert_eq!(dbg, "IpcAuthToken([REDACTED])");
    assert!(!dbg.contains(t1.as_str()));
}

#[test]
fn token_from_hex_and_constant_time_verify() {
    let upper = "0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF";
    let lower = upper.to_ascii_lowercase();
    let token = IpcAuthToken::from_hex(upper).expect("valid hex token");

    assert_eq!(token.as_str(), lower);
    assert!(token.verify(&lower));
    assert!(!token.verify(upper));
    assert!(!token.verify(""));
    assert!(!token.verify(&lower[..lower.len() - 1]));
    assert!(!token.verify(&format!("{lower}0")));

    let mut flipped = lower.into_bytes();
    flipped[IPC_TOKEN_HEX_LEN - 1] = b'0';
    let flipped_str = String::from_utf8(flipped).expect("utf8");
    assert!(!token.verify(&flipped_str));

    assert!(IpcAuthToken::from_hex("short").is_err());
    assert!(IpcAuthToken::from_hex(&"g".repeat(IPC_TOKEN_HEX_LEN)).is_err());
}

#[test]
fn parses_and_authenticates_all_commands() {
    let token = IpcAuthToken::generate().expect("token");
    let commands = vec![
        IpcCommand::Ping,
        IpcCommand::GetStatus,
        IpcCommand::Play,
        IpcCommand::Pause,
        IpcCommand::TogglePause,
        IpcCommand::Stop,
        IpcCommand::SeekMs { position_ms: 45000 },
        IpcCommand::SeekRelativeMs { delta_ms: -5000 },
        IpcCommand::SetVolume { percent: 85 },
        IpcCommand::NextItem,
        IpcCommand::PrevItem,
        IpcCommand::SetTheme { mode: 2 },
    ];

    for (idx, cmd) in commands.into_iter().enumerate() {
        let req = IpcRequest {
            id: idx as u64 + 1,
            token: token.as_str().to_string(),
            command: cmd,
        };
        let line = format!("{}\r\n", serde_json::to_string(&req).expect("serialize"));
        let parsed = parse_and_auth_request(&line, &token).expect("valid request");
        assert_eq!(parsed, req);
    }
}

#[test]
fn rejects_oversized_and_malformed_lines() {
    let token = IpcAuthToken::generate().expect("token");
    let req = IpcRequest {
        id: 9,
        token: token.as_str().to_string(),
        command: IpcCommand::Ping,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    assert!(json.len() < MAX_IPC_LINE_BYTES);

    let exact_cap = format!("{json}{}", " ".repeat(MAX_IPC_LINE_BYTES - json.len()));
    assert_eq!(exact_cap.len(), MAX_IPC_LINE_BYTES);
    assert!(parse_and_auth_request(&exact_cap, &token).is_ok());

    let over_cap = format!("{exact_cap} ");
    assert_eq!(over_cap.len(), MAX_IPC_LINE_BYTES + 1);
    let err = parse_and_auth_request(&over_cap, &token).expect_err("must reject > 16 KiB");
    assert!(!err.ok);
    assert!(err.error.as_deref().is_some_and(|m| m.contains("16 KiB")));

    let empty_err = parse_and_auth_request("   \r\n", &token).expect_err("empty");
    assert!(!empty_err.ok);

    let bad_json = parse_and_auth_request("{not valid json", &token).expect_err("bad json");
    assert!(!bad_json.ok);

    let multiline = format!(
        "{{\"id\":1,\n\"token\":\"{}\",\"command\":\"Ping\"}}",
        token.as_str()
    );
    let ml_err = parse_and_auth_request(&multiline, &token).expect_err("multiline");
    assert!(!ml_err.ok);
}

#[test]
fn rejects_missing_and_invalid_tokens_preserving_id() {
    let token = IpcAuthToken::generate().expect("token");
    let other = IpcAuthToken::generate().expect("other token");

    let missing = r#"{"id":42,"command":"Ping"}"#;
    let err_missing = parse_and_auth_request(missing, &token).expect_err("missing token");
    assert_eq!(err_missing.id, 42);
    assert!(!err_missing.ok);
    assert!(
        err_missing
            .error
            .as_deref()
            .is_some_and(|m| m.contains("missing IPC token"))
    );

    let empty_tok = r#"{"id":43,"token":"","command":"Play"}"#;
    let err_empty = parse_and_auth_request(empty_tok, &token).expect_err("empty token");
    assert_eq!(err_empty.id, 43);
    assert!(!err_empty.ok);

    let wrong = format!(
        r#"{{"id":44,"token":"{}","command":"UnknownFutureCommand"}}"#,
        other.as_str()
    );
    let err_wrong = parse_and_auth_request(&wrong, &token).expect_err("wrong token");
    assert_eq!(err_wrong.id, 44);
    assert!(!err_wrong.ok);
    assert!(
        err_wrong
            .error
            .as_deref()
            .is_some_and(|m| m.contains("invalid IPC token"))
    );

    let bad_cmd = format!(
        r#"{{"id":45,"token":"{}","command":"UnknownFutureCommand"}}"#,
        token.as_str()
    );
    let err_cmd = parse_and_auth_request(&bad_cmd, &token).expect_err("unknown cmd");
    assert_eq!(err_cmd.id, 45);
    assert!(!err_cmd.ok);

    let missing_id = format!(r#"{{"token":"{}","command":"Ping"}}"#, token.as_str());
    let err_id = parse_and_auth_request(&missing_id, &token).expect_err("missing id");
    assert!(!err_id.ok);
}

#[test]
fn response_constructors_round_trip() {
    let status = IpcPlayerStatus {
        version: "1.9.3.1.2".to_string(),
        playing: true,
        paused: false,
        position_ms: 12_500,
        duration_ms: 90_000,
        volume: 75,
        title: "Episode 01".to_string(),
    };

    for resp in [
        IpcResponse::ok(1),
        IpcResponse::ok_status(2, status),
        IpcResponse::error(3, "failed"),
    ] {
        let json = serde_json::to_string(&resp).expect("serialize");
        let back: IpcResponse = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, resp);
    }
}

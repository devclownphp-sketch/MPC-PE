use pe_shm_bridge::{
    DEFAULT_SHM_SLAB_BYTES, InMemoryShmChannel, SHM_HEADER_BYTES, ShmError, ShmHeader,
    extract_stream_token_from_loopback_url, run_synthetic_shm_benchmark, shm_names_for_token,
};

#[test]
fn shm_header_round_trip_and_token_validation() {
    let mut raw = vec![0u8; SHM_HEADER_BYTES];
    let hdr = ShmHeader::new(69_700_000_000, DEFAULT_SHM_SLAB_BYTES, true);
    hdr.encode_into(&mut raw).unwrap();
    let decoded = ShmHeader::decode_from(&raw).unwrap();
    assert_eq!(decoded.total_size, 69_700_000_000);
    assert_eq!(decoded.slab_capacity as usize, DEFAULT_SHM_SLAB_BYTES);

    raw[0] = b'X';
    assert_eq!(ShmHeader::decode_from(&raw), Err(ShmError::InvalidMagic));

    let tok = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let names = shm_names_for_token(tok).unwrap();
    assert!(
        names
            .mapping
            .starts_with("Local\\MPCPE_SHM_0123456789abcdef")
    );
    assert!(names.req_event.ends_with("_REQ"));
    assert!(names.ack_event.ends_with("_ACK"));

    assert_eq!(shm_names_for_token("../evil"), Err(ShmError::InvalidToken));

    let url = format!("http://127.0.0.1:54321/s/{tok}/Movie.4K.mkv");
    assert_eq!(
        extract_stream_token_from_loopback_url(&url).as_deref(),
        Some(tok)
    );
    assert_eq!(
        extract_stream_token_from_loopback_url(&format!("http://192.168.1.5:8080/s/{tok}/a.mkv")),
        None
    );
}

#[test]
fn shm_window_hits_and_sub_millisecond_benchmark() {
    let mut chan = InMemoryShmChannel::new(100 * 1024 * 1024 * 1024, 256 * 1024, true);
    let mut buf = vec![0u8; 64 * 1024];
    let mut provider_calls = 0usize;

    let (n1, hit1) = chan
        .read_with_provider(0, &mut buf, |off, out| {
            provider_calls += 1;
            out.fill(((off >> 16) as u8).wrapping_add(7));
            Ok(out.len())
        })
        .unwrap();
    assert_eq!(n1, 64 * 1024);
    assert!(!hit1);
    assert_eq!(provider_calls, 1);

    let (n2, hit2) = chan
        .read_with_provider(64 * 1024, &mut buf, |_off, out| {
            provider_calls += 1;
            out.fill(99);
            Ok(out.len())
        })
        .unwrap();
    assert_eq!(n2, 64 * 1024);
    assert!(hit2);
    assert_eq!(provider_calls, 1);

    let bench = run_synthetic_shm_benchmark(512, 64 * 1024);
    assert_eq!(bench.iterations, 512);
    assert!(bench.window_hits > 450);
    assert!(bench.avg_read_micros < 500.0);
    assert!(bench.throughput_mbps > 500.0);

    chan.mark_closed();
    assert!(
        chan.read_with_provider(0, &mut buf, |_o, _d| Ok(0))
            .is_err()
    );
}

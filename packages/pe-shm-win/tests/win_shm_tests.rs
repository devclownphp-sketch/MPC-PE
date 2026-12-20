#[cfg(windows)]
#[test]
fn real_win32_named_shared_memory_round_trip_and_speed() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Instant;

    use pe_shm_bridge::DEFAULT_SHM_SLAB_BYTES;
    use pe_shm_win::{WinShmClient, WinShmServer};

    let pid = std::process::id();
    let token = format!("{pid:08x}a1b2c3d4e5f60718293a4b5c6d7e8f90");
    let logical_size: u64 = 120 * 1024 * 1024 * 1024;
    let mut server =
        WinShmServer::create(&token, logical_size, DEFAULT_SHM_SLAB_BYTES, true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let done_srv = Arc::clone(&done);

    let srv_thread = thread::spawn(move || {
        while !done_srv.load(Ordering::Relaxed) {
            match server.serve_next(50, |off, out| {
                let seed = ((off >> 12) & 0xFF) as u8;
                out.fill(seed ^ 0x5A);
                Ok(out.len())
            }) {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });

    let mut client = WinShmClient::open(&token).unwrap();
    assert_eq!(client.total_size(), logical_size);

    let mut dst = vec![0u8; 64 * 1024];
    let started = Instant::now();
    let (n1, hit1) = client.read_at(0, &mut dst, 2000).unwrap();
    assert_eq!(n1, 64 * 1024);
    assert!(!hit1);
    assert_eq!(dst[0], 0x5A);

    let mut hit_count = 0usize;
    for i in 1..64u64 {
        let (n, hit) = client.read_at(i * 64 * 1024, &mut dst, 2000).unwrap();
        assert_eq!(n, 64 * 1024);
        if hit {
            hit_count += 1;
        }
    }
    let elapsed_us = started.elapsed().as_micros();
    assert!(hit_count >= 60);
    assert!(elapsed_us < 100_000);

    let deep_off = 96 * 1024 * 1024 * 1024u64;
    let (n_deep, hit_deep) = client.read_at(deep_off, &mut dst, 2000).unwrap();
    assert_eq!(n_deep, 64 * 1024);
    assert!(!hit_deep);
    assert_eq!(dst[0], (((deep_off >> 12) & 0xFF) as u8) ^ 0x5A);

    done.store(true, Ordering::Relaxed);
    drop(client);
    srv_thread.join().unwrap();
}

#[cfg(windows)]
#[test]
fn real_win32_shm_handles_partial_slab_fills_across_multi_chunk_reads() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use pe_shm_bridge::DEFAULT_SHM_SLAB_BYTES;
    use pe_shm_win::{WinShmClient, WinShmServer};

    let pid = std::process::id();
    let token = format!("{pid:08x}f0e1d2c3b4a5968778695a4b3c2d1e0f");
    let logical_size: u64 = 10 * 1024 * 1024;
    let mut server =
        WinShmServer::create(&token, logical_size, DEFAULT_SHM_SLAB_BYTES, true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let done_srv = Arc::clone(&done);

    let srv_thread = thread::spawn(move || {
        while !done_srv.load(Ordering::Relaxed) {
            match server.serve_next(50, |off, out| {
                let take = out.len().min(256 * 1024);
                for (i, b) in out[..take].iter_mut().enumerate() {
                    *b = (((off + i as u64) >> 10) & 0xFF) as u8;
                }
                Ok(take)
            }) {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });

    let mut client = WinShmClient::open(&token).unwrap();
    let mut dst = vec![0u8; 768 * 1024];
    let (n, hit) = client.read_at(1024 * 1024, &mut dst, 3000).unwrap();
    assert_eq!(n, 768 * 1024);
    assert!(!hit);
    assert_eq!(dst[0], ((1024u64 * 1024) >> 10) as u8);
    assert_eq!(
        dst[512 * 1024],
        (((1024u64 * 1024 + 512 * 1024) >> 10) & 0xFF) as u8
    );

    done.store(true, Ordering::Relaxed);
    drop(client);
    srv_thread.join().unwrap();
}

#[cfg(windows)]
#[test]
fn stop_signal_is_safe_after_server_already_dropped() {
    use pe_shm_bridge::DEFAULT_SHM_SLAB_BYTES;
    use pe_shm_win::WinShmServer;

    let token = format!("{:032x}", std::process::id() as u128 + 0x5555_6666_7777);
    let server = WinShmServer::create(&token, 4 * 1024 * 1024, DEFAULT_SHM_SLAB_BYTES, true)
        .expect("create server");
    let stop_sig = server.stop_handle();
    drop(server);
    stop_sig.signal_stop();
    stop_sig.signal_stop();
}

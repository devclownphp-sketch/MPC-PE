# MPC-PE (Pink Edition) — Core Architecture & Integration Reference (`@code_ec`)

**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Repository:** [https://github.com/devclownphp-sketch/MPC-PE](https://github.com/devclownphp-sketch/MPC-PE)  
**Active Beta Release:** `1.9.3.1.9-beta` (`11` Rust crates · `60` `.rs` files · `523,941` B · `60/60` tests · `pe_ffi.dll` `16` C-ABI exports)  
**Base Player Attribution:** Upstream **MPC-BE (`1.9.3`)** and **MPC Video Renderer (`0.11.1`)** belong strictly to their original open-source creators (GPLv3). This document covers the custom **MPC-PE (Pink Edition)** Rust crates (`pe-types`, `pe-settings`, `pe-audiotools`, `pe-subtitles`, `pe-hls`, `pe-demux-mkv`, `pe-demux-mp4`, `pe-demux-mpeg`, `pe-demux-avi`, `pe-ffi`, and `stream-core`), player integration, updater, security model, and portable setup built by `@code_ec`.

---

## 1. Module & Language Breakdown (`packages/stream-core/`)

`stream-core.exe` (`#![forbid(unsafe_code)]`, Rust 2024 edition) runs as an isolated worker process launched by `mpc-be64.exe` over anonymous `stdin`/`stdout` pipes:

| Module (`src/`) | Lines | Responsibility |
|---|---:|---|
| `session.rs` | 1,436 | `StreamSession`, adaptive chunk sizing (`1–2 MB`), parallel `6–12` chunk workers, `10s–100s` hot-start (`compute_hot_start_chunks`), sequential `200 OK` feeder (`read_sequential_bridge_range`), behind-playhead eviction (`<= 3,200 MiB` RAM cap) |
| `container_probe.rs` | 960 | Pure-Rust bounded header parser for MKV/WebM (EBML, SegmentInfo Title/Duration, Tracks), MP4/MOV (`moov` head/tail), AVI, WAV, FLAC, Ogg, MPEG-TS |
| `transport.rs` | 770 | `rustls` TLS (`webpki-roots`), ALPN `http/1.1`, IPv4-first connect fallback, Keep-Alive connection pool (`<= 8` idle conns/host, `45s` TTL), `60s` validated DNS cache, Chrome `User-Agent` default, `open_stream_with_redirects` |
| `bridge.rs` | 732 | Loopback `127.0.0.1:0` HTTP/1.1 server: `HEAD`, `GET`, `206` Range, sequential `200 OK` (`Accept-Ranges: none`, `416` on out-of-window tail seeks), `/control/status`, `/control/throttle?bps=`, `/control/stop` |
| `probe.rs` | 417 | `HEAD` + `GET Range: bytes=0-0` + plain `200 OK` fallback on `400`/`405`/`501`, `Content-Disposition` filename extraction |
| `main.rs` | 244 | Single-line JSON stdin handshake, stdout bridge response, detached `std::thread` stdin-EOF monitor for `< 5 ms` clean shutdown on `/control/stop` |
| `metrics.rs` | 230 | Atomic RX/TX throughput counters, TCP ping RTT, `ahead_bytes`, `buffered_bytes`, cancellable token-bucket `throttle_rx` |
| `range.rs` | 182 | Strict 64-bit HTTP `Range` / `Content-Range` parser and validation (`> 150 GB` safe) |
| `buffer.rs` | 149 | `BoundedChunkCache` LRU cache with chunk pinning (chunk `0` + tail `moov`/`Cues` or chunks `0..=3` for sequential mode) and `evict_past_window` |
| `url_policy.rs` | 143 | `http`/`https` validation, SSRF IPv4/IPv6/loopback/metadata blocking, cross-origin credential stripping (`same_origin`), URL token redaction |
| `logger.rs` | 95 | Thread-safe size-rotated diagnostic log writer (`logs/mpc-be-stream.log`) |
| `error.rs` | 75 | Typed error enum (`StreamError`) with retry classification |
| `retry.rs` | 45 | Exponential backoff + `Retry-After` honoring for `408`/`429`/`5xx` |
| `lib.rs` | 14 | Public crate exports |

---

## 2. Launch IPC & Authenticated Control API

Secrets (`Authorization`, `Cookie`, custom headers, signed query tokens) are **never** passed on command-line arguments:

1. **Stdin Request (1 JSON line):**
   ```json
   {
     "url": "https://example.com/movie-remux.mkv",
     "headers": [{ "name": "Authorization", "value": "Bearer ..." }],
     "allow_local_targets": false,
     "max_buffer_bytes": 3355443200,
     "max_rx_bytes_per_sec": 0,
     "hot_start_min_secs": 10,
     "hot_start_max_secs": 100,
     "filename_hint": "movie-remux.mkv"
   }
   ```
2. **Stdout Response (1 JSON line):** Returns `ok`, randomized 256-bit `bridge_url` (`http://127.0.0.1:<port>/s/<64-hex-token>/<safe_filename>`), `control_url`, `control_token`, and probed `metadata`.
3. **Loopback Guards:** Peer IP must be loopback, `Host` must match bound loopback port, non-empty `Origin` returns `403`, and tokens use constant-time compare (`ct_eq`).
4. **Control Endpoints (`X-Control-Token` header required):**
   - `GET /control/status` — Live metrics (`rx_bytes_per_sec`, `tx_bytes_per_sec`, `buffered_bytes`, `ahead_bytes`, `ping_ms`, `active_connections`, `retry_count`).
   - `POST /control/throttle?bps=<n>` — Live RX cap (`0` = unlimited) used when hot-loading a second stream alongside active playback (`S / 2` sharing).
   - `POST /control/stop` — Cancels upstream tasks, clears RAM cache, shuts down HTTP bridge cleanly.

---

## 3. Windows C++20 Player & Renderer Integration (`apps/windows/`)

- **`StreamClient.h/.cpp` (`818` lines):** Manages `stream-core.exe` child process pipes (`CREATE_NO_WINDOW`), 45s handshake, WinINet loopback `/control/status`, `/control/throttle` (`SetBandwidthLimit`), and `/control/stop`.
- **`StreamDlg.h/.cpp` (`1,369` lines):** Dark MFC `Open Network Media` dialog (`URL`, `Information`, `Advanced`, `Bar / HUD` tabs), debounced warm hot-start probe, bitrate/headroom calculator, `@code_ec` (`https://t.me/code_ec`) link, and `S / 2` dual-stream pacing (`ComputeDualStreamHalfRateBps`).
- **`PlayerFlyBar.h/.cpp` & `MainFrm.cpp`:** Right-aligned customizable telemetry strip (`DL`, `Fwd`, `Ping`, `UL`, `Buf`), synchronous seekbar repaint + `75 ms` keyboard seek coalescing (`TIMER_STREAM_SEEK_COALESCE`), `IsBridgeUrl` session ownership across `OpenMedia`, and zero MRU URL history persistence.
- **Bundled Video Renderers (`DSUtil.cpp`, `MPCVRAllocatorPresenter.cpp`, `FGManager.cpp`, `MainFrm.cpp`):**
  - Ships official **MPC Video Renderer (`MpcVideoRenderer64.ax` `0.11.1`)** loaded directly in-process via `LoadLibraryW` + `DllGetClassObject` (portable without admin `regsvr32`) with per-user `HKCU` registration in Setup.
  - Automatic fallback chain across **`MPC Video Renderer` -> `Enhanced Video Renderer (custom presenter)` -> `Enhanced Video Renderer`** if a driver rejects a renderer.
  - `FGManager.cpp` adds a `64 KB` loopback `Range` header probe and suppresses `ShoutcastSource` on bridged containers; `MatroskaSplitter.cpp` (`!m_pFile->IsURL()`) and `AviSplitter.cpp` skip full-file Cluster/AVI reindex stalls on streaming URLs without Cues.
- **Portable Installer (`apps/installer/setup_main.cpp`, `1,198` lines):** Packages `dist\windows-x64\` via LZMA2 ultra `.tar.xz` into `MPC-BE-Stream-Portable-Setup.exe` with Win32 Wizard UI, `HKCU\Environment\Path`, `--shortcuts`, per-user Open With registration, and `--uninstall`.

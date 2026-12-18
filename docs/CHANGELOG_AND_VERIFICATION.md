# Stream Core `1.9.3.1.1` Changelog & Verification Report (`@code_ec`)

**Version Scheme:** `1.9.3.1.1` (`1.9.3` = upstream MPC-BE base version; `.1.1` = custom `@code_ec` Stream Core version, targeting `x.x.x.2.5` for multi-platform parity)  
**Plugin Creator:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Target Platform:** **Windows x64** (`MPC-BE 1.9.3` host base; all original MPC-BE copyrights & GPLv3 credits remain reserved to the MPC-BE open-source authors).

---

## 1. Summary of `@code_ec` Plugin Development & Fixes

1. **Pure-Rust Streaming Core (`packages/stream-core/`):**
   - `#![forbid(unsafe_code)]`, `rustls` + `webpki-roots` TLS verification, ALPN `http/1.1` + IPv4-first connect fallback, SSRF IP blocking, cross-origin `Authorization`/`Cookie` stripping, `60s` validated DNS cache, HTTP/1.1 Keep-Alive connection pool (`<= 8`/host, `45s` TTL), and redacted `logs/mpc-be-stream.log`.
   - Parallel multi-worker `206` range streaming with upcoming-only bounded RAM buffering (`<= 3,200 MiB` cache / `<= 4 GB` total app footprint), immediate behind-playhead eviction, and pinned container header + tail `moov`/`Cues`.
   - Pure-Rust header/track probe (`Content-Disposition`, MKV Title/Audio/Subtitle tracks, MP4 head/tail `moov`, AVI, WAV, FLAC, Ogg, MPEG-TS).
2. **Sequential `200 OK` Links, `10s–100s` Hot-Start & Dual-Stream Half-Speed Pacing:**
   - Added single-connection sequential chunk feeder (`read_sequential_bridge_range` + byte staging + pinned opening chunks) serving `Accept-Ranges: none` (`video-downloads.googleusercontent.com` & direct `200 OK` servers), Chrome `User-Agent` default, `400`/`405`/`501` Range fallback to plain `200 OK`, and `< 5 ms` clean exit on `/control/stop`.
   - Added `10s` min – `100s` max idle hot-start pre-loading and `POST /control/throttle?bps=...` automatic half-speed (`S / 2`) sharing across active playback and newly loaded second links.
3. **Black-Screen Reindex Fix & Renderer Integration (`MPCVR` + `EVR`):**
   - Bundled official **MPC Video Renderer (`MpcVideoRenderer64.ax` `0.11.1`)** via portable in-process loading + per-user `HKCU` registration, alongside automatic **Enhanced Video Renderer (`EVR` / `EVR-CP`)** fallback in `OpenFile`.
   - Fixed black-screen startup stall on no-Cues MKV/AVI HTTP links (`MatroskaSplitter.cpp:2079` & `AviSplitter.cpp:233` skipping full-file Cluster/AVI reindex when `IsURL()`), preserved extensions in bridge filenames (`sanitize_filename`), bypassed `ShoutcastSource` / redundant `CheckConnect` probes on bridged streams, and added right-aligned customizable `Bar / HUD` telemetry (`DL`, `Fwd`, `Ping`, `UL`, `Buf`).
4. **Single Portable Win32 Installer (`install/MPC-BE-Stream-Portable-Setup.exe`):**
   - Consolidated distribution strictly to the ultra-compressed LZMA2 `.tar.xz` Win32 Portable Setup (`~14.2 MiB`), supporting interactive dark GUI wizard, `--silent --shortcuts --dir`, `HKCU\Environment\Path`, `HKCU` Open With associations, and `--uninstall`.

---

## 2. Automated Build, Test & Security Gates

Executed via `scripts\build-all.ps1` (`cargo +stable-x86_64-pc-windows-msvc` + VS 2022 MSVC `Release|x64`):

- **Formatting (`cargo fmt --check`):** Passed (`exit 0`).
- **Rust Test Suite (`cargo test --workspace`):** **`26 / 26` passed (`0` failed, `0` ignored)** across:
  - `container_probe.rs`: `6/6` passed (`100 GB` tail-`moov`, MKV tracks/title, truncation safety).
  - `integration_streaming_and_bridge.rs`: `8/8` passed (`120 GB` tail seek, non-range enforcement, `200 OK` sequential bridge streaming, ETag mismatch guard, 503 retry, SSRF & cross-origin auth strip, `/control/throttle`, `10s–100s` hot-start cap).
  - `phase8_security_audit.rs`: `2/2` passed (cloud metadata SSRF block, untrusted TLS rejection).
  - `phase9_large_file_benchmarks.rs`: `3/3` passed (`5–150 GB` seeks, HTTP 429 recovery, jitter drop recovery).
  - `unit_policy_range_math.rs`: `7/7` passed (64-bit ranges, SSRF rules, LRU eviction, token redaction).
- **Security Audits:**
  - `cargo audit`: `0` vulnerabilities across `95` crate dependencies (`1,662` advisories loaded).
  - `cargo deny check`: `advisories ok, bans ok, licenses ok, sources ok`.
- **Live Deployed End-to-End Verification (`C:\Users\VIPIN\Desktop\D\MPC-BE-SREAM-CODEC\MPC-BE-STREAM\`):**
  - Multi-cluster no-Cues H.265 `200 OK` MKV live playback inside `mpc-be64.exe`:
    - `OpenFile RenderFile hr=0x00000000`
    - `OpenFile graph has_video=1 filters=[MPC Audio Renderer | MPC Video Renderer | Audio Switcher | MPC Video Decoder | MPC Audio Decoder | MPC Matroska Source]`
    - `http_requests=3` (zero Cluster reindex loops).
  - Strict `HEAD 405` + `GET Range -> 400 (no Content-Length)` fallback to plain `200 OK`: `RenderFile hr=0x00000000`.

---

## 3. Verified Release Binary Checksums (`Windows x64`)

| Artifact | Size | SHA-256 |
|---|---:|---|
| `MPC-BE-Stream-Portable-Setup.exe` (`install\` & `dist\`) | `14,868,992` B | `8C1E5C1C53EE4CEC4C62377B58A270492511084CFCC71D4929AC3DD10FA515D6` |
| `mpc-be64.exe` (`dist\windows-x64\`) | `34,661,376` B | `1C9EF8A2002BE0D3A44B0412748120C48E77AF5A0D63FEC09B8321C7D0215B9B` |
| `stream-core.exe` (`dist\windows-x64\`) | `1,948,672` B | `7541C33B3BA010E833ACFD84C91D49D64710B17F9463225932F6FF5F778A469B` |
| `MpcVideoRenderer64.ax` (`0.11.1`, `dist\windows-x64\`) | `1,128,960` B | `7D93EE392053F956EDACC5EC00E6A58B8424F9EA19B6F883A1CFED683AC8AA04` |
| `MPCBEShellExt64.dll` (`dist\windows-x64\`) | `187,904` B | `DC386D49B1B027EA7CBA1DB1616DDFB0DF127DB38A8AC59825DD22947393F428` |
| `mpciconlib.dll` (`dist\windows-x64\`) | `5,992,448` B | `563851829533EC3D9F3A053142CDE1752CE1FA8D77960BD7F98577A31E3BFAC3` |

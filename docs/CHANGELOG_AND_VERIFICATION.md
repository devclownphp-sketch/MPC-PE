# MPC-BE Stream — Changelog & Verification (`@code_ec`)

**Version Scheme:** `1.9.3.1.1` (`1.9.3` = upstream MPC-BE base; `.1.1` = `@code_ec` Stream Core progressing toward `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Base Attribution:** Built on open-source MPC-BE (`1.9.3`) by **aleksoid1978 & others** (MPC-BE, MPC Video Renderer, FFmpeg, Rust — GPLv3).

---

## Release Stack Index

| Release | Tag | Date | Channel | Upstream Base | Highlights |
|---|---|---|---|---|---|
| **MPC-BE Stream 1.9.3.1.1** | `1.9.3.1.1` | 2026-12-18 | `main` (`Latest`) & `beta` | `1.9.3` | Versioning, open-source credits, portable-only installer, `MPC-BE-SC` deploy, dual-branch setup |
| **MPC-BE Stream 1.9.3.1.0** | `1.9.3.1.0` | 2026-12-17 | History | `1.9.3` | `200 OK` sequential streaming, no-Cues MKV/AVI black-screen fix, `10s–100s` hot-start, `S/2` throttle |
| **MPC-BE Stream 1.9.3.0.4** | `1.9.3.0.4` | 2026-12-17 | History | `1.9.3` | Bundled `MPCVR 0.11.1` + `EVR` fallback, upcoming-only `<= 3.2 GiB` cache, `75 ms` seek coalescing, `Bar / HUD` tab |
| **MPC-BE Stream 1.9.3.0.3** | `1.9.3.0.3` | 2026-12-17 | History | `1.9.3` | Pre-Play track & title auto-detection, warm hot-start playback, instant seekbar/OSD repaint |
| **MPC-BE Stream 1.9.3.0.2** | `1.9.3.0.2` | 2026-12-17 | History | `1.9.3` | Fix bridge `File not found`, HTTP Keep-Alive pool, DNS SSRF cache, live TCP ping, redacted logs |
| **MPC-BE Stream 1.9.3.0.1** | `1.9.3.0.1` | 2026-12-16 | History | `1.9.3` | Initial `stream-core` Rust daemon, MFC Stream UI, WinINet pipe bridge, zero-history privacy |

---

## MPC-BE Stream 1.9.3.1.1
> Tag: `1.9.3.1.1` · Date: `2026-12-18` · Channel: `main` (`Latest`) & `beta` · Asset: [MPC-BE-Stream-Portable-Setup.exe](install/MPC-BE-Stream-Portable-Setup.exe)

**StreamCore**  
Adopted dual-component crate version `1.1.0` mapping to public release `1.9.3.1.1` (`1.9.3` reserved strictly for upstream MPC-BE updates; `.1.1` -> `x.x.x.2.5` reserved for `@code_ec` Stream Core).  
Retained `#![forbid(unsafe_code)]`, `rustls` + `webpki-roots` TLS verification, SSRF private-IP blocklist, cross-origin credential stripping, `<= 3,200 MiB` upcoming-only RAM cache, and `S/2` bandwidth sharing.

**VideoRenderers**  
Bundled unmodified **MPC Video Renderer (`MpcVideoRenderer64.ax` `0.11.1`)** loaded in-process via `LoadLibraryW` + `DllGetClassObject` (`DSUtil.cpp`, `MPCVRAllocatorPresenter.cpp`).  
Retained automatic **Enhanced Video Renderer (`EVR-CP` / `EVR`)** fallback inside `MainFrm.cpp::OpenFile`.

**Player**  
Updated `AboutDlg.cpp`, `mplayerc.rc`, and right-aligned HUD branding to `MPC-BE Stream 1.9.3.1.1 (@code_ec)`.

**Installer**  
Consolidated distribution strictly to portable wizard `MPC-BE-Stream-Portable-Setup.exe` (`14,868,992` B, `.tar.xz` LZMA2) with `--silent --shortcuts --dir`, `HKCU` PATH / Open With associations, and `--uninstall`.  
Enabled Add/Remove Programs metadata (`DisplayVersion = 1.9.3.1.1`, `Publisher = @code_ec (https://t.me/code_ec)`) when shortcuts are enabled and deployed cleanly to `C:\Users\VIPIN\Desktop\D\MPC-BE-SC`.

**Repository & Docs**  
Consolidated repository documentation to [README.md](README.md) and 2 official files in `docs/` with `✅/⚠️/❌` player comparison and `main` (`MPC-BE-Stream-Complete`) vs. `beta` (`MPC-BE-Stream-Beta`) workflow.  
Added persistent workspace rules in `rules/AGENT.md` and `AGENTS.md`.

---

## MPC-BE Stream 1.9.3.1.0
> Tag: `1.9.3.1.0` · Date: `2026-12-17 (Late)` · Base: `MPC-BE 1.9.3`

**MatroskaSplitter / AviSplitter**  
Excluded streaming URLs (`!m_pFile->IsURL()`) from full-file Cluster and AVI reindex loops inside `DemuxInit()` to prevent black-screen startup stalls when tail `Cues` are unreachable (`Accept-Ranges: none`).

**StreamCore**  
Added `read_sequential_bridge_range` single-connection sequential chunk feeder (`bridge.rs`, `session.rs`, `transport.rs`, `probe.rs`) for `200 OK` / non-Range servers such as `video-downloads.googleusercontent.com`.  
Added `HEAD`/`Range 400`/`405`/`501` automatic fallback to plain `200 OK`, standard Chrome `User-Agent` default, `32`-chunk interleave window, `3,072`-chunk lookahead, `416` on distant unbuffered probes, and `< 5 ms` exit on `/control/stop`.  
Added `POST /control/throttle?bps=<n>` RX pace limiter and `[10s, 100s]` idle `hot_start` bounds.

**Player**  
Added automatic half-speed (`S / 2`) throttle sharing between active playback and a newly pasted second URL using `m_capturedBaseHalfBps` so repeated edits never compound to `S / 4`.  
Added `OpenFile graph` filter list and video-pin diagnostic logging in `MainFrm.cpp`.

---

## MPC-BE Stream 1.9.3.0.4
> Tag: `1.9.3.0.4` · Date: `2026-12-17 (Evening)` · Base: `MPC-BE 1.9.3`

**StreamCore**  
Consolidated runtime target to **Windows x64** (`build-all.cmd`, `scripts/build-all.ps1`, `apps/windows/build-windows.ps1`).  
Removed `Past 5s`/`10s` retention in favor of **upcoming-only** `<= 3,200 MiB` RAM caching (`<= 4 GB` total app footprint, `0` disk writes).  
Preserved original container file extensions in `bridge.rs::sanitize_filename` and added ALPN `http/1.1` with IPv4-first connect fallback.

**VideoRenderers**  
Integrated **MPC Video Renderer (`MpcVideoRenderer64.ax` `0.11.1`)** directly into portable builds alongside per-user `HKCU` CLSID registration and `EVR-CP` / `EVR` fallback.  
Removed app-forced `DisplayConfigSetDeviceInfo` HDR overrides in favor of native Windows OS + renderer HDR auto-detection.

**Player**  
Added `64 KB` loopback `Range` probe and suppressed `ShoutcastSource` on bridged containers (`FGManager.cpp`), bypassed duplicate `CheckConnect` / `yt-dlp` probes via `IsBridgeUrl`.  
Tightened keyboard seek coalescing to `75 ms`, moved telemetry to the upper-right bar, and added the **Bar / HUD** customization tab in `CStreamDlg`.

---

## MPC-BE Stream 1.9.3.0.3
> Tag: `1.9.3.0.3` · Date: `2026-12-17 (Afternoon)` · Base: `MPC-BE 1.9.3`

**StreamCore**  
Added `Content-Disposition` filename resolution, Matroska Segment Title (`0x7BA9`) extraction, and full audio & subtitle track enumeration in `container_probe.rs`.  
Added warm `hot_start` pre-buffering immediately on URL inspection before Play is pressed.

**Player**  
Updated `CStreamDlg` to auto-display resolved movie names, audio streams, and subtitle tracks prior to playback.  
Reduced seekbar drag update latency with synchronous seekbar/OSD repaint (`>= 200 ms` drag throttle).

---

## MPC-BE Stream 1.9.3.0.2
> Tag: `1.9.3.0.2` · Date: `2026-12-17 (Morning)` · Base: `MPC-BE 1.9.3`

**StreamCore**  
Added HTTP/1.1 Keep-Alive connection pooling (`<= 8` sockets/host, `45s` TTL), `60s` SSRF-validated DNS cache, live TCP ping measurement, and pure-Rust `container_probe.rs`.

**Player**  
Fixed `File not found` (`VFW_E_NOT_FOUND`) on stream launch via `CStreamClient::IsBridgeUrl`.  
Added debounced background `TIMER_DLG_AUTOPROBE` on URL paste and thread-safe redacted file logging (`logs/mpc-be-stream.log`).

---

## MPC-BE Stream 1.9.3.0.1
> Tag: `1.9.3.0.1` · Date: `2026-12-16` · Base: `MPC-BE 1.9.3`

**StreamCore**  
Built initial `#![forbid(unsafe_code)]` Rust `stream-core` engine (`url_policy.rs`, `range.rs`, `buffer.rs`, `transport.rs`, `session.rs`, `bridge.rs`, `main.rs`) with authenticated loopback HTTP/1.1 bridge and `128 KB` stdin pipe option handoff.

**Player**  
Added `CStreamClient`, `CStreamDlg`, `PlayerFlyBar` button (`ID_FILE_OPENSTREAM`), dark `Open Network Media` dialog, and recent URL history / `Content::Online` cache suppression.

---

## Verification & Security Gates (`1.9.3.1.1`)

Executed via `scripts\build-all.ps1` (`cargo +stable-x86_64-pc-windows-msvc` + VS 2022 MSVC `Release|x64`):

- **Formatting (`cargo fmt --check`):** Passed (`exit 0`).
- **Rust Test Suite (`cargo test --workspace`):** **`26 / 26` passed (`0` failed, `0` ignored)** across:
  - `container_probe.rs`: `6/6` passed (`100 GB` tail-`moov`, MKV tracks/title, truncation safety).
  - `integration_streaming_and_bridge.rs`: `8/8` passed (`120 GB` tail seek, non-range enforcement, `200 OK` sequential bridge streaming, ETag mismatch guard, `503` retry, SSRF & cross-origin auth strip, `/control/throttle`, `10s–100s` hot-start cap).
  - `phase8_security_audit.rs`: `2/2` passed (cloud metadata SSRF block, untrusted TLS rejection).
  - `phase9_large_file_benchmarks.rs`: `3/3` passed (`5–150 GB` seeks, HTTP `429` recovery, jitter drop recovery).
  - `unit_policy_range_math.rs`: `7/7` passed (`64`-bit ranges, SSRF rules, LRU eviction, token redaction).
- **Security Audits:**
  - `cargo audit`: `0` vulnerabilities across `95` crate dependencies (`1,662` advisories loaded).
  - `cargo deny check`: `advisories ok, bans ok, licenses ok, sources ok`.
- **Live Deployed End-to-End Verification (`mpc-be64.exe` + `stream-core.exe`):**
  - Multi-cluster no-Cues H.265 `200 OK` MKV live playback inside `mpc-be64.exe`:
    - `OpenFile RenderFile hr=0x00000000`
    - `OpenFile graph has_video=1 filters=[MPC Audio Renderer | MPC Video Renderer | Audio Switcher | MPC Video Decoder | MPC Audio Decoder | MPC Matroska Source]`
    - `http_requests=3` (zero Cluster reindex loops).
  - Strict `HEAD 405` + `GET Range -> 400 (no Content-Length)` fallback to plain `200 OK`: `RenderFile hr=0x00000000`.

---

## Verified Release Binary Checksums (`Windows x64`, Version `1.9.3.1.1`)

| Artifact | Size | SHA-256 |
|---|---:|---|
| `MPC-BE-Stream-Portable-Setup.exe` (`install\` & `dist\`) | `14,868,992` B | `8C1E5C1C53EE4CEC4C62377B58A270492511084CFCC71D4929AC3DD10FA515D6` |
| `mpc-be64.exe` (`dist\windows-x64\` & `Desktop\D\MPC-BE-SC\`) | `34,661,376` B | `1C9EF8A2002BE0D3A44B0412748120C48E77AF5A0D63FEC09B8321C7D0215B9B` |
| `stream-core.exe` (`dist\windows-x64\` & `Desktop\D\MPC-BE-SC\`) | `1,948,672` B | `7541C33B3BA010E833ACFD84C91D49D64710B17F9463225932F6FF5F778A469B` |
| `MpcVideoRenderer64.ax` (`0.11.1`, `dist\windows-x64\`) | `1,128,960` B | `7D93EE392053F956EDACC5EC00E6A58B8424F9EA19B6F883A1CFED683AC8AA04` |
| `MPCBEShellExt64.dll` (`dist\windows-x64\`) | `187,904` B | `DC386D49B1B027EA7CBA1DB1616DDFB0DF127DB38A8AC59825DD22947393F428` |
| `mpciconlib.dll` (`dist\windows-x64\`) | `5,992,448` B | `563851829533EC3D9F3A053142CDE1752CE1FA8D77960BD7F98577A31E3BFAC3` |

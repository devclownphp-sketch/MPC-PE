# MPC-PE (Pink Edition) — Architecture & Security Reference (`@code_ec`)

**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Repository:** [https://github.com/devclownphp-sketch/MPC-PE](https://github.com/devclownphp-sketch/MPC-PE)  
**Active Rolling Beta:** `1.9.3.1.2` (`beta` — maintained clean for promotion to `main`, then advances to `1.9.3.1.3`)  
**Base Attribution:** Built on open-source **MPC-BE (`1.9.3`)**, **MPC Video Renderer (`0.11.1.2636`)**, **FFmpeg (`libavcodec 63.25.102`)**, **dav1d (`7.0.0`)**, **vvdec (`3.2.1`)**, and **Rust** by **aleksoid1978 & others** (GPLv3). All custom architecture below is **`@code_ec`'s independent MPC-PE (Pink Edition)** codebase.

---

## 1. 27-Crate Safe-Rust Workspace (`packages/`)

All new custom engines, shared-memory transport, protocol parsers, zero-extraction archive slicing, GPU/HDR truth inspectors, DSP, subtitle processing, playlist sorting, security policies, update verification, and the Windows portable installer are written in **Rust (`2024` edition)** (`120` `.rs` files · `36,118` lines · `10.13%` non-`ExtLib` · `168/168` tests · `0` `clippy -D warnings` · `0` `cargo audit` vulnerabilities across `121` deps · `cargo deny` OK):

| Crate (`packages/`) | Safety Policy | Role |
|---|---|---|
| `stream-core` (`stream-core.exe`) | `#![forbid(unsafe_code)]` | Multi-worker (`6–12`) parallel HTTP/1.1 range & `200 OK` streaming engine, `<= 3.2 GiB` upcoming-only RAM cache, `8 MiB` head + `4 MiB` tail pinning, `ReadRole::Probe` epoch guard, `32–64 MiB` back-jump cushion, progressive bridge framing, Windows Named Shared-Memory host integration (`LocalBridge`), `LocalArchiveBridge` zero-extract HTTP `206` server, `AdaptiveBridge` HLS/DASH (`/control/quality`), multi-link scanner + bundled `yt-dlp`, Ed25519 auto-updater, bi-directional loopback TCP `ipc_server` |
| `pe-shm-bridge` | `#![forbid(unsafe_code)]` | Fixed-layout 4 KiB header + 4 MiB slab window protocol (`MPCPESHM` v1), 128-bit hex token validation, `Local\MPCPE_SHM_*` naming, window-hit zero-syscall logic, and throughput benchmarks |
| `pe-shm-win` | Isolated Win32 OS adapter | Safe RAII wrapper (`WinShmServer`, `WinShmClient`, `WinShmStopSignal`) encapsulating `CreateFileMappingW`, `OpenFileMappingW`, `MapViewOfFile`, `CreateEventW`, and `WaitForMultipleObjects` |
| `pe-archive` | `#![forbid(unsafe_code)]` | Pure-Rust zero-extraction media indexer and bounded `ArchiveSliceReader` for stored ZIP (incl. ZIP64), stored RAR4/RAR5, and ISO-9660 with strict bounds & depth caps |
| `pe-codec-probe` | `#![forbid(unsafe_code)]` | Hardware decoder capability matrix (`H264`, `HEVC` 8/10/12b 4:2:0/4:2:2/4:4:4, `AV1`, `VP9`, `MPEG2`, `VC1`, `VVC`) and plain-English HW vs SW fallback diagnostics |
| `pe-color` | `#![forbid(unsafe_code)]` | HDR10 / HLG / HDR10+ / Dolby Vision Profile `5/7/8.1/8.4` honest output-path inspector + PQ OETF HDR subtitle brightness nit-cap calculator (`80–400 nits`) |
| `pe-audiotools` | `#![forbid(unsafe_code)]` | Real-time 10-band parametric EQ (`Flat`, `Bass Boost`, `Vocal Clarity`, `Cinema`, `Night Dialogue`), Night-Mode DRC, EBU R128 loudness normalizer, **WSOLA pitch-locked time stretcher (`0.25x–4.0x`)**, **ReplayGain/R128 tag parser with clip guard**, **`ClockSyncResampler` (4-point Hermite display-sync ratio)**, stereo widener, TPDF dither, ITU downmix |
| `pe-installer-win` | `cli.rs` `#![forbid(unsafe_code)]` | 100% pure-Rust Windows portable setup (`MPC-PE-Portable-Setup.exe`); Dark/Pink `#FF5CA8` Win32 Wizard, embedded LZMA2 `.tar.xz`, `HKCU` `PATH` / `Open With` / `MPCVR` / COM shortcuts, `--silent`, `--register`, `--uninstall` (`0` `cmd.exe`) |
| `pe-ffi` (`pe_ffi.dll`, `pe_ffi.h`) | Panic-guarded C-ABI (`62` exports) | Unified C-ABI bridge loaded live by `mpc-pe64.exe` (`AudioSwitcher`, `PPageMpcPe`, `PPageSheet`, `PlayerPlaylistBar`, `StreamDlg`, `MainFrm`, `AboutDlg`) |
| `pe-search` | `#![forbid(unsafe_code)]` | Live word-by-word & fuzzy `Options (O)` search index mapping directly to `CPPageSheet` pages (`0..=26`) + exact child `control_id` focus |
| `pe-profiles` | `#![forbid(unsafe_code)]` | Smart Auto-Profiles (`HDR`, `Anime`, `4K`, `Night Audio`), 1-click HLSL presets (`Off`, `Anime Crisp`, `Deband`, `Cinema Sharpen`), and smart `--alang`/`--slang` + `"Signs & Songs"`/`"Forced"` vs `"Commentary"`/`"SDH"` track selector |
| `pe-chapters` | `#![forbid(unsafe_code)]` | Automatic Intro / OP / ED / Recap / Credits / Sponsor chapter detector and bounded skip merger |
| `pe-palette` | `#![forbid(unsafe_code)]` | `Ctrl+K` Command Palette (`41` fuzzy actions) + **3-Page `Shift+I` Live Playback-Chain Stats Overlay** (Measured vs Estimated, decoder backend/reason, color/DV truth, display Hz, subtitle nit-cap, pitch speed) |
| `pe-library` | `#![forbid(unsafe_code)]` | Privacy-safe local watch-history, scene bookmarks, A-B loops, and per-file **Watch-Later state** (position, tracks, delays, EQ, speed — strictly refuses all `http://`/`https://`/signed URLs) |
| `pe-network` | `#![forbid(unsafe_code)]` | Strict protocol classifier, credential redactor, SMB2/3 `smb:// -> \\server\share` UNC mapper (blocking raw `..`/`%2e%2e` traversal), UNIX/DOS FTP listing parser, SRT parameter inspector, WebDAV/HTTP autoindex |
| `pe-clipper`, `pe-subtitles`, `pe-ipc`, `pe-playlist`, `pe-hls` | `#![forbid(unsafe_code)]` | Lossless keyframe clip planner, SRT/VTT/ASS SDH cleaner & FPS resync, authenticated loopback JSON-RPC, M3U8/PLS/XSPF natural episode sorter, HLS/DASH parser |
| `pe-settings`, `pe-installer`, `pe-types`, `pe-demux-{mkv,mp4,mpeg,avi}` | `#![forbid(unsafe_code)]` | Atomic portable settings, safe install planner, shared brand/time types, bounded container header/Cue parsers |

---

## 2. Windows Playback Host, DirectShow SHM & Codec Matrix (`mpc-pe64.exe`)

- **Direct Shared-Memory DirectShow Source (`AsyncReader.h/.cpp`):** `CAsyncFileReader` (`SourceType::SHM`) intercepts `http://127.0.0.1:<port>/s/<hex_token>/...` URLs from `stream-core`, attaches to `Local\MPCPE_SHM_<prefix32>` guarded by a cross-reader Win32 Named Mutex (`_MTX`), serves slab-window hits via direct RAM `memcpy` (zero syscalls), cancels in-flight refills immediately via `m_hBreakEvent`, and falls back seamlessly to `CHTTPAsync` (`32` loopback connections) if SHM is unavailable.
- **Live Rust PCM Audio Pipeline (`AudioSwitcher.cpp`, `MainFrm.cpp`):** Runs 10-band EQ, Night-Mode DRC, EBU R128 loudness, WSOLA pitch-locked speed, ReplayGain linear gain, and Display-Sync clock ratio (`pe_audio_dsp_set_clock_ratio`) in-place inside `CAudioSwitcherFilter::Transform`, paired with automatic `IMMNotificationClient` audio-device hot-switch and asynchronous 256 KiB OS page-cache pre-warming for gapless local playlist handoff.
- **Verified Bundled Codec & Renderer Ecosystem:**
  - **`MPCVideoDec` + `ExtLib`:** `libavcodec 63.25.102`, `dav1d API 7.0.0` (AV1 SW), `vvdec 3.2.1` (H.266/VVC), `D3D11VA`, `D3D12CopyBack`, `NVDEC`, `HEVC Main / Main10 / RExt (4:2:2 / 4:4:4 / 12-bit)`, `AV1 8/10-bit`, `VP9 8/10-bit`, and `Dolby Vision RPU` parsing.
  - **`MpcVideoRenderer64.ax 0.11.1.2636`:** Loaded in-process with Spline HDR10/Dolby Vision tone mapping and per-frame Measured HDR-to-SDR, with automatic `EVR-CP`/`EVR` fallback and native OS HDR auto-detect (zero forced OS HDR toggles).
- **Unified Polished UI (`PPageMpcPe.cpp`, `PPageSheet.cpp`, `PlayerToolBar.cpp`, `StreamDlg.cpp`):** Movable live telemetry (`Toolbar Gap` default vs `Top-Right FlyBar`) with unified `Fwd` seconds, Windows-style `Apply`/`Close` in `Ctrl+O`, synced `Options (O) → MPC-PE` page with live search + exact child-control focus, `41`-action `Ctrl+K`, 3-page `Shift+I`, and 3 high-contrast themes (`Default Black`, `Pink Dark`, `Pink Light`) with zero layout changes.

---

## 3. Security & Privacy Model

1. **Zero Secret Leakage:** Stream headers, tokens, and URLs are exchanged strictly over anonymous `stdin`/`stdout` pipes — never command-line argv. Logs (`logs/mpc-pe.log`), `pe-network` displays, and OSD redact embedded credentials and query tokens; zero remote URLs are persisted to MRU history or `pe-library`.
2. **Network, SHM & Archive Hardening:** `rustls` + `webpki-roots` strict TLS, SSRF private/loopback/link-local blocklist, cross-origin `Authorization`/`Cookie` stripping on redirects, constant-time 256-bit token checks on loopback HTTP & TCP IPC, per-session `Local\` SHM namespace with 128-bit CSPRNG names, raw `..`/`%2e%2e` rejection before SMB URL normalization, and bounded archive entry/depth caps (`4096` entries, depth `<= 16`).
3. **Signed In-Place Auto-Updater:** Checks `main` GitHub Releases (`devclownphp-sketch/MPC-PE`) over HTTPS only, verifying offline Ed25519 manifest signatures against pinned public key `aef2369187ac4fec2981a39a995e6ce6191c2879155f284163be49dc6bb1480e` + SHA-256 asset hashes before launching in-place upgrades with user consent.

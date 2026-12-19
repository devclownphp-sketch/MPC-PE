# MPC-PE (Pink Edition) `1.9.3.2.2-beta` — **Beta Development Branch (`beta`)** (`@code_ec`)

> **Branch Role:** Active **Beta (`beta`)** development workspace for **MPC-PE (Pink Edition)** — testing new Rust modules, speed fixes, and features before promotion to **`main`** (`MPC-BE-Stream-Complete`).

**Version Format:** `1.9.3.2.2-beta` (`1.9.3` = upstream MPC-BE base version; `.2.2` = `@code_ec` **MPC-PE** Beta advancing toward `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Repository:** [https://github.com/devclownphp-sketch/MPC-PE](https://github.com/devclownphp-sketch/MPC-PE)  
**Beta Portable Release:** [install/MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe) (`1.9.3.2.2-beta`, bundles verified `yt-dlp.exe` `2026.12.12`)

---

## Open-Source Credits, Special Thanks & Attribution

Special thanks and full credit to the open-source developers and communities whose work makes this project possible:

- **MPC-BE Team (`1.9.3`) & Original Founders:**
  - Deepest thanks to **Gabest** (original *Media Player Classic*), **Casimir666** (*MPC-HC*), and the entire **MPC-BE development team** (**aleksoid1978**, **v0lt**, **judelaw**, **szl/alexins**, **Ivan Shatsky**, **Ti-BEN**, **arestarh1986**, and all past contributors, translators, and beta testers listed in `Authors mpc-hc team.txt` and `Authors.txt`).
  - **All rights and credits for the core MPC-BE player, DirectShow splitters, audio/video decoders, HLSL shaders, UI shell, and icons remain 100% reserved to their original open-source authors under GPLv3** (`LICENSE.txt`).
- **MPC Video Renderer (`0.11.1`):**
  - Special thanks to **aleksoid1978** & **v0lt** and contributors for **MPC Video Renderer (`MpcVideoRenderer64.ax`)**, bundled unmodified alongside Windows **Enhanced Video Renderer (`EVR` / `EVR-CP`)** automatic fallback.
- **Core Media & Rust Open-Source Libraries:**
  - Thanks to the maintainers of **FFmpeg**, **zlib**, **RapidJSON**, **MediaInfo**, **Little-CMS**, and the **Rust** ecosystem crates (`tokio`, `hyper`, `rustls`, `webpki-roots`, `serde`, `bytes`, `url`, `getrandom`, `http-body-util`).
- **Our Custom Stream Core & Integration (`@code_ec` — [https://t.me/code_ec](https://t.me/code_ec)):**
  - **`@code_ec` claims credit strictly and solely for the custom additions built on top of MPC-BE:**
  1. **`stream-core` (`packages/stream-core/`):** Pure-Rust (`#![forbid(unsafe_code)]`) multi-worker HTTP/1.1 range & sequential streaming engine, bounded upcoming-only RAM cache, pure-Rust container probe, telemetry metrics, SSRF/TLS security layer, and authenticated `127.0.0.1` loopback HTTP bridge.
  2. **MPC-BE Stream Integration (`StreamClient`, `StreamDlg`, `StreamLogger`, `PlayerFlyBar`, `MainFrm`, `FGManager`):** Native dark `Open Network Media` dialog (`URL`, `Information`, `Advanced`, `Bar / HUD` tabs), auto-metadata & track detection, `10s–100s` warm hot-start, automatic dual-stream half-speed (`S / 2`) throttling, live HUD telemetry bar, coalesced fast seeking, and redacted logging.
  3. **Renderer Integration & Stream Reliability Fixes:** Bundled local **MPC Video Renderer (`0.11.1`)** loading alongside automatic **Enhanced Video Renderer (`EVR` / `EVR-CP`)** fallback, preserved container extensions on bridge URLs, `64 KB` loopback probe guard, and skipping full-file Cluster/AVI reindex stalls on URL streams without Cues (`MatroskaSplitter` / `AviSplitter`).
  4. **Native Win32 Portable Setup (`apps/installer/`):** Ultra-compressed `.tar.xz` LZMA2 portable wizard (`MPC-BE-Stream-Portable-Setup.exe`) with folder picker, `HKCU\Environment\Path`, shortcuts (`--shortcuts`), per-user `HKCU` media/Open-With + `MPCVR` registration, and `--uninstall`.

---

## Why MPC-BE + Stream Core Instead of VLC or mpv?

Most players hit a practical wall when streaming large remote media files (`20 GB – 150 GB` 4K HDR / Dolby Vision remuxes):
- **Why MPC-BE as the Windows playback host:** On Windows, MPC-BE already delivers ultra-low-latency DirectShow hardware decoding (`D3D11` / `DXVA2` / `NVDEC`), crisp native **HDR10 / HLG / Dolby Vision** passthrough via **MPC Video Renderer** + **Enhanced Video Renderer (`EVR` / `EVR-CP`)** fallback, multi-track audio/subtitle switching, HLSL shaders, and a complete mouse-and-keyboard desktop GUI without needing manual CLI configs.
- **What upstream MPC-BE lacked for large network streams:** Stock MPC-BE uses single-stream WinINet reads with small caching, stalls on high-bitrate or CDN-throttled `20–150 GB` remote files, hangs on random timeline jumps, writes URL history, and lacked pre-Play bandwidth/track inspection.
- **Why `@code_ec` built `stream-core`:** Adding a memory-safe **Rust** (`5,492` lines, `0` `unsafe`) parallel HTTP/1.1 streaming daemon feeding MPC-BE over an authenticated localhost bridge combines **MPC-BE's native HDR video rendering & full Windows UI** with **multi-worker (`6–12` connection) `<= 3.2 GiB` ahead RAM buffering**, instant disjoint seeking, and zero-disk-write privacy.

---

## Honest Comparison: MPC-BE Stream vs. Stock MPC-BE vs. VLC vs. mpv

Legend: `✅` Full Support &nbsp;|&nbsp; `⚠️` Partial / Caveats &nbsp;|&nbsp; `❌` Not Supported

| Feature / Capability | MPC-BE Stream (`@code_ec`) | Stock MPC-BE | VLC (`3.x`) | mpv |
|---|---|---|---|---|
| **Windows Native HDR10 / HLG / Dolby Vision (`MPCVR 0.11.1` + `EVR`/`EVR-CP` Fallback)** | ✅ Bundled `MPCVR` + auto `EVR` fallback | ⚠️ Manual external `MPCVR` install | ⚠️ Weak HDR->SDR tone mapping | ✅ `gpu-next` (`libplacebo` Vulkan) |
| **Heavy `20–150 GB` High-Bitrate `206` Remux Smooth Playback** | ✅ `6–12` parallel HTTP/1.1 workers + `<= 3.2 GiB` RAM | ❌ Stalls easily on high bitrate | ❌ Single stream + small `1s` cache | ⚠️ Single TCP stream by default |
| **Instant Seek (`< 100 ms`) on `100+ GB` Remote `206` Files** | ✅ Pinned header/tail `moov`/`Cues` + abort stale seeks | ⚠️ Slow re-open per WinINet seek | ❌ Frequent 3–10s freeze / desync | ⚠️ Single TCP seek; strong with custom cache |
| **Non-Range `200 OK` Links (`googleusercontent`, no-Cues MKV)** | ⚠️ Plays cleanly from `00:00` (no unbuffered jump) | ❌ Freezes scanning `30 GB` MKV Cues | ⚠️ Plays sequentially; weak jitter buffer | ✅ `libavformat` plays sequentially smoothly |
| **Upcoming-Only RAM Buffer (`<= 4 GB` Total App Footprint, `0` Disk)** | ✅ Immediate behind-playhead eviction | ❌ Fixed small cache | ⚠️ Small fixed cache | ⚠️ Requires manual `mpv.conf` tuning |
| **Pre-Play Movie/Track/Bitrate Auto-Detect + `10s–100s` Hot-Start** | ✅ Warm pre-buffer + headroom UI | ❌ None | ❌ None | ❌ None |
| **Dual-Stream Automatic Half-Speed (`S / 2`) Sharing** | ✅ Active + hot-load split `S / 2` | ❌ None | ❌ None | ❌ None |
| **Customizable Live Telemetry HUD (`DL`, `Fwd`, `Ping`, `UL`, `Buf`)** | ✅ Right-aligned toggleable `Bar / HUD` | ❌ None | ❌ Statistics dialog only | ⚠️ Keyboard `Shift+I` overlay |
| **SSRF IP Blocklist + `webpki-roots` TLS + Cross-Origin Secret Strip** | ✅ Built into Rust core + no MRU history | ❌ Keeps recent URLs | ❌ Keeps recent media list | ⚠️ Configurable; allows LAN by default |
| **Hardware Decoding (`D3D11`/`DXVA2`) + Full Windows GUI Controls** | ✅ Full upstream MPC-BE GUI | ✅ Full GUI | ✅ Full GUI | ⚠️ Minimal OSC / CLI (`mpv.conf` needed) |
| **Custom Post-Processing Video Shaders & Scaling** | ⚠️ HLSL Shaders + `MPCVR` | ⚠️ HLSL Shaders | ⚠️ Basic effects | ✅ Best (`libplacebo` / Anime4K / interpolation) |
| **Adaptive `HLS (.m3u8)` / `DASH (.mpd)` & `yt-dlp` Web Pages** | ✅ Bundled `yt-dlp.exe` (`2026.12.12`) + pure-Rust `AdaptiveBridge` (auto-bitrate HLS + DASH VOD fMP4) | ⚠️ Basic HLS / external `yt-dlp` | ✅ Native HLS/DASH | ✅ First-class `yt-dlp` + FFmpeg |
| **HTML Redirect / Ad-Chain Links (`goflix.sbs`, etc.)** | ❌ Requires final direct media URL | ❌ Fails | ❌ Fails | ⚠️ Works on `yt-dlp` supported sites only |
| **LAN / NAS Browser (`WebDAV`, `HTTP Index`, `UNC`, `DLNA`)** | ⚠️ Pure-Rust WebDAV `PROPFIND`, HTTP index, UNC & SSDP (`raw SMBv2/3 & SFTP pending`) | ❌ Windows file paths only | ✅ Built-in browser | ⚠️ Partial (`smb://` / mounts) |
| **Wireless Casting (`DLNA` / `Chromecast` / `AirPlay`)** | ⚠️ Pure-Rust UPnP/DLNA SSDP + `AVTransport:1` SOAP (`AirPlay 2 / Cast v2 pending`) | ❌ Not supported | ✅ Chromecast built-in | ❌ Not supported |
| **Built-In Dual Subtitles & Online Search** | ⚠️ Built-in Dual-Subtitle ASS merger (`#FF80BE`) + OpenSubtitles `sub_search` (`Sub Web`, user `OPENSUBTITLES_API_KEY`) | ❌ External | ✅ Built-in `VLSub` | ⚠️ `secondary-sid` + Lua scripts |
| **Selectable Themes (`Default Black` / `Pink #FF5CA8` / `White`)** | ✅ Live 3-preset Theme selector in `Ctrl+O → HUD / Seek` (zero layout change) + Ed25519 pinned updates | ❌ None | ⚠️ Unsigned/external | ❌ Manual |
| **Cross-Platform (`Linux`, `macOS`, `Android`, `iOS`)** | ❌ Windows x64 only (queued for `x.x.x.2.5`) | ❌ Windows only | ✅ All platforms | ✅ All major platforms |

> **Neutral Summary:** Use **MPC-BE Stream** on **Windows** for direct `20–150 GB` HTTP/HTTPS HDR movies where multi-connection RAM buffering, pre-Play track/bitrate inspection, live telemetry, and native Windows MPCVR + EVR GUI matter. Use **mpv** for `yt-dlp` web sites, `HLS`/`DASH`, Linux/macOS, or Vulkan `libplacebo` shaders; use **VLC** for `SMB`/NAS browsing, Chromecast, mobile devices, or discs.

---

## Languages & Engineering Stack (Our Added Stream Core Layer)

| Component | Language / Stack | Verified Volume | Role |
|---|---|---|---|
| **Streaming Engine (`packages/stream-core/src/`)** | **Rust** (`2024` edition, `#![forbid(unsafe_code)]`, `tokio`, `hyper 1.x`, `rustls`, `webpki-roots`) | `5,492` lines (`14` modules) | Async HTTP/1.1 Keep-Alive pool, parallel `206` workers + sequential `200 OK` feeder, `3,200 MiB` RAM cache, pure-Rust container probe, SSRF/TLS policy, `/control/*` & loopback bridge |
| **Core Automated Tests (`packages/stream-core/tests/`)** | **Rust** (`tokio::test`, `rcgen`, local HTTP mocks) | `1,922` lines (`5` suites, `26` tests) | Range math, SSRF/TLS security audits, `120–150 GB` simulated seeks, sequential `200 OK`, hot-start & throttle tests |
| **Player Integration UI & IPC (`apps/windows/.../mplayerc/` & splitters)** | **C++20 / MFC / WinINet / DirectShow** | `2,323+` new lines (`Stream*`) + targeted hooks | `CStreamClient`, `CStreamDlg`, `CStreamLogger`, `CFlyBar` HUD, `MPCVR` loader + `EVR` fallback, `MatroskaSplitter`/`AviSplitter` URL no-Cues fix |
| **Portable Setup Wizard (`apps/installer/setup_main.cpp`)** | **C++20 / Win32 API / LZMA2 `.tar.xz`** | `1,198` lines | Dark Win32 Wizard UI, progress bar, `HKCU` `PATH` + Open With + `MPCVR` registration, `--silent`, `--shortcuts`, `--uninstall` |
| **Build & Packaging Automation (`scripts/`, `apps/`)** | **PowerShell & Windows Batch** | `~180` lines | Single-command fmt, test, security audit, MSVC Release x64 build, and `.tar.xz` portable installer packing |

---

## Quick Start & Build

- **Current Pure-Rust Workspace (`packages/` — `13` Crates, `67/67` Tests, Strict `clippy -D warnings`):**
  - `packages/pe-types/` (`#![forbid(unsafe_code)]`, zero deps) — shared `MPC-PE (Pink Edition)` brand constants, `ReferenceTime`, `FourCc`, HDR/color enums, and bitrate math.
  - `packages/pe-settings/` (`#![forbid(unsafe_code)]`) — atomic symlink-safe JSON settings store (`settings_load`/`settings_save` IPC).
  - `packages/pe-audiotools/` (`#![forbid(unsafe_code)]`, zero deps) — `SampleFormat`, PCM converters, TPDF `DitherInt16`, `BassRedirect`, and ITU downmix `Mixer`.
  - `packages/pe-subtitles/` (`#![forbid(unsafe_code)]`) — BOM/UTF-16 decoder, SRT/WebVTT/SSA/ASS parser & `O(log N + K)` cue scheduler.
  - `packages/pe-hls/` (`#![forbid(unsafe_code)]`) — HLS `.m3u8` + MPEG-DASH `.mpd` parser, HDR `VIDEO-RANGE`/CICP, strict HTTP/HTTPS URI resolver.
  - `packages/pe-network/` & `packages/pe-installer/` (`#![forbid(unsafe_code)]`) — WebDAV/HTTP directory index & safe install-plan foundation.
  - `packages/pe-demux-mkv/`, `pe-demux-mp4/`, `pe-demux-mpeg/`, `pe-demux-avi/` (`#![forbid(unsafe_code)]`) — pure-Rust MKV/WebM, MP4/MOV (`co64`), MPEG-TS/M2TS, AVI/WAV/FLAC header readers.
  - `packages/pe-ffi/` (`cdylib` + `pe_ffi.h`) — `16` panic-guarded C-ABI exports, live-loaded in `AboutDlg.cpp`.
  - `packages/stream-core/` (`#![forbid(unsafe_code)]`, `2.0.0`) — parallel streaming engine, `AdaptiveBridge` HLS/DASH feeder, `O(log N)` cache, multi-link scanner + bundled `yt-dlp`, Ed25519 in-place auto-updater (`devclownphp-sketch/MPC-PE`).
- **Launch Packaged Build:** Double-click `start-player.cmd`.
- **Full Rebuild from Source (`Windows x64`, requires VS 2022 + Rust stable-msvc):**
  ```cmd
  build-all.cmd
  ```
- **Documentation:**
  - [docs/STREAM_CORE_ARCHITECTURE.md](docs/STREAM_CORE_ARCHITECTURE.md) — Stream Core modules, languages, HTTP bridge protocol, security model, & renderer integration.
  - [docs/CHANGELOG_AND_VERIFICATION.md](docs/CHANGELOG_AND_VERIFICATION.md) — Our `@code_ec` changes, `26/26` test & security audit results, and binary SHA-256 checksums.

---

## Branch & Development Workflow (`main` vs. `beta`)

- **`main` (`MPC-BE-Stream-Complete/`):** Clean, verified production release (`Windows x64`, portable installer + tested build). Updated **only** after features pass full build, security audit, and live playback checks on `beta`.
- **`beta` (`MPC-BE-Stream-Beta/`):** Exact mirror of `main` used for active development, multi-platform (`Android` / `iOS` / `macOS` / `Linux`) expansion, efficiency tuning, and experimental feature testing before merging to `main`.

---

## Next Goal & Long-Term Roadmap

1. **Multi-Platform Expansion (Milestone Target `x.x.x.2.5`):**
   - Extend the unified **Rust (`stream-core`)** network, security, and RAM-buffering engine beyond Windows x64 to **Android, iOS/macOS, and Linux** with lightweight native UIs so every device shares the exact same fast streaming core by release `x.x.x.2.5` (preserving the upstream MPC-BE base number as `x.x.x`).
2. **Maximum Efficiency, Speed & Lightweight Footprint:**
   - Further optimize startup time, decoder/GPU frame pacing, RAM/CPU/battery efficiency, seek latency (`TTFF`), and compact binary size without sacrificing stability on 20–150 GB+ 4K HDR / Dolby Vision remuxes.
3. **Feature-Rich All-in-One Replacement:**
   - Progressively add adaptive `HLS (.m3u8)` & `MPEG-DASH (.mpd)`, LAN/NAS protocols (`SMB`, `SFTP`, `WebDAV`, `DLNA`), custom GPU/tone-mapping shaders, built-in online subtitle search + dual subtitles, casting, and extensible media tools — aiming to replace multiple separate players with one fast, clean, powerful player.

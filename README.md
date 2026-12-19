# MPC-PE (Pink Edition) `1.9.3.2.4-beta` — **Beta Development Branch (`beta`)** (`@code_ec`)

> **Branch Role:** Active **Beta (`beta`)** development workspace for **MPC-PE (Pink Edition)** — testing new Rust modules, speed fixes, and features before promotion to **`main`** (`MPC-BE-Stream-Complete`).

**Version Format:** `1.9.3.2.4-beta` (`1.9.3` = upstream MPC-BE base version; `.2.4` = `@code_ec` **MPC-PE** Beta advancing toward `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Repository:** [https://github.com/devclownphp-sketch/MPC-PE](https://github.com/devclownphp-sketch/MPC-PE)  
**Beta Portable Release:** [install/MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe) (`1.9.3.2.4-beta`, 100% pure-Rust Windows installer, bundles verified `yt-dlp.exe` `2026.12.12`)

---

## Open-Source Base Attribution

Built on open-source **MPC-BE (`1.9.3`)**, **MPC Video Renderer (`0.11.1`)**, **FFmpeg**, and **Rust** by **aleksoid1978 & others** (GPLv3, see `LICENSE.txt`). All upstream rights remain reserved to their original creators. Everything above that base is **`@code_ec`'s independent feature-rich player project — MPC-PE (Pink Edition)** ([https://t.me/code_ec](https://t.me/code_ec)).

---

## Why MPC-PE (Pink Edition) Instead of VLC or mpv?

Most players hit a practical wall when streaming large remote media files (`20 GB – 150 GB` 4K HDR / Dolby Vision remuxes):
- **Native Windows Hardware Decoding & HDR:** DirectShow `D3D11` / `DXVA2` / `NVDEC`, bundled **MPC Video Renderer (`0.11.1`)** + automatic **EVR / EVR-CP** fallback, multi-track audio/subtitle switching, HLSL presets, and a complete mouse-and-keyboard desktop GUI without manual CLI configs.
- **22 Safe-Rust Crates Built In (`packages/`):** Multi-worker (`6–12` connection) parallel HTTP/1.1 streaming with `<= 3.2 GiB` ahead RAM buffering, `< 5 ms` RAM cushion seeking, live Audio DSP (`10`-band EQ, Night-Mode DRC, EBU R128 loudness), dedicated `Options (O) → MPC-PE` page with live search, `33`-action `Ctrl+K` Command Palette, Smart Auto-Profiles, Auto Intro/OP/ED Chapter Skip, Lossless Clipper, Subtitle Cleaner/Resync, authenticated loopback IPC server, Ed25519-signed updates, and a 100% pure-Rust portable installer (`mpc-pe64.exe`).

---

## Honest Comparison: MPC-PE (Pink Edition) vs. Stock MPC-BE vs. VLC vs. mpv

Legend: `✅` Full Support &nbsp;|&nbsp; `⚠️` Partial / Caveats &nbsp;|&nbsp; `❌` Not Supported

| Feature / Capability | MPC-PE (`@code_ec`) | Stock MPC-BE | VLC (`3.x`) | mpv |
|---|---|---|---|---|
| **Windows Native HDR10 / HLG / Dolby Vision (`MPCVR 0.11.1` + `EVR`/`EVR-CP` Fallback)** | ✅ Bundled `MPCVR` + auto `EVR` fallback | ⚠️ Manual external `MPCVR` install | ⚠️ Weak HDR->SDR tone mapping | ✅ `gpu-next` (`libplacebo` Vulkan) |
| **Heavy `20–150 GB` High-Bitrate `206` Remux Smooth Playback** | ✅ `6–12` parallel HTTP/1.1 workers + `<= 3.2 GiB` RAM | ❌ Stalls easily on high bitrate | ❌ Single stream + small `1s` cache | ⚠️ Single TCP stream by default |
| **Instant Seek (`< 5 ms` RAM) on `69.7–150 GB` Remote `206` Files** | ✅ Pinned `8 MiB` head + `4 MiB` tail `moov`/`Cues`, metadata-read epoch guard, `32–64 MiB` back cushion, `32` WinINet loopback conns, `160 ms` arrow coalescing | ⚠️ Slow re-open per WinINet seek | ❌ Frequent 3–10s freeze / desync | ⚠️ Single TCP seek; strong with custom cache |
| **Non-Range `200 OK` Links (`googleusercontent`, no-Cues MKV)** | ⚠️ Plays cleanly from `00:00` (no unbuffered jump) | ❌ Freezes scanning `30 GB` MKV Cues | ⚠️ Plays sequentially; weak jitter buffer | ✅ `libavformat` plays sequentially smoothly |
| **Upcoming-Only RAM Buffer (`<= 4 GB` Total App Footprint, `0` Disk)** | ✅ Immediate behind-playhead eviction | ❌ Fixed small cache | ⚠️ Small fixed cache | ⚠️ Requires manual `mpv.conf` tuning |
| **Pre-Play Movie/Track/Bitrate Auto-Detect + `10s–100s` Hot-Start** | ✅ Warm pre-buffer + headroom UI | ❌ None | ❌ None | ❌ None |
| **Dual-Stream Automatic Half-Speed (`S / 2`) Sharing** | ✅ Active + hot-load split `S / 2` | ❌ None | ❌ None | ❌ None |
| **Customizable Live Telemetry HUD (`DL`, `Fwd`, `Ping`, `UL`, `Buf`)** | ✅ Right-aligned toggleable `Bar / HUD` | ❌ None | ❌ Statistics dialog only | ⚠️ Keyboard `Shift+I` overlay |
| **SSRF IP Blocklist + `webpki-roots` TLS + Cross-Origin Secret Strip** | ✅ Built into Rust core + no MRU history | ❌ Keeps recent URLs | ❌ Keeps recent media list | ⚠️ Configurable; allows LAN by default |
| **Hardware Decoding (`D3D11`/`DXVA2`) + Full Windows GUI Controls** | ✅ Full upstream MPC-BE GUI | ✅ Full GUI | ✅ Full GUI | ⚠️ Minimal OSC / CLI (`mpv.conf` needed) |
| **Custom Post-Processing Video Shaders & Smart Auto-Profiles** | ✅ 1-click HLSL presets (`Anime Crisp`, `Deband`, `Cinema Sharpen`, `Off`) + Rust Auto-Profiles (`Ctrl+K`) + `MPCVR` | ⚠️ Manual HLSL Shaders | ⚠️ Basic effects | ✅ Best (`libplacebo` / Anime4K / interpolation) |
| **Adaptive `HLS (.m3u8)` / `DASH (.mpd)` & `yt-dlp` Web Pages** | ✅ Bundled `yt-dlp.exe` (`2026.12.12`) + pure-Rust `AdaptiveBridge` (live `/control/quality` switching + DASH VOD) | ⚠️ Basic HLS / external `yt-dlp` | ✅ Native HLS/DASH | ✅ First-class `yt-dlp` + FFmpeg |
| **Live Options Search (`O`), Dedicated `MPC-PE` Page, `Ctrl+K` Palette & `Shift+I` Stats** | ✅ Word-by-word Options search with exact child-control focus (`pe-search`), dedicated `Options (O) → MPC-PE (Pink Edition)` page, `Ctrl+K` **33-action** Command Palette (`pe-palette`), live `Shift+I` Renderer FPS/Drops Stats OSD | ❌ None | ⚠️ Basic prefs filter | ⚠️ `Shift+I` stats only |
| **Live Rust Audio DSP, Lossless Clipper, Subtitle Cleaner & Loopback IPC** | ✅ Live `AudioSwitcher` 10-band EQ + Night-Mode DRC + EBU R128 normalizer (`pe-audiotools`), auto Intro/OP/ED chapter skip (`pe-chapters`), lossless A-B clip export (`pe-clipper`), SDH cleaner + `25 <-> 23.976 fps` resync (`pe-subtitles`), natural `S01E01 -> S01E10` playlist sort (`pe-playlist`), authenticated loopback TCP JSON-RPC (`pe-ipc`), privacy-safe local bookmarks (`pe-library`) | ⚠️ Basic audio switcher | ✅ Built-in 10-band EQ | ⚠️ Filter flags (`mpv.conf`) |
| **Selectable Themes (`Default Black` / `Pink Dark` / `Pink Light`)** | ✅ Exact stock `Default Black`, high-contrast `Pink Dark` (`#FF5CA8`), and soft-gradient `Pink Light` (zero layout change) + Ed25519 signed updates | ❌ None | ⚠️ Unsigned/external | ❌ Manual |
| **Cross-Platform (`Linux`, `macOS`, `Android`, `iOS`)** | ❌ Windows x64 only (queued for `x.x.x.2.5`) | ❌ Windows only | ✅ All platforms | ✅ All major platforms |

> **Neutral Summary:** Use **MPC-PE (Pink Edition)** on **Windows** for direct `20–150 GB` HTTP/HTTPS HDR movies, bundled `yt-dlp`, adaptive HLS/DASH, live Rust Audio DSP, `Options (O)` search, `Ctrl+K` Command Palette, and native Windows `MPCVR` + `EVR` GUI. Use **mpv** for Linux/macOS or Vulkan `libplacebo` shaders; use **VLC** for raw SMBv2/3 NAS shares, Chromecast, mobile devices, or discs.

---

## Languages & Engineering Stack (MPC-PE Layer)

| Component | Language / Stack | Verified Volume | Role |
|---|---|---|---|
| **Streaming Engine (`packages/stream-core/src/`)** | **Rust** (`2024` edition, `#![forbid(unsafe_code)]`, `tokio`, `hyper 1.x`, `rustls`, `webpki-roots`) | `5,492` lines (`14` modules) | Async HTTP/1.1 Keep-Alive pool, parallel `206` workers + sequential `200 OK` feeder, `3,200 MiB` RAM cache, pure-Rust container probe, SSRF/TLS policy, `/control/*` & loopback bridge |
| **Core Automated Tests (`packages/stream-core/tests/`)** | **Rust** (`tokio::test`, `rcgen`, local HTTP mocks) | `1,922` lines (`5` suites, `26` tests) | Range math, SSRF/TLS security audits, `120–150 GB` simulated seeks, sequential `200 OK`, hot-start & throttle tests |
| **Player Integration UI & IPC (`apps/windows/.../mplayerc/` & splitters)** | **C++20 / MFC / WinINet / DirectShow** | `2,323+` new lines (`Stream*`) + targeted hooks | `CStreamClient`, `CStreamDlg`, `CStreamLogger`, `CFlyBar` HUD, `MPCVR` loader + `EVR` fallback, `MatroskaSplitter`/`AviSplitter` URL no-Cues fix |
| **Portable Setup Wizard (`packages/pe-installer-win/`)** | **100% Pure Rust** (`windows-sys 0.61`, `pe-installer`, LZMA2 `.tar.xz`) | `~1,000` lines (`cli.rs` `#![forbid(unsafe_code)]`, `0` `cmd.exe`) | Dark/Pink (`#FF5CA8`) Win32 Wizard UI, `HKCU` `PATH` + Open With + `MPCVR` registration, COM shortcuts, `--silent`, `--register`, `--uninstall` (retired `setup_main.cpp`) |
| **Build & Packaging Automation (`scripts/`, `apps/`)** | **PowerShell & Windows Batch** | `~180` lines | Single-command fmt, test, security audit, MSVC Release x64 build, and `.tar.xz` portable installer packing |

---

## Quick Start & Build

- **Current Pure-Rust Workspace (`packages/` — `22` Crates, `101` `.rs` Files / `30,699` Lines / `1,047 KB` / `8.01%` Non-`ExtLib` Rust / `1.21%` Full Repo, `150/150` Tests, Pure `clippy -D warnings`):**
  - `packages/pe-types/` (`#![forbid(unsafe_code)]`, zero deps) — shared `MPC-PE (Pink Edition)` `1.9.3.2.4` brand constants, `ReferenceTime`, `FourCc`, HDR/color enums, and bitrate math.
  - `packages/pe-installer-win/` (`cli.rs` `#![forbid(unsafe_code)]`) — 100% pure-Rust Windows portable installer (`MPC-PE-Portable-Setup.exe`) replacing legacy `apps/installer/setup_main.cpp` with zero `cmd.exe` calls.
  - `packages/pe-search/` (`#![forbid(unsafe_code)]`) — word-by-word & fuzzy Options (`O`) search index with exact child-control focus redirect wired live into `PPageSheet.cpp` & `PPageMpcPe.cpp`.
  - `packages/pe-profiles/` (`#![forbid(unsafe_code)]`) — Smart Auto-Profiles rule engine (`HDR`, `Anime`, `4K`, `Night Audio`) hooked live into `OnFilePostOpenMedia` + 1-click HLSL presets (`Anime Crisp`, `Deband`, `Cinema Sharpen`, `Off`).
  - `packages/pe-audiotools/` (`#![forbid(unsafe_code)]`, zero deps) — 10-band parametric EQ presets, EBU R128 loudness normalizer, Night-Mode dialogue compressor, stereo widener, TPDF dither, and ITU downmix mixer wired live into `AudioSwitcher` float PCM processing.
  - `packages/pe-chapters/` (`#![forbid(unsafe_code)]`) — automatic Intro / OP / ED / Recap / Credits / Sponsor chapter detector and bounded jump merger hooked into live `IDSMChapterBag` chapters.
  - `packages/pe-palette/` (`#![forbid(unsafe_code)]`) — `Ctrl+K` Command Palette (**`33`** fuzzy actions) and `Shift+I` aligned 8-line Live Stats Overlay formatter wired into `MainFrm.cpp` (with live `IQualProp` FPS & frame-drop counters).
  - `packages/pe-library/` (`#![forbid(unsafe_code)]`) — privacy-safe local watch-history, scene bookmarks, and A-B loops (strictly refuses all signed/network stream URLs; atomic writes).
  - `packages/pe-clipper/` & `packages/pe-subtitles/` (`#![forbid(unsafe_code)]`) — lossless keyframe clip/snapshot arg planner (wired to safe `CreateProcessW` `ffmpeg`) + SRT/VTT/ASS parser, SDH tag stripper, and `25fps <-> 23.976fps` resync with live reload.
  - `packages/pe-ipc/` & `packages/pe-playlist/` (`#![forbid(unsafe_code)]`) — authenticated loopback-only TCP JSON-RPC server (`stream-core.exe` `ipc_server` mode, `64`-hex CSPRNG token) + natural `S01E01 -> S01E10` series sorter wired into `PlayerPlaylistBar` context menu & `Ctrl+K`.
  - `packages/pe-hls/`, `pe-settings/`, `pe-network/`, `pe-installer/`, `pe-demux-mkv/`, `pe-demux-mp4/`, `pe-demux-mpeg/`, `pe-demux-avi/` (`#![forbid(unsafe_code)]`) — HLS/DASH parsers with live `/control/quality` switching, atomic settings store, WebDAV/HTTP index, safe install planner, and pure-Rust container readers.
  - `packages/pe-ffi/` (`cdylib` + `pe_ffi.h`) — **`46` panic-guarded C-ABI exports**, live-loaded across `AudioSwitcher.cpp`, `PPageMpcPe.cpp`, `PPageSheet.cpp`, `PlayerPlaylistBar.cpp`, `MainFrm.cpp`, and `AboutDlg.cpp`.
  - `packages/stream-core/` (`#![forbid(unsafe_code)]`, `2.0.0`) — millisecond hot-start (`8 MiB` head + `4 MiB` tail pinning, metadata-read epoch guard, `32–64 MiB` back cushion), `AdaptiveBridge` with `/control/quality`, `ipc_server` mode, multi-link scanner + bundled `yt-dlp 2026.12.12`, Ed25519 in-place auto-updater (`devclownphp-sketch/MPC-PE`).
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

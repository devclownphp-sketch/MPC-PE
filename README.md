# MPC-PE (Pink Edition) `1.9.3.1.2-beta` — Rolling Beta (`@code_ec`)

> **Branch Policy:** `MPC-PE-Beta` (`beta`) is the clean rolling latest-changes branch maintained to the exact same standards as `main` (`MPC-PE`). All accumulated updates stay at **`1.9.3.1.2`** on `beta` until promoted as a major release to `main` (`1.9.3.1.2`), after which `beta` advances to **`1.9.3.1.3`**.

**Version:** `1.9.3.1.2-beta` (`1.9.3` = upstream MPC-BE base · `.1.2` = `@code_ec` **MPC-PE** release targeting `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Repository:** [https://github.com/devclownphp-sketch/MPC-PE](https://github.com/devclownphp-sketch/MPC-PE)  
**Portable Installer:** [install/MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe) (100% pure-Rust setup, `mpc-pe64.exe`, bundled `yt-dlp.exe 2026.12.12` + `MpcVideoRenderer64.ax 0.11.1.2636`)

---

## Open-Source Base Attribution

Built on open-source **MPC-BE (`1.9.3`)**, **MPC Video Renderer (`0.11.1`)**, **FFmpeg (`libavcodec 63.25.102`)**, **dav1d (`7.0.0`)**, **vvdec (`3.2.1`)**, and **Rust** by **aleksoid1978 & others** (GPLv3, see `LICENSE.txt`). Upstream rights remain reserved to their original creators; everything above that base is **`@code_ec`'s independent feature-rich player project — MPC-PE (Pink Edition)**.

---

## Why MPC-PE (Pink Edition)?

- **Zero-Socket Shared-Memory Streaming & Heavy `20–150 GB` 4K HDR Playback:** Multi-worker (`6–12` connection) pure-Rust HTTP/1.1 streaming with `<= 3.2 GiB` upcoming-only RAM cache, `8 MiB` head + `4 MiB` tail (`Cues`/`moov`) pinning, `< 5 ms` RAM seeks, Windows Named Shared-Memory direct `CAsyncFileReader` transport (`1.71 µs` / `306.8 Gbps` slab reads bypassing WinINet loopback TCP copies), `32` WinINet fallback connections, `160 ms` arrow-burst coalescing, `10s–100s` hot-start, and dual-stream `S/2` pacing.
- **27-Crate Safe-Rust Engine (`36,118` Lines · `10.13%` Non-`ExtLib` · `62` FFI Exports · `168/168` Tests):** Live `AudioSwitcher` 10-band EQ + Night-Mode DRC + EBU R128 Loudness + **WSOLA Pitch-Locked Speed (`0.25x–4.0x`)** + **ReplayGain** + **Display-Sync Clock Ratio (`pe_audio_dsp_set_clock_ratio`)** + **Audio Device Hot-Switch (`IMMNotificationClient`)** + **Gapless Local Playlist Pre-Warm**, live **DXGI/D3D11 GPU Hardware Decoder Probe**, **HDR & Dolby Vision Profile `5/7/8.1/8.4` Truth Inspector**, **HDR Subtitle Nit-Cap (`150–300 nits`, live apply)**, **3-Page `Shift+I` Live Chain Diagnostics**, **Smart `--alang`/`--slang` Track Rules**, **Privacy-Safe Local Watch-Later Resume**, **Bi-Directional Authenticated Loopback JSON-RPC IPC**, **SMB2/3 UNC / RTSP / RTMP / SRT / FTP / SFTP** protocol support, **Zero-Extraction Stored `.zip` / `.rar` / `.iso` Streaming**, polished **`Options (O) → MPC-PE`** page with live word-by-word search + exact child focus, **`41`-Action `Ctrl+K` Command Palette**, **`Apply`/`Close`** `Ctrl+O` dialog with movable **Toolbar Gap / Top-Right** telemetry + pre-loaded `Fwd` seconds, 3 crisp themes (`Default Black` / `Pink Dark` / `Pink Light`), **Ed25519 Signed In-Place Auto-Updater** (`Help → Check for Updates` / `Ctrl+O → Updates`, verified signature + SHA-256 + silent in-place restart), and a 100% Pure-Rust Portable Setup (`mpc-pe64.exe`).

---

## Neutral Comparison: MPC-PE vs. Stock MPC-BE vs. VLC vs. mpv

Legend: `✅` Full Support &nbsp;|&nbsp; `⚠️` Partial / Caveats &nbsp;|&nbsp; `❌` Not Supported

| Feature / Capability | MPC-PE (`@code_ec`) | Stock MPC-BE | VLC (`3.x`) | mpv |
|---|---|---|---|---|
| **Windows Native HDR10 / HLG / DV RPU (`MPCVR 0.11.1` + `EVR`) & HDR Sub Nit-Cap** | ✅ Bundled `MPCVR` + honest DV inspector + `150–300 nit` sub cap | ⚠️ Manual `MPCVR`, no nit cap | ⚠️ Weak HDR->SDR tone mapping | ✅ `gpu-next` (`libplacebo` Vulkan) |
| **Heavy `20–150 GB` High-Bitrate `206` Remux + Zero-Socket SHM Bridge** | ✅ `6–12` workers + `<= 3.2 GiB` RAM + `1.71 µs` Named SHM slab | ❌ Stalls easily | ❌ Single stream + tiny cache | ⚠️ Single TCP stream by default |
| **Millisecond Pre-Loaded RAM Seek (`< 5 ms`) & Zero-Freeze Arrows** | ✅ Pinned head/tail + `32–64 MiB` cushion + `160 ms` coalesce | ⚠️ Slow WinINet re-open | ❌ Frequent 3–10s freeze | ⚠️ Single TCP seek |
| **Network Protocols (`SMB`/`FTP`/`SRT`/`RTSP`/`RTMP`) & Zero-Extract Archives** | ✅ Native SMB2/3 UNC, RTSP/RTMP/SRT, stored `.zip`/`.rar`/`.iso` | ⚠️ Basic HTTP/RTSP only | ✅ Broad protocols & archives | ✅ Via FFmpeg/libarchive |
| **Adaptive `HLS` / `DASH` (`/control/quality`) & Bundled `yt-dlp`** | ✅ Built-in `AdaptiveBridge` + bundled `yt-dlp 2026.12.12` | ⚠️ External `yt-dlp` | ✅ Native HLS/DASH | ✅ First-class `yt-dlp` + FFmpeg |
| **Live `Options (O)` Search, `41`-Action `Ctrl+K`, 3-Page `Shift+I`, GPU Probe** | ✅ Full Rust search + child focus + 3-page chain stats + D3D11 probe | ❌ None | ⚠️ Basic prefs filter | ⚠️ `Shift+I` stats only |
| **Live Rust Audio DSP (10-Band EQ, WSOLA Pitch Speed, Night DRC, R128, ReplayGain)** | ✅ Live inside `AudioSwitcher` + audio hot-switch + gapless warm | ⚠️ Basic switcher | ✅ 10-band EQ + scaletempo | ✅ `scaletempo2` + lavfi |
| **Smart Auto-Profiles, Track Rules, Auto Chapter Skip, Local Watch-Later, IPC** | ✅ All wired live via `pe_ffi.dll` (`62` exports) + bi-directional IPC | ⚠️ Manual only | ⚠️ Basic resume | ✅ Scripts + JSON IPC |
| **Privacy & Security (SSRF Blocklist, `webpki-roots`, Zero URL History, Ed25519)** | ✅ Enforced across `27` Rust crates + signed updates + cred redaction | ❌ Keeps URL MRU | ❌ Keeps recent URLs | ⚠️ Allows LAN by default |
| **3 High-Contrast Themes (`Default Black` / `Pink Dark` / `Pink Light`)** | ✅ Live toggle, zero layout change | ❌ Stock only | ⚠️ Unsigned skins | ❌ Manual |
| **Cross-Platform (`Linux`, `macOS`, `Android`, `iOS`)** | ❌ Windows x64 (queued for `x.x.x.2.5`) | ❌ Windows only | ✅ All platforms | ✅ All major platforms |

---

## Verified Laptop Benchmarks (`AMD Ryzen AI 7 350 w/ Radeon 860M`, `23.3 GB RAM`, `60 Hz`)

| Metric | MPC-PE `1.9.3.1.2-beta` (`installedbeta\`) | Stock `MPC-BE 1.9.3` Baseline |
|---|---|---|
| **Cold Window Startup** | **`365 ms`** (`MPC-PE x64 1.9.3.1.2`) | `360 ms` (`MPC-BE x64 1.9.3`) |
| **Idle Private RAM / Working Set** | **`13.58 MB`** / `31.49 MB` (`+0.19 MB` delta!) | `13.39 MB` / `31.11 MB` |
| **Shared-Memory Zero-Socket Slab (`1,024 × 64 KiB`)** | **`1.71 µs/read`** · **`307.5 Gbps`** (`1,023/1,024` hits) | N/A (WinINet loopback HTTP) |
| **Zero-Extraction Stored `.zip` Indexing (`16 MB`)** | **`37 ms`** · **`0 B`** extracted to temp disk | Requires full extraction |
| **Simulated `5–150 GB` & `69.7 GB` MKV Release Seek Suite** | **`5/5 PASS`** (`0.16 s` + `0.84 s`, `< 5 ms` RAM seeks) | N/A |

---

## Quick Start & Build

- **Install Portable Build:** Run [install/MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe) (or `start-player.cmd` for unpacked `dist\windows-x64\mpc-pe64.exe`).
- **Full Verified Build (`fmt` + `clippy -D warnings` + `168` tests + `cargo audit` + `cargo deny` + MSVC x64 + Pure-Rust Setup):**
  ```powershell
  .\scripts\build-all.ps1
  ```
- **Official Documentation (`docs/`):**
  - [docs/MPC_PE_ARCHITECTURE.md](docs/MPC_PE_ARCHITECTURE.md) — 27-crate Rust architecture, `mpc-pe64.exe` integration, codec audit, and security model
  - [docs/CHANGELOG_AND_VERIFICATION.md](docs/CHANGELOG_AND_VERIFICATION.md) — Stacked release history & verified SHA-256/benchmark proofs

---

## Roadmap

- **Next (`1.9.3.1.2` → `main`):** Promote verified `1.9.3.1.2` mass release to `main`, then open `1.9.3.1.3-beta` for ongoing optimizations and deeper Rust migration.
- **Long-Term (`x.x.x.2.5`):** Cross-platform **`MPC-PE`** (`Windows`, `Linux`, `Android`, `iOS/macOS`) sharing the pure-Rust core crates with native GPU rendering and minimal footprint.

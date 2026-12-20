# MPC-PE (Pink Edition) — Changelog (`@code_ec`)

**Version Scheme:** `<MPC-BE>.<PE_MAJOR>.<PE_MINOR>` (`1.9.3` = upstream MPC-BE base · `.1.2` = `@code_ec` MPC-PE release line toward `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Base Attribution:** Built on open-source **MPC-BE (`1.9.3`)**, **MPC Video Renderer (`0.11.1.2636`)**, **FFmpeg (`libavcodec 63.25.102`)**, **dav1d (`7.0.0`)**, **vvdec (`3.2.1`)**, and **Rust** by **aleksoid1978 & others** (GPLv3).

---

## Release History

| Release | Tag | Date | Upstream Base | Summary |
|---|---|---|---|---|
| **MPC-PE 1.9.3.1.2 (Pink Edition)** | `1.9.3.1.2` | 2026-12-20 | `1.9.3` | Full **MPC-PE** brand & binary (`mpc-pe64.exe`, `MPC-PE-Portable-Setup.exe`), **29** safe-Rust crates (`69` `pe_ffi.dll` exports, `183/183` tests), **4 cohesive WCAG-verified themes** (`Black Classic`, `White Classic`, `Pink Black`, `Pink White`) with zero-interruption live stream switching, minimalist `Options (O)` with 2-line search cards & full arrow-key navigation, minimal media-only `Ctrl+O` (`Open File...` + 5 tabs), dedicated **`MPC-PE` Tools Menu** (Lossless A-B Clip, SDH Clean, FPS Resync, M3U/PLS/XSPF Import & Natural Sort, GPU Report, Watch-Later), compact timeline/status bar, Windows Named Shared-Memory DirectShow streaming (`1.71 µs` / `307.5 Gbps`) with fast uncached seeks & arrow-seek EOF guards, `SMB2/3`/`RTSP`/`RTMP`/`SRT`/`FTP`/`SFTP` & zero-extract `.zip`/`.rar`/`.iso` streaming, live cached-pointer Rust Audio DSP (10-band EQ, WSOLA pitch-locked speed, Night DRC, EBU R128, ReplayGain, Display-Sync, audio hot-switch, gapless pre-warm), DXGI/D3D11 GPU probe, HDR/DV truth inspector + `150–300 nit` HDR subtitle brightness cap, 3-page `Shift+I`, `44`-action `Ctrl+K`, smart track rules, local Watch-Later resume, authenticated loopback JSON-RPC IPC, app-isolated pure-Rust portable installer, and Ed25519 signed in-place auto-updater |
| **MPC-PE 1.9.3.1.1** | `1.9.3.1.1` | 2026-12-18 | `1.9.3` | Initial public release: multi-worker Rust streaming engine (`stream-core`), bundled `MPCVR 0.11.1` + `EVR` fallback, `200 OK` sequential streaming, `10s–100s` hot-start, `S/2` dual-stream pacing, portable installer |

---

## MPC-PE 1.9.3.1.2 (Changes Since `1.9.3.1.1`)
> Tag: `1.9.3.1.2` · Date: `2026-12-20` · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Rebrand & 29-Crate Safe-Rust Engine**
- Rebranded player, registry, logs, and installer cleanly to **MPC-PE (Pink Edition)** (`mpc-pe64.exe`, `MPC-PE-Portable-Setup.exe`, `Software\MPC-PE`, `logs\mpc-pe.log`).
- Expanded the pure-Rust workspace to **29 crates** (`26/29` `#![forbid(unsafe_code)]`, `37,833+` lines / `125` `.rs` files, `69` `pe_ffi.dll` C-ABI exports, `183/183` tests including hostile-CDN/50-seek/1,200-cycle soak, SHM epoch-bump & partial-slab/stop-signal safety, source-repo guard, and multi-vendor AMD/NVIDIA/Intel GPU + HDR/DV color matrices, `0` vulnerabilities).

**Minimalist UI, 4 Cohesive Themes & Keyboard-First Controls**
- Added **4 WCAG-verified Rust themes** (`packages/pe-theme`) shared seamlessly across both the main player and every dialog (eliminating light/dark clashes): **Black Classic** (OG dark), **White Classic** (OG light with dark SVG icons), **Pink Black** (obsidian-rose dark + `#FF5CA8` accent), and **Pink White** (soft pink gradient + deep plum-ink contrast + plum SVG icons), with instant live repaint inside open `Options (O)` windows and matched Win11 titlebars.
- Tightened the bottom timeline, toolbar, and status bar (`11` DLU) to eliminate wasted space and cut-off `"Playing"` text, with movable live stream telemetry (**Toolbar Gap** or **Top-Right FlyBar**) showing pre-buffered `Fwd` seconds.
- Redesigned **`Options (O)`** with a wider `256px` navigation column, owner-drawn 2-line minimal search cards (zero text clipping), consolidated `Options (O) → MPC-PE` page for all player/stream settings, and full Rust-driven keyboard navigation (`Up`/`Down`/`Left`/`Right`/`Enter`/`Space`/`Esc` + bounded clamped numeric editing for seek steps `0.1–3600s` and repeat delay `0–500ms`).
- Redesigned **`Ctrl+O` (`Open Media & Stream`)** into a minimal media-only dialog with a prominent top **`Open File...`** button (videos, audio, `.zip`/`.rar`/`.iso`, `.txt`/`.m3u8` lists), 5 focused tabs (`URL / File`, `Queue`, `Not Playable`, `Stream Info`, `Headers`), `Left`/`Right` tab switching, and direct **`Settings (O)...`** jump.

**Zero-Socket Streaming, Seek Speed, Protocols & Archives**
- Added Windows Named Shared-Memory DirectShow source (`CAsyncFileReader` `SourceType::SHM`, `pe-shm-bridge` + `pe-shm-win`) serving `4 MiB` slab hits at **`1.71 µs/read` (`307.5 Gbps`)** with instant seek cancellation and `32`-connection WinINet fallback.
- Added `8 MiB` head + `4 MiB` tail (`Cues`/`moov`) pinning, metadata-read epoch guard, `32–64 MiB` back-jump cushion (`< 5 ms` pre-loaded RAM seeks), `160 ms` zero-freeze arrow-burst coalescing, and progressive bridge framing.
- Added validated credential-redacting support for **`SMB2/3` (`smb://` → safe Windows UNC blocking `..`), `RTSP(S)`, `RTMP(S)`, `SRT`, `FTP(S)`, `SFTP`**, adaptive **HLS / DASH** live quality switching, bundled **`yt-dlp 2026.12.12`**, multi-link paragraph/`.txt` scanning with `Ctrl+Shift+N` next-video switching, and **zero-extraction stored `.zip`/ZIP64, `.rar`, `.iso`** streaming.

**Audio DSP, HDR Protection, Diagnostics & Power QoL**
- Wired live Rust Audio DSP inside `CAudioSwitcherFilter`: **10-band EQ presets**, **WSOLA pitch-locked speed (`0.25x–4.0x`)**, **Night-Mode DRC**, **EBU R128 loudness**, **ReplayGain**, **Display-Sync clock ratio**, `IMMNotificationClient` automatic audio-device hot-switch, and 256 KiB async gapless local playlist pre-warming.
- Added live **DXGI/D3D11 GPU Hardware Decoder Probe**, **HDR10 / HLG / HDR10+ / Dolby Vision Profile `5/7/8.1/8.4` Truth Inspector**, and live **HDR Subtitle Brightness Cap (`Off` / `150–300 nits` PQ OETF)** alongside bundled `MpcVideoRenderer64.ax 0.11.1.2636` + `EVR` fallback and active `vvdec 3.2.1` (H.266/VVC) + `dav1d 7.0.0` (AV1).
- Added **3-Page `Shift+I` Live Chain Diagnostics**, **`44`-Action `Ctrl+K` Command Palette**, dedicated **`MPC-PE` Tools Menu** (menu bar & right-click), **Smart Auto-Profiles** & 1-click HLSL presets, **Auto-Skip Intro/OP/ED/Recap/Credits**, **Smart `--alang`/`--slang` Track Rules**, **SDH Subtitle Cleaner & `25↔23.976 fps` Resync**, **Lossless Keyframe Clip Planner**, **Natural `S01E01` Series Sorter & M3U/PLS/XSPF Importer**, **Privacy-Safe Local Watch-Later Resume** (never saves URLs), and **Bi-Directional Authenticated Loopback JSON-RPC IPC**.

**Pure-Rust Installer, Security & Signed Auto-Updater**
- Replaced the legacy installer with a 100% pure-Rust portable setup (`packages/pe-installer-win`, `0` `cmd.exe` calls) with `--silent`, `--wait-pid`, `--relaunch`, `--register`, and `--uninstall`.
- Added an **Ed25519 cryptographically signed in-place auto-updater** (`Help → Check for Updates` / `Ctrl+O → Updates` / `Ctrl+K → Check for Updates`) verifying manifest signatures + SHA-256 checksums before updating and restarting cleanly.

**Fixes & Optimizations (Included in `1.9.3.1.2`)**
- Hardened Shared-Memory (`SHM`) seeking and shutdown: fixed `IsURL()` / `512 KiB` splitter cache recognition for `SourceType::SHM` (preventing Matroska full-stream reindexing and subtitle-cue scan stalls), eliminated the SHM stale `playback_epoch` race after HTTP probes, removed `m_hBreakEvent` (`CAMThread::m_EventSend`) abort inside `ShmSyncRead` so `DemuxSeek()` never aborts with `E_ABORT` / `EC_COMPLETE` (jumping to end of movie), eliminated the `WinShmStopSignal` drop race on `/control/stop`, switched uncached SHM misses to fast `512 KiB` fills while keeping `4 MiB` zero-syscall RAM hits, and made `/control/stop` exit cleanly in `< 50 ms`.
- Guarded arrow-key and keyframe seeks against jumping to EOF or accidentally triggering end-of-movie (`EC_COMPLETE`) on sparse-cue MKV streams, and synchronized `Options (O) → MPC-PE` with `Miscellaneous` and `Interface` tabs so settings never overwrite each other.
- Made live theme switching (`Black Classic`, `White Classic`, `Pink Black`, `Pink White`) strictly chrome-only with diff-based `Options (O)` Apply — eliminating video surface resets, subtitle flushes, and stream interruptions during active playback.
- Cached `pe_ffi.dll` Audio DSP function pointers and dirty-flagged filter parameter updates inside `AudioSwitcher`, eliminating per-buffer `GetProcAddress` and biquad recomputation overhead.
- Hardened `pe-installer-win` in-place auto-updates with locked-DLL safe staging (`MPCBEShellExt64.dll` / `pe_ffi.dll` / `MpcVideoRenderer64.ax`), automatic detection of existing installed `MPC-PE` app folders on direct setup launch, a strict guard refusing source repository directories (`.git` + `Cargo.toml`), and universal Ed25519-verified in-place update/sync/reinstall support for older, mismatched/dev, and current builds directly from GitHub `main`.

**Verified Release Checksums (`1.9.3.1.2`)**
- `MPC-PE-Portable-Setup.exe` (`38,392,320` B): `8B72579D5BF7234BE59F46C3DD1E0BD9A3D02FEB55C001A8A2DF8C740A52094A`
- `mpc-pe64.exe` (`34,882,048` B): `CDAED7751588D983355437B6BE8FDEC0B6B7120BCBEACF86CD461037CC0F88D5`
- `stream-core.exe` (`2,481,664` B): `1C8F817A6308820F5A020091D6E87CB31BA1D20A6C21583CE2831AF08C007FDE`
- `pe_ffi.dll` (`836,608` B): `BBDB2B07B56D47F6BD39B47A20B33D1005F0283C86B9F30091F5082FC1440181`
- `MpcVideoRenderer64.ax` (`1,128,960` B, `0.11.1.2636`): `7D93EE392053F956EDACC5EC00E6A58B8424F9EA19B6F883A1CFED683AC8AA04`
- `yt-dlp.exe` (`23,676,803` B, `2026.12.12`): `4ECF269CF8D492DF9A1E5C8B52658A2B531BB18CB7739045229707FA3D8C76B6`
- `MPCBEShellExt64.dll` (`187,904` B): `E9E006DBE6EDB78B316038EB39F93A5E257078A133D4329DB3488EAD39C828F2`

---

## MPC-PE 1.9.3.1.1
> Tag: `1.9.3.1.1` · Date: `2026-12-18`

**Initial Public Release**
- Multi-worker pure-Rust HTTP/1.1 streaming daemon (`stream-core`) with bounded upcoming-only RAM buffer (`<= 3.2 GiB`), `200 OK` sequential streaming, no-Cues MKV/AVI playback fix, `10s–100s` warm hot-start, dual-stream `S/2` pacing, bundled `MpcVideoRenderer64.ax` (`0.11.1`) + automatic `EVR`/`EVR-CP` fallback, customizable `Bar / HUD` telemetry, and portable installer.

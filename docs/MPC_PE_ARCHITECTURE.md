# MPC-PE (Pink Edition) — Architecture & Security Reference (`@code_ec`)

**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Repository:** [https://github.com/devclownphp-sketch/MPC-PE](https://github.com/devclownphp-sketch/MPC-PE)  
**Release Version:** `1.9.3.1.2` (`1.9.3` upstream MPC-BE base · `.1.2` `@code_ec` MPC-PE milestone toward `x.x.x.2.5`)  
**Base Attribution:** Built on open-source **MPC-BE (`1.9.3`)**, **MPC Video Renderer (`0.11.1.2636`)**, **FFmpeg (`libavcodec 63.25.102`)**, **dav1d (`7.0.0`)**, **vvdec (`3.2.1`)**, and **Rust** by **aleksoid1978 & others** (GPLv3). All custom architecture below is **`@code_ec`'s independent MPC-PE (Pink Edition)** codebase.

---

## 1. 29-Crate Safe-Rust Workspace (`packages/`)

All custom streaming, shared-memory transport, protocol parsers, zero-extraction archive slicing, GPU/HDR truth inspectors, DSP, subtitle processing, playlist sorting, WCAG 4-theme design tokens, keyboard-first UI navigation, security policies, update verification, and the Windows portable installer are written in **Rust (`2024` edition)** (`125` `.rs` files · `37,833` lines · `9.62%` non-`ExtLib` · `179/179` tests · `0` `clippy -D warnings` · `0` `cargo audit` vulnerabilities across `123` deps · `cargo deny` OK):

| Crate (`packages/`) | Safety Policy | Role |
|---|---|---|
| `stream-core` (`stream-core.exe`) | `#![forbid(unsafe_code)]` | Multi-worker (`6–12`) parallel HTTP/1.1 range & `200 OK` streaming engine, `<= 3.2 GiB` upcoming-only RAM cache, `8 MiB` head + `4 MiB` tail pinning, `ReadRole::Probe` epoch guard, `32–64 MiB` back-jump cushion, progressive bridge framing, Windows Named Shared-Memory host (`LocalBridge`), `LocalArchiveBridge` zero-extract HTTP `206` server, `AdaptiveBridge` HLS/DASH (`/control/quality`), multi-link scanner + bundled `yt-dlp`, Ed25519 auto-updater, bi-directional loopback TCP `ipc_server` |
| `pe-theme` | `#![forbid(unsafe_code)]` | WCAG AA/AAA contrast-verified 4-theme design token engine (**Black Classic**, **White Classic**, **Pink Black**, **Pink White** with soft pink gradient stops) supplying 40 O(1) Win32 `COLORREF` surface/text/bar/gradient slots |
| `pe-ui-nav` | `#![forbid(unsafe_code)]` | Keyboard navigation state machine (`Up`/`Down`/`Left`/`Right`/`Enter`/`Space`/`Esc` across search box, 2-line search cards, page tree, and Options controls), bounded numeric step/clamp engine (`0.1–3600s` seek steps, `0–500ms` delay), and ellipsis card formatter |
| `pe-shm-bridge` | `#![forbid(unsafe_code)]` | Fixed-layout 4 KiB header + 4 MiB slab window protocol (`MPCPESHM` v1), 128-bit hex token validation, `Local\MPCPE_SHM_*` naming, zero-syscall window-hit logic, and throughput benchmarks |
| `pe-shm-win` | Isolated Win32 OS adapter | Safe RAII wrapper (`WinShmServer`, `WinShmClient`, `WinShmStopSignal`) encapsulating `CreateFileMappingW`, `OpenFileMappingW`, `MapViewOfFile`, `CreateEventW`, and `WaitForMultipleObjects` |
| `pe-archive` | `#![forbid(unsafe_code)]` | Pure-Rust zero-extraction media indexer and bounded `ArchiveSliceReader` for stored ZIP (incl. ZIP64), stored RAR4/RAR5, and ISO-9660 with strict bounds & depth caps |
| `pe-codec-probe` | `#![forbid(unsafe_code)]` | Hardware decoder capability matrix (`H264`, `HEVC` 8/10/12b 4:2:0/4:2:2/4:4:4, `AV1`, `VP9`, `MPEG2`, `VC1`, `VVC` -> `vvdec SW (MT)`), verified across AMD / NVIDIA / Intel / Legacy SW test profiles |
| `pe-color` | `#![forbid(unsafe_code)]` | HDR10 / HLG / HDR10+ / Dolby Vision Profile `5/7/8.1/8.4` honest output-path inspector + PQ OETF HDR subtitle brightness nit-cap calculator (`80–400 nits`) |
| `pe-audiotools` | `#![forbid(unsafe_code)]` | Real-time 10-band parametric EQ, Night-Mode DRC, EBU R128 loudness normalizer, **WSOLA pitch-locked time stretcher (`0.25x–4.0x`)**, **ReplayGain/R128 tag parser with clip guard**, **`ClockSyncResampler` (4-point Hermite display-sync ratio)**, stereo widener, TPDF dither, ITU downmix |
| `pe-installer-win` | `cli.rs` `#![forbid(unsafe_code)]` | 100% pure-Rust Windows portable setup (`MPC-PE-Portable-Setup.exe`); Dark/Pink `#FF5CA8` Win32 Wizard, embedded LZMA2 `.tar.xz`, `HKCU` `PATH` / `Open With` / `MPCVR` / COM shortcuts, `--silent`, `--wait-pid`, `--relaunch`, `--register`, `--uninstall` (`0` `cmd.exe`) |
| `pe-ffi` (`pe_ffi.dll`, `pe_ffi.h`) | Panic-guarded C-ABI (`69` exports) | Unified C-ABI bridge loaded live by `mpc-pe64.exe` (`DarkTheme`, `AudioSwitcher`, `PPageMpcPe`, `PPageSheet`, `PlayerSeekBar`, `PlayerToolBar`, `PlayerStatusBar`, `PlayerFlyBar`, `PlayerPlaylistBar`, `StreamDlg`, `MainFrm`, `AboutDlg`) |
| `pe-search` | `#![forbid(unsafe_code)]` | Live word-by-word & fuzzy `Options (O)` search index mapping directly to `CPPageSheet` pages (`0..=26`) + exact child `control_id` focus |
| `pe-profiles` | `#![forbid(unsafe_code)]` | Smart Auto-Profiles (`HDR`, `Anime`, `4K`, `Night Audio`), 1-click HLSL presets (`Off`, `Anime Crisp`, `Deband`, `Cinema Sharpen`), and smart `--alang`/`--slang` + `"Signs & Songs"`/`"Forced"` vs `"Commentary"`/`"SDH"` track selector |
| `pe-chapters` | `#![forbid(unsafe_code)]` | Automatic Intro / OP / ED / Recap / Credits / Sponsor chapter detector and bounded skip merger |
| `pe-palette` | `#![forbid(unsafe_code)]` | `Ctrl+K` Command Palette (`44` fuzzy actions including all 4 themes, direct local `Open File`, and `M3U/PLS/XSPF` import/sort) + **3-Page `Shift+I` Live Playback-Chain Stats Overlay** |
| `pe-library` | `#![forbid(unsafe_code)]` | Privacy-safe local watch-history, scene bookmarks, A-B loops, and per-file **Watch-Later state** (strictly refuses all `http://`/`https://`/signed URLs) |
| `pe-network` | `#![forbid(unsafe_code)]` | Strict protocol classifier, credential redactor, SMB2/3 `smb:// -> \\server\share` UNC mapper (blocking raw `..`/`%2e%2e` traversal), UNIX/DOS FTP listing parser, SRT parameter inspector, WebDAV/HTTP autoindex |
| `pe-clipper`, `pe-subtitles`, `pe-ipc`, `pe-playlist`, `pe-hls` | `#![forbid(unsafe_code)]` | Lossless keyframe clip planner, SRT/VTT/ASS SDH cleaner & FPS resync, authenticated loopback JSON-RPC, M3U8/PLS/XSPF natural episode sorter, HLS/DASH parser |
| `pe-settings`, `pe-installer`, `pe-types`, `pe-demux-{mkv,mp4,mpeg,avi}` | `#![forbid(unsafe_code)]` | Atomic portable settings, safe install planner, shared brand/time types, bounded container header/Cue parsers |

---

## 2. Windows Playback Host, DirectShow SHM & Minimalist UI (`mpc-pe64.exe`)

- **Direct Shared-Memory DirectShow Source (`AsyncReader.h/.cpp`):** `CAsyncFileReader` (`SourceType::SHM`) attaches to `Local\MPCPE_SHM_<prefix32>` guarded by a cross-reader Win32 Named Mutex (`_MTX`), serves slab-window hits via direct RAM `memcpy` (zero syscalls), cancels in-flight refills immediately via `m_hBreakEvent`, and falls back seamlessly to `CHTTPAsync` (`32` loopback connections).
- **Live Rust PCM Audio Pipeline (`AudioSwitcher.cpp`, `MainFrm.cpp`):** Runs 10-band EQ, Night-Mode DRC, EBU R128 loudness, WSOLA pitch-locked speed, ReplayGain linear gain, and Display-Sync clock ratio (`pe_audio_dsp_set_clock_ratio`) in-place inside `CAudioSwitcherFilter::Transform`, paired with automatic `IMMNotificationClient` audio-device hot-switch and asynchronous 256 KiB OS page-cache pre-warming for gapless local playlist handoff.
- **Verified Bundled Codec & Renderer Ecosystem:** `libavcodec 63.25.102`, `dav1d API 7.0.0`, `vvdec 3.2.1` (H.266/VVC), `D3D11VA`, `D3D12CopyBack`, `NVDEC`, `HEVC Main / Main10 / RExt (4:2:2 / 4:4:4 / 12-bit)`, `AV1 8/10-bit`, `VP9 8/10-bit`, `Dolby Vision RPU`, and bundled `MpcVideoRenderer64.ax 0.11.1.2636` with automatic `EVR-CP`/`EVR` fallback and native OS HDR auto-detect.
- **Unified Minimalist UI & 4 Cohesive Themes (`DarkTheme`, `PPageSheet`, `PPageMpcPe`, `StreamDlg`, `PlayerSeekBar`, `PlayerToolBar`, `PlayerStatusBar`):**
  - All 4 themes (**Black Classic**, **White Classic**, **Pink Black**, **Pink White** with soft pink gradient) read colors directly from `pe_theme_color_bgr` across main bars, crisp SVG light/dark toolbar icons, `Options (O)`, `Ctrl+O`, `Ctrl+K`, and message boxes — eliminating all light/dark theme clashes.
  - Compact bottom chrome (`IDD_PLAYERSEEKBAR` `11` DLU, `IDD_PLAYERSTATUSBAR` `11` DLU with centered baseline and 1px hairline divider) eliminates wasted space under the timeline.
  - All settings consolidated into **`Options (O) → MPC-PE`** with `256px` left pane, 2-line minimal owner-drawn search cards, and Rust `pe-ui-nav` keyboard navigation (`Up`/`Down`/`Left`/`Right`/`Enter`/`Space`/`Esc` + bounded numeric clamping); **`Ctrl+O`** is media-only with a prominent top **`Open File...`** button; and a dedicated **`MPC-PE` Tools Menu** (menu bar & right-click) exposes Lossless A-B Clip, SDH Cleaner, `25↔23.976 fps` Resync, Natural Series Sort, **M3U/PLS/XSPF Import & Natural Sort** (`ImportAndSortExternalPlaylist` via `pe_playlist_parse_and_sort_json`), GPU Decoder Report, Watch-Later Restore, and Signed Updates in 1 click.

---

## 3. Security & Privacy Model

1. **Zero Secret Leakage:** Stream headers, tokens, and URLs pass strictly over anonymous `stdin`/`stdout` pipes — never command-line argv. Logs (`logs/mpc-pe.log`), `pe-network`, and OSD redact embedded credentials and query tokens; zero remote URLs are persisted to MRU or `pe-library`.
2. **Network, SHM & Archive Hardening:** `rustls` + `webpki-roots` strict TLS, SSRF private/loopback/link-local blocklist, cross-origin `Authorization`/`Cookie` stripping on redirects, constant-time 256-bit token checks on loopback HTTP & TCP IPC, per-session `Local\` SHM namespace with 128-bit CSPRNG names, raw `..`/`%2e%2e` rejection before SMB URL normalization, and bounded archive entry/depth caps (`4096` entries, depth `<= 16`).
3. **Signed In-Place Auto-Updater:** Checks `main` GitHub Releases (`devclownphp-sketch/MPC-PE`) over HTTPS only, verifying offline Ed25519 manifest signatures against pinned public key `aef2369187ac4fec2981a39a995e6ce6191c2879155f284163be49dc6bb1480e` + SHA-256 asset hashes before launching silent in-place upgrades (`--silent --wait-pid --dir --relaunch`) with user consent.

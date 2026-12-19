# MPC-PE (Pink Edition) — Changelog & Verification (`@code_ec`)

**Version Scheme:** `1.9.3.1.2` (`beta` — rolling latest branch maintained just like `main`; promotes to `main` as `1.9.3.1.2`, then `beta` advances to `1.9.3.1.3` toward `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Base Attribution:** Built on open-source **MPC-BE (`1.9.3`)**, **MPC Video Renderer (`0.11.1.2636`)**, **FFmpeg (`libavcodec 63.25.102`)**, **dav1d (`7.0.0`)**, **vvdec (`3.2.1`)**, and **Rust** by **aleksoid1978 & others** (GPLv3).

---

## Release Stack Index

| Release | Tag | Date | Channel | Upstream Base | Highlights |
|---|---|---|---|---|---|
| **MPC-PE 1.9.3.1.2 (Beta — Pink Edition)** | `1.9.3.1.2-beta` | 2026-12-19 | `beta` (`Rolling Pre-release`) | `1.9.3` | Full **MPC-PE** rebrand (`mpc-pe64.exe`, `MPC-PE x64 1.9.3.1.2`, `MPC-PE-Portable-Setup.exe`, `logs\mpc-pe.log`, `Software\MPC-PE`), **27** Rust crates (`168/168` tests, `36,118` lines / `10.13%` non-`ExtLib`, `62` `pe_ffi.dll` exports), Phases N1–N4 + Double Security Scan complete: Windows Named Shared-Memory zero-socket DirectShow `CAsyncFileReader` (`1.71 µs` / `307.5 Gbps` slab reads + real Win32 SHM E2E test), WSOLA pitch-locked speed + ReplayGain + live Display-Sync clock ratio + audio hot-switch + gapless playlist pre-warm, DXGI/D3D11 GPU decoder probe, HDR/Dolby Vision truth inspector + live `150–300 nit` HDR subtitle brightness cap, 3-page `Shift+I` live chain stats, `41`-action `Ctrl+K`, smart `--alang`/`--slang` track rules, privacy-safe local Watch-Later resume, bi-directional authenticated loopback IPC, `SMB2/3`/`FTP`/`SFTP`/`SRT`/`RTSP`/`RTMP` protocols, zero-extraction stored `.zip`/`.rar`/`.iso` streaming, movable Toolbar Gap / Top-Right telemetry with `Fwd` seconds, `Apply`/`Close` `Ctrl+O` & polished `Options (O) → MPC-PE` page, 3 crisp themes, pure-Rust portable installer (`0` `cmd.exe`), E2E verified Ed25519 signed in-place auto-updater |
| **MPC-PE 1.9.3.1.1** | `1.9.3.1.1` | 2026-12-18 | `main` (`Latest`) | `1.9.3` | Initial public release: multi-worker Rust streaming engine (`stream-core`), bundled `MPCVR 0.11.1` + `EVR` fallback, `200 OK` sequential streaming, `10s–100s` hot-start, `S/2` dual-stream pacing, portable installer |

---

## MPC-PE 1.9.3.1.2 (Beta — Pink Edition)
> Tag: `1.9.3.1.2-beta` · Date: `2026-12-19` · Channel: `beta` (`Rolling Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Phase N1 — Playback Core Intelligence & Power QoL (`pe-audiotools`, `pe-codec-probe`, `pe-color`, `pe-profiles`, `pe-library`, `pe-palette`, `stream-core`, `MainFrm.cpp`, `AudioSwitcher.cpp`)**  
- **WSOLA Pitch-Locked Speed (`0.25x–4.0x`):** Real-time `WsolaTimeStretcher` wired live into `CAudioSwitcherFilter::Transform` (`SetPeAudioDspEx`) alongside 10-band EQ, Night-Mode DRC, and EBU R128 loudness normalizer.
- **GPU Hardware Decoder Probe & HDR/DV Truth Inspector:** Added Crate #23 `pe-codec-probe` + live DXGI/`ID3D11VideoDevice` profile querying (`ProbeLocalGpuCapsJson`, `ShowPeGpuCapabilityReport`) and Crate #24 `pe-color` inspecting HDR10/HLG/HDR10+/Dolby Vision Profile `5/7/8.1/8.4` with honest Windows HDR10 output reporting + PQ OETF **HDR Subtitle Brightness Cap (`Off` / `150` / `200` / `250` / `300 nits`)**.
- **3-Page `Shift+I` Diagnostics & `41`-Action `Ctrl+K`:** Upgraded `Shift+I` to cycle across 3 full pages (Playback Chain, Network & Frame Timing [Measured vs Estimated], Full Track/Color Breakdown); expanded `Ctrl+K` from `33` to `41` live actions.
- **Smart Track Rules, Local Watch-Later & Bi-Directional Loopback IPC:** Added `--alang`/`--slang` + `"Signs & Songs"`/`"Forced"` vs `"Commentary"`/`"SDH"` scoring (`ApplySmartTrackRulesOnLoad`), local-only Watch-Later state saving/restoring (`SaveLocalWatchLaterOnClose`, `RestoreLocalWatchLaterOnLoad` — blocks all `http://`/`https://` URLs), and full bi-directional TCP JSON-RPC dispatch (`WM_PE_IPC_CMD`, live `status_update` push).

**Phase N2 — Zero-Socket Shared-Memory DirectShow Bridge, Protocols & Zero-Extraction Archives (`pe-shm-bridge`, `pe-shm-win`, `pe-network`, `pe-archive`, `AsyncReader.cpp`, `StreamClient.cpp`, `StreamDlg.cpp`)**  
- **Windows Named Shared-Memory DirectShow Source (`pe-shm-bridge`, `pe-shm-win`, `CAsyncFileReader`):** `LocalBridge` publishes a 4 MiB shared-memory slab (`Local\MPCPE_SHM_<prefix32>`) alongside HTTP loopback; `CAsyncFileReader` (`SourceType::SHM`) serves sequential slab hits via direct RAM `memcpy` (zero syscalls), guards multi-splitter access with a Named Mutex (`_MTX`), cancels seeks immediately via `m_hBreakEvent`, and falls back seamlessly to `CHTTPAsync`.
- **Network Protocols (`pe-network/src/protocols.rs`, `StreamDlg.cpp`):** Added strict validation, credential redaction, and routing for `smb://` (safe Windows UNC mapping blocking `..`/`%2e%2e`), `\\server\share`, `rtsp://`, `rtsps://`, `rtmp://`, `rtmps://`, `srt://`, `ftp://`, `ftps://`, and `sftp://`.
- **Direct Archive Streaming (`pe-archive`, `stream-core/src/archive_bridge.rs`, `StreamClient::StartArchiveSession`):** Streams stored `.zip` (incl. ZIP64), stored RAR4/RAR5, and `.iso` (ISO-9660) media tracks via HTTP `206` range slicing with zero temporary disk extraction.

**Phase N3 — Codec/Renderer Ecosystem Audit, Audio/Display Polish & Real Benchmarks (`AudioSwitcher`, `MainFrm.cpp`, `dev/bench-mpc-pe-vs-stock.ps1`)**  
- **Bundled Codec & Renderer Audit:** Confirmed bundled `libavcodec 63.25.102`, `dav1d API 7.0.0`, `vvdec 3.2.1` (H.266/VVC active), `D3D11`/`D3D12CopyBack`/`NVDEC`, `HEVC RExt 4:2:2/4:4:4`, `AV1 8/10-bit`, `Dolby Vision RPU`, and `MpcVideoRenderer64.ax 0.11.1.2636` (Spline HDR10/DV tone mapping + per-frame Measured HDR-to-SDR).
- **ReplayGain, Display-Sync, Audio Hot-Switch & Gapless Warm-Up:** Wired `IDSMPropertyBag` ReplayGain tag gain (`pe_audio_replaygain_linear_from_db`), `ClockSyncResampler` display refresh ratio (`pe_audio_display_sync_ratio`), `IMMNotificationClient` automatic audio-device hot-switch (`WM_PE_AUDIO_DEVICE_CHANGED`), and asynchronous 256 KiB OS cache pre-warming for gapless local playlists.
- **Side-by-Side Laptop Benchmarks (`AMD Ryzen AI 7 350 w/ Radeon 860M`, `23.3 GB RAM`, `60 Hz`):**
  - Cold launch & idle RAM: `MPC-PE 1.9.3.1.2-beta` (`365 ms`, `13.58 MB` private / `31.49 MB` WS) vs stock `MPC-BE 1.9.3` (`360 ms`, `13.39 MB` private / `31.11 MB` WS) — virtually zero overhead (`+0.19 MB` private RAM, `+5 ms`).
  - Shared-Memory slab: `1,024 × 64 KiB` (`67.1 MB`) in `1,750 µs` (**`1.71 µs/read`**, **`306.8 Gbps`**, `1,023/1,024` hits).
  - Zero-extract 16 MB stored `.zip` inspect: **`37 ms`**, **`0 B`** extracted temp bytes.
  - Release large-file seek suite (`5–150 GB` & `69.7 GB` MKV): **`5/5 PASS`** (`0.16 s` + `0.84 s`, `< 5 ms` RAM seeks).

**Phase N4 — Unified UI Polish, Pure-Rust Installer Fix & Full Verification (`PPageMpcPe`, `StreamDlg`, `PlayerToolBar`, `pe-search`, `build-installer.ps1`)**  
- **Polished `Options (O) → MPC-PE` & `Ctrl+O`:** Exposed Telemetry Position (`Toolbar Gap` default vs `Top-Right FlyBar`), Pitch-Locked Speed, HDR Subtitle Nit-Cap (`Off`/`150`/`200`/`250`/`300 nits`), Local Watch-Later Resume, and Smart Track Rules cleanly inside `IDD_PPAGEMPCPE`, synced with `Ctrl+O` (`Apply`/`Close` + unified `Fwd` seconds) and indexed in `pe-search` with exact child-control focus.
- **Installer Relink Fix (`apps/installer/build-installer.ps1`):** Forced `pe-installer-win` relink whenever embedded `setup.res` updates so `MPC-PE-Portable-Setup.exe` never ships a stale cached payload.

**Verification (`1.9.3.1.2` — Double Security Scan Passed)**  
- **Rust Workspace (`27` Crates, `120` `.rs` Files, `36,118` Lines — `10.13%` Non-`ExtLib`):** `cargo fmt --check`, pure `cargo clippy --workspace --all-targets -- -D warnings` (`0` warnings), **`168 passed / 0 failed / 0 ignored`** (including real Win32 `local_bridge_exposes_real_win32_shared_memory_slab` E2E test), `cargo audit` (`0` vulnerabilities across `121` deps / `1,663` advisories), `cargo deny check` (`advisories ok, bans ok, licenses ok, sources ok`)  
- **Double Security Scan (Pass 1 Static + Pass 2 Dynamic Penetration & Signed Updater E2E):**  
  - Pass 1: `24/27` crates `#![forbid(unsafe_code)]` at crate root (`pe-ffi`, `pe-installer-win`, and `pe-shm-win` isolate OS/C-ABI bindings, with `pe-installer-win/src/cli.rs` `#![forbid(unsafe_code)]`); `0` TLS bypasses; `0` `cmd.exe` calls; `0` `.pem`/`.key`/secret leaks; `0` added `//` or `/*` comments; `dumpbin /EXPORTS pe_ffi.dll` verified **`62`** exported `pe_*` C-ABI symbols (including `pe_audio_dsp_set_clock_ratio`)  
  - Pass 2: `phase8_security_audit` (`2/2 PASS`); SSRF cloud metadata (`169.254.169.254`) & loopback (`127.0.0.1`) blocked; SMB `../../` traversal blocked with password redacted; RTSP embedded password redacted; `pe_library_record_watch_later` refused `https://` URLs (`0`) while allowing local files (`1`); live Ed25519 signed updater E2E verified (`1.9.3.1.1 -> 1.9.3.1.2` `signed_verified=true`, 1-byte tampered `.sig` rejected, installer download + SHA-256 verified, bad SHA-256 rejected with zero leftover file, live GitHub HTTPS API reachable)  
- **Offline Ed25519 Release Manifest Signing (`1.9.3.1.2`):** `dist/update-manifest.json` (`channel: "main"`, `version: "1.9.3.1.2"`) + `.sig` verified via `openssl pkeyutl -verify`: **`Signature Verified Successfully` (`EXIT=0`)**  
- **Live Runtime Self-Tests (`installedbeta\`):** `shm_benchmark` (`1.71 µs/read`, `307.5 Gbps`, `1023/1024` hits), `SMB -> UNC` (`\\nas.local\movies\demo.mkv`), live `pe_ffi.dll` P/Invoke (`1.9.3.1.2`, `dsp_clock_frames=480`, `hdr_sub_200nit_luma=196`, `rg=-6dB -> 0.5012`), `installedbeta\` **`6/6`** matching SHA-256 hashes, and live `mpc-pe64.exe` GUI launch (`alive=True, title='MPC-PE x64 1.9.3.1.2', stray=0`)  
- **Verified Binary SHA-256 Hashes (`dist\windows-x64\` & `install\`):**  
  - `mpc-pe64.exe` (`34,861,568` B): `A84078916E61391371D7FDA9DF31C6C21278E80A7E2EB354E12EBF0AA782C843`  
  - `MPCBEShellExt64.dll` (`187,904` B): `E9E006DBE6EDB78B316038EB39F93A5E257078A133D4329DB3488EAD39C828F2`  
  - `stream-core.exe` (`2,472,960` B): `220D03256329FDDFBED6C4AD0651195214EB523C3F59619A2C84EC6C4E1D5E19`  
  - `pe_ffi.dll` (`820,736` B): `04C49009B999F55D83E995AB902A23055C356411DB8314C1E8365E576A4FE41A`  
  - `yt-dlp.exe` (`23,676,803` B, `2026.12.12`): `4ECF269CF8D492DF9A1E5C8B52658A2B531BB18CB7739045229707FA3D8C76B6`  
  - `MpcVideoRenderer64.ax` (`1,128,960` B, `0.11.1.2636`): `7D93EE392053F956EDACC5EC00E6A58B8424F9EA19B6F883A1CFED683AC8AA04`  
  - `MPC-PE-Portable-Setup.exe` (`38,374,400` B): `041B7ADAC673400E4727C0E96C5C8311C3CF40B6BF3D232660CFC3F22720C870`

---

## MPC-PE 1.9.3.1.1
> Tag: `1.9.3.1.1` · Date: `2026-12-18` · Channel: `main` (`Latest`)

**Initial Public Baseline**  
Pure-Rust multi-worker HTTP/1.1 streaming daemon (`stream-core`), bounded upcoming-only RAM buffer (`<= 3.2 GiB`), `200 OK` sequential streaming + no-Cues MKV/AVI black-screen fix, `10s–100s` warm hot-start, dual-stream `S/2` pacing, bundled `MpcVideoRenderer64.ax` (`0.11.1`) + automatic `EVR`/`EVR-CP` fallback, customizable `Bar / HUD` telemetry, and portable installer.

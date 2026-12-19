# MPC-PE (Pink Edition) — Changelog & Verification (`@code_ec`)

**Version Scheme:** `1.9.3.2.2` (`beta` — `1.9.3` = upstream MPC-BE base; `.2.2` = `@code_ec` **MPC-PE — Pink Edition** progressing toward `x.x.x.2.5`)  
**Author & Publisher:** **@code_ec** ([https://t.me/code_ec](https://t.me/code_ec))  
**Base Attribution:** Built on open-source MPC-BE (`1.9.3`) by **aleksoid1978 & others** (MPC-BE, MPC Video Renderer, FFmpeg, Rust — GPLv3).

---

## Release Stack Index

| Release | Tag | Date | Channel | Upstream Base | Highlights |
|---|---|---|---|---|---|
| **MPC-PE 1.9.3.2.2 (Beta — Pink Edition)** | `1.9.3.2.2-beta` | 2026-12-19 | `beta` (`Pre-release`) | `1.9.3` | Merged duplicate jump-distance & keyframe seek controls in `Ctrl+O → HUD / Seek` with single source of truth `Options (O) → Misc / Playback`, immediate `SaveSettings()`, live `sample-links-test.txt` (`7` playable / `1` dead `404`) |
| **MPC-PE 1.9.3.2.1 (Beta — Pink Edition)** | `1.9.3.2.1-beta` | 2026-12-19 | `beta` (`History`) | `1.9.3` | Selectable `Default Black / Pink Edition #FF5CA8 / White` live Theme switcher, DLNA `AVTransport:1` XML resolver + TV push + `cast_stop`, OpenSubtitles `sub_search` (`Sub Web`), `SEC-05` fixed (`0` `cmd.exe` in `setup_main.cpp`), synced `MPC-PE\MPC-PE-beta` & `MPC-BE-SC` |
| **MPC-PE 1.9.3.2.0 (Beta — Pink Edition)** | `1.9.3.2.0-beta` | 2026-12-19 | `beta` (`History`) | `1.9.3` | Bundled `yt-dlp 2026.12.12`, offline Ed25519 key pinned, `13` Rust crates (`AdaptiveBridge` HLS/DASH, `pe-network`, `pe-installer`, dual-sub ASS merger), Pink `#FF5CA8` theme, `Updates`/`Dual Subs`/`Cast/DLNA` buttons (`67/67` unique tests) |
| **MPC-PE 1.9.3.1.9 (Beta — Pink Edition)** | `1.9.3.1.9-beta` | 2026-12-19 | `beta` (`History`) | `1.9.3` | `11` Rust crates (`pe-hls` + IPC, `pe-demux-mp4`, `pe-demux-mpeg`, `pe-demux-avi`, `16` `pe_ffi.dll` exports, `60/60` tests, `MPC-BE-SC` synced) |
| **MPC-PE 1.9.3.1.8 (Beta — Pink Edition)** | `1.9.3.1.8-beta` | 2026-12-19 | `beta` (`History`) | `1.9.3` | Repo renamed to `MPC-PE`, closed `SEC-01/02/07/08/12/13/14`, strict `clippy -D warnings` gate, live `pe_ffi.dll` in `AboutDlg.cpp` (`55/55` tests) |
| **MPC-PE 1.9.3.1.7 (Beta — Pink Edition)** | `1.9.3.1.7-beta` | 2026-12-18 | `beta` (`History`) | `1.9.3` | `pe-ffi` (`141 KB` `pe_ffi.dll`, `15` C-ABI exports + `pe_ffi.h`), `pe-demux-mkv` EBML/Cue reader, `RunUninstall` Pink cleanup (`54/54` tests) |
| **MPC-PE 1.9.3.1.6 (Beta — Pink Edition)** | `1.9.3.1.6-beta` | 2026-12-18 | `beta` (`History`) | `1.9.3` | Pure-Rust `pe-subtitles` (SRT/VTT/ASS, `O(log N+K)`), `pe-settings` IPC, `pe-audiotools` Mixer matrix (`50/50` tests, `46` `.rs` files) |
| **MPC-PE 1.9.3.1.5 (Beta — Pink Edition)** | `1.9.3.1.5-beta` | 2026-12-18 | `beta` (`History`) | `1.9.3` | Rebrand to **MPC-PE (Pink Edition)**, `pe-types` + `pe-audiotools` pure-Rust Wave 1 crates (`44/44` tests), `MPC-PE-Portable-Setup.exe` (`#FF5CA8` title) |
| **MPC-BE Stream 1.9.3.1.4 (Beta)** | `1.9.3.1.4-beta` | 2026-12-18 | `beta` (`History`) | `1.9.3` | Signed Ed25519 in-place auto-updater (`main` releases), `--wait-pid`/`--relaunch` installer, `settings_store.rs` Wave 1, pure-Rust migration master plan |
| **MPC-BE Stream 1.9.3.1.3 (Beta)** | `1.9.3.1.3-beta` | 2026-12-18 | `beta` (`History`) | `1.9.3` | Unified `Ctrl+O`, multi-link scanner (`.txt`/paste, `<= 50`), `yt-dlp` toggle, `Not Playable` recent-expired sort, `Ctrl+Shift+N` queue |
| **MPC-BE Stream 1.9.3.1.2 (Beta)** | `1.9.3.1.2-beta` | 2026-12-18 | `beta` (`History`) | `1.9.3` | `O(log N)` cache, `15–16 ms` buffered seeks, zero tail-probe wipe, ordered prefetch, customizable seek |
| **MPC-BE Stream 1.9.3.1.1** | `1.9.3.1.1` | 2026-12-18 | `main` (`Latest`) | `1.9.3` | Versioning, open-source credits, portable-only installer, `MPC-BE-SC` deploy, dual-branch setup |
| **MPC-BE Stream 1.9.3.1.0** | `1.9.3.1.0` | 2026-12-17 | History | `1.9.3` | `200 OK` sequential streaming, no-Cues MKV/AVI black-screen fix, `10s–100s` hot-start, `S/2` throttle |
| **MPC-BE Stream 1.9.3.0.4** | `1.9.3.0.4` | 2026-12-17 | History | `1.9.3` | Bundled `MPCVR 0.11.1` + `EVR` fallback, upcoming-only `<= 3.2 GiB` cache, `75 ms` seek coalescing, `Bar / HUD` tab |
| **MPC-BE Stream 1.9.3.0.3** | `1.9.3.0.3` | 2026-12-17 | History | `1.9.3` | Pre-Play track & title auto-detection, warm hot-start playback, instant seekbar/OSD repaint |
| **MPC-BE Stream 1.9.3.0.2** | `1.9.3.0.2` | 2026-12-17 | History | `1.9.3` | Fix bridge `File not found`, HTTP Keep-Alive pool, DNS SSRF cache, live TCP ping, redacted logs |
| **MPC-BE Stream 1.9.3.0.1** | `1.9.3.0.1` | 2026-12-16 | History | `1.9.3` | Initial `stream-core` Rust daemon, MFC Stream UI, WinINet pipe bridge, zero-history privacy |

---

## MPC-PE 1.9.3.2.2 (Beta — Pink Edition)
> Tag: `1.9.3.2.2-beta` · Date: `2026-12-19` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Player (`StreamDlg` — Merged Seek Settings)**  
Removed duplicate `Small`/`Medium`/`Large` edit boxes and duplicate `Keyframe fast seek` checkbox from `Ctrl+O → HUD / Seek`. Jump distances and fast seek now live solely in **`Options (O) → Miscellaneous / Playback`**, with a live-synced summary (`Small: Xs | Medium: Ys | Large: Zs | Fast seek: ON/OFF`), **`Edit in Options (O)...`** button, and immediate `s.SaveSettings()` on `Apply Delay` and `Theme:` changes.

**Verification (`1.9.3.2.2-beta`)**  
- Full `build-all.ps1` passed (`fmt --check`, strict `clippy -D warnings`, **`67/67` unique tests**, `cargo audit` `0` vulns, `cargo deny` ok, MSVC Release x64, `MPC-PE-Portable-Setup.exe` `38,226,432` B SHA-256 `E12DF807A65DACBB984D5A33F3EA9C4C9C3F16F2B02A0750CDD9DCF326A41720`)  
- Signed `dist\update-manifest.json` + `.sig` via offline Ed25519 key  
- Deployed to idle `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\` (`MPC-PE\MPC-PE-beta\` was actively playing PID `61612`, left running undisturbed)

---

## MPC-PE 1.9.3.2.1 (Beta — Pink Edition)
> Tag: `1.9.3.2.1-beta` · Date: `2026-12-19` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Selectable Themes (`Default Black` / `Pink Edition #FF5CA8` / `White (Light)`)**  
Added `nPeThemeMode` (`PeThemeMode`, default `1` = Pink Edition so `#FF5CA8` is visible out of the box with zero layout change, `0` = classic Default Black, `2` = White/Light) in `AppSettings`, gated `DarkTheme.cpp`, `PlayerSeekBar.cpp`, and `PlayerFlyBar.cpp` on `nPeThemeMode`, and added a live **Theme** dropdown in `Ctrl+O → HUD / Seek` calling `SetColor()`, `SetColorTitle()`, `SetColorMenu()`, `FlyBarSetPos()`, and `DarkTheme::RefreshTheme(...)` instantly.

**Upgraded DLNA Cast & Online Subtitle Search (`pe-network`, `stream-core`, `StreamDlg`)**  
Added `parse_avtransport_control_url` in `pe-network/src/dlna.rs`, auto-resolving `<controlURL>` from TV device XML in `cast_dlna_play` + `cast_dlna_stop`, and upgraded `Cast/TV` in `CStreamDlg` to push active HTTP/HTTPS URLs directly to discovered TVs.  
Added `search_opensubtitles` (`mode: "sub_search"`) + **`Sub Web`** button in `CStreamDlg` (HTTPS `api.opensubtitles.com`, user-supplied `OPENSUBTITLES_API_KEY` env var — zero hardcoded keys).

**Installer Hardening (`SEC-05` Fixed)**  
Removed **both** `cmd.exe /c ... del /f /q` calls from `setup_main.cpp` (`SETUP_CMD_EXE_HITS=0`), replacing them with direct Win32 `MoveFileExW(..., nullptr, MOVEFILE_DELAY_UNTIL_REBOOT)`.

**Verification (`1.9.3.2.1-beta`)**  
- `cargo fmt --check`, strict `clippy -D warnings`, **`67/67` unique tests** (`134` executions, `0` failures), `cargo audit` **`107` deps / `1,662` advisories — `0` vulns**, `cargo deny check` ok  
- `openssl pkeyutl -verify`: **`Signature Verified Successfully`** (`OPENSSL_VERIFY_EC=0`)  
- Installed silently to **`C:\Users\VIPIN\Desktop\D\MPC-PE\MPC-PE-beta\`** (registered via `--register`) and **`C:\Users\VIPIN\Desktop\D\MPC-BE-SC\`** (all 5 SHA-256 hashes matched)  
- Live checks: `yt-dlp.exe` (`2026.12.12`), `scan_links` (`yt_dlp_available: true`), `sub_search` (cleanly asks for `OPENSUBTITLES_API_KEY`), `check_update` (`1.9.3.2.1` vs `devclownphp-sketch/MPC-PE`), smoke launch `mpc-be64.exe` (`SMOKE_LAUNCH_ALIVE=True EXIT_CODE=0`)  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,726,400` B): `CF2DBCE0CCAD95F2E13906FD6418A964BF39CD4CC3CF80F0E736E33E9C2CA6BB`  
  - `stream-core.exe` (`2,415,616` B): `B938EE2153165CB6560D3B8A7D6FED2ADD1F050DDA79D05A26F10E44F1B68DC2`  
  - `pe_ffi.dll` (`162,304` B): `E4F1F951B72ECFF1AE68E85E7594DE7C8D719C1046C91B18E121C2E9471689D1`  
  - `MPC-PE-Portable-Setup.exe` (`38,229,504` B): `4E6F0F0E0C300277D15FC8A56E3F8CD119DA855658F0175A238A08BCBC8F9D15`

---

## MPC-PE 1.9.3.2.0 (Beta — Pink Edition)
> Tag: `1.9.3.2.0-beta` · Date: `2026-12-19` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Bundled `yt-dlp` & Ed25519 Update Signing (`SEC-06`)**  
Bundled official SHA-256-verified **`yt-dlp.exe` `2026.12.12`** (`23,676,803` B, `4ECF269CF8D492DF9A1E5C8B52658A2B531BB18CB7739045229707FA3D8C76B6`) inside `MPC-PE-Portable-Setup.exe` and `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\`; `RunUninstall` cleans it up cleanly.  
Generated offline Ed25519 signing key **outside the repository** (`%USERPROFILE%\.mpc-pe-signing\ed25519_private.pem`) and pinned public key hex **`aef2369187ac4fec2981a39a995e6ce6191c2879155f284163be49dc6bb1480e`** into `updater.rs::EMBEDDED_UPDATE_PUBKEY_HEX`. Signed `dist\update-manifest.json` + `.sig` verified with `openssl pkeyutl -verify`.

**Pure-Rust Crates (`packages/`, Now `13` Crates / `72` `.rs` Files / `620,958` B)**  
- **`pe-hls/src/dash.rs`**: Pure-Rust MPEG-DASH `.mpd` parser (`<AdaptationSet>`, `<Representation>`, `<SegmentTemplate>`, `cicp:TransferCharacteristics` / `23001-8` HDR10/HLG detection, strict `http`/`https`).  
- **`stream-core/src/hls_session.rs` (`AdaptiveBridge`)**: Transparent loopback feeder for `.m3u8` (master/media, auto-bitrate variant switching on TS, fMP4 `#EXT-X-MAP` init prepend, `#EXT-X-BYTERANGE`, live refresh loop) and `.mpd` (VOD `SegmentTemplate`), wired directly into `stream-core` `2.0.0` (including post-`yt-dlp` resolved `.m3u8` URLs).  
- **`packages/pe-network/`** (`0.1.0`, `#![forbid(unsafe_code)]`): WebDAV `PROPFIND` XML parser, HTTP autoindex parser, UNC path validator, UPnP/DLNA SSDP discovery (`239.255.255.250:1900`, `<= 3s`), and double-XML-escaped `AVTransport:1` SOAP casting builders (`net_browse`, `cast_discover`, `cast_play` IPC modes).  
- **`pe-subtitles/src/ass.rs`**: Dual-subtitle ASS merger (`merge_dual_tracks`, bottom white `Primary` + top pink `#FF80BE` `Secondary`, override-tag sanitizer) wired via `sub_merge_dual`.  
- **`packages/pe-installer/`** (`0.1.0`, `#![forbid(unsafe_code)]`): Pure-Rust safe install-plan, traversal/symlink validation, and managed-file cleanup foundation (`SEC-05`).

**Pink Edition Theme & `Ctrl+O` Buttons (`PlayerSeekBar`, `DarkTheme`, `PlayerFlyBar`, `StreamDlg`, `SEC-15`)**  
Themed `DarkTheme.cpp` default/focus button borders and slider thumbs (`#FF5CA8` / hover `#FF82BD` / pressed `#FFA8D2`), `PlayerSeekBar.cpp` played gradient and edge pen (while keeping HDR obsidian dark backgrounds), and `PlayerFlyBar.cpp` live HUD text.  
Added **`Updates`** (`UpdateChecker::CheckForUpdate(false)`), **`Dual Subs`** (2-file picker -> merged `.ass`), and **`Cast/DLNA`** (bounded LAN SSDP discovery) buttons in `IDD_STREAM_DLG`.

**Verification (`1.9.3.2.0-beta`)**  
- `cargo fmt --check`: pass  
- `cargo clippy --workspace --all-targets -- -D warnings -A clippy::collapsible_if`: **pass (`0` errors, `0` warnings)**  
- `cargo test --workspace`: **`67/67` unique tests passed** (run twice in `build-all.ps1` = `134` executions, `0` failures)  
- `cargo audit`: **`107` deps / `1,662` advisories — `0` vulnerabilities**  
- `cargo deny check`: **`advisories ok, bans ok, licenses ok, sources ok`**  
- `openssl pkeyutl -verify` on `dist\update-manifest.json` + `.sig`: **`Signature Verified Successfully`** (`OPENSSL_VERIFY_EC=0`)  
- Installed silently to `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\` (`INSTALLER_EXIT_CODE=0`, all 5 binary SHA-256 hashes matched `dist\windows-x64\`)  
- Live installed binary checks: `yt-dlp.exe --version` = `2026.12.12`; `scan_links` (`yt_dlp_available: true`, `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\yt-dlp.exe`); `parse_dash` (`EC=0`, `4k` `Hdr10`); `sub_merge_dual` (`EC=0`, `merged_cues_count: 2`, `#FF80BE` present); `cast_discover` (`EC=0`); `check_update` (`EC=0` vs `devclownphp-sketch/MPC-PE`); smoke launch `mpc-be64.exe` (`SMOKE_LAUNCH_ALIVE=True EXIT_CODE=0`).  
- Exact Rust coverage: **`4.85%`** of non-`ExtLib` code (`620,958` B / `12,799,449` B) · **`0.72%`** of full repo incl. `ExtLib/` (`73,693,304` B)  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,719,232` B): `74F594ECC2DA5A5345FBC29B148052A61B54E0AC9DDF6E168617BAB62F2D9971`  
  - `stream-core.exe` (`2,404,352` B): `9C354F7AB50443698E5E52EBBAA8471B717C896DC1392D1F13B68DE3AAFD3DB8`  
  - `pe_ffi.dll` (`162,304` B): `8CEEEDB73286F1459261D07BE294E24752A91AF986F2CDA583492FB8F1B72FEC`  
  - `yt-dlp.exe` (`23,676,803` B): `4ECF269CF8D492DF9A1E5C8B52658A2B531BB18CB7739045229707FA3D8C76B6`  
  - `MpcVideoRenderer64.ax` (`1,128,960` B): `7D93EE392053F956EDACC5EC00E6A58B8424F9EA19B6F883A1CFED683AC8AA04`  
  - `MPC-PE-Portable-Setup.exe` (`38,222,848` B): `DE2090D51DA9AF1E13A816F4F2939E491748F89DF5B25D45366E149A0D434C77`

**Honest Remaining Scope (Outside This Single Windows Release)**  
Raw SMBv2/3 authentication & SFTP/SSH browser, proprietary encrypted AirPlay 2 & Google Cast v2 casting, online subtitle API key search UI, Android/iOS/macOS/Linux builds, full replacement of legacy C/C++ internals (`setup_main.cpp`, DirectShow/MFC shell), and human visual/interactive verification remain pending.

---

## MPC-PE 1.9.3.1.9 (Beta — Pink Edition)
> Tag: `1.9.3.1.9-beta` · Date: `2026-12-19` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Pure-Rust Crates (`packages/`, Now `11` Crates / `60` `.rs` Files / `523,941` B)**  
Added **`packages/pe-hls/`** (`0.1.0`, `#![forbid(unsafe_code)]`): HLS `.m3u8` master/media playlist parser (`#EXT-X-STREAM-INF`, `VIDEO-RANGE=PQ|HLG`, `#EXT-X-MEDIA`, `#EXT-X-MAP`, `#EXT-X-BYTERANGE`, `#EXT-X-DISCONTINUITY`), `pick_best_variant`, `4 MiB` / `10,000` entry caps, and strict `http`/`https` URI resolution blocking `file://` etc.  
Added **`packages/pe-demux-mp4/`** (`0.1.0`, `#![forbid(unsafe_code)]`): ISOBMFF/MP4/MOV box parser (`ftyp`, `moov`, `mvhd`, `tkhd`, `mdhd`, `hdlr`, `stsd`, `stco`/`co64`, 64-bit `largesize`, `find_top_level_box`, `is_fast_start`, bounded `256` tracks / `250,000` offsets).  
Added **`packages/pe-demux-mpeg/`** (`0.1.0`, `#![forbid(unsafe_code)]`): MPEG-TS/M2TS (`188`/`192`-byte) sync detector and PAT/PMT elementary stream classifier (`H.264`, `HEVC`, `VVC`, `AC-3`, `E-AC-3`, `TrueHD`, `DTS`, `AAC`, `PGS`).  
Added **`packages/pe-demux-avi/`** (`0.1.0`, `#![forbid(unsafe_code)]`): RIFF/AVI (`avih`), WAV (`fmt `/`data`), FLAC (`STREAMINFO`), and Ogg/FLV header readers.  
Wired `pe-hls` into `stream-core` `1.9.0` (`mode: "parse_hls"`) and wired all 4 demuxer crates into `pe-ffi` (`pe_detect_container_id`, **`16` exported C-ABI symbols**).

**Player, Docs & Installer**  
Bumped `brand.rs`, `pe-ffi`, `AboutDlg.cpp`, `UpdateChecker.cpp`, `StreamClient.cpp`, `mplayerc.rc`, and `setup_main.cpp` to **`1.9.3.1.9`**.  
Hardened `.gitignore` (ignoring keys `*.pem`/`*.key`/`.mpc-pe-signing/`, build/temp/archive/log/IDE/cache artifacts, legacy setup EXEs, local `settings.json`/`mpc-be64.ini`; keeping `install/MPC-PE-Portable-Setup.exe` and `apps/windows/filters/MpcVideoRenderer64.ax`).

**Verification (`1.9.3.1.9-beta`)**  
- `cargo fmt --check`: pass  
- `cargo clippy --workspace --all-targets -- -D warnings -A clippy::collapsible_if`: **pass (`0` errors, `0` warnings)**  
- `cargo test --workspace`: **`60/60` passed** across 11 crates (`pe-audiotools` `5`, `pe-demux-avi` `1`, `pe-demux-mkv` `2`, `pe-demux-mp4` `1`, `pe-demux-mpeg` `1`, `pe-ffi` `2`, `pe-hls` `2`, `pe-settings` `2`, `pe-subtitles` `3`, `pe-types` `3`, `stream-core` `38`)  
- `cargo audit`: **`105` deps / `1,662` advisories — `0` vulnerabilities**  
- `cargo deny check`: **`advisories ok, bans ok, licenses ok, sources ok`**  
- `dumpbin /EXPORTS dist\windows-x64\pe_ffi.dll`: **all 16 `pe_*` C-ABI symbols verified**  
- Live `parse_hls` smoke tests: master 4K HDR10 `.m3u8` (`exit 0`, `video_range: "Hdr10"`); `file://` URI rejected (`exit 2`)  
- Live `check_update` (`1.9.3.1.9` vs `devclownphp-sketch/MPC-PE` `1.9.3.1.1`): `exit 0`, `update_available: false`  
- Installed to `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\` (`DEPLOY_19319_EC=0`, all 4 core binary SHA-256 hashes matched `dist\windows-x64\`)  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,711,040` B): `FD1359C348454BE8949C2F202B06DA0C055085181684EBE5138124442507D641`  
  - `stream-core.exe` (`2,231,808` B): `B8582A469ADCCD6D11A2ABC7A3509ADB09C9F16E56D9B0AA19678C54B2464557`  
  - `pe_ffi.dll` (`162,304` B): `9F8007BADFC687F620ED0FD6D70C84CCE7D15BC8F297C718FB8BF2EEF84815FA`  
  - `MPC-PE-Portable-Setup.exe` (`15,062,528` B): `6E3C0474D9304B81FFFAF9B2323521A612C77530881D91E02ED76D0A4197500D`

---

## MPC-PE 1.9.3.1.8 (Beta — Pink Edition)
> Tag: `1.9.3.1.8-beta` · Date: `2026-12-19` · Channel: `beta` (`History`) · Asset: `MPC-PE-Portable-Setup.exe`

**Repository Rename (`STREAM-CORE` → `MPC-PE`)**  
Updated updater endpoint (`DEFAULT_RELEASE_API_URL`), `dev/sign-release.ps1` (`$Repo = 'devclownphp-sketch/MPC-PE'`, key dir `.mpc-pe-signing`), `AGENTS.md`, `rules/AGENT.md`, and plans to `https://github.com/devclownphp-sketch/MPC-PE`.

**Security Hardening Wave 2B (`SEC-01`, `02`, `07`, `08`, `12`, `13`, `14`)**  
- `link_scanner.rs`: full `is_forbidden_ip` + async DNS resolution SSRF check on `yt-dlp` output (`SEC-01`); `is_valid_ytdlp_override_path` basename/no-`..`/symlink guard (`SEC-02`); `symlink_metadata` + `File::take(MAX_LINK_FILE_BYTES + 1)` TOCTOU fix (`SEC-08`); concurrent piped stdout/stderr capped at `16 MiB` / `64 KiB` (`SEC-12`).  
- `logger.rs` & `bridge.rs`: `symlink_metadata` guards on log + `.prev.log` (`SEC-07`); `sanitize_log_header` (`<= 200` chars, control chars stripped); strict single `bps` param capped at `10 GB/s` on `/control/throttle` (`SEC-13`).  
- Enabled `cargo clippy --workspace --all-targets -- -D warnings -A clippy::collapsible_if` inside `scripts/build-all.ps1` (`SEC-14`); fixed `range.rs::is_empty`, `transport.rs::DnsCacheMap`, `updater.rs::is_multiple_of`, and `container_probe.rs` match guards.

**Player Integration**  
Wired live runtime `LoadLibraryExW` + `GetProcAddress` load of `pe_ffi.dll` into `AboutDlg.cpp` (`[Rust 1.9.3.1.8]`), proving real C++ ↔ Rust DLL execution.

**Verification (`1.9.3.1.8-beta`)**  
- `cargo fmt --check`, strict `clippy -D warnings`, `cargo test --workspace` (**`55/55` passed**), `cargo audit` (`101` deps / `0` vulns), `cargo deny check` ok  
- Live `check_update` against `https://api.github.com/repos/devclownphp-sketch/MPC-PE/releases/latest`: `exit 0` (`200 OK`, `latest_version: "1.9.3.1.1"`)  
- Deployed to `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\` (`DEPLOY_19318_EC=0`)  
- Beta SHA-256: `mpc-be64.exe` `859232C07C65135970A7C83C66C88479A3F7E0A9CA239D274B9EEF0ACF0B926E`, `stream-core.exe` `733E8FB6FF94A978A47990EB3E72961F794342E822B2E92297B914250EA4DEF9`, `pe_ffi.dll` `C72F698D856C0A1EFE2F1319650D41486AFEA363C45309945193F93D0A59DE57`

---

## MPC-PE 1.9.3.1.7 (Beta — Pink Edition)
> Tag: `1.9.3.1.7-beta` · Date: `2026-12-18` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Pure-Rust Wave 3 Crates (`packages/`)**  
Added **`packages/pe-ffi/`** (`0.1.0`, `cdylib` + `rlib`, panic-guarded `catch_unwind` + null-checked C-ABI + `include/pe_ffi.h`) exporting **15 symbols** for Windows C++, Linux, Android JNI, and Apple Swift (`pe_version_utf8`, `pe_product_name_utf8`, `pe_pink_accent_rgb`, `pe_parse_timestamp_ticks`, `pe_avg_bitrate_mbps`, `pe_sub_*`, `pe_audio_dither_*`, `pe_audio_build_mix_matrix`).  
Added **`packages/pe-demux-mkv/`** (`0.1.0`, `#![forbid(unsafe_code)]`, only dep `pe-types`): pure-Rust EBML vInt/element parser and Matroska/WebM `Info` / `Tracks` / `Cues` reader with `find_cue_at(ReferenceTime, track_filter)` for cue-accurate seeking.  
Bumped `pe-types` `CURRENT_VERSION` and `stream-core` to `1.9.3.1.7` / `1.7.0`.

**Packaging & Installer**  
Updated `apps/windows/build-windows.ps1` to bundle release **`pe_ffi.dll`** (`144,896` B) into `dist\windows-x64\` and `MPC-PE-Portable-Setup.exe`.  
Fixed `setup_main.cpp::RunUninstall` to remove `MPC-PE Pink Edition` shortcuts, `HKCU` Uninstall entry, legacy `MPC-BE Stream` entries, and `pe_ffi.dll`.  
Bumped `AboutDlg.cpp`, `UpdateChecker.cpp`, `mplayerc.rc`, and `setup_main.cpp` to **`1.9.3.1.7`**.

**Security Hardening Sweep (`dev/plans/07_SECURITY_AUDIT_AND_HARDENING_PLAN.md`)**  
Completed 2-pass static + manual threat-model audit across all Pink Edition crates and C++ helpers: fixed 18 `clippy::not_unsafe_ptr_arg_deref` soundness errors, UTF-8 char-boundary truncation, channel clamp (`<= 32`), and `NaN`/`Inf` matrix checks in `pe-ffi`; enforced non-symlink `.json` / no-`..` paths in `pe-settings`; fixed `ass.rs` `split_at` multi-byte UTF-8 panic + `32 MiB` / `100,000` cue caps; added `256` track / `200,000` cue DoS caps + checked `try_from` in `pe-demux-mkv`; added finite/non-negative gain checks in `mixer.rs`/`dither.rs`; hardened `updater.rs` with `.exe` / no-`..` / symlink / `getrandom` nonce `.part` / 64-hex SHA-256 guards; hardened `setup_main.cpp` with `CoCreateGuid` + `CREATE_NEW` temp `.tar.xz` and `MPC-PE-Update.exe` self-cleanup; updated `StreamClient.cpp` User-Agent to `MPC-PE/1.7`.

**Verification (`1.9.3.1.7-beta`)**  
- `cargo fmt --check`: pass  
- `cargo clippy --workspace --all-targets -- -A clippy::collapsible_if`: **`0` errors**  
- `cargo test --workspace`: **`54/54` passed** across 7 crates (`pe-audiotools` `5`, `pe-demux-mkv` `2`, `pe-ffi` `2`, `pe-settings` `2`, `pe-subtitles` `3`, `pe-types` `3`, `stream-core` `37`)  
- `cargo audit`: **`101` deps / `1,662` advisories — `0` vulnerabilities**  
- `cargo deny check`: **`advisories ok, bans ok, licenses ok, sources ok`**  
- `dumpbin /EXPORTS dist\windows-x64\pe_ffi.dll`: **all 15 `pe_*` C-ABI symbols verified**  
- Installed to `C:\Users\VIPIN\Desktop\D\MPC-BE-SC\` via `MPC-PE-Portable-Setup.exe --silent --shortcuts --dir` (`INSTALLER_EXIT=0`, all 4 core binary SHA-256 hashes matched `dist\windows-x64\`)  
- Live hardened IPC rejection smoke tests: `settings_save` `.exe` (`exit 2`), `settings_save` `..` (`exit 2`), `download_update` `.cmd` (`exit 2`), `download_update` bad SHA-256 (`exit 2`)  
- Beta Rust source footprint: **`52` `.rs` files / `462,954` B**  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,710,016` B): `38A1508514B983EBE9F654FA277BAFC81B13A0A962B58CE534C3082F0BF3CD0A`  
  - `stream-core.exe` (`2,191,872` B): `1F2285412F1AA4277F7A996BD1156E79E58CEC8F421B89693E36E6B9C99E5BAB`  
  - `pe_ffi.dll` (`145,408` B): `EE9C3B433C79C58A8B621FABD8185E22108532F0D2AA3F0C3A7D3AB90F6278D7`  
  - `MPC-PE-Portable-Setup.exe` (`15,034,880` B): `65EB341F3559BAF2C5E80F5E1EAD87AEA87CD9BAEBDE51A6C38E1920986B4209`

**Pending / Remaining Roadmap**  
- Full pure-Rust migration (`pe-demux-mp4`, `pe-demux-mpeg`, `pe-demux-avi`, `pe-i18n`, `pe-installer`, `pe-ui-win32`, replacing C++ filters/MFC dialogs behind `pe_ffi.dll` with golden packet/pixel-diff parity) remains a multi-quarter Waves 3–5 effort.  
- `EMBEDDED_UPDATE_PUBKEY_HEX` in `updater.rs` stays empty until `@code_ec` runs `dev/sign-release.ps1 -Action keygen` offline and pins the public key hex.  
- Live GUI verification on `1.9.3.1.7-beta` and promotion to `main` (`MPC-BE-Stream-Complete`) await manual user approval.

---

## MPC-PE 1.9.3.1.6 (Beta — Pink Edition)
> Tag: `1.9.3.1.6-beta` · Date: `2026-12-18` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Pure-Rust Wave 2 Crates (`packages/`)**  
Added **`packages/pe-subtitles/`** (`0.1.0`, `#![forbid(unsafe_code)]`, zero external deps except `pe-types`): UTF-8/UTF-8-BOM/UTF-16LE/UTF-16BE/Latin-1 decoding, SRT/WebVTT/SSA/ASS parsers (dynamic `Format:` column order, `\N`/`\n`/`\h`, `NOTE`/tag handling), SRT/WebVTT serializers, delay shifting, tag stripping, and sorted prefix-max-end **`O(log N + K)` `active_cues_at` scheduler**.  
Added **`packages/pe-settings/`** (`0.1.0`, `#![forbid(unsafe_code)]`): extracted `settings_store.rs` into dedicated shared `PeSettings` crate (schema v1, Pink Edition accent/audio/subtitle defaults, legacy JSON compatibility, `<= 256 KiB` load guard, NUL-safe atomic `.json.tmp` commit). Kept `stream-core::settings_store` re-exporting `PeSettings` (`StreamCoreSettings` alias) for zero breakage.  
Added **`packages/pe-audiotools/src/mixer.rs`**: pure-Rust channel matrix builder (`mono->stereo`, `stereo->surround`, identity center/surround gain, `5.1`/`7.1` -> stereo ITU `sqrt(1/2)` downmix + LFE option + matrix peak normalization + `apply_interleaved_f32`).  
Wired `stream-core` `1.6.0` to reuse `pe-types` (`CURRENT_VERSION`, `INSTALLER_ASSET_NAME`, `LEGACY_INSTALLER_ASSET_NAME`) as single source of truth and added **`mode: "settings_load"`** and **`mode: "settings_save"`** JSON IPC.

**Player & Installer**  
Bumped `AboutDlg.cpp`, `UpdateChecker.cpp`, `mplayerc.rc`, and `setup_main.cpp` metadata/shortcuts to **`1.9.3.1.6`**.

**Verification (`1.9.3.1.6-beta`)**  
- `cargo fmt --check`: pass  
- `cargo test --workspace`: **`50/50` passed** (`pe-audiotools` `5/5`, `pe-settings` `2/2`, `pe-subtitles` `3/3`, `pe-types` `3/3`, `stream-core` `37/37`)  
- `cargo audit`: **`99` deps / `1,662` advisories — `0` vulnerabilities**  
- `cargo deny check`: **`advisories ok, bans ok, licenses ok, sources ok`**  
- Beta Rust source footprint: **`46` `.rs` files / `431,218` B** (up from `262,905` B pre-`1.9.3.1.4`)  
- Live `settings_save` / `settings_load` IPC smoke test: clamped `seek_small_ms: 25 -> 100`, `subtitle_scale_pct: 999 -> 300`, round-tripped `bass_redirect_cutoff_hz: 140`, `pink_accent_enabled: true` (`exit 0`)  
- Live `check_update` (`1.9.3.1.6` vs `main` `1.9.3.1.1`): `exit 0`, `update_available: false`  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,710,016` B): `6BB14D490C743FC9C3EC382267366268CF50F63475687FAD8065A0DB497D7A5D`  
  - `stream-core.exe` (`2,185,216` B): `DEEB775EAD6AA9CC3A2C872A5C62497D02A271E2FBEDC7DD6D2192A64EA51E1E`  
  - `MPC-PE-Portable-Setup.exe` (`14,965,760` B): `20EC96C4DC4F1E6C396718F06EF080E34A24A31AD0A2714CFD9BC4D91D96DC7B`

**Pending / Caveats**  
- `pe-audiotools` and `pe-subtitles` are verified pure-Rust libraries not yet linked into the C++ DirectShow filter graph (`pe-ffi` C-ABI shim is the next step).  
- `EMBEDDED_UPDATE_PUBKEY_HEX` in `updater.rs` stays empty until `@code_ec` runs `dev/sign-release.ps1 -Action keygen` offline and pins the public key hex.  
- Manual GUI verification of `MPC-PE` Beta (`1.9.3.1.6-beta`) and promotion to `main` (`MPC-BE-Stream-Complete`) await user approval.

---

## MPC-PE 1.9.3.1.5 (Beta — Pink Edition)
> Tag: `1.9.3.1.5-beta` · Date: `2026-12-18` · Channel: `beta` (`Pre-release`) · Asset: [MPC-PE-Portable-Setup.exe](install/MPC-PE-Portable-Setup.exe)

**Rebrand & Pure-Rust Workspace (`packages/`)**  
Rebranded Beta identity from *MPC-BE Stream / Stream Core* to **MPC-PE (`Pink Edition`, accent `#FF5CA8`)** — positioning the player as a feature-rich, multi-system pure-Rust media player rather than a single-purpose stream add-on (remote stays `devclownphp-sketch/STREAM-CORE` and internal `packages/stream-core/` stays intact until repo rename).  
Added **`packages/pe-types/`** (`0.1.0`, `#![forbid(unsafe_code)]`, zero external deps): shared Pink Edition brand constants, `ReferenceTime` (100 ns ticks + `HH:MM:SS.mmm` / SRT timestamp parsing), `FourCc`, `MediaContainer`, `HdrMetadataKind`, `ColorTransfer`/`ColorPrimaries`/`ColorRange`, `PlaybackState`, `MediaResolution`, and bitrate math.  
Added **`packages/pe-audiotools/`** (`0.1.0`, `#![forbid(unsafe_code)]`, zero external deps): pure-Rust port of `AudioTools` fundamentals — `SampleFormat`, PCM converters (`U8`/`S16`/`S24`/`S32`/`F32`/`F64`, planar interleave/deinterleave), deterministic per-channel TPDF `DitherInt16`, and `BassRedirect` 1st-order LFE crossover filter.  
Bumped `stream-core` to `1.5.0`; updated `updater.rs` to prefer `MPC-PE-Portable-Setup.exe` while keeping legacy `MPC-BE-Stream-Portable-Setup.exe` fallback for older `main` releases (`1.9.3.1.1`).

**Player**  
Updated `AboutDlg.cpp` (`PE — Pink Edition`, fixed stale `.1.1` → `.1.5`), `PlayerFlyBar.cpp` (Pink Edition brand tint `RGB(255, 128, 190)` on idle HUD line + tooltip branding), `UpdateChecker.cpp` (`1.9.3.1.5`, `MPC-PE-Update.exe`), and `mplayerc.rc` (`About` credit + `Open Media & Stream` caption).

**Installer**  
Renamed portable installer output to **`MPC-PE-Portable-Setup.exe`** (removing stale `MPC-BE-Stream-Portable-Setup.exe` from Beta `install\`/`dist\`), updated default install folder to `MPC-PE`, shortcuts/uninstall registry keys to `MPC-PE Pink Edition` (`1.9.3.1.5`), and applied `#FF5CA8` Pink Edition accent to the wizard title.

**Verification (`1.9.3.1.5-beta`)**  
- `cargo fmt --check`: pass  
- `cargo test --workspace`: **`44/44` passed** (`pe-types` `3/3`, `pe-audiotools` `4/4`, `stream-core` `37/37`)  
- `cargo audit`: **`97` deps / `1,662` advisories — `0` vulnerabilities**  
- `cargo deny check`: **`advisories ok, bans ok, licenses ok, sources ok`**  
- Beta Rust source footprint: **`36` `.rs` files / `398,621` B** (up from `262,905` B)  
- Beta `install\` folder contents: **`MPC-PE-Portable-Setup.exe` only**  
- Live `check_update` (`1.9.3.1.5` vs `main` `1.9.3.1.1`): `update_available: false`; (`1.9.3.1.0` vs `main` `1.9.3.1.1`): `update_available: true`, legacy asset `MPC-BE-Stream-Portable-Setup.exe` matched cleanly  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,710,016` B): `15408E878DA2DE4F8058634065DAC129EBCC077E22F91A31502D50B74ADC96B5`  
  - `stream-core.exe` (`2,169,856` B): `0CAA86DBCE0070CDC47685E1FDEFE7BEFA52B285D80BC7EE2FEB8229254AE068`  
  - `MPC-PE-Portable-Setup.exe` (`14,973,440` B): `8FEFD19C298EC8B520782F9B26F2844181792733170B053A3DA0A3EE3F02DD3A`

**Pending / Caveats**  
- `pe-audiotools` and `settings_store.rs` are verified pure-Rust Wave 1 library crates; C++ filter/UI integration via `pe-ffi` comes in Wave 2+.  
- `EMBEDDED_UPDATE_PUBKEY_HEX` in `updater.rs` stays empty until `@code_ec` runs `dev/sign-release.ps1 -Action keygen` and pins the public key hex.  
- Live GUI visual check of the Pink Edition HUD/wizard and `main` promotion await manual user approval.

---

## MPC-BE Stream 1.9.3.1.4 (Beta)
> Tag: `1.9.3.1.4-beta` · Date: `2026-12-18` · Channel: `beta` (`Pre-release`) · Asset: [MPC-BE-Stream-Portable-Setup.exe](install/MPC-BE-Stream-Portable-Setup.exe)

**StreamCore**  
Added pure-Rust `updater.rs` (`#![forbid(unsafe_code)]`, crate version `1.4.0`, using already-locked `ring 0.17.14`) querying `devclownphp-sketch/STREAM-CORE` `releases/latest` over HTTPS with strict GitHub host allowlisting, draft/prerelease filtering, 5-part version comparison, Ed25519 manifest signature verification, and streaming `.exe.part` download + size + SHA-256 verification.  
Added `mode: "check_update"` and `mode: "download_update"` JSON IPC in `main.rs`.  
Added portable `settings_store.rs` (`Wave 1` pure-Rust foundation: clamped config struct, atomic `.json.tmp` write + rename, corrupt-JSON default fallback — library-ready, not yet replacing MFC `AppSettings.cpp`).

**Player**  
Replaced upstream `UpdateChecker.cpp` (`Aleksoid1978/MPC-BE` browser redirect) with `stream-core.exe` in-place updater flow: checks `main` stable releases, shows honest signature status (`Ed25519 verified` when `EMBEDDED_UPDATE_PUBKEY_HEX` is pinned, or `Unpinned build (HTTPS GitHub + SHA-256 checked)` while empty), displays release notes + target install directory, asks explicit `MB_YESNO` permission, downloads verified installer to `%TEMP%`, launches silent in-place update with `--wait-pid` + `--relaunch`, and posts `ID_FILE_EXIT` for mandatory automatic restart.  
Updated `IDD_STREAM_DLG` caption in `mplayerc.rc` to `1.9.3.1.4`.

**Installer**  
Added `--wait-pid <pid>` (waits up to `30s` for parent exit before overwriting binaries, returning exit code `2` on timeout) and `--relaunch` (`CreateProcessW` on updated `mpc-be64.exe`) to `setup_main.cpp`.  
Bumped Beta portable installer metadata (`DisplayVersion = 1.9.3.1.4`, `MPC-BE Stream 1.9.3.1.4 (@code_ec)`).

**Tooling & Plans**  
Added offline Ed25519 keygen/manifest signing script (`dev/sign-release.ps1`) storing private keys outside the repo (`%USERPROFILE%\.stream-core-signing\`) and documented the measured non-`ExtLib` pure-Rust migration roadmap in `dev/plans/05_FULL_PURE_RUST_MIGRATION_MASTER_PLAN.md`.

**Verification (`1.9.3.1.4-beta`)**  
- `cargo fmt --check`: pass  
- `cargo test --workspace`: **`37/37` passed** (including `updater_and_settings_tests.rs` `3/3` and `phase1_seek_performance.rs` `4/4`)  
- `cargo audit`: **`95` deps / `1,662` advisories — `0` vulnerabilities**  
- `cargo deny check`: **`advisories ok, bans ok, licenses ok, sources ok`**  
- `dev/sign-release.ps1` isolated temp Ed25519 round-trip: **`OPENSSL_VERIFY_EC=0`** (`PUBLEN=64`, `SIGLEN=128`)  
- Live `check_update` (`1.9.3.1.4` vs `main` `1.9.3.1.1`): `update_available: false`; (`1.9.3.1.0` vs `main` `1.9.3.1.1`): `update_available: true`; untrusted-host `download_update`: rejected (`exit 2`)  
- Live seek regression (`dev/test-seek-beta.ps1`): `BRIDGE_SEEK_PASS max_ms=58.87` (`1.64–23.30 ms` buffered seeks, `16 MiB` buffered / `15 MiB` ahead)  
- Beta binary SHA-256:  
  - `mpc-be64.exe` (`34,709,504` B): `4A16CA5ED5A44BB5D1A4781C36F5051FA0984695E77EC4743F88918159C2A1B2`  
  - `stream-core.exe` (`2,169,856` B): `6E4296BA9706FAD9F553D83B8294F559ACD18685444A981C4637F388D9C412E3`  
  - `MPC-BE-Stream-Portable-Setup.exe` (`14,960,128` B): `62820DF4EE2CD904996A0F6F1103F2F256C301C9EA02BCA10A19B7DA0B6384D4`

**Pending / Caveats**  
- `EMBEDDED_UPDATE_PUBKEY_HEX` in `updater.rs` is intentionally empty until `@code_ec` generates an offline keypair with `dev/sign-release.ps1 -Action keygen` and pins the hex public key for strict Ed25519 enforcement.  
- Live GUI playback seek/updater click-through and `MPC-BE-Stream-Complete` (`main`) promotion await manual user verification.

---

## MPC-BE Stream 1.9.3.1.3 (Beta)
> Tag: `1.9.3.1.3-beta` · Date: `2026-12-18` · Channel: `beta` (`Pre-release`) · Asset: [MPC-BE-Stream-Portable-Setup.exe](install/MPC-BE-Stream-Portable-Setup.exe)

**StreamCore**  
Added pure-Rust `link_scanner.rs` (`#![forbid(unsafe_code)]`, crate version `1.3.0`) extracting, trimming, deduplicating, and probing up to `50` unique `http://` / `https://` links (`<= 512 KiB` pasted text, `<= 2 MiB` UTF-8 `.txt` files, `<= 6` concurrent workers).  
Blocked `.zip`, `.rar`, `.7z`, `.exe`, `.dll`, images, PDFs, NUL bytes, and non-video HTTP content (`text/html`, `application/json`, etc.) via both extension and magic-byte checks.  
Added safe `yt-dlp` detection and resolution (`--no-playlist`, `--no-exec`, `--`, `20s` timeout, SSRF validation) for YouTube, Twitch, Vimeo, TikTok, SoundCloud, Kick, etc.  
Added `mode: "scan_links"` JSON IPC and sticky **most-recently-expired-first** sorting (`expired_at_ms` descending) for `not_playable` results.

**Player**  
Unified `Ctrl+O` (`ID_FILE_OPENFILEURL`) to open `CStreamDlg` directly with **`URL` | `Queue (N)` | `Not Playable (N)` | `Info (i)` | `Advanced` | `HUD / Seek`** tabs.  
Added **`Use yt-dlp`** toggle (`CAppSettings::bYdlEnable`), **`Scan Links`** button, auto-scan on multi-link paste, and **`Browse File...`** filtered strictly to video/audio files and `.txt` link files.  
Added session-RAM queue with automatic background refresh on dialog open, locked **most-recently-expired-first** `Not Playable` error inspector, new non-conflicting **`Ctrl+Shift+N`** (`ID_STREAM_QUEUE_NEXT`) shortcut, near-complete OSD prompt (`<= 30s` or `>= 97%`), and auto-open `Queue` tab on `EC_COMPLETE`.

**Installer**  
Bumped Beta portable installer metadata (`DisplayVersion = 1.9.3.1.3`, `MPC-BE Stream 1.9.3.1.3 (@code_ec)`).

---

## MPC-BE Stream 1.9.3.1.2 (Beta)
> Tag: `1.9.3.1.2-beta` · Date: `2026-12-18` · Channel: `beta` (`Pre-release`) · Asset: [MPC-BE-Stream-Portable-Setup.exe](install/MPC-BE-Stream-Portable-Setup.exe)

**StreamCore**  
Replaced `O(N^2)` `VecDeque::retain` cache management in `buffer.rs` with indexed `BTreeSet` + `BTreeMap` LRU structures (`O(log N)` get, insert, eviction, and gap scan).  
Added `ReadRole::{Playback { epoch }, Probe}` and `playback_epoch` so tail `Cues`/`moov` probes and stale sockets never cancel prefetch, overwrite `playhead_byte`, or wipe the `<= 3,200 MiB` RAM cache.  
Fixed broken `idx + 64` prefetch chaining on buffered seeks using `next_uncached_skipping` and replaced blind worker contention with an ordered sequential-first worker pool (`X+1, X+2, X+3` before distant chunks).  
Raised `bridge.rs` loopback pump step to `1 MiB` (`mpsc::channel(4)`) and bumped crate version to `1.2.0`.

**MatroskaSplitter / BaseSplitterFile**  
Disabled backward `30s` `m_bSupportSubtitlesCueDuration` re-seek loops on HTTP/HTTPS streams (`!m_pFile->IsURL()`), stopping post-seek WinINet socket teardown storms.  
Raised HTTP splitter read cache (`BaseSplitterFile.cpp`) from `64 KB` to `512 KB` while keeping local files at `64 KB`.

**Player**  
Added **Customizable Seek** controls inside `CStreamDlg` (`HUD / Seek` tab): Small/Medium/Large skip seconds (`0.1–3600`), Keyframe fast seek toggle (`fFastSeek`), and Repeat delay (`StreamSeekCoalesceMs`, default `35 ms`, range `0–500 ms`).  
Added `QueryPerformanceCounter` `[mpc-be:seek]` latency logging in `MainFrm.cpp::SeekTo`.

**Installer**  
Bumped Beta portable installer metadata (`DisplayVersion = 1.9.3.1.2`, `MPC-BE Stream 1.9.3.1.2 (@code_ec)`).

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

## Verification & Security Gates (`1.9.3.1.3-beta`)

Executed via `MPC-BE-Stream-Beta\scripts\build-all.ps1` and `dev\test-seek-beta.ps1` (`cargo +stable-x86_64-pc-windows-msvc` + VS 2022 MSVC `Release|x64`):

- **Formatting (`cargo fmt --check`):** Passed (`exit 0`).
- **Rust Test Suite (`cargo test --workspace`):** **`34 / 34` passed (`0` failed, `0` ignored)** across:
  - `container_probe.rs`: `6/6` passed.
  - `integration_streaming_and_bridge.rs`: `8/8` passed.
  - `link_scanner_tests.rs`: `4/4` passed (paragraph extraction/dedup/`50`-cap, `.zip`/`.exe`/oversize/NUL rejection, sticky recent-expired sort, playable/expired/HTML/`yt-dlp`-disabled separation).
  - `phase1_seek_performance.rs`: `4/4` passed (`3,200`-chunk `O(log N)` cache, `6` buffered seeks `< 100 ms` + tail probe cache preservation, prefetch resume beyond buffered window, stale epoch rejection).
  - `phase8_security_audit.rs`: `2/2` passed.
  - `phase9_large_file_benchmarks.rs`: `3/3` passed.
  - `unit_policy_range_math.rs`: `7/7` passed.
- **Security Audits:**
  - `cargo audit`: passed (`exit 0`, `95` crate dependencies scanned, `1,662` advisories loaded).
  - `cargo deny check`: `advisories ok, bans ok, licenses ok, sources ok`.
- **Live `scan_links` Smoke Test (`stream-core.exe`):**
  - `SCAN_PARAGRAPH playable=1 not_playable=3 total=4 ytdlp_avail=False`
  - `ZIP_REJECTED error=unsupported file type '.zip' (only .txt link lists and video files are allowed)`
- **Live Loopback Bridge Seek Probe (`dev\test-seek-beta.ps1 -SkipRustTests`):**
  - `off=0`: `59.17 ms` | `2 MB`: `1.89 ms` | `4 MB`: `1.57 ms` | `1 MB`: `13.14 ms` | `3 MB`: `1.82 ms` | `512 KB`: `13.15 ms`.
  - `buffered_bytes=16777216`, `ahead_bytes=15728640` (`BRIDGE_SEEK_PASS max_ms=59.17`).

---

## Verified Release Binary Checksums (`Windows x64`, Beta `1.9.3.1.3-beta`)

| Artifact | Size | SHA-256 |
|---|---:|---|
| `MPC-BE-Stream-Portable-Setup.exe` (`install\`, Beta) | `14,945,280` B | `535F7C81BA111E65BA2226503307C35D8B4016CDE5BB10324FB3479F3680DC32` |
| `mpc-be64.exe` (`dist\windows-x64\`, Beta) | `34,697,216` B | `2CD5EA0A9C969E2345F076836879D85E46BDB08CF74F19FB86E42BE7327609EF` |
| `stream-core.exe` (`dist\windows-x64\`, Beta) | `2,135,040` B | `1B8A923A05053EFD7CBAEBC68BE652D666B22CC16C86FAA95011F3023272F364` |

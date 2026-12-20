#![forbid(unsafe_code)]

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingEntry {
    pub id: &'static str,
    pub page_id: u32,
    pub page_name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub keywords: &'static str,
    pub control_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    pub entry: SettingEntry,
    pub score: u32,
}

const DEFAULT_OPTIONS_CATALOG: &[SettingEntry] = &[
    SettingEntry {
        id: "player.single_instance",
        page_id: 0,
        page_name: "Player",
        title: "Open Files in Same Player",
        description: "Reuse the running player window or launch a new instance per media file.",
        keywords: "single instance multiple reuse window launch startup player",
        control_id: 0,
    },
    SettingEntry {
        id: "player.history_resume",
        page_id: 0,
        page_name: "Player",
        title: "Remember File Position & History",
        description: "Save recent file history and resume playback from the last watched timestamp.",
        keywords: "resume history recent bookmark continue position remember watched",
        control_id: 0,
    },
    SettingEntry {
        id: "player.portable_ini",
        page_id: 0,
        page_name: "Player",
        title: "Store Settings in Portable File",
        description: "Keep all player preferences inside a portable configuration file beside the executable.",
        keywords: "portable ini config settings backup export reset file",
        control_id: 0,
    },
    SettingEntry {
        id: "player.tray_icon",
        page_id: 0,
        page_name: "Player",
        title: "Show Tray Icon & Minimize",
        description: "Display a notification tray icon and optionally hide to tray when minimized.",
        keywords: "tray icon taskbar minimize background notification area",
        control_id: 0,
    },
    SettingEntry {
        id: "formats.file_assoc",
        page_id: 1,
        page_name: "Formats",
        title: "File Associations & Default Player",
        description: "Register video and audio file extensions so Windows opens them with this player.",
        keywords: "formats associations default player mp4 mkv avi webm mov flac mp3 extension",
        control_id: 0,
    },
    SettingEntry {
        id: "formats.autoplay_context",
        page_id: 1,
        page_name: "Formats",
        title: "Explorer Context Menu & Autoplay",
        description: "Configure right-click Explorer integration and optical disc autoplay actions.",
        keywords: "context menu explorer shell right click autoplay dvd bluray",
        control_id: 0,
    },
    SettingEntry {
        id: "keys.hotkeys",
        page_id: 2,
        page_name: "Keys/Hotkeys",
        title: "Keyboard Shortcuts & Hotkeys",
        description: "Customize global and local keyboard bindings for playback, audio, and window controls.",
        keywords: "hotkey hotkeys key keys shortcut binding keymap media global remap",
        control_id: 0,
    },
    SettingEntry {
        id: "keys.seek_bindings",
        page_id: 2,
        page_name: "Keys/Hotkeys",
        title: "Seek & Jump Key Bindings",
        description: "Assign arrow and modifier keys for short, 5 sec, medium, and long jump distances.",
        keywords: "seek jump key hotkey arrow left right 5 sec 5s forward rewind skip",
        control_id: 0,
    },
    SettingEntry {
        id: "mouse.bindings",
        page_id: 3,
        page_name: "Mouse",
        title: "Mouse Wheel & Click Actions",
        description: "Map mouse clicks, double-click fullscreen toggle, and scroll wheel volume or seek actions.",
        keywords: "mouse wheel scroll click double middle gesture volume seek fullscreen",
        control_id: 0,
    },
    SettingEntry {
        id: "logo.background",
        page_id: 4,
        page_name: "Logo",
        title: "Player Background Logo",
        description: "Choose the built-in idle logo or load a custom image for the empty player viewport.",
        keywords: "logo background idle splash image custom startup picture",
        control_id: 0,
    },
    SettingEntry {
        id: "interface.dark_theme",
        page_id: 5,
        page_name: "Interface",
        title: "Interface Theme & Accent Color",
        description: "Enable dark mode, adjust surface brightness, and set toolbar accent color styling.",
        keywords: "interface theme dark light black pink color accent brightness toolbar ui skin",
        control_id: 0,
    },
    SettingEntry {
        id: "interface.seekbar_preview",
        page_id: 5,
        page_name: "Interface",
        title: "Seekbar Time Preview & Snapshots",
        description: "Show hover timestamps, chapter markers, and video thumbnail previews on the seekbar.",
        keywords: "seek seekbar preview thumbnail hover tooltip chapter marker progress",
        control_id: 0,
    },
    SettingEntry {
        id: "interface.language",
        page_id: 5,
        page_name: "Interface",
        title: "Interface Language",
        description: "Select the display language used across menus, dialogs, and status text.",
        keywords: "language locale translation english ui interface",
        control_id: 0,
    },
    SettingEntry {
        id: "osd.display",
        page_id: 6,
        page_name: "OSD",
        title: "On-Screen Display (OSD)",
        description: "Configure OSD overlay font, size, colors, transparency, and fade duration.",
        keywords: "osd on-screen overlay font text size position timeout fade status",
        control_id: 0,
    },
    SettingEntry {
        id: "osd.statistics",
        page_id: 6,
        page_name: "OSD",
        title: "Playback Statistics & Debug Overlay",
        description: "Toggle frame timing, dropped frames, jitter graphs, and bitrate telemetry via Ctrl+J.",
        keywords: "stats statistics osd hud telemetry fps dropped frames jitter bitrate ctrl+j",
        control_id: 0,
    },
    SettingEntry {
        id: "window.auto_fit",
        page_id: 7,
        page_name: "Window Size",
        title: "Startup Window Size & Auto-Fit",
        description: "Control initial zoom scale, video-to-window fitting, and aspect ratio bounds.",
        keywords: "window size resize auto fit zoom scale aspect ratio monitor border",
        control_id: 0,
    },
    SettingEntry {
        id: "web.remote_control",
        page_id: 8,
        page_name: "Web Interface",
        title: "Web Interface & Remote Control",
        description: "Host the built-in HTTP server to control playback from browsers or mobile devices.",
        keywords: "web remote http port server browser phone lan localhost control api",
        control_id: 0,
    },
    SettingEntry {
        id: "playback.volume_step",
        page_id: 9,
        page_name: "Playback",
        title: "Default Volume & Step Size",
        description: "Set startup volume level, balance, and increment size per wheel or hotkey press.",
        keywords: "volume step balance mute audio loudness level default",
        control_id: 0,
    },
    SettingEntry {
        id: "playback.loop_repeat",
        page_id: 9,
        page_name: "Playback",
        title: "Playback Loop & Auto-Advance",
        description: "Repeat the current media file, stop after finish, or auto-play the next folder item.",
        keywords: "loop repeat playlist next folder auto advance playback end",
        control_id: 0,
    },
    SettingEntry {
        id: "playback.autoload_tracks",
        page_id: 9,
        page_name: "Playback",
        title: "Auto-Load Audio & Subtitles",
        description: "Automatically load external audio tracks, subtitles, and preferred language order.",
        keywords: "autoload audio subtitle subtitles track language preferred external",
        control_id: 0,
    },
    SettingEntry {
        id: "playback.speed_control",
        page_id: 9,
        page_name: "Playback",
        title: "Playback Speed Control",
        description: "Adjust speed step increments for slow motion and fast playback while preserving pitch.",
        keywords: "speed tempo rate slow motion fast forward 1.5x 2x pitch playback",
        control_id: 0,
    },
    SettingEntry {
        id: "dvd.settings",
        page_id: 10,
        page_name: "DVD-Video",
        title: "DVD-Video Menu & Region Settings",
        description: "Configure DVD drive paths, preferred menu languages, angles, and closed captions.",
        keywords: "dvd disc menu region angle closed captions language drive iso",
        control_id: 0,
    },
    SettingEntry {
        id: "capture.tuner",
        page_id: 11,
        page_name: "Video Capture",
        title: "Video Capture & TV Tuner Device",
        description: "Select webcams, capture cards, and BDA TV tuners for live device playback.",
        keywords: "capture tuner tv webcam bda hdmi input live device video",
        control_id: 0,
    },
    SettingEntry {
        id: "youtube.parser",
        page_id: 12,
        page_name: "YouTube/Online",
        title: "YouTube & Online Stream Parser",
        description: "Configure built-in online video parsing, preferred codec selection, and maximum resolution.",
        keywords: "youtube online stream url ytdlp yt-dlp quality format codec vp9 av1 h264",
        control_id: 0,
    },
    SettingEntry {
        id: "youtube.ytdlp_path",
        page_id: 12,
        page_name: "YouTube/Online",
        title: "yt-dlp Integration & Options",
        description: "Point to yt-dlp for YouTube, Twitch, and web streams with custom extractor flags.",
        keywords: "yt-dlp ytdlp youtube twitch bilibili cookies extractor executable online",
        control_id: 0,
    },
    SettingEntry {
        id: "video.renderer",
        page_id: 13,
        page_name: "Video",
        title: "Video Renderer (MPCVR / EVR)",
        description: "Choose MPC Video Renderer, EVR Custom Presenter, or D3D11 output presentation mode.",
        keywords: "mpcvr evr evr-cp renderer video d3d11 dx11 vulkan output exclusive",
        control_id: 0,
    },
    SettingEntry {
        id: "video.hdr_tone_mapping",
        page_id: 13,
        page_name: "Video",
        title: "HDR & Dolby Vision Passthrough",
        description: "Enable HDR10, HLG, and Dolby Vision passthrough or tone mapping to SDR displays.",
        keywords: "hdr hdr10 hdr10+ dolby vision dv hlg bt2020 tone mapping nits mpcvr",
        control_id: 0,
    },
    SettingEntry {
        id: "video.hardware_decode",
        page_id: 13,
        page_name: "Video",
        title: "Hardware Video Decoding (GPU)",
        description: "Use D3D11VA, DXVA2, NVDEC, or Quick Sync GPU decoding for smooth 4K and HEVC playback.",
        keywords: "hardware gpu d3d11 d3d11va dxva2 nvdec qsv cuda vaapi acceleration decode",
        control_id: 0,
    },
    SettingEntry {
        id: "video.shaders",
        page_id: 13,
        page_name: "Video",
        title: "Pixel Shaders & Anime Upscaling",
        description: "Chain pre-resize and post-resize HLSL pixel shaders for sharpening, denoising, and anime4k.",
        keywords: "shader shaders hlsl anime anime4k upscale sharpen fsr cas denoise grain",
        control_id: 0,
    },
    SettingEntry {
        id: "video.debanding",
        page_id: 13,
        page_name: "Video",
        title: "Video Debanding & Dithering",
        description: "Smooth 8-bit color banding gradients in skies, dark scenes, and anime sources.",
        keywords: "deband debanding banding gradient dither color 8bit 10bit anime video",
        control_id: 0,
    },
    SettingEntry {
        id: "video.screenshot",
        page_id: 13,
        page_name: "Video",
        title: "Screenshots & Save Frame Format",
        description: "Configure default screenshot folder, image format, and JPEG or PNG capture quality.",
        keywords: "screenshot snapshot save frame png jpg webp capture folder alt+i",
        control_id: 0,
    },
    SettingEntry {
        id: "video.frame_scaling",
        page_id: 13,
        page_name: "Video",
        title: "Resizer & Chroma Scaling Algorithm",
        description: "Select Lanczos, Bicubic, Spline, or bilinear scaling filters for GPU video resizing.",
        keywords: "resizer scaling chroma lanczos bicubic spline bilinear sharpen gpu quality",
        control_id: 0,
    },
    SettingEntry {
        id: "color.correction",
        page_id: 14,
        page_name: "Color Correction",
        title: "Brightness, Contrast, Hue & Saturation",
        description: "Calibrate video picture brightness, contrast, hue, saturation, and gamma levels.",
        keywords: "color brightness contrast hue saturation gamma calibration video reset",
        control_id: 0,
    },
    SettingEntry {
        id: "sync.vsync_clock",
        page_id: 15,
        page_name: "Sync",
        title: "VSync & Display Refresh Sync",
        description: "Align video presentation with monitor refresh rate to eliminate tearing and judder.",
        keywords: "sync vsync refresh rate stutter judder tearing clock 24fps 60hz 120hz",
        control_id: 0,
    },
    SettingEntry {
        id: "fullscreen.display_mode",
        page_id: 16,
        page_name: "Fullscreen",
        title: "Fullscreen Auto-Change Monitor Mode",
        description: "Switch display refresh rate and resolution automatically when entering fullscreen playback.",
        keywords: "fullscreen monitor display hz refresh rate resolution switch launch",
        control_id: 0,
    },
    SettingEntry {
        id: "fullscreen.exit_behavior",
        page_id: 16,
        page_name: "Fullscreen",
        title: "Fullscreen Controls & Exit Options",
        description: "Control auto-hiding toolbars, cursor hiding, borderless mode, and exit behavior.",
        keywords: "fullscreen hide controls cursor taskbar escape exit borderless exclusive",
        control_id: 0,
    },
    SettingEntry {
        id: "audio.renderer",
        page_id: 17,
        page_name: "Audio",
        title: "Audio Output Device & Renderer",
        description: "Pick WASAPI shared or exclusive audio device, speakers, headphones, or HDMI output.",
        keywords: "audio device renderer wasapi exclusive speakers headphones hdmi spdif output",
        control_id: 0,
    },
    SettingEntry {
        id: "audio.bitstreaming",
        page_id: 17,
        page_name: "Audio",
        title: "Dolby Atmos / DTS Bitstreaming",
        description: "Pass through TrueHD, Atmos, E-AC3, AC3, and DTS-HD surround streams to an AVR receiver.",
        keywords: "dolby atmos truehd dts dts-hd eac3 ac3 bitstream passthrough surround avr audio",
        control_id: 0,
    },
    SettingEntry {
        id: "audio.sync_delay",
        page_id: 17,
        page_name: "Audio",
        title: "Audio Sync & Lip-Sync Delay",
        description: "Shift audio timing earlier or later in milliseconds to fix lip-sync mismatch.",
        keywords: "audio delay sync lip-sync offset ms milliseconds shift timing",
        control_id: 0,
    },
    SettingEntry {
        id: "sound.equalizer",
        page_id: 18,
        page_name: "Sound Processing",
        title: "Audio Equalizer (EQ) & Presets",
        description: "Tune multi-band audio frequencies with bass, vocal, music, and cinema EQ presets.",
        keywords: "audio eq equalizer bands bass treble preset vocal music cinema flat",
        control_id: 0,
    },
    SettingEntry {
        id: "sound.night_mode",
        page_id: 18,
        page_name: "Sound Processing",
        title: "Night Mode & Volume Normalization",
        description: "Compress loud explosions and boost quiet dialogue for comfortable late-night listening.",
        keywords: "night mode normalize normalization compressor dynamic range drc loud quiet dialogue audio",
        control_id: 0,
    },
    SettingEntry {
        id: "sound.bass_redirect",
        page_id: 18,
        page_name: "Sound Processing",
        title: "Bass Redirection & Channel Mixing",
        description: "Route low frequencies to a subwoofer crossover or downmix surround audio to stereo.",
        keywords: "bass subwoofer lfe crossover stereo downmix surround channel mixer audio",
        control_id: 0,
    },
    SettingEntry {
        id: "subtitles.renderer",
        page_id: 19,
        page_name: "Subtitles",
        title: "Subtitle Renderer & Loading",
        description: "Configure SRT, ASS, SSA, WebVTT, and PGS subtitle rendering and automatic track matching.",
        keywords: "subtitle subtitles srt ass ssa vtt pgs renderer autoload track",
        control_id: 0,
    },
    SettingEntry {
        id: "subtitles.delay",
        page_id: 19,
        page_name: "Subtitles",
        title: "Subtitle Timing & Delay Offset",
        description: "Adjust subtitle display delay step intervals to synchronize captions with speech.",
        keywords: "subtitle subtitles delay sync offset timing earlier later ms shift",
        control_id: 0,
    },
    SettingEntry {
        id: "subtitles.misc",
        page_id: 20,
        page_name: "Subtitles Misc",
        title: "Subtitle Search Paths & Download",
        description: "Manage external subtitle folders, online download providers, and character encoding.",
        keywords: "subtitle subtitles download opensubtitles online folder path encoding utf8",
        control_id: 0,
    },
    SettingEntry {
        id: "subtitles.style_font",
        page_id: 21,
        page_name: "Subtitles Style",
        title: "Subtitle Font, Size & Color",
        description: "Customize subtitle font family, text size, outline thickness, shadow, color, and margins.",
        keywords: "subtitle subtitles font size color outline shadow border box style margin position",
        control_id: 0,
    },
    SettingEntry {
        id: "filters.internal",
        page_id: 22,
        page_name: "Internal Filters",
        title: "Internal Source & Transform Filters",
        description: "Enable or disable built-in splitters and decoders for MKV, MP4, AVI, HEVC, AV1, and audio.",
        keywords: "filter filters internal lav splitter decoder mkv mp4 avi h264 hevc av1 gpu hardware d3d11",
        control_id: 0,
    },
    SettingEntry {
        id: "filters.buffer_queue",
        page_id: 22,
        page_name: "Internal Filters",
        title: "Demuxer Buffer & Queue Size",
        description: "Tune internal packet queue memory and read-ahead RAM buffer to prevent playback stutter.",
        keywords: "buffer ram memory cache queue preload read ahead splitter filter stutter",
        control_id: 0,
    },
    SettingEntry {
        id: "filters.external",
        page_id: 23,
        page_name: "External Filters",
        title: "External DirectShow Filters",
        description: "Add, prefer, or block external DirectShow codecs, renderers, and AviSynth processors.",
        keywords: "filter filters external directshow merit prefer block ffdshow avisynth vapoursynth",
        control_id: 0,
    },
    SettingEntry {
        id: "filters.priority",
        page_id: 24,
        page_name: "Filters Priority",
        title: "File Extension Filter Priority",
        description: "Override which source or splitter filter handles specific container file extensions.",
        keywords: "filter filters priority extension override source splitter decoder container",
        control_id: 0,
    },
    SettingEntry {
        id: "misc.seek_jump",
        page_id: 25,
        page_name: "Miscellaneous/Tweaks",
        title: "Seek & Jump Step Sizes (5 sec / Short / Long)",
        description: "Set exact small, 5 sec, medium, and large seek jump durations and fast keyframe seeking.",
        keywords: "seek jump 5 sec 5s step short medium long keyframe delay forward rewind",
        control_id: 0,
    },
    SettingEntry {
        id: "misc.jump_keyframe",
        page_id: 25,
        page_name: "Miscellaneous/Tweaks",
        title: "Fast Keyframe Seeking & Scrubbing",
        description: "Toggle instant keyframe-aligned jumping versus frame-accurate timeline scrubbing.",
        keywords: "seek jump keyframe scrub slider accurate fast 5 sec skip",
        control_id: 0,
    },
    SettingEntry {
        id: "misc.updates_check",
        page_id: 25,
        page_name: "Miscellaneous/Tweaks",
        title: "Auto-Check Updates & Portable Config",
        description: "Check for newer releases automatically and export, import, or reset player settings.",
        keywords: "update updates version check changelog portable backup export import reset",
        control_id: 0,
    },
    SettingEntry {
        id: "misc.playlist_behavior",
        page_id: 25,
        page_name: "Miscellaneous/Tweaks",
        title: "Playlist Panel & Drag-Drop Options",
        description: "Adjust playlist docking, shuffle behavior, sorting, and drag-and-drop queueing.",
        keywords: "playlist queue shuffle repeat dock sort drag drop panel",
        control_id: 0,
    },
    SettingEntry {
        id: "misc.gpu_shader_cache",
        page_id: 25,
        page_name: "Miscellaneous/Tweaks",
        title: "Tweaks, Brightness Steps & Cache",
        description: "Fine-tune thumbnail cache limits, brightness step increments, and buffer tweaks.",
        keywords: "tweak tweaks brightness cache thumbnail ram buffer preload hardware misc",
        control_id: 0,
    },
    SettingEntry {
        id: "pe.theme.default_black",
        page_id: 26,
        page_name: "MPC-PE",
        title: "Theme: Black Classic (Default)",
        description: "Pure OG MPC-BE high-contrast dark theme across player and all dialogs.",
        keywords: "theme black dark default classic amoled oled neutral appearance ui skin color",
        control_id: 22141,
    },
    SettingEntry {
        id: "pe.theme.white_classic",
        page_id: 26,
        page_name: "MPC-PE",
        title: "Theme: White Classic",
        description: "Pure crisp light theme with dark ink and vector toolbar icons across player and dialogs.",
        keywords: "theme white light classic bright day clean appearance ui skin color",
        control_id: 22141,
    },
    SettingEntry {
        id: "pe.theme.pink_dark",
        page_id: 26,
        page_name: "MPC-PE",
        title: "Theme: Pink Black (Pink Dark)",
        description: "Obsidian-rose dark palette paired with vibrant Pink Edition accents.",
        keywords: "theme pink black dark night magenta rose neon accent appearance ui skin color",
        control_id: 22141,
    },
    SettingEntry {
        id: "pe.theme.pink_light",
        page_id: 26,
        page_name: "MPC-PE",
        title: "Theme: Pink Light",
        description: "Pink White light palette with soft pink header gradient and deep plum-ink contrast.",
        keywords: "theme pink white light bright day pastel rose gradient accent appearance ui skin color",
        control_id: 22141,
    },
    SettingEntry {
        id: "pe.seek.distances",
        page_id: 26,
        page_name: "MPC-PE",
        title: "Seek Steps (Small / Medium / Large)",
        description: "Adjust 1s, 5s, and 20s jump steps plus keyframe fast seek with arrow keys or direct value entry.",
        keywords: "seek jump small medium large step 1s 5s 20s fast keyframe arrow left right distance",
        control_id: 22166,
    },
    SettingEntry {
        id: "pe.hud.telemetry",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "HUD Telemetry Overlay",
        description: "Show live network ping, download speed, bitrate, buffer fill, RAM, CPU, and GPU stats.",
        keywords: "hud ping speed bitrate buffer ram cpu gpu latency fps telemetry network stats overlay",
        control_id: 22142,
    },
    SettingEntry {
        id: "pe.stream.repeat_delay",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Repeat & Seek Delay",
        description: "Configure pause delay between loops and debounce timing for repeated 5 sec seek jumps.",
        keywords: "repeat delay seek jump 5 sec 5s loop pause gap timer interval stream",
        control_id: 22148,
    },
    SettingEntry {
        id: "pe.stream.ytdlp",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Stream Resolver (yt-dlp)",
        description: "Resolve YouTube, Twitch, HLS, and DASH URLs directly through yt-dlp in Ctrl+O.",
        keywords: "yt-dlp ytdlp youtube twitch hls m3u8 dash live url stream resolver extractor online",
        control_id: 22149,
    },
    SettingEntry {
        id: "pe.stream.queue",
        page_id: 100,
        page_name: "Ctrl+O Stream & Pink Edition",
        title: "Stream Queue & Playlist Manager",
        description: "Queue upcoming streams, reorder tracks, loop entries, and auto-play the next item.",
        keywords: "queue playlist stream next reorder history autoplay loop watch later",
        control_id: 0,
    },
    SettingEntry {
        id: "pe.updates.ed25519",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Signed In-Place Auto-Updater",
        description: "Verify Ed25519-signed releases and apply in-place upgrades without losing portable settings.",
        keywords: "update updates auto-update ed25519 signed verify sha256 release beta channel install",
        control_id: 22157,
    },
    SettingEntry {
        id: "pe.profiles.auto",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Auto-Profiles (Anime / HDR / Cinema)",
        description: "Automatically switch shaders, debanding, audio presets, and renderer rules by content type.",
        keywords: "profile profiles auto-profile anime hdr cinema resolution format preset shader deband",
        control_id: 22150,
    },
    SettingEntry {
        id: "pe.audio.eq_night",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Pink Edition Audio EQ & Night Mode",
        description: "Enable quick equalizer presets, bass boost, vocal clarity, loudness normalizer, and night mode compression.",
        keywords: "audio eq equalizer night mode bass boost vocal compressor loudnorm ebu r128 dialogue preset",
        control_id: 22152,
    },
    SettingEntry {
        id: "pe.chapters.auto_skip",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Chapter Auto-Skip (Intro / Outro)",
        description: "Automatically skip anime openings, endings, intros, outros, and marked filler chapters.",
        keywords: "chapter chapters skip auto-skip intro outro opening ending filler recap seek jump",
        control_id: 22151,
    },
    SettingEntry {
        id: "pe.ipc.loopback",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Loopback JSON-RPC Control API",
        description: "Enable authenticated 127.0.0.1 local automation API for Stream Deck, scripts, and remote controllers.",
        keywords: "ipc rpc json api loopback localhost automation stream deck discord remote token",
        control_id: 22155,
    },
    SettingEntry {
        id: "pe.hud.position",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Telemetry Position (Toolbar Gap / Top-Right)",
        description: "Move live download speed and forward buffer telemetry between the toolbar gap and top-right overlay.",
        keywords: "hud telemetry toolbar gap top-right position fwd seconds download buffer strip",
        control_id: 22161,
    },
    SettingEntry {
        id: "pe.audio.pitch_speed",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Pitch-Locked Speed Control (WSOLA)",
        description: "Keep voices natural without chipmunk pitch shift when watching at 1.25x to 2.5x speed.",
        keywords: "pitch speed wsola scaletempo2 tempo playback rate audio voice natural replaygain",
        control_id: 22162,
    },
    SettingEntry {
        id: "pe.sub.hdr_nits_cap",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "HDR Subtitle Brightness Cap (Nits)",
        description: "Cap subtitle white luminance (150-300 nits) during HDR10 and Dolby Vision playback to prevent eye strain.",
        keywords: "hdr subtitle brightness nits cap dim blinding dolby vision pq white subtitles",
        control_id: 22163,
    },
    SettingEntry {
        id: "pe.library.watch_later",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Local Watch-Later Per-File Resume",
        description: "Remember exact timestamp, EQ preset, delays, and playback speed for local files only (never signed URLs).",
        keywords: "watch later resume position remember local file history state per-file privacy",
        control_id: 22164,
    },
    SettingEntry {
        id: "pe.profiles.track_rules",
        page_id: 26,
        page_name: "MPC-PE (Pink Edition)",
        title: "Smart Track Language & Title Rules",
        description: "Automatically prefer preferred audio/subtitle languages and Signs & Songs while skipping Commentary/SDH.",
        keywords: "track rules alang slang language preferred forced signs songs commentary sdh auto select",
        control_id: 22165,
    },
    SettingEntry {
        id: "pe.stream.protocols_archive_shm",
        page_id: 100,
        page_name: "Ctrl+O Stream & Pink Edition",
        title: "Shared-Memory Bridge, SMB/RTSP/SRT & Zero-Extract Archives",
        description: "Stream directly over Windows shared memory, SMB/UNC, RTSP, RTMP, SRT, FTP, or stored ZIP/RAR/ISO archives.",
        keywords: "shm shared memory smb unc nas sftp ftp srt rtsp rtmp live zip rar iso archive stream",
        control_id: 0,
    },
    SettingEntry {
        id: "pe.stream.quality_switcher",
        page_id: 100,
        page_name: "Ctrl+O Stream & Pink Edition",
        title: "Stream Quality & Bitrate Switcher",
        description: "Switch HLS, YouTube, and Twitch stream quality from 480p to 1080p, 1440p, 4K, or adaptive.",
        keywords: "quality resolution 4k 1440p 1080p 720p bitrate adaptive abr hls twitch youtube switch",
        control_id: 0,
    },
    SettingEntry {
        id: "pe.stream.ram_buffer",
        page_id: 100,
        page_name: "Ctrl+O Stream & Pink Edition",
        title: "Stream RAM Buffer & Pre-Cache",
        description: "Allocate adaptive RAM read-ahead cache to smooth high-bitrate HLS and online stream playback.",
        keywords: "buffer ram memory cache preload prefetch read ahead stream network stutter hls speed ping",
        control_id: 0,
    },
    SettingEntry {
        id: "pe.command_palette",
        page_id: 100,
        page_name: "Open/Stream",
        title: "Command Palette (Ctrl+K) & MPC-PE Tools Menu",
        description: "Fuzzy launcher and MPC-PE menu for A-B lossless clips, SDH subtitle cleaner, FPS resync, GPU probe, and natural playlist sort.",
        keywords: "command palette ctrl+k tools menu clip sdh subtitle resync playlist sort gpu probe search",
        control_id: 0,
    },
    SettingEntry {
        id: "pe.about.edition",
        page_id: 100,
        page_name: "Ctrl+O Stream & Pink Edition",
        title: pe_types::PRODUCT_FULL_NAME,
        description: "Independent GPLv3 Pink Edition build maintained by @code_ec on top of open-source MPC-BE.",
        keywords: "mpc-pe pink edition theme version about author @code_ec gpl3 mpc-be",
        control_id: 0,
    },
];

const POPULAR_IDS: [&str; 12] = [
    "pe.theme.pink_dark",
    "pe.theme.pink_light",
    "pe.theme.default_black",
    "pe.command_palette",
    "pe.stream.ytdlp",
    "pe.hud.telemetry",
    "video.renderer",
    "video.hdr_tone_mapping",
    "video.hardware_decode",
    "pe.audio.eq_night",
    "subtitles.style_font",
    "misc.seek_jump",
];

pub fn default_options_catalog() -> &'static [SettingEntry] {
    DEFAULT_OPTIONS_CATALOG
}

pub fn search_options(query: &str, max_results: usize) -> Vec<SearchHit> {
    if max_results == 0 {
        return Vec::new();
    }

    let trimmed = query.trim();
    if trimmed.is_empty() {
        return popular_hits(max_results);
    }

    let raw_query_lower = trimmed.to_lowercase();
    let query_tokens = split_words(&raw_query_lower);
    if query_tokens.is_empty() {
        return Vec::new();
    }
    let query_norm = query_tokens.join(" ");

    let mut hits = Vec::new();
    for entry in default_options_catalog() {
        if let Some(score) = score_entry(entry, &raw_query_lower, &query_norm, &query_tokens) {
            hits.push(SearchHit {
                entry: entry.clone(),
                score,
            });
        }
    }

    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| {
                a.entry
                    .title
                    .to_lowercase()
                    .cmp(&b.entry.title.to_lowercase())
            })
            .then_with(|| a.entry.id.cmp(b.entry.id))
    });
    hits.truncate(max_results);
    hits
}

fn popular_hits(max_results: usize) -> Vec<SearchHit> {
    let catalog = default_options_catalog();
    let mut hits = Vec::with_capacity(POPULAR_IDS.len().min(max_results));
    for (idx, id) in POPULAR_IDS.iter().enumerate() {
        if hits.len() >= max_results {
            break;
        }
        if let Some(entry) = catalog.iter().find(|item| item.id == *id) {
            let rank = POPULAR_IDS.len().saturating_sub(idx);
            let score = u32::try_from(rank).unwrap_or(0);
            hits.push(SearchHit {
                entry: entry.clone(),
                score,
            });
        }
    }
    hits
}

fn is_token_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '-' || ch == '+'
}

fn split_words(text: &str) -> Vec<String> {
    text.split(|ch: char| !is_token_char(ch))
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn expand_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    for part in text.split(|ch: char| !is_token_char(ch)) {
        if part.is_empty() {
            continue;
        }
        words.push(part.to_lowercase());
        if part.contains('-') || part.contains('+') {
            for sub in part
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|s| !s.is_empty())
            {
                words.push(sub.to_lowercase());
            }
        }
    }
    words
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut hay_chars = haystack.chars();
    for ch in needle.chars() {
        if !hay_chars.any(|h| h == ch) {
            return false;
        }
    }
    true
}

fn match_word_list(
    words: &[String],
    token: &str,
    token_chars: usize,
    exact: u32,
    prefix: u32,
    contains: u32,
) -> u32 {
    let mut best = 0;
    for word in words {
        if word == token {
            return exact;
        }
        if word.starts_with(token) {
            best = best.max(prefix);
        } else if token_chars >= 3 && word.contains(token) {
            best = best.max(contains);
        }
    }
    best
}

fn score_token(
    token: &str,
    title_words: &[String],
    keyword_words: &[String],
    page_words: &[String],
    desc_words: &[String],
    title_compact: &str,
) -> Option<u32> {
    let token_chars = token.chars().count();
    let mut best = match_word_list(title_words, token, token_chars, 45, 32, 16);

    if best < 45 {
        best = best.max(match_word_list(
            keyword_words,
            token,
            token_chars,
            35,
            24,
            14,
        ));
    }

    if best < 35 {
        best = best.max(match_word_list(page_words, token, token_chars, 28, 18, 12));
    }

    if best < 28 {
        best = best.max(match_word_list(desc_words, token, token_chars, 20, 14, 10));
    }

    if best == 0 && token_chars >= 2 {
        let fuzzy_hit = is_subsequence(token, title_compact)
            || title_words.iter().any(|w| is_subsequence(token, w))
            || keyword_words.iter().any(|w| is_subsequence(token, w))
            || page_words.iter().any(|w| is_subsequence(token, w));
        if fuzzy_hit {
            best = 10;
        }
    }

    if best > 0 { Some(best) } else { None }
}

fn score_entry(
    entry: &SettingEntry,
    raw_query_lower: &str,
    query_norm: &str,
    query_tokens: &[String],
) -> Option<u32> {
    let title_lower = entry.title.to_lowercase();
    let title_words = expand_words(&title_lower);
    let keyword_words = expand_words(entry.keywords);
    let page_words = expand_words(entry.page_name);
    let desc_words = expand_words(entry.description);
    let title_compact: String = title_lower
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();

    let mut score: u32 = 0;
    for token in query_tokens {
        let token_score = score_token(
            token,
            &title_words,
            &keyword_words,
            &page_words,
            &desc_words,
            &title_compact,
        )?;
        score = score.saturating_add(token_score);
    }

    let title_norm = split_words(&title_lower).join(" ");
    if title_lower == raw_query_lower || title_norm == query_norm {
        score = score.saturating_add(100);
    } else if title_lower.starts_with(raw_query_lower) || title_norm.starts_with(query_norm) {
        score = score.saturating_add(60);
    }

    Some(score)
}

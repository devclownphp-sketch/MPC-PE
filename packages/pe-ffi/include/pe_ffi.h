#ifndef MPC_PE_FFI_H
#define MPC_PE_FFI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PeSubtitleHandle PeSubtitleHandle;
typedef struct PeDitherHandle PeDitherHandle;
typedef struct PeAudioDspHandle PeAudioDspHandle;
typedef struct PeLibraryHandle PeLibraryHandle;

const char* pe_version_utf8(void);
const char* pe_product_name_utf8(void);
uint32_t pe_pink_accent_rgb(void);

int32_t pe_parse_timestamp_ticks(const char* utf8, int64_t* out_ticks);
int32_t pe_avg_bitrate_mbps(uint64_t size_bytes, double duration_secs, double* out_mbps);
int32_t pe_detect_container_id(const uint8_t* data, size_t len);

PeSubtitleHandle* pe_sub_open_bytes(const uint8_t* data, size_t len);
size_t pe_sub_cue_count(const PeSubtitleHandle* handle);
size_t pe_sub_active_text_at(const PeSubtitleHandle* handle, int64_t ticks, char* buf, size_t cap);
void pe_sub_shift_ms(PeSubtitleHandle* handle, int64_t delta_ms);
size_t pe_sub_clean_sdh_utf8(const char* raw_utf8, char* buf, size_t cap);
int32_t pe_sub_clean_file_srt(
    const char* in_path_utf8,
    const char* out_path_utf8,
    int32_t strip_sdh,
    double src_fps,
    double dst_fps
);
void pe_sub_free(PeSubtitleHandle* handle);

PeDitherHandle* pe_audio_dither_new(void);
void pe_audio_dither_config(PeDitherHandle* handle, int32_t sample_format_id, size_t channels);
size_t pe_audio_dither_process_f32(PeDitherHandle* handle, const float* src, int16_t* dst, size_t frames);
void pe_audio_dither_free(PeDitherHandle* handle);
size_t pe_audio_eq_preset_gains(int32_t preset_id, float* out_gains_db, size_t out_cap);
PeAudioDspHandle* pe_audio_dsp_new(uint32_t sample_rate, size_t channels);
int32_t pe_audio_dsp_set_eq_preset(PeAudioDspHandle* handle, int32_t preset_id);
void pe_audio_dsp_set_night_mode(PeAudioDspHandle* handle, int32_t enabled);
void pe_audio_dsp_set_loudness(PeAudioDspHandle* handle, int32_t enabled);
void pe_audio_dsp_reset(PeAudioDspHandle* handle);
void pe_audio_dsp_set_pitch_speed(PeAudioDspHandle* handle, double rate, int32_t preserve_pitch);
void pe_audio_dsp_set_replaygain(PeAudioDspHandle* handle, float linear_gain);
void pe_audio_dsp_set_clock_ratio(PeAudioDspHandle* handle, double ratio);
double pe_audio_display_sync_ratio(double video_fps, double display_hz);
size_t pe_audio_dsp_process_f32(PeAudioDspHandle* handle, float* samples_inout, size_t frames);
void pe_audio_dsp_free(PeAudioDspHandle* handle);

int32_t pe_audio_build_mix_matrix(
    uint32_t in_layout,
    uint32_t out_layout,
    double center_level,
    double surround_level,
    double lfe_level,
    int32_t normalize_matrix,
    double* out_coeffs,
    size_t out_cap,
    size_t* out_in_channels,
    size_t* out_out_channels
);

size_t pe_search_options_json(const char* query_utf8, size_t max_results, char* buf, size_t cap);
int32_t pe_search_options_best(const char* query_utf8, uint32_t* out_page_id, char* title_buf, size_t title_cap);

size_t pe_palette_filter_json(const char* query_utf8, size_t max_results, char* buf, size_t cap);
size_t pe_palette_format_stats_json(const char* snapshot_json_utf8, char* buf, size_t cap);
size_t pe_palette_format_stats_page_json(uint32_t page_idx, const char* snapshot_json_utf8, char* buf, size_t cap);

size_t pe_profiles_shader_plan_json(const char* preset_id_utf8, char* buf, size_t cap);
size_t pe_profiles_evaluate_json(const char* ctx_json_utf8, char* buf, size_t cap);

int32_t pe_chapters_classify(const char* title_utf8, double start_secs, double duration_secs, double total_duration_secs);
size_t pe_chapters_find_skip_json(
    const char* chapters_json_utf8,
    int64_t total_ms,
    int64_t position_ms,
    const char* policy_json_utf8,
    char* buf,
    size_t cap
);

PeLibraryHandle* pe_library_new(void);
PeLibraryHandle* pe_library_load_json(const char* path_utf8);
int32_t pe_library_record_progress(
    PeLibraryHandle* handle,
    const char* media_path_utf8,
    uint64_t pos_ms,
    uint64_t dur_ms,
    uint64_t now_ms
);
int32_t pe_library_add_bookmark(
    PeLibraryHandle* handle,
    const char* media_path_utf8,
    const char* name_utf8,
    uint64_t pos_ms,
    uint64_t created_at_ms
);
int32_t pe_library_get_resume_ms(
    const PeLibraryHandle* handle,
    const char* media_path_utf8,
    uint64_t* out_pos_ms
);
int32_t pe_library_save_atomic(const PeLibraryHandle* handle, const char* path_utf8);
void pe_library_free(PeLibraryHandle* handle);

size_t pe_clipper_plan_json(
    const char* input_utf8,
    const char* output_utf8,
    int64_t start_ms,
    int64_t end_ms,
    int32_t copy_streams,
    const int64_t* keyframes_ms,
    size_t keyframe_count,
    char* buf,
    size_t cap
);

size_t pe_ipc_generate_token(char* buf, size_t cap);
int32_t pe_ipc_parse_and_auth_json(
    const char* raw_line_utf8,
    const char* expected_token_utf8,
    char* buf,
    size_t cap
);

size_t pe_playlist_parse_and_sort_json(
    const char* format_utf8,
    const char* raw_utf8,
    int32_t sort_series,
    char* buf,
    size_t cap
);
size_t pe_playlist_export_m3u(const char* items_json_utf8, char* buf, size_t cap);

size_t pe_codec_select_decoder_json(const char* profile_json_utf8, const char* caps_json_utf8, char* buf, size_t cap);
size_t pe_color_inspect_pipeline_json(const char* input_json_utf8, char* buf, size_t cap);
uint8_t pe_color_hdr_sub_brightness(uint32_t target_nits);
size_t pe_profiles_select_tracks_json(const char* req_json_utf8, char* buf, size_t cap);
int32_t pe_library_record_watch_later(
    PeLibraryHandle* handle,
    const char* media_path_utf8,
    uint64_t pos_ms,
    uint64_t dur_ms,
    uint64_t now_ms,
    int32_t audio_track,
    int32_t sub_track,
    int32_t audio_delay_ms,
    int32_t sub_delay_ms,
    int32_t eq_preset,
    uint32_t speed_rate_x100
);
size_t pe_library_get_watch_later_json(const PeLibraryHandle* handle, const char* media_path_utf8, char* buf, size_t cap);

float pe_audio_replaygain_linear_from_db(float track_gain_db, float track_peak, float preamp_db);
size_t pe_shm_benchmark_json(size_t iterations, size_t chunk_bytes, char* buf, size_t cap);
size_t pe_network_classify_url_json(const char* url_utf8, char* buf, size_t cap);
size_t pe_network_smb_to_unc(const char* url_utf8, char* buf, size_t cap);
size_t pe_archive_list_media_json(const char* path_utf8, char* buf, size_t cap);

uint32_t pe_theme_color_bgr(uint8_t theme_id, uint32_t slot);
int32_t pe_theme_is_dark(uint8_t theme_id);
size_t pe_theme_palette_json(uint8_t theme_id, char* buf, size_t cap);
int32_t pe_ui_nav_route_key(
    uint8_t zone,
    uint8_t key,
    size_t list_len,
    ptrdiff_t list_sel,
    uint8_t control_kind,
    int32_t search_has_text,
    int32_t direct_editing,
    int32_t* out_arg
);
double pe_ui_nav_step_clamped(uint32_t preset_id, double current, int32_t direction, int32_t fast);
double pe_ui_nav_parse_clamped(
    uint32_t preset_id,
    const char* raw_utf8,
    double fallback,
    char* out_formatted,
    size_t cap
);
int32_t pe_ui_nav_format_search_card(
    const char* title_utf8,
    const char* page_utf8,
    const char* desc_utf8,
    size_t max_title_chars,
    size_t max_sub_chars,
    char* out_title,
    size_t title_cap,
    char* out_sub,
    size_t sub_cap
);

#ifdef __cplusplus
}
#endif

#endif

#ifndef MPC_PE_FFI_H
#define MPC_PE_FFI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PeSubtitleHandle PeSubtitleHandle;
typedef struct PeDitherHandle PeDitherHandle;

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
void pe_sub_free(PeSubtitleHandle* handle);

PeDitherHandle* pe_audio_dither_new(void);
void pe_audio_dither_config(PeDitherHandle* handle, int32_t sample_format_id, size_t channels);
size_t pe_audio_dither_process_f32(PeDitherHandle* handle, const float* src, int16_t* dst, size_t frames);
void pe_audio_dither_free(PeDitherHandle* handle);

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

#ifdef __cplusplus
}
#endif

#endif

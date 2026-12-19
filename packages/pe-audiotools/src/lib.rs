#![forbid(unsafe_code)]

pub mod bass_redirect;
pub mod convert;
pub mod dither;
pub mod dynamics;
pub mod eq;
pub mod mixer;
pub mod replaygain;
pub mod resampler;
pub mod sample_format;
pub mod wsola;

pub use bass_redirect::{
    BassRedirect, SPEAKER_FRONT_CENTER, SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT,
    SPEAKER_LOW_FREQUENCY,
};
pub use dither::DitherInt16;
pub use dynamics::{LoudnessNormalizer, NightModeCompressor, StereoWidener};
pub use eq::{
    EQ_BAND_COUNT, EQ_BAND_FREQUENCIES, EQ_MAX_CHANNELS, EQ_MAX_GAIN_DB, EQ_MAX_SAMPLE_RATE,
    EQ_MIN_GAIN_DB, EQ_MIN_SAMPLE_RATE, EqPreset, TenBandEq,
};
pub use mixer::{
    LAYOUT_5POINT1, LAYOUT_5POINT1_SIDE, LAYOUT_7POINT1, LAYOUT_MONO, LAYOUT_STEREO, MixMatrix,
    MixerOptions, SPEAKER_BACK_CENTER, SPEAKER_BACK_LEFT, SPEAKER_BACK_RIGHT, SPEAKER_SIDE_LEFT,
    SPEAKER_SIDE_RIGHT, build_mix_matrix,
};
pub use replaygain::{
    MAX_REPLAYGAIN_DB, MIN_REPLAYGAIN_DB, ReplayGainMetadata, ReplayGainMode,
    apply_linear_gain_f32, compute_linear_gain, parse_replaygain_tags,
};
pub use resampler::{
    ClockSyncResampler, MAX_CLOCK_DRIFT_RATIO, MAX_RESAMPLE_CHANNELS, MIN_CLOCK_DRIFT_RATIO,
};
pub use sample_format::SampleFormat;
pub use wsola::{WSOLA_MAX_CHANNELS, WSOLA_MAX_RATE, WSOLA_MIN_RATE, WsolaTimeStretcher};

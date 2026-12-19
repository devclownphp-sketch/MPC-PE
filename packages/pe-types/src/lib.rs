#![forbid(unsafe_code)]

pub mod brand;
pub mod media;
pub mod time;

pub use brand::{
    AUTHOR_HANDLE, AUTHOR_URL, CURRENT_VERSION, MULTI_PLATFORM_MILESTONE, PINK_ACCENT_HEX,
    PINK_ACCENT_RGB, PRODUCT_EDITION, PRODUCT_FULL_NAME, PRODUCT_NAME, UPSTREAM_BASE_VERSION,
};
pub use media::{
    ColorPrimaries, ColorRange, ColorTransfer, FourCc, HdrMetadataKind, MediaContainer,
    MediaResolution, PlaybackState, TrackKind, avg_bitrate_mbps, suggested_throughput_mbps,
};
pub use time::ReferenceTime;

#![forbid(unsafe_code)]

pub mod ebml;
pub mod parser;

pub use ebml::{EbmlHeader, read_element_id, read_element_size, read_float, read_uint};
pub use parser::{MkvCuePoint, MkvHeader, MkvTrack, parse_mkv_slice};

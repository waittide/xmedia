pub mod book;
pub mod comic;
pub mod common;
pub mod error;
pub mod font;
pub mod music;
pub mod video;
pub mod zip_cache;

pub use common::{
    BinaryAsset, decode_text_smart, probe_image_dimensions_bytes, probe_reader_dimensions,
    sniff_image_mime, sniff_raster_image_mime,
};
pub use error::{FormatError, FormatResult};
pub use font::{DetectedFontInfo, FontFormat, inspect_font_bytes, sniff_font_format};
pub use zip_cache::{ZipIndexCacheStats, read_zip_entry_cached, zip_index_cache_stats};

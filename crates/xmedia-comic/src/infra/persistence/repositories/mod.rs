mod chapters;
mod reading;
mod series;

use xmedia_core::domain::error::DomainError;

pub use super::source_repository::SqlxComicSourceRepository;
pub use chapters::SqlxChapterRepository;
pub use reading::SqlxComicReadingRepository;
pub use series::SqlxSeriesRepository;

pub(super) fn db_err(err: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(err.to_string())
}

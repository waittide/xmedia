pub mod repositories;

use xmedia_core::Db;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    SqlColType, SqlColumnSpec, SqlTableCol, ensure_sql_columns, ensure_sql_index, ensure_sql_table,
};

pub async fn ensure_book_indexes(db: &Db) -> DomainResult<()> {
    for (idx, spec) in [
        (
            "idx_books_library_missing_title",
            "book_books (library_id, is_missing, title_lower)",
        ),
        ("idx_books_file_hash", "book_books (file_hash)"),
    ] {
        ensure_sql_index(db, idx, spec).await?;
    }
    Ok(())
}

const BOOK_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::text_nullable("series"),
    SqlColumnSpec::real_nullable("series_index"),
    SqlColumnSpec::real_nullable("rating"),
];

pub async fn ensure_book_schema(db: &Db) -> DomainResult<()> {
    ensure_sql_table(
        db,
        "book_books",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::not_null("format", SqlColType::VarChar),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::not_null("title_lower", SqlColType::VarChar),
            SqlTableCol::not_null("source", SqlColType::Text),
            SqlTableCol::not_null("file_size", SqlColType::BigInt),
            SqlTableCol::not_null("file_hash", SqlColType::VarChar),
            SqlTableCol::nullable("cover_key", SqlColType::Text),
            SqlTableCol::nullable("series", SqlColType::Text),
            SqlTableCol::nullable("series_index", SqlColType::Double),
            SqlTableCol::nullable("rating", SqlColType::Double),
            SqlTableCol::not_null("metadata", SqlColType::Text),
            SqlTableCol::not_null("is_missing", SqlColType::Bool),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_book_books_library_id", "library_id"),
            ("idx_book_books_format", "format"),
            ("idx_book_books_is_missing", "is_missing"),
        ],
    )
    .await?;

    ensure_sql_columns(db, "book_books", BOOK_LEGACY_COLUMNS).await?;

    ensure_sql_table(
        db,
        "book_reading_progresses",
        &[
            SqlTableCol::pk("progress_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("book_id", SqlColType::Uuid),
            SqlTableCol::not_null("location", SqlColType::Text),
            SqlTableCol::not_null("last_read_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_book_reading_progresses_user_id", "user_id"),
            ("idx_book_reading_progresses_book_id", "book_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "book_bookmarks",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("book_id", SqlColType::Uuid),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::nullable("note", SqlColType::Text),
            SqlTableCol::not_null("location", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_book_bookmarks_user_id", "user_id"),
            ("idx_book_bookmarks_book_id", "book_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "book_favorites",
        &[
            SqlTableCol::pk("fav_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("book_id", SqlColType::Uuid),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_book_favorites_user_id", "user_id"),
            ("idx_book_favorites_book_id", "book_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "book_shelves",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::not_null("is_favorite", SqlColType::Bool),
            SqlTableCol::not_null("book_ids", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[("idx_book_shelves_user_id", "user_id")],
    )
    .await?;

    ensure_book_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[tokio::test]
    async fn ensure_book_schema_migrates_legacy_book_books_missing_columns() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("legacy_books.db").display());
        let db = Db::connect(&db_url).await.unwrap();

        db.exec_raw_stmt(
            r#"CREATE TABLE "book_books" (
                "id" BLOB NOT NULL PRIMARY KEY,
                "library_id" BLOB NOT NULL,
                "format" TEXT NOT NULL,
                "title" TEXT NOT NULL,
                "title_lower" TEXT NOT NULL,
                "source" TEXT NOT NULL,
                "file_size" BIGINT NOT NULL,
                "file_hash" TEXT NOT NULL,
                "cover_key" TEXT,
                "metadata" TEXT NOT NULL,
                "is_missing" BOOLEAN NOT NULL,
                "created_at" TEXT NOT NULL,
                "updated_at" TEXT NOT NULL
            )"#,
        )
        .await
        .unwrap();

        ensure_book_schema(&db).await.unwrap();
        ensure_book_schema(&db).await.unwrap();

        assert!(
            db.exec_raw_query("SELECT id, series, series_index, rating FROM book_books LIMIT 1")
                .await
                .is_ok()
        );
    }
}

pub(crate) mod models;
pub mod repositories;

use toasty::Db;
use toasty::schema::{Model, ModelSet};
use tracing::info;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    SqlColumnSpec, ensure_sql_columns, push_model_set, sql_table_exists,
};

use models::{
    BookBookmarkModel, BookFavoriteModel, BookModel, BookReadingProgressModel, BookShelfModel,
};

pub fn register_book_models(set: &mut ModelSet) {
    <BookModel as Model>::register(set);
    <BookReadingProgressModel as Model>::register(set);
    <BookBookmarkModel as Model>::register(set);
    <BookFavoriteModel as Model>::register(set);
    <BookShelfModel as Model>::register(set);
}

const BOOK_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::text_nullable("series"),
    SqlColumnSpec::real_nullable("series_index"),
    SqlColumnSpec::real_nullable("rating"),
];

pub async fn ensure_book_schema(db: &mut Db, database_url: &str) -> DomainResult<()> {
    if !sql_table_exists(db, "book_books").await {
        info!("initializing book database schema via toasty");
        let mut set = ModelSet::new();
        register_book_models(&mut set);
        return push_model_set(database_url, "book database", set).await;
    }

    ensure_sql_columns(db, "book_books", BOOK_LEGACY_COLUMNS).await?;

    let mut missing = ModelSet::new();
    let mut labels = Vec::new();
    if BookReadingProgressModel::all()
        .limit(1)
        .exec(db)
        .await
        .is_err()
    {
        <BookReadingProgressModel as Model>::register(&mut missing);
        labels.push("book_reading_progress");
    }
    if BookBookmarkModel::all().limit(1).exec(db).await.is_err() {
        <BookBookmarkModel as Model>::register(&mut missing);
        labels.push("book_bookmarks");
    }
    if BookFavoriteModel::all().limit(1).exec(db).await.is_err() {
        <BookFavoriteModel as Model>::register(&mut missing);
        labels.push("book_favorites");
    }
    if BookShelfModel::all().limit(1).exec(db).await.is_err() {
        <BookShelfModel as Model>::register(&mut missing);
        labels.push("book_shelves");
    }
    if !labels.is_empty() {
        let joined = labels.join(", ");
        info!("migrating book tables ({joined}) via toasty");
        push_model_set(database_url, &joined, missing).await?;
    }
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
        let mut set = ModelSet::new();
        register_book_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();

        toasty::sql::statement(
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
        .exec(&mut db)
        .await
        .unwrap();

        ensure_book_schema(&mut db, &db_url).await.unwrap();
        ensure_book_schema(&mut db, &db_url).await.unwrap();

        assert!(BookModel::all().limit(1).exec(&mut db).await.is_ok());
    }
}

// Fixture: the corrected patterns. Must produce zero findings.
// Each block mirrors the "instead:" text of the matching rule.

#![forbid(unsafe_code)]

use std::sync::Arc;
use tokio::sync::Semaphore;

pub async fn find(conn: &Connection, id: u64) -> Result<Book, ApiError> {
    let book = conn
        .query_row("SELECT id, title FROM books WHERE id = ?1", (id,), map_book)
        .map_err(ApiError::Database)?;
    Ok(book)
}

pub async fn stream_pdf(path: &Path, max_bytes: u64) -> Result<impl Body, ApiError> {
    let file = tokio::fs::File::open(path).await.map_err(ApiError::Io)?;
    let limited = file.take(max_bytes);
    Ok(ReaderStream::new(limited))
}

pub async fn catalogue_page(conn: &Connection, cursor: Cursor, limit: u32) -> Result<Vec<Book>, ApiError> {
    let stmt = conn
        .prepare_cached(
            "SELECT id, title, sort_key FROM books \
             WHERE (sort_key, id) > (?1, ?2) ORDER BY sort_key, id LIMIT ?3",
        )
        .map_err(ApiError::Database)?;
    stmt.query(BookRow::from(cursor).with_limit(limit))
        .map_err(ApiError::Database)
}

pub async fn publish(queue: &Queue, upload_id: u64, permits: Arc<Semaphore>) -> Result<(), ApiError> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|_| ApiError::ShuttingDown)?;
    queue.send(Job::new(upload_id)).await.map_err(ApiError::Queue)?;
    tracing::info!(upload_id, "queued for publication");
    Ok(())
}

pub fn config() -> Arc<Config> {
    Arc::new(Config::default())
}

pub fn parse_header(header: [u8; 4]) -> u32 {
    u32::from_le_bytes(header)
}

pub fn kind(raw: u8) -> Result<Kind, ParseError> {
    Kind::try_from(raw)
}

#[cfg(test)]
mod tests {
    // Production-only rules do not apply here: panics in tests are assertions.
    #[test]
    fn unwrap_is_fine_in_tests() {
        let v: Option<u8> = Some(1);
        assert_eq!(v.unwrap(), 1);
    }
}

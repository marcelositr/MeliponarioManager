use super::*;

pub async fn complete_transport(
    pool: State<'_, SqlitePool>,
    mut input: CompleteTransport,
) -> Result<TransportReturn, IpcError> {
    input.returned_at = Some(
        time::normalize_or_now(&pool, &input.returned_at, false)
            .await
            .map_err(message)?,
    );
    complete(&pool, input).await.map_err(message)
}

pub async fn list_transport_returns(
    pool: State<'_, SqlitePool>,
    colony_id: String,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<TransportReturn>, IpcError> {
    list_by_colony(
        &pool,
        &colony_id,
        crate::repository::Page::from_options(limit, offset),
    )
    .await
    .map_err(message)
}

pub async fn reopen_transport(
    pool: State<'_, SqlitePool>,
    input: ReopenTransport,
) -> Result<(), IpcError> {
    reopen(&pool, &input.movement_id, &input.reason)
        .await
        .map_err(message)
}

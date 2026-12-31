use super::*;

pub async fn edit_box(pool: &SqlitePool, input: EditBox) -> Result<HiveBox, AppError> {
    let id = required(&input.id, "Caixa")?;
    let code = required(&input.code, "Identificação da caixa")?;
    let reason = required(&input.reason, "Motivo da edição")?;
    let current: Option<(String, String)> =
        sqlx::query_as("SELECT meliponary_id, code FROM boxes WHERE id = ?")
            .bind(&id)
            .fetch_optional(pool)
            .await?;
    let (meliponary_id, current_code) =
        current.ok_or_else(|| AppError::NotFound("Caixa não encontrada.".to_owned()))?;
    if crate::identity::text_key(&current_code) != crate::identity::text_key(&code) {
        crate::identity::ensure_box_code_available(pool, &meliponary_id, &code, Some(&id)).await?;
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let before = get_box(&mut tx, &id).await?;
    sqlx::query(
        "UPDATE boxes
         SET code = ?, model = ?, material = ?, location_note = ?, notes = ?,
             updated_at = datetime('now','localtime')
         WHERE id = ?",
    )
    .bind(code)
    .bind(optional(&input.model)?)
    .bind(optional(&input.material)?)
    .bind(optional(&input.location_note)?)
    .bind(optional(&input.notes)?)
    .bind(&id)
    .execute(&mut *tx)
    .await?;
    let after = get_box(&mut tx, &id).await?;
    audit::record_tx(
        &mut tx,
        "box",
        &id,
        "edit",
        &reason,
        Some(audit::value(&before)?),
        Some(audit::value(&after)?),
    )
    .await?;
    tx.commit().await?;
    Ok(after)
}

pub async fn delete_box(pool: &SqlitePool, input: EntityAction) -> Result<(), AppError> {
    let id = required(&input.id, "Caixa")?;
    let reason = required(&input.reason, "Motivo da exclusão")?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let used: bool = sqlx::query_scalar(
        "SELECT
            EXISTS(SELECT 1 FROM colony_box_occupancies WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM box_maintenance_records WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM colony_events WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM inspections WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM feedings WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM production_records WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM colony_lifecycle_records WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM colony_movements WHERE from_box_id = ? OR to_box_id = ?)
            OR EXISTS(SELECT 1 FROM box_state_records WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM scheduled_tasks WHERE box_id = ?)
            OR EXISTS(SELECT 1 FROM colony_divisions WHERE source_box_id = ?)",
    )
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .bind(&id)
    .fetch_one(&mut *tx)
    .await?;
    if used {
        return Err(AppError::Validation(
            "Esta caixa possui histórico. Aposente-a em vez de excluí-la.".to_owned(),
        ));
    }
    let before = get_box(&mut tx, &id).await?;
    sqlx::query("DELETE FROM boxes WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(|_| {
            AppError::Validation(
                "Esta caixa possui histórico. Aposente-a em vez de excluí-la.".to_owned(),
            )
        })?;
    audit::record_tx(
        &mut tx,
        "box",
        &id,
        "delete",
        &reason,
        Some(audit::value(&before)?),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

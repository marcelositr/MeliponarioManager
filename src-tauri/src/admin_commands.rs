use crate::{
    audit::{self, AuditRecord},
    domain::{Colony, HiveBox, Meliponary, Species},
    master_data::{self, EditBox, EditColony, EditMeliponary, EditSpecies, EntityAction},
    record_corrections::{
        self, CorrectDivision, CorrectEvent, CorrectFeeding, CorrectInspection, CorrectMaintenance,
        CorrectMovementDetails, CorrectOccupancy, CorrectProduction, UpdateMovementDocument,
        VoidDivision, VoidRecord,
    },
    repository::{self, IpcError},
    reversals::{self, ReverseRecord},
};
use sqlx::SqlitePool;
use tauri::State;

fn message(error: repository::AppError) -> IpcError {
    IpcError::from(error)
}

#[tauri::command]
pub async fn edit_meliponary(
    pool: State<'_, SqlitePool>,
    input: EditMeliponary,
) -> Result<Meliponary, IpcError> {
    master_data::edit_meliponary(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn archive_meliponary(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
) -> Result<Meliponary, IpcError> {
    master_data::archive_meliponary(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn reactivate_meliponary(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
) -> Result<Meliponary, IpcError> {
    master_data::reactivate_meliponary(&pool, input)
        .await
        .map_err(message)
}

// Finding 9: hard deletes require explicit user confirmation validated in
// the backend. The frontend only sends `confirm: true` after the existing
// ReasonDialog ("Excluir definitivamente"); the guarded wrappers below keep
// that check ahead of any mutation and stay directly testable.
async fn delete_meliponary_confirmed(
    pool: &SqlitePool,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    crate::require_confirmation(
        confirm,
        "Confirmação necessária: excluir o meliponário exige confirmação explícita do usuário.",
    )?;
    master_data::delete_meliponary(pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn delete_meliponary(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    delete_meliponary_confirmed(&pool, input, confirm).await
}

#[tauri::command]
pub async fn edit_species(
    pool: State<'_, SqlitePool>,
    input: EditSpecies,
) -> Result<Species, IpcError> {
    master_data::edit_species(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn archive_species(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
) -> Result<Species, IpcError> {
    master_data::archive_species(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn reactivate_species(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
) -> Result<Species, IpcError> {
    master_data::reactivate_species(&pool, input)
        .await
        .map_err(message)
}

async fn delete_species_confirmed(
    pool: &SqlitePool,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    crate::require_confirmation(
        confirm,
        "Confirmação necessária: excluir a espécie exige confirmação explícita do usuário.",
    )?;
    master_data::delete_species(pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn delete_species(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    delete_species_confirmed(&pool, input, confirm).await
}

#[tauri::command]
pub async fn edit_box(pool: State<'_, SqlitePool>, input: EditBox) -> Result<HiveBox, IpcError> {
    master_data::edit_box(&pool, input).await.map_err(message)
}

async fn delete_box_confirmed(
    pool: &SqlitePool,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    crate::require_confirmation(
        confirm,
        "Confirmação necessária: excluir a caixa exige confirmação explícita do usuário.",
    )?;
    master_data::delete_box(pool, input).await.map_err(message)
}

#[tauri::command]
pub async fn delete_box(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    delete_box_confirmed(&pool, input, confirm).await
}

#[tauri::command]
pub async fn edit_colony(
    pool: State<'_, SqlitePool>,
    input: EditColony,
) -> Result<Colony, IpcError> {
    master_data::edit_colony(&pool, input)
        .await
        .map_err(message)
}

async fn delete_colony_confirmed(
    pool: &SqlitePool,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    crate::require_confirmation(
        confirm,
        "Confirmação necessária: excluir a colônia exige confirmação explícita do usuário.",
    )?;
    master_data::delete_colony(pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn delete_colony(
    pool: State<'_, SqlitePool>,
    input: EntityAction,
    confirm: Option<bool>,
) -> Result<(), IpcError> {
    delete_colony_confirmed(&pool, input, confirm).await
}

#[tauri::command]
pub async fn list_audit_records(
    pool: State<'_, SqlitePool>,
    entity_type: String,
    entity_id: String,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<AuditRecord>, IpcError> {
    audit::list_by_entity(
        &pool,
        &entity_type,
        &entity_id,
        crate::repository::Page::from_options(limit, offset),
    )
    .await
    .map_err(message)
}

#[tauri::command]
pub async fn correct_inspection(
    pool: State<'_, SqlitePool>,
    input: CorrectInspection,
) -> Result<(), IpcError> {
    record_corrections::correct_inspection(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_inspection(
    pool: State<'_, SqlitePool>,
    input: VoidRecord,
) -> Result<(), IpcError> {
    record_corrections::void_inspection(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_feeding(
    pool: State<'_, SqlitePool>,
    input: CorrectFeeding,
) -> Result<(), IpcError> {
    record_corrections::correct_feeding(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_feeding(pool: State<'_, SqlitePool>, input: VoidRecord) -> Result<(), IpcError> {
    record_corrections::void_feeding(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_production_record(
    pool: State<'_, SqlitePool>,
    input: CorrectProduction,
) -> Result<(), IpcError> {
    record_corrections::correct_production(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_production_record(
    pool: State<'_, SqlitePool>,
    input: VoidRecord,
) -> Result<(), IpcError> {
    record_corrections::void_production(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_box_maintenance(
    pool: State<'_, SqlitePool>,
    input: CorrectMaintenance,
) -> Result<(), IpcError> {
    record_corrections::correct_maintenance(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_box_maintenance(
    pool: State<'_, SqlitePool>,
    input: VoidRecord,
) -> Result<(), IpcError> {
    record_corrections::void_maintenance(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_colony_event(
    pool: State<'_, SqlitePool>,
    input: CorrectEvent,
) -> Result<(), IpcError> {
    record_corrections::correct_event(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_colony_event(
    pool: State<'_, SqlitePool>,
    input: VoidRecord,
) -> Result<(), IpcError> {
    record_corrections::void_event(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_movement_details(
    pool: State<'_, SqlitePool>,
    input: CorrectMovementDetails,
) -> Result<(), IpcError> {
    record_corrections::correct_movement_details(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_transport(
    pool: State<'_, SqlitePool>,
    input: VoidRecord,
) -> Result<(), IpcError> {
    record_corrections::void_transport(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn update_movement_document(
    pool: State<'_, SqlitePool>,
    input: UpdateMovementDocument,
) -> Result<(), IpcError> {
    record_corrections::update_movement_document(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_movement_document(
    pool: State<'_, SqlitePool>,
    input: VoidRecord,
) -> Result<(), IpcError> {
    record_corrections::void_movement_document(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_colony_division(
    pool: State<'_, SqlitePool>,
    input: CorrectDivision,
) -> Result<(), IpcError> {
    record_corrections::correct_division(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn void_colony_division(
    pool: State<'_, SqlitePool>,
    input: VoidDivision,
) -> Result<(), IpcError> {
    record_corrections::void_division(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn correct_box_occupancy(
    pool: State<'_, SqlitePool>,
    input: CorrectOccupancy,
) -> Result<(), IpcError> {
    record_corrections::correct_occupancy(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn reverse_colony_lifecycle(
    pool: State<'_, SqlitePool>,
    input: ReverseRecord,
) -> Result<(), IpcError> {
    reversals::reverse_lifecycle(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn reverse_colony_movement(
    pool: State<'_, SqlitePool>,
    input: ReverseRecord,
) -> Result<(), IpcError> {
    reversals::reverse_movement(&pool, input)
        .await
        .map_err(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn seeded_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../migrations").run(&pool).await.unwrap();
        for sql in [
            "INSERT INTO meliponaries(id,name) VALUES('m1','Principal')",
            "INSERT INTO species(id,common_name) VALUES('s1','Jataí')",
            "INSERT INTO boxes(id,meliponary_id,code) VALUES('b1','m1','CX-001')",
            "INSERT INTO colonies(id,meliponary_id,species_id,code,installed_at) \
             VALUES('c1','m1','s1','JAT-001','2026-01-01 09:00:00')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        pool
    }

    fn action(id: &str) -> EntityAction {
        EntityAction {
            id: id.to_owned(),
            reason: "Cadastro de teste".to_owned(),
        }
    }

    async fn count(pool: &SqlitePool, table: &str) -> i64 {
        // Table names are internal constants, never user input.
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn hard_deletes_require_explicit_confirmation() {
        let pool = seeded_pool().await;

        // Missing or false confirmation refuses every hard delete and
        // leaves all rows untouched.
        for confirm in [None, Some(false)] {
            let errors = [
                delete_colony_confirmed(&pool, action("c1"), confirm).await,
                delete_box_confirmed(&pool, action("b1"), confirm).await,
                delete_species_confirmed(&pool, action("s1"), confirm).await,
                delete_meliponary_confirmed(&pool, action("m1"), confirm).await,
            ];
            for error in errors {
                let error = error.unwrap_err();
                assert!(
                    error.message.contains("Confirmação necessária"),
                    "{error:?}"
                );
                assert_eq!(error.code, "operation");
            }
            assert_eq!(count(&pool, "colonies").await, 1);
            assert_eq!(count(&pool, "boxes").await, 1);
            assert_eq!(count(&pool, "species").await, 1);
            assert_eq!(count(&pool, "meliponaries").await, 1);
        }

        // With explicit confirmation the deletes execute (dependency order).
        delete_colony_confirmed(&pool, action("c1"), Some(true))
            .await
            .unwrap();
        delete_box_confirmed(&pool, action("b1"), Some(true))
            .await
            .unwrap();
        delete_species_confirmed(&pool, action("s1"), Some(true))
            .await
            .unwrap();
        delete_meliponary_confirmed(&pool, action("m1"), Some(true))
            .await
            .unwrap();
        assert_eq!(count(&pool, "colonies").await, 0);
        assert_eq!(count(&pool, "boxes").await, 0);
        assert_eq!(count(&pool, "species").await, 0);
        assert_eq!(count(&pool, "meliponaries").await, 0);
    }
}

use super::*;
use crate::{
    agenda,
    inspections::{self, CreateInspection},
};
use sqlx::sqlite::SqlitePoolOptions;

#[test]
fn database_error_display_is_safe_for_ipc() {
    let error = AppError::Database(sqlx::Error::RowNotFound);
    assert_eq!(
        error.to_string(),
        "Não foi possível acessar os dados locais."
    );
}

#[test]
fn ipc_error_carries_stable_code_and_public_message() {
    let validation = IpcError::from(AppError::Validation("Valor inválido.".to_owned()));
    assert_eq!(validation.code, "validation");
    assert_eq!(validation.message, "Valor inválido.");

    let not_found = IpcError::from(AppError::NotFound("Registro não encontrado.".to_owned()));
    assert_eq!(not_found.code, "not_found");
    assert_eq!(not_found.message, "Registro não encontrado.");

    // Driver detail never crosses the IPC boundary.
    let database = IpcError::from(AppError::Database(sqlx::Error::RowNotFound));
    assert_eq!(database.code, "database");
    assert_eq!(
        database.message,
        "Não foi possível acessar os dados locais."
    );

    let operation = IpcError::from("Não foi possível gravar o arquivo.".to_owned());
    assert_eq!(operation.code, "operation");

    let legacy =
        IpcError::from("LEGACY_CONFIRMATION_REQUIRED: este backup não possui manifest.".to_owned());
    assert_eq!(legacy.code, "legacy_confirmation_required");
    assert_eq!(legacy.message, "este backup não possui manifest.");
    assert!(!legacy.message.contains("LEGACY_CONFIRMATION_REQUIRED"));
}

#[test]
fn domain_error_display_preserves_user_facing_messages() {
    assert_eq!(
        AppError::Validation("Valor inválido.".to_owned()).to_string(),
        "Valor inválido."
    );
    assert_eq!(
        AppError::NotFound("Registro não encontrado.".to_owned()).to_string(),
        "Registro não encontrado."
    );
}

async fn test_pool() -> SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::migrate!("../migrations").run(&pool).await.unwrap();
    pool
}

async fn seed(pool: &SqlitePool) -> (Meliponary, Species, HiveBox, HiveBox, Colony) {
    let meliponary = create_meliponary(
        pool,
        CreateMeliponary {
            name: "Meliponário principal".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();

    let species = create_species(
        pool,
        CreateSpecies {
            common_name: "Jataí".into(),
            scientific_name: Some("Tetragonisca angustula".into()),
            genus: Some("Tetragonisca".into()),
            notes: None,
        },
    )
    .await
    .unwrap();

    let box_one = create_box(
        pool,
        CreateHiveBox {
            meliponary_id: meliponary.id.clone(),
            code: "CX-001".into(),
            model: None,
            material: None,
            location_note: None,
            notes: None,
        },
    )
    .await
    .unwrap();

    let box_two = create_box(
        pool,
        CreateHiveBox {
            meliponary_id: meliponary.id.clone(),
            code: "CX-002".into(),
            model: None,
            material: None,
            location_note: None,
            notes: None,
        },
    )
    .await
    .unwrap();

    let colony = create_colony(
        pool,
        CreateColony {
            meliponary_id: meliponary.id.clone(),
            species_id: species.id.clone(),
            code: "JAT-001".into(),
            origin_type: Some("historical".into()),
            origin_notes: None,
            installed_at: None,
            mother_colony_id: None,
            notes: None,
        },
    )
    .await
    .unwrap();

    (meliponary, species, box_one, box_two, colony)
}

async fn create_pending_inspection(pool: &SqlitePool, colony_id: &str) -> String {
    inspections::create(
        pool,
        CreateInspection {
            colony_id: colony_id.to_owned(),
            inspected_at: Some("2026-01-10 10:00:00".into()),
            strength: Some("medium".into()),
            queen_present: None,
            laying_status: None,
            food_reserves: None,
            brood_status: None,
            pests_notes: None,
            observations: None,
            actions_taken: None,
            next_inspection_at: Some("2026-03-01 10:00:00".into()),
        },
    )
    .await
    .unwrap();
    agenda::reconcile_inspection(pool, colony_id).await.unwrap();
    sqlx::query_scalar(
        "SELECT id FROM scheduled_tasks
         WHERE colony_id=? AND task_type='inspection' AND status='pending'",
    )
    .bind(colony_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn moving_colony_preserves_box_history_and_updates_derived_agenda_context() {
    let pool = test_pool().await;
    let (_, _, box_one, box_two, colony) = seed(&pool).await;

    place_colony(
        &pool,
        PlaceColony {
            colony_id: colony.id.clone(),
            box_id: box_one.id.clone(),
            started_at: Some("2026-01-01 10:00:00".into()),
            reason: Some("Instalação".into()),
            notes: None,
        },
    )
    .await
    .unwrap();

    let task_id = create_pending_inspection(&pool, &colony.id).await;
    let task_box_before: Option<String> =
        sqlx::query_scalar("SELECT box_id FROM scheduled_tasks WHERE id=?")
            .bind(&task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(task_box_before.as_deref(), Some(box_one.id.as_str()));

    place_colony(
        &pool,
        PlaceColony {
            colony_id: colony.id.clone(),
            box_id: box_two.id.clone(),
            started_at: Some("2026-02-01 10:00:00".into()),
            reason: Some("Troca de caixa".into()),
            notes: None,
        },
    )
    .await
    .unwrap();

    let history_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM colony_box_occupancies WHERE colony_id = ?")
            .bind(&colony.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(history_count, 2);

    let colonies = list_colonies(&pool, Page::default()).await.unwrap();
    assert_eq!(colonies[0].current_box_code.as_deref(), Some("CX-002"));

    let task_after: (String, Option<String>) =
        sqlx::query_as("SELECT id,box_id FROM scheduled_tasks WHERE id=?")
            .bind(&task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(task_after.0, task_id);
    assert_eq!(task_after.1.as_deref(), Some(box_two.id.as_str()));
}

#[tokio::test]
async fn agenda_failure_rolls_back_box_placement() {
    let pool = test_pool().await;
    let (_, _, box_one, box_two, colony) = seed(&pool).await;
    place_colony(
        &pool,
        PlaceColony {
            colony_id: colony.id.clone(),
            box_id: box_one.id.clone(),
            started_at: Some("2026-01-01 10:00:00".into()),
            reason: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    create_pending_inspection(&pool, &colony.id).await;
    sqlx::query(
        "CREATE TRIGGER fail_agenda_context_update
         BEFORE UPDATE ON scheduled_tasks
         WHEN OLD.source_type='inspection'
         BEGIN
           SELECT RAISE(ABORT,'forced agenda failure');
         END",
    )
    .execute(&pool)
    .await
    .unwrap();

    let result = place_colony(
        &pool,
        PlaceColony {
            colony_id: colony.id.clone(),
            box_id: box_two.id,
            started_at: Some("2026-02-01 10:00:00".into()),
            reason: Some("Troca deve falhar".into()),
            notes: None,
        },
    )
    .await;
    assert!(result.is_err());

    let active_box: String = sqlx::query_scalar(
        "SELECT box_id FROM colony_box_occupancies
         WHERE colony_id=? AND ended_at IS NULL",
    )
    .bind(&colony.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active_box, box_one.id);
    let occupancy_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM colony_box_occupancies WHERE colony_id=?")
            .bind(&colony.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(occupancy_count, 1);
}

#[tokio::test]
async fn colony_cannot_be_placed_in_box_from_another_meliponary() {
    let pool = test_pool().await;
    let (_, _, _, _, colony) = seed(&pool).await;

    let other = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Outro meliponário".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();

    let other_box = create_box(
        &pool,
        CreateHiveBox {
            meliponary_id: other.id,
            code: "CX-100".into(),
            model: None,
            material: None,
            location_note: None,
            notes: None,
        },
    )
    .await
    .unwrap();

    let result = place_colony(
        &pool,
        PlaceColony {
            colony_id: colony.id,
            box_id: other_box.id,
            started_at: None,
            reason: None,
            notes: None,
        },
    )
    .await;

    assert!(matches!(result, Err(AppError::Validation(_))));
}

#[tokio::test]
async fn nonactive_box_is_rejected_by_repository() {
    for status in ["maintenance", "retired"] {
        let pool = test_pool().await;
        let (_, _, box_one, _, colony) = seed(&pool).await;
        sqlx::query("UPDATE boxes SET status = ? WHERE id = ?")
            .bind(status)
            .bind(&box_one.id)
            .execute(&pool)
            .await
            .unwrap();

        let result = place_colony(
            &pool,
            PlaceColony {
                colony_id: colony.id,
                box_id: box_one.id,
                started_at: Some("2026-01-01 10:00:00".into()),
                reason: None,
                notes: None,
            },
        )
        .await;

        assert!(matches!(result, Err(AppError::Validation(_))));
    }
}

#[tokio::test]
async fn archived_master_data_cannot_receive_new_operational_children() {
    let pool = test_pool().await;
    let mel = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Arquivado".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    let species = create_species(
        &pool,
        CreateSpecies {
            common_name: "Mandaçaia".into(),
            scientific_name: None,
            genus: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE meliponaries SET archived_at = datetime('now','localtime') WHERE id = ?")
        .bind(&mel.id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE species SET archived_at = datetime('now','localtime') WHERE id = ?")
        .bind(&species.id)
        .execute(&pool)
        .await
        .unwrap();

    assert!(create_box(
        &pool,
        CreateHiveBox {
            meliponary_id: mel.id.clone(),
            code: "CX-X".into(),
            model: None,
            material: None,
            location_note: None,
            notes: None,
        },
    )
    .await
    .is_err());

    let active_mel = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Ativo".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(create_colony(
        &pool,
        CreateColony {
            meliponary_id: active_mel.id,
            species_id: species.id,
            code: "MAN-001".into(),
            origin_type: None,
            origin_notes: None,
            installed_at: None,
            mother_colony_id: None,
            notes: None,
        },
    )
    .await
    .is_err());
}

#[tokio::test]
async fn creation_rejects_normalized_master_data_duplicates_but_keeps_scoped_codes() {
    let pool = test_pool().await;
    let mel = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Meliponário Norte".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        create_meliponary(
            &pool,
            CreateMeliponary {
                name: "  MELIPONÁRIO NORTE  ".into(),
                responsible_name: None,
                location: None,
                notes: None,
            },
        )
        .await,
        Err(AppError::Validation(_))
    ));

    let species = create_species(
        &pool,
        CreateSpecies {
            common_name: "Jataí".into(),
            scientific_name: Some("Tetragonisca angustula".into()),
            genus: Some("Tetragonisca".into()),
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        create_species(
            &pool,
            CreateSpecies {
                common_name: "Outro nome".into(),
                scientific_name: Some("  TETRAGONISCA ANGUSTULA ".into()),
                genus: Some("Outro".into()),
                notes: None,
            },
        )
        .await,
        Err(AppError::Validation(_))
    ));
    create_species(
        &pool,
        CreateSpecies {
            common_name: "Mandaçaia".into(),
            scientific_name: None,
            genus: Some("Melipona".into()),
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        create_species(
            &pool,
            CreateSpecies {
                common_name: " mandaçaia ".into(),
                scientific_name: None,
                genus: Some(" MELIPONA ".into()),
                notes: None,
            },
        )
        .await,
        Err(AppError::Validation(_))
    ));

    create_box(
        &pool,
        CreateHiveBox {
            meliponary_id: mel.id.clone(),
            code: "CX-01".into(),
            model: None,
            material: None,
            location_note: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        create_box(
            &pool,
            CreateHiveBox {
                meliponary_id: mel.id.clone(),
                code: "  cx-01  ".into(),
                model: None,
                material: None,
                location_note: None,
                notes: None,
            },
        )
        .await,
        Err(AppError::Validation(_))
    ));
    create_colony(
        &pool,
        CreateColony {
            meliponary_id: mel.id.clone(),
            species_id: species.id.clone(),
            code: "JAT-01".into(),
            origin_type: None,
            origin_notes: None,
            installed_at: None,
            mother_colony_id: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        create_colony(
            &pool,
            CreateColony {
                meliponary_id: mel.id.clone(),
                species_id: species.id.clone(),
                code: " jat-01 ".into(),
                origin_type: None,
                origin_notes: None,
                installed_at: None,
                mother_colony_id: None,
                notes: None,
            },
        )
        .await,
        Err(AppError::Validation(_))
    ));

    let other_mel = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Meliponário Sul".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    create_box(
        &pool,
        CreateHiveBox {
            meliponary_id: other_mel.id.clone(),
            code: "cx-01".into(),
            model: None,
            material: None,
            location_note: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    create_colony(
        &pool,
        CreateColony {
            meliponary_id: other_mel.id,
            species_id: species.id,
            code: "jat-01".into(),
            origin_type: None,
            origin_notes: None,
            installed_at: None,
            mother_colony_id: None,
            notes: None,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn pagination_limits_and_offsets_list_results() {
    let pool = test_pool().await;
    for name in ["Alfa", "Beta", "Gama"] {
        create_meliponary(
            &pool,
            CreateMeliponary {
                name: name.into(),
                responsible_name: None,
                location: None,
                notes: None,
            },
        )
        .await
        .unwrap();
    }
    let first = list_meliponaries(&pool, Page::from_options(Some(2), None))
        .await
        .unwrap();
    assert_eq!(first.len(), 2);
    let rest = list_meliponaries(&pool, Page::from_options(Some(2), Some(2)))
        .await
        .unwrap();
    assert_eq!(rest.len(), 1);
    assert_ne!(first[0].id, rest[0].id);
    // Default generoso não quebra a UI atual.
    assert_eq!(
        list_meliponaries(&pool, Page::default())
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn oversized_strings_are_rejected() {
    let pool = test_pool().await;
    let error = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "x".repeat(501),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("excede o limite"), "{error}");
    let error = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Principal".into(),
            responsible_name: None,
            location: None,
            notes: Some("x".repeat(4001)),
        },
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("excede o limite"), "{error}");
}

#[tokio::test]
async fn mother_colony_must_match_meliponary_species_and_age() {
    let pool = test_pool().await;
    let (mel, species, _b1, _b2, mother) = seed(&pool).await;
    let other_mel = create_meliponary(
        &pool,
        CreateMeliponary {
            name: "Outro".into(),
            responsible_name: None,
            location: None,
            notes: None,
        },
    )
    .await
    .unwrap();
    let daughter =
        |meliponary_id: String, species_id: String, installed_at: Option<String>| CreateColony {
            meliponary_id,
            species_id,
            code: "JAT-002".into(),
            origin_type: None,
            origin_notes: None,
            installed_at,
            mother_colony_id: Some(mother.id.clone()),
            notes: None,
        };
    // Meliponário diferente da mãe.
    assert!(create_colony(
        &pool,
        daughter(other_mel.id.clone(), species.id.clone(), None)
    )
    .await
    .is_err());
    // Espécie diferente da mãe.
    let other_species = create_species(
        &pool,
        CreateSpecies {
            common_name: "Mandaçaia".into(),
            scientific_name: Some("Melipona quadrifasciata".into()),
            genus: Some("Melipona".into()),
            notes: None,
        },
    )
    .await
    .unwrap();
    assert!(
        create_colony(&pool, daughter(mel.id.clone(), other_species.id, None))
            .await
            .is_err()
    );
    // Filha anterior à entrada da mãe (mãe entrou agora, filha em 2020).
    assert!(create_colony(
        &pool,
        daughter(
            mel.id.clone(),
            species.id.clone(),
            Some("2020-01-01 10:00:00".into())
        )
    )
    .await
    .is_err());
    // Mãe válida: mesmo meliponário/espécie, entrada posterior.
    create_colony(&pool, daughter(mel.id, species.id, None))
        .await
        .unwrap();
}

#[tokio::test]
async fn future_colony_entry_and_future_fact_are_rejected() {
    let pool = test_pool().await;
    let (mel, species, _b1, _b2, colony) = seed(&pool).await;
    assert!(create_colony(
        &pool,
        CreateColony {
            meliponary_id: mel.id,
            species_id: species.id,
            code: "JAT-009".into(),
            origin_type: None,
            origin_notes: None,
            installed_at: Some("2099-01-01 10:00:00".into()),
            mother_colony_id: None,
            notes: None,
        }
    )
    .await
    .is_err());
    let error = inspections::create(
        &pool,
        CreateInspection {
            colony_id: colony.id,
            inspected_at: Some("2099-01-01 10:00:00".into()),
            strength: Some("medium".into()),
            queen_present: None,
            laying_status: None,
            food_reserves: None,
            brood_status: None,
            pests_notes: None,
            observations: None,
            actions_taken: None,
            next_inspection_at: None,
        },
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("futuro"), "{error}");
}

#[tokio::test]
async fn management_after_local_entry_is_accepted_single_clock() {
    // Caso concreto da auditoria (achado 8): colônia entrou às 09h locais
    // e o manejo às 10h locais era rejeitado como anterior à entrada por
    // mistura UTC×local. Aqui: entrada há 2h, manejo há 1h (relógio local).
    let pool = test_pool().await;
    let (_mel, _species, _b1, _b2, colony) = seed(&pool).await;
    sqlx::query(
        "UPDATE colonies SET installed_at = datetime('now','localtime','-2 hours'), \
         created_at = datetime('now','localtime','-2 hours') WHERE id = ?",
    )
    .bind(&colony.id)
    .execute(&pool)
    .await
    .unwrap();
    let managed_at: String = sqlx::query_scalar("SELECT datetime('now','localtime','-1 hour')")
        .fetch_one(&pool)
        .await
        .unwrap();
    inspections::create(
        &pool,
        CreateInspection {
            colony_id: colony.id.clone(),
            inspected_at: Some(managed_at),
            strength: Some("medium".into()),
            queen_present: None,
            laying_status: None,
            food_reserves: None,
            brood_status: None,
            pests_notes: None,
            observations: None,
            actions_taken: None,
            next_inspection_at: None,
        },
    )
    .await
    .unwrap();
    // created_at de cadastro novo nasce no relógio local (trigger 0018).
    let drift_seconds: f64 = sqlx::query_scalar(
        "SELECT ABS(julianday(created_at) - julianday('now','localtime')) * 86400 \
         FROM colonies WHERE id = ?",
    )
    .bind(&colony.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(drift_seconds > 7000.0, "setup do teste: {drift_seconds}");
    let (_m, _s, _x, _y, fresh) = {
        let pool2 = test_pool().await;
        let seeded = seed(&pool2).await;
        let drift: f64 = sqlx::query_scalar(
            "SELECT ABS(julianday(created_at) - julianday('now','localtime')) * 86400 \
             FROM colonies WHERE id = ?",
        )
        .bind(&seeded.4.id)
        .fetch_one(&pool2)
        .await
        .unwrap();
        assert!(drift < 120.0, "created_at fora do relógio local: {drift}s");
        seeded
    };
    let _ = fresh;
}

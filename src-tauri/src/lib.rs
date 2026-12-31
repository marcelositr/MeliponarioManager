mod admin_commands;
mod agenda;
mod agenda_commands;
mod agenda_execution;
mod alerts;
mod attachments;
mod audit;
mod box_states;
mod commands;
mod dashboard;
mod data_management;
mod database;
mod divisions;
mod documents;
mod domain;
mod feeding;
mod history;
mod identity;
mod inspections;
mod lifecycle;
mod maintenance;
mod managed_files;
mod master_data;
mod media;
#[cfg(test)]
mod migration_tests;
mod movements;
mod operational;
mod photo_preview;
mod production;
mod record_centers;
mod record_corrections;
mod record_states;
mod reports;
mod repository;
mod reversals;
mod species_import;
#[cfg(test)]
mod stage4_migration_tests;
#[cfg(test)]
mod stage5c_migration_tests;
mod time;
mod timeline;
mod transport;

use sqlx::SqlitePool;
use tauri::Manager;

/// Finding 9: destructive IPC commands (restore staging and hard deletes)
/// require explicit user confirmation validated in the backend. The
/// frontend only sends `confirm: true` after its existing confirmation
/// dialog; a missing or false value is refused before any side effect.
pub(crate) fn require_confirmation(confirm: Option<bool>, message: &str) -> Result<(), String> {
    if confirm == Some(true) {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

pub fn run() {
    tauri::Builder::default()
        // Single-instance antes de qualquer restore/migration: uma segunda
        // abertura só foca a janela existente (auditoria, achado 4).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            tauri::async_runtime::block_on(data_management::apply_pending_restore(&data_dir))
                .map_err(std::io::Error::other)?;
            std::fs::create_dir_all(data_dir.join("media").join("inspections"))?;
            std::fs::create_dir_all(
                data_dir
                    .join("media")
                    .join("attachments")
                    .join("meliponaries"),
            )?;

            let database_path = data_dir.join("meliponario.db");
            let pool: SqlitePool = match tauri::async_runtime::block_on(
                database::initialize(&database_path),
            ) {
                Ok(pool) => {
                    // Banco (restaurado ou não) abriu e migrou: só agora o
                    // rollback da restauração pode ser descartado.
                    data_management::confirm_restore_applied(&data_dir)
                        .map_err(std::io::Error::other)?;
                    pool
                }
                Err(error) => {
                    // Banco restaurado não abriu/migrou: volta ao estado
                    // anterior em vez de deixar o app sem abrir.
                    let rolled_back = data_management::rollback_pending_restore(&data_dir)
                        .map_err(std::io::Error::other)?;
                    if !rolled_back {
                        return Err(std::io::Error::other(error).into());
                    }
                    eprintln!(
                        "Restauração revertida: o banco restaurado não abriu ({error}). Estado anterior recuperado."
                    );
                    tauri::async_runtime::block_on(database::initialize(&database_path))
                        .map_err(std::io::Error::other)?
                }
            };
            tauri::async_runtime::block_on(agenda::reconcile_all(&pool))
                .map_err(std::io::Error::other)?;
            // Finding 10: remove crash leftovers (.deleting-* tombstones and
            // managed files with no database row) once at startup, before
            // serving commands. Best effort: a sweep failure must not keep
            // the app from opening.
            match tauri::async_runtime::block_on(managed_files::sweep_managed_files(
                &pool, &data_dir,
            )) {
                Ok(report)
                    if report.removed_tombstones > 0 || report.removed_orphans > 0 =>
                {
                    eprintln!(
                        "Limpeza de arquivos gerenciados: {} tombstone(s) e {} órfão(s) removidos.",
                        report.removed_tombstones, report.removed_orphans
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    eprintln!("Limpeza de arquivos gerenciados falhou: {error}");
                }
            }
            app.manage(pool);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_core_summary,
            commands::get_inspection_count,
            commands::get_inspection_photo_count,
            commands::get_event_count,
            commands::get_division_count,
            commands::get_feeding_count,
            commands::get_production_count,
            commands::get_movement_count,
            commands::get_movement_document_count,
            commands::get_alert_count,
            commands::get_box_maintenance_count,
            commands::get_lifecycle_count,
            dashboard::get_dashboard_overview,
            reports::get_operational_report,
            reports::get_production_report,
            reports::get_cost_report,
            reports::get_agenda_report,
            reports::get_colony_report,
            reports::get_meliponary_report,
            reports::export_report_csv,
            data_management::create_full_backup,
            data_management::export_portable_json,
            data_management::generate_management_report,
            data_management::stage_restore,
            managed_files::diagnose_managed_files,
            managed_files::open_managed_attachment,
            managed_files::reveal_managed_attachment,
            managed_files::open_inspection_photo,
            managed_files::reveal_inspection_photo,
            photo_preview::get_inspection_photo_preview,
            attachments::import_meliponary_attachment,
            attachments::list_meliponary_attachments,
            attachments::update_meliponary_attachment,
            attachments::remove_meliponary_attachment,
            species_import::analyze_species_csv,
            species_import::import_species_csv,
            commands::list_alerts,
            commands::create_meliponary,
            commands::list_meliponaries,
            commands::create_species,
            commands::list_species,
            commands::create_box,
            commands::list_boxes,
            commands::change_box_state,
            commands::list_box_state_history,
            commands::create_box_maintenance,
            commands::list_box_maintenance,
            commands::create_colony,
            commands::list_colonies,
            commands::place_colony,
            commands::change_colony_lifecycle,
            commands::list_colony_lifecycle,
            commands::create_inspection,
            commands::list_colony_inspections,
            commands::import_inspection_photo,
            commands::list_inspection_photos,
            commands::list_colony_photos,
            commands::delete_inspection_photo,
            commands::create_colony_event,
            commands::list_colony_events,
            commands::get_colony_timeline,
            commands::create_colony_division,
            commands::list_colony_divisions,
            commands::get_colony_genealogy,
            commands::create_feeding,
            commands::list_colony_feedings,
            commands::create_production_record,
            commands::list_colony_production,
            commands::create_colony_movement,
            commands::list_colony_movements,
            commands::create_movement_document,
            commands::list_movement_documents,
            commands::list_colony_documents,
            commands::get_movement_traceability,
            transport::complete_transport,
            transport::list_transport_returns,
            transport::reopen_transport,
            admin_commands::edit_meliponary,
            admin_commands::archive_meliponary,
            admin_commands::reactivate_meliponary,
            admin_commands::delete_meliponary,
            admin_commands::edit_species,
            admin_commands::archive_species,
            admin_commands::reactivate_species,
            admin_commands::delete_species,
            admin_commands::edit_box,
            admin_commands::delete_box,
            admin_commands::edit_colony,
            admin_commands::delete_colony,
            admin_commands::list_audit_records,
            admin_commands::correct_inspection,
            admin_commands::void_inspection,
            admin_commands::correct_feeding,
            admin_commands::void_feeding,
            admin_commands::correct_production_record,
            admin_commands::void_production_record,
            admin_commands::correct_box_maintenance,
            admin_commands::void_box_maintenance,
            admin_commands::correct_colony_event,
            admin_commands::void_colony_event,
            admin_commands::correct_movement_details,
            admin_commands::void_transport,
            admin_commands::update_movement_document,
            admin_commands::void_movement_document,
            admin_commands::correct_colony_division,
            admin_commands::void_colony_division,
            admin_commands::correct_box_occupancy,
            admin_commands::reverse_colony_lifecycle,
            admin_commands::reverse_colony_movement,
            record_states::list_record_admin_states,
            agenda_commands::create_task,
            agenda_commands::list_tasks,
            agenda_commands::get_task,
            agenda_commands::get_agenda_summary,
            agenda_commands::reschedule_task,
            agenda_commands::cancel_task,
            agenda_commands::skip_task,
            agenda_commands::complete_generic_task,
            agenda_commands::duplicate_task,
            agenda_commands::complete_inspection_task,
            agenda_commands::complete_feeding_task,
            agenda_commands::complete_maintenance_task,
            record_centers::get_colony_record_center,
            record_centers::get_box_record_center,
            record_centers::get_meliponary_record_center,
            record_centers::list_box_occupancies,
            record_centers::list_box_context_photos,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MeliponarioManager");
}

#[cfg(test)]
mod confirmation_tests {
    use super::require_confirmation;

    #[test]
    fn missing_or_false_confirmation_is_refused() {
        assert!(require_confirmation(None, "Confirmação necessária.").is_err());
        assert!(require_confirmation(Some(false), "Confirmação necessária.").is_err());
        assert_eq!(
            require_confirmation(None, "Confirmação necessária.").unwrap_err(),
            "Confirmação necessária."
        );
    }

    #[test]
    fn explicit_confirmation_is_accepted() {
        assert!(require_confirmation(Some(true), "Confirmação necessária.").is_ok());
    }
}

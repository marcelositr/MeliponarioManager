use crate::{
    agenda::{
        self, AgendaSummary, CreateTask, DuplicateTask, RescheduleTask, ScheduledTask, TaskQuery,
        TaskReason,
    },
    agenda_execution::{
        self, CompleteFeedingTask, CompleteInspectionTask, CompleteMaintenanceTask, TaskCompletion,
    },
    repository::{AppError, IpcError},
};
use sqlx::SqlitePool;
use tauri::State;

fn message(error: AppError) -> IpcError {
    IpcError::from(error)
}

#[tauri::command]
pub async fn create_task(
    pool: State<'_, SqlitePool>,
    input: CreateTask,
) -> Result<ScheduledTask, IpcError> {
    agenda::create_manual(&pool, input).await.map_err(message)
}

#[tauri::command]
pub async fn list_tasks(
    pool: State<'_, SqlitePool>,
    query: TaskQuery,
) -> Result<Vec<ScheduledTask>, IpcError> {
    // Leitura não escreve: reconcile roda no startup e nas mutações (achado 31).
    agenda::list(&pool, query).await.map_err(message)
}

#[tauri::command]
pub async fn get_agenda_summary(
    pool: State<'_, SqlitePool>,
    meliponary_id: Option<String>,
) -> Result<AgendaSummary, IpcError> {
    agenda::summary(&pool, meliponary_id.as_deref())
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn reschedule_task(
    pool: State<'_, SqlitePool>,
    input: RescheduleTask,
) -> Result<ScheduledTask, IpcError> {
    agenda::reschedule(&pool, input).await.map_err(message)
}

#[tauri::command]
pub async fn cancel_task(
    pool: State<'_, SqlitePool>,
    input: TaskReason,
) -> Result<ScheduledTask, IpcError> {
    agenda::cancel(&pool, input).await.map_err(message)
}

#[tauri::command]
pub async fn skip_task(
    pool: State<'_, SqlitePool>,
    input: TaskReason,
) -> Result<ScheduledTask, IpcError> {
    agenda::skip(&pool, input).await.map_err(message)
}

#[tauri::command]
pub async fn complete_generic_task(
    pool: State<'_, SqlitePool>,
    task_id: String,
) -> Result<ScheduledTask, IpcError> {
    agenda::complete_generic(&pool, &task_id)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn duplicate_task(
    pool: State<'_, SqlitePool>,
    input: DuplicateTask,
) -> Result<ScheduledTask, IpcError> {
    agenda::duplicate(&pool, input).await.map_err(message)
}

#[tauri::command]
pub async fn complete_inspection_task(
    pool: State<'_, SqlitePool>,
    input: CompleteInspectionTask,
) -> Result<TaskCompletion, IpcError> {
    agenda_execution::complete_inspection(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn complete_feeding_task(
    pool: State<'_, SqlitePool>,
    input: CompleteFeedingTask,
) -> Result<TaskCompletion, IpcError> {
    agenda_execution::complete_feeding(&pool, input)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn complete_maintenance_task(
    pool: State<'_, SqlitePool>,
    input: CompleteMaintenanceTask,
) -> Result<TaskCompletion, IpcError> {
    agenda_execution::complete_maintenance(&pool, input)
        .await
        .map_err(message)
}

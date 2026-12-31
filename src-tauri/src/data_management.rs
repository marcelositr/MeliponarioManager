use crate::{dashboard, repository};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    Column, Row, SqlitePool, TypeInfo,
};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

const BACKUP_FORMAT: &str = "meliponariomanager-backup";
const BACKUP_FORMAT_VERSION: u32 = 1;
const PORTABLE_FORMAT: &str = "meliponariomanager-portable-json";
const PORTABLE_FORMAT_VERSION: u32 = 1;
use crate::database::{CURRENT_SCHEMA_VERSION, MIN_SUPPORTED_SCHEMA_VERSION};

/// Marcador devolvido ao frontend quando a origem é legada (sem manifest)
/// e ainda não houve confirmação explícita do usuário (default aprovado).
pub(crate) const LEGACY_CONFIRMATION_REQUIRED: &str = "LEGACY_CONFIRMATION_REQUIRED";

/// Trava de mutação de mídia: backup/restauração pegam a trava exclusiva;
/// importar/remover foto ou anexo pega a compartilhada. Assim o snapshot
/// banco×mídia do backup não muda no meio da cópia (achado 3).
pub(crate) static MEDIA_MUTATION_LOCK: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());
const DATABASE_FILE: &str = "meliponario.db";

/// Achado 32: cópia/hash/escrita pesada fora das threads async.
pub(super) async fn blocking<T, F>(work: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| "A operação de arquivos foi interrompida.".to_owned())?
}

/// Achado 32: retenção dos artefatos internos. Mantém os `keep` mais
/// recentes com o prefixo dado; o resto é removido (best effort).
pub(super) fn prune_old_artifacts(dir: &Path, prefix: &str, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut matching: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    matching.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in matching.into_iter().skip(keep) {
        if path.is_dir() {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

pub(super) const BACKUP_RETENTION: usize = 5;
pub(super) const SAFETY_BACKUP_RETENTION: usize = 3;
pub(super) const EXPORT_RETENTION: usize = 10;
const MEDIA_ROOT: &str = "media";
const BACKUP_MANIFEST: &str = "manifest.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedArtifact {
    pub kind: String,
    pub path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreStageResult {
    pub source: String,
    pub includes_media: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupManifest {
    format: String,
    format_version: u32,
    created_at: String,
    app_version: String,
    schema_version: i64,
    database: String,
    /// SHA-256 do arquivo do banco. Ausente só em manifests antigos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    database_sha256: Option<String>,
    media_root: String,
    assets: Vec<BackupAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupAsset {
    relative_path: String,
    byte_size: u64,
    sha256: String,
}

#[derive(Debug, Clone)]
struct ValidatedRestoreSource {
    database: PathBuf,
    media: Option<PathBuf>,
    schema_version: i64,
    manifest: Option<BackupManifest>,
    database_sha256: String,
}

impl ValidatedRestoreSource {
    fn is_legacy(&self) -> bool {
        self.manifest.is_none()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PortableExport {
    format: &'static str,
    format_version: u32,
    generated_at: String,
    app_version: &'static str,
    schema_version: i64,
    assets_embedded: bool,
    tables: PortableTables,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PortableTables {
    meliponaries: Vec<Value>,
    species: Vec<Value>,
    boxes: Vec<Value>,
    box_state_records: Vec<Value>,
    colonies: Vec<Value>,
    colony_box_occupancies: Vec<Value>,
    inspections: Vec<Value>,
    inspection_photos: Vec<Value>,
    feedings: Vec<Value>,
    production_records: Vec<Value>,
    box_maintenance_records: Vec<Value>,
    colony_events: Vec<Value>,
    colony_divisions: Vec<Value>,
    colony_movements: Vec<Value>,
    transport_returns: Vec<Value>,
    movement_documents: Vec<Value>,
    colony_lifecycle_records: Vec<Value>,
    scheduled_tasks: Vec<Value>,
    audit_records: Vec<Value>,
    managed_attachments: Vec<Value>,
}

fn storage_error(context: &str) -> String {
    context.to_owned()
}

async fn timestamp(pool: &SqlitePool) -> Result<String, String> {
    sqlx::query_scalar::<_, String>("SELECT strftime('%Y%m%d-%H%M%S', 'now', 'localtime')")
        .fetch_one(pool)
        .await
        .map_err(|_| "Não foi possível obter a data para o arquivo gerado.".to_owned())
}

fn ensure_plain_relative_path(path: &str) -> Result<(), String> {
    let path = Path::new(path);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("O backup contém um caminho de arquivo inválido.".to_owned());
    }
    Ok(())
}

pub(crate) fn sync_file(path: &Path) -> Result<(), String> {
    let file = fs::File::open(path)
        .map_err(|_| storage_error("Não foi possível sincronizar um arquivo."))?;
    file.sync_all()
        .map_err(|_| storage_error("Não foi possível sincronizar um arquivo."))
}

#[cfg(unix)]
pub(crate) fn sync_dir(path: &Path) -> Result<(), String> {
    let dir = fs::File::open(path)
        .map_err(|_| storage_error("Não foi possível sincronizar um diretório."))?;
    dir.sync_all()
        .map_err(|_| storage_error("Não foi possível sincronizar um diretório."))
}

#[cfg(not(unix))]
pub(crate) fn sync_dir(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// ID vindo de um banco (possivelmente forjado) nunca pode virar componente
/// de caminho com separador ou `..` (achado 6).
pub(crate) fn ensure_safe_id_component(id: &str) -> Result<(), String> {
    let valid = !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(())
    } else {
        Err("O banco contém um identificador inválido para caminho de arquivo.".to_owned())
    }
}

/// Escrita atômica: grava em temporário no mesmo diretório, sincroniza e
/// renomeia por cima do destino.
pub(crate) fn write_file_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| storage_error("Não foi possível gravar um arquivo."))?;
    let temp = parent.join(format!(".tmp-{}", Uuid::new_v4()));
    let result = (|| {
        fs::write(&temp, bytes)
            .map_err(|_| storage_error("Não foi possível gravar um arquivo."))?;
        sync_file(&temp)?;
        fs::rename(&temp, path)
            .map_err(|_| storage_error("Não foi possível gravar um arquivo."))?;
        sync_dir(parent)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|_| storage_error("Não foi possível verificar um arquivo do backup."))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| storage_error("Não foi possível verificar um arquivo do backup."))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(lower_hex(hasher.finalize().as_ref()))
}

fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
    if !source.exists() {
        fs::create_dir_all(target)
            .map_err(|_| storage_error("Não foi possível preparar a árvore de arquivos."))?;
        return Ok(());
    }
    fs::create_dir_all(target)
        .map_err(|_| storage_error("Não foi possível preparar a árvore de arquivos."))?;
    let entries = fs::read_dir(source)
        .map_err(|_| storage_error("Não foi possível ler a árvore de arquivos."))?;
    for entry in entries {
        let entry = entry.map_err(|_| storage_error("Não foi possível ler um arquivo."))?;
        let file_type = entry
            .file_type()
            .map_err(|_| storage_error("Não foi possível identificar um arquivo."))?;
        if file_type.is_symlink() {
            return Err("A árvore de arquivos contém um link simbólico não suportado.".to_owned());
        }
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_tree(&source_path, &target_path)?;
        } else if file_type.is_file() {
            fs::copy(&source_path, &target_path)
                .map_err(|_| storage_error("Não foi possível copiar um arquivo gerenciado."))?;
            sync_file(&target_path)?;
        }
    }
    Ok(())
}

fn collect_assets(root: &Path) -> Result<Vec<BackupAsset>, String> {
    fn walk(base: &Path, current: &Path, output: &mut Vec<BackupAsset>) -> Result<(), String> {
        if !current.exists() {
            return Ok(());
        }
        let entries = fs::read_dir(current)
            .map_err(|_| storage_error("Não foi possível verificar os arquivos do backup."))?;
        for entry in entries {
            let entry = entry
                .map_err(|_| storage_error("Não foi possível verificar um arquivo do backup."))?;
            let file_type = entry
                .file_type()
                .map_err(|_| storage_error("Não foi possível identificar um arquivo do backup."))?;
            if file_type.is_symlink() {
                return Err(
                    "A árvore de arquivos contém um link simbólico não suportado.".to_owned(),
                );
            }
            let path = entry.path();
            if file_type.is_dir() {
                walk(base, &path, output)?;
            } else if file_type.is_file() {
                let relative = path
                    .strip_prefix(base)
                    .map_err(|_| {
                        storage_error("Não foi possível identificar um arquivo do backup.")
                    })?
                    .to_string_lossy()
                    .replace('\\', "/");
                ensure_plain_relative_path(&relative)?;
                let byte_size = entry
                    .metadata()
                    .map_err(|_| {
                        storage_error("Não foi possível verificar o tamanho de um arquivo.")
                    })?
                    .len();
                let sha256 = sha256_file(&path)?;
                output.push(BackupAsset {
                    relative_path: relative,
                    byte_size,
                    sha256,
                });
            }
        }
        Ok(())
    }

    let mut output = Vec::new();
    walk(root, root, &mut output)?;
    output.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(output)
}

async fn database_schema_version(pool: &SqlitePool) -> Result<i64, String> {
    crate::database::schema_version(pool).await
}

mod backup;
mod exports;
mod restore;

pub use restore::{apply_pending_restore, confirm_restore_applied, rollback_pending_restore};

#[cfg(test)]
use backup::create_backup_at;
#[cfg(test)]
use exports::portable_tables;
#[cfg(test)]
use restore::{stage_restore_at, validate_restore_source, RestoreJournal};

#[tauri::command]
pub async fn create_full_backup(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
) -> Result<GeneratedArtifact, String> {
    backup::create_full_backup(app, pool).await
}

#[tauri::command]
pub async fn export_portable_json(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
) -> Result<GeneratedArtifact, String> {
    exports::export_portable_json(app, pool).await
}

#[tauri::command]
pub async fn generate_management_report(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
) -> Result<GeneratedArtifact, String> {
    exports::generate_management_report(app, pool).await
}

#[tauri::command]
pub async fn stage_restore(
    app: AppHandle,
    backup_path: String,
    allow_legacy: bool,
    confirm: Option<bool>,
) -> Result<RestoreStageResult, String> {
    restore::stage_restore(app, backup_path, allow_legacy, confirm).await
}

#[cfg(test)]
mod tests;

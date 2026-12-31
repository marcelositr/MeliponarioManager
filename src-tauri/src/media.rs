use crate::{managed_files, repository::AppError};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use std::path::{Path, PathBuf};
use tokio::{fs, io::AsyncReadExt};
use uuid::Uuid;

/// Approved ceiling for an inspection photo import (25 MiB).
const MAX_PHOTO_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct InspectionPhoto {
    pub id: String,
    pub inspection_id: String,
    pub colony_id: String,
    pub colony_code: String,
    pub relative_path: String,
    pub original_name: String,
    pub mime_type: String,
    pub byte_size: i64,
    pub captured_at: String,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportInspectionPhoto {
    pub inspection_id: String,
    pub source_path: String,
    pub captured_at: Option<String>,
    pub notes: Option<String>,
}

fn required(value: &str, field: &str) -> Result<String, AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::Validation(format!("{field} é obrigatório.")));
    }
    crate::repository::ensure_text_limit(value, field)?;
    Ok(value.to_owned())
}

fn optional(value: &Option<String>) -> Result<Option<String>, AppError> {
    let value = value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(value) = value {
        crate::repository::ensure_text_limit(value, "Notas")?;
    }
    Ok(value.map(ToOwned::to_owned))
}

fn storage_error(context: &str, error: std::io::Error) -> AppError {
    // Achado 33: detalhe do SO só no stderr; frontend recebe mensagem fixa.
    eprintln!("{context}: {error}");
    AppError::Validation(format!("{context}."))
}

fn image_format(path: &Path) -> Result<(&'static str, &'static str), AppError> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| {
            AppError::Validation("A foto precisa ter uma extensão reconhecida.".to_owned())
        })?;

    match extension.as_str() {
        "jpg" | "jpeg" => Ok(("jpg", "image/jpeg")),
        "png" => Ok(("png", "image/png")),
        "webp" => Ok(("webp", "image/webp")),
        _ => Err(AppError::Validation(
            "Formato de foto não suportado. Use JPG, PNG ou WebP.".to_owned(),
        )),
    }
}

fn ensure_photo_size(byte_size: u64) -> Result<(), AppError> {
    if byte_size > MAX_PHOTO_BYTES {
        return Err(AppError::Validation(format!(
            "A foto tem {:.1} MiB e o limite é 25 MiB. Reduza a imagem e tente novamente.",
            byte_size as f64 / (1024.0 * 1024.0)
        )));
    }
    Ok(())
}

/// Magic bytes per accepted format, so a renamed file (an executable or a
/// PNG called `.jpg`) is refused instead of stored under a false type.
fn matches_image_magic(extension: &str, header: &[u8]) -> bool {
    match extension {
        "jpg" => header.starts_with(&[0xff, 0xd8, 0xff]),
        "png" => header.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        "webp" => header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP",
        _ => false,
    }
}

async fn ensure_image_content(path: &Path, extension: &str) -> Result<(), AppError> {
    let mut file = fs::File::open(path)
        .await
        .map_err(|error| storage_error("Não foi possível acessar a foto de origem", error))?;
    let mut header = [0u8; 12];
    let mut read = 0;
    while read < header.len() {
        match file.read(&mut header[read..]).await {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(error) => {
                return Err(storage_error(
                    "Não foi possível acessar a foto de origem",
                    error,
                ));
            }
        }
    }
    if matches_image_magic(extension, &header[..read]) {
        Ok(())
    } else {
        Err(AppError::Validation(format!(
            "O conteúdo do arquivo não corresponde ao formato {} indicado pela extensão. Selecione a foto original, sem renomear outro arquivo.",
            extension.to_ascii_uppercase()
        )))
    }
}

async fn get(pool: &SqlitePool, id: &str) -> Result<InspectionPhoto, AppError> {
    Ok(sqlx::query_as::<_, InspectionPhoto>(
        "SELECT
            p.id,
            p.inspection_id,
            i.colony_id,
            c.code AS colony_code,
            p.relative_path,
            p.original_name,
            p.mime_type,
            p.byte_size,
            p.captured_at,
            p.notes,
            p.created_at
         FROM inspection_photos p
         JOIN inspections i ON i.id = p.inspection_id
         JOIN colonies c ON c.id = i.colony_id
         WHERE p.id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?)
}

pub async fn import_photo(
    pool: &SqlitePool,
    data_dir: &Path,
    input: ImportInspectionPhoto,
) -> Result<InspectionPhoto, AppError> {
    // Trava compartilhada de mídia: backup/restauração tomam a exclusiva
    // e o snapshot banco×mídia não muda no meio (auditoria, achado 3).
    let _media_guard = crate::data_management::MEDIA_MUTATION_LOCK.read().await;
    let inspection_id = required(&input.inspection_id, "Inspeção")?;
    let source_path = PathBuf::from(required(&input.source_path, "Arquivo de origem")?);

    let inspection: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT colony_id, inspected_at, voided_at FROM inspections WHERE id = ?")
            .bind(&inspection_id)
            .fetch_optional(pool)
            .await?;
    let (_, inspected_at, voided_at) =
        inspection.ok_or_else(|| AppError::NotFound("Inspeção não encontrada.".to_owned()))?;
    if voided_at.is_some() {
        return Err(AppError::Validation(
            "Inspeção anulada não pode receber foto.".to_owned(),
        ));
    }

    let metadata = fs::metadata(&source_path)
        .await
        .map_err(|error| storage_error("Não foi possível acessar a foto de origem", error))?;
    if !metadata.is_file() {
        return Err(AppError::Validation(
            "O caminho informado precisa apontar para um arquivo.".to_owned(),
        ));
    }

    ensure_photo_size(metadata.len())?;
    let (extension, mime_type) = image_format(&source_path)?;
    ensure_image_content(&source_path, extension).await?;
    let original_name = source_path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| AppError::Validation("Nome do arquivo de origem é inválido.".to_owned()))?
        .to_owned();
    let captured_at = optional(&input.captured_at)?.unwrap_or(inspected_at);
    let notes = optional(&input.notes)?;
    let id = Uuid::new_v4().to_string();

    let target_dir = data_dir
        .join("media")
        .join("inspections")
        .join(&inspection_id);
    fs::create_dir_all(&target_dir)
        .await
        .map_err(|error| storage_error("Não foi possível criar o diretório de mídia", error))?;

    let stored_name = format!("{id}.{extension}");
    let target_path = target_dir.join(&stored_name);
    let relative_path = format!("media/inspections/{inspection_id}/{stored_name}");

    let copied = fs::copy(&source_path, &target_path)
        .await
        .map_err(|error| storage_error("Não foi possível copiar a foto", error))?;
    // The stored size comes from the copy itself, checked against the
    // source: a divergence means a truncated/changed file, never stored.
    let byte_size = match managed_files::verified_copied_size(
        copied,
        metadata.len(),
        "A cópia da foto ficou incompleta. Tente importar novamente.",
    ) {
        Ok(byte_size) => byte_size,
        Err(error) => {
            let _ = fs::remove_file(&target_path).await;
            return Err(error);
        }
    };

    let insert_result = sqlx::query(
        "INSERT INTO inspection_photos (
            id, inspection_id, relative_path, original_name, mime_type,
            byte_size, captured_at, notes
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&inspection_id)
    .bind(&relative_path)
    .bind(original_name)
    .bind(mime_type)
    .bind(byte_size)
    .bind(captured_at)
    .bind(notes)
    .execute(pool)
    .await;

    if let Err(error) = insert_result {
        let _ = fs::remove_file(&target_path).await;
        return Err(AppError::Database(error));
    }

    get(pool, &id).await
}

pub async fn list_by_inspection(
    pool: &SqlitePool,
    inspection_id: &str,
    page: crate::repository::Page,
) -> Result<Vec<InspectionPhoto>, AppError> {
    let inspection_id = required(inspection_id, "Inspeção")?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inspections WHERE id = ?)")
        .bind(&inspection_id)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(AppError::NotFound("Inspeção não encontrada.".to_owned()));
    }

    Ok(sqlx::query_as::<_, InspectionPhoto>(
        "SELECT
            p.id,
            p.inspection_id,
            i.colony_id,
            c.code AS colony_code,
            p.relative_path,
            p.original_name,
            p.mime_type,
            p.byte_size,
            p.captured_at,
            p.notes,
            p.created_at
         FROM inspection_photos p
         JOIN inspections i ON i.id = p.inspection_id
         JOIN colonies c ON c.id = i.colony_id
         WHERE p.inspection_id = ?
         ORDER BY p.captured_at DESC, p.created_at DESC LIMIT ? OFFSET ?",
    )
    .bind(inspection_id)
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(pool)
    .await?)
}

pub async fn list_by_colony(
    pool: &SqlitePool,
    colony_id: &str,
    page: crate::repository::Page,
) -> Result<Vec<InspectionPhoto>, AppError> {
    let colony_id = required(colony_id, "Colônia")?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM colonies WHERE id = ?)")
        .bind(&colony_id)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(AppError::NotFound("Colônia não encontrada.".to_owned()));
    }

    Ok(sqlx::query_as::<_, InspectionPhoto>(
        "SELECT
            p.id,
            p.inspection_id,
            i.colony_id,
            c.code AS colony_code,
            p.relative_path,
            p.original_name,
            p.mime_type,
            p.byte_size,
            p.captured_at,
            p.notes,
            p.created_at
         FROM inspection_photos p
         JOIN inspections i ON i.id = p.inspection_id
         JOIN colonies c ON c.id = i.colony_id
         WHERE i.colony_id = ?
         ORDER BY p.captured_at DESC, p.created_at DESC LIMIT ? OFFSET ?",
    )
    .bind(colony_id)
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(pool)
    .await?)
}

pub async fn delete_photo(
    pool: &SqlitePool,
    data_dir: &Path,
    photo_id: &str,
) -> Result<(), AppError> {
    // Trava compartilhada de mídia: backup/restauração tomam a exclusiva
    // e o snapshot banco×mídia não muda no meio (auditoria, achado 3).
    let _media_guard = crate::data_management::MEDIA_MUTATION_LOCK.read().await;
    let photo_id = required(photo_id, "Foto")?;
    let relative_path: Option<String> =
        sqlx::query_scalar("SELECT relative_path FROM inspection_photos WHERE id = ?")
            .bind(&photo_id)
            .fetch_optional(pool)
            .await?;
    let relative_path =
        relative_path.ok_or_else(|| AppError::NotFound("Foto não encontrada.".to_owned()))?;
    managed_files::ensure_managed_prefix(&relative_path, &["media", "inspections"])?;
    let file_path = managed_files::absolute_media_path(data_dir, &relative_path)?;

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let tombstone = file_path.with_file_name(format!(".deleting-{}", Uuid::new_v4()));
    let moved_to_tombstone = match fs::metadata(&file_path).await {
        Ok(metadata) if metadata.is_file() => {
            fs::rename(&file_path, &tombstone).await.map_err(|error| {
                storage_error("Não foi possível preparar a exclusão da foto", error)
            })?;
            true
        }
        Ok(_) => {
            return Err(AppError::Validation(
                "O caminho da mídia não aponta para um arquivo.".to_owned(),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(storage_error(
                "Não foi possível verificar a foto armazenada",
                error,
            ));
        }
    };

    let delete_result = sqlx::query("DELETE FROM inspection_photos WHERE id = ?")
        .bind(&photo_id)
        .execute(&mut *tx)
        .await;
    if let Err(error) = delete_result {
        if moved_to_tombstone {
            let _ = fs::rename(&tombstone, &file_path).await;
        }
        return Err(AppError::Database(error));
    }

    if let Err(error) = tx.commit().await {
        if moved_to_tombstone {
            let _ = fs::rename(&tombstone, &file_path).await;
        }
        return Err(AppError::Database(error));
    }

    if moved_to_tombstone {
        fs::remove_file(&tombstone).await.map_err(|error| {
            storage_error(
                "Metadados removidos, mas não foi possível apagar o arquivo",
                error,
            )
        })?;
    }

    Ok(())
}

pub async fn count(pool: &SqlitePool) -> Result<i64, AppError> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM inspection_photos")
        .fetch_one(pool)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{CreateColony, CreateMeliponary, CreateSpecies},
        inspections::{self, CreateInspection},
        repository,
    };
    use sqlx::sqlite::SqlitePoolOptions;

    async fn test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../migrations").run(&pool).await.unwrap();
        pool
    }

    async fn seed_inspection(pool: &SqlitePool) -> (String, String) {
        let meliponary = repository::create_meliponary(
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
        let species = repository::create_species(
            pool,
            CreateSpecies {
                common_name: "Jataí".into(),
                scientific_name: None,
                genus: None,
                notes: None,
            },
        )
        .await
        .unwrap();
        let colony = repository::create_colony(
            pool,
            CreateColony {
                meliponary_id: meliponary.id,
                species_id: species.id,
                code: "JAT-001".into(),
                origin_type: None,
                origin_notes: None,
                installed_at: None,
                mother_colony_id: None,
                notes: None,
            },
        )
        .await
        .unwrap();
        let inspection = inspections::create(
            pool,
            CreateInspection {
                colony_id: colony.id.clone(),
                inspected_at: Some("2026-04-10 09:30:00".into()),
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
        (colony.id, inspection.id)
    }

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("meliponariomanager-media-{}", Uuid::new_v4()))
    }

    #[tokio::test]
    async fn imports_photo_to_managed_storage_and_preserves_context() {
        let pool = test_pool().await;
        let (colony_id, inspection_id) = seed_inspection(&pool).await;
        let root = temp_root();
        fs::create_dir_all(&root).await.unwrap();
        let source = root.join("IMG_0001.JPG");
        fs::write(&source, b"\xff\xd8\xff\xe0jpeg-content")
            .await
            .unwrap();
        let data_dir = root.join("data");

        let photo = import_photo(
            &pool,
            &data_dir,
            ImportInspectionPhoto {
                inspection_id: inspection_id.clone(),
                source_path: source.to_string_lossy().into_owned(),
                captured_at: None,
                notes: Some("Vista frontal".into()),
            },
        )
        .await
        .unwrap();

        assert_eq!(photo.inspection_id, inspection_id);
        assert_eq!(photo.colony_id, colony_id);
        assert_eq!(photo.mime_type, "image/jpeg");
        assert_eq!(photo.byte_size, 16);
        assert_eq!(photo.captured_at, "2026-04-10 09:30:00");
        assert!(data_dir.join(&photo.relative_path).is_file());

        let by_colony = list_by_colony(&pool, &photo.colony_id, crate::repository::Page::default())
            .await
            .unwrap();
        assert_eq!(by_colony.len(), 1);

        let _ = fs::remove_dir_all(root).await;
    }

    #[tokio::test]
    async fn rejects_unsupported_file_extension() {
        let pool = test_pool().await;
        let (_, inspection_id) = seed_inspection(&pool).await;
        let root = temp_root();
        fs::create_dir_all(&root).await.unwrap();
        let source = root.join("notes.txt");
        fs::write(&source, b"not an image").await.unwrap();

        let result = import_photo(
            &pool,
            &root.join("data"),
            ImportInspectionPhoto {
                inspection_id,
                source_path: source.to_string_lossy().into_owned(),
                captured_at: None,
                notes: None,
            },
        )
        .await;
        assert!(matches!(result, Err(AppError::Validation(_))));

        let count = count(&pool).await.unwrap();
        assert_eq!(count, 0);
        let _ = fs::remove_dir_all(root).await;
    }

    #[tokio::test]
    async fn rejects_unknown_inspection_before_copying_file() {
        let pool = test_pool().await;
        let root = temp_root();
        fs::create_dir_all(&root).await.unwrap();
        let source = root.join("photo.png");
        fs::write(&source, b"\x89PNG\r\n\x1a\npng-content")
            .await
            .unwrap();
        let data_dir = root.join("data");

        let result = import_photo(
            &pool,
            &data_dir,
            ImportInspectionPhoto {
                inspection_id: "missing".into(),
                source_path: source.to_string_lossy().into_owned(),
                captured_at: None,
                notes: None,
            },
        )
        .await;
        assert!(matches!(result, Err(AppError::NotFound(_))));
        assert!(!data_dir.exists());
        let _ = fs::remove_dir_all(root).await;
    }

    #[tokio::test]
    async fn delete_photo_removes_metadata_and_managed_file() {
        let pool = test_pool().await;
        let (_, inspection_id) = seed_inspection(&pool).await;
        let root = temp_root();
        fs::create_dir_all(&root).await.unwrap();
        let source = root.join("photo.webp");
        fs::write(&source, b"RIFF\x10\x00\x00\x00WEBPwebp-content")
            .await
            .unwrap();
        let data_dir = root.join("data");

        let photo = import_photo(
            &pool,
            &data_dir,
            ImportInspectionPhoto {
                inspection_id,
                source_path: source.to_string_lossy().into_owned(),
                captured_at: None,
                notes: None,
            },
        )
        .await
        .unwrap();
        let managed_path = data_dir.join(&photo.relative_path);
        assert!(managed_path.exists());

        delete_photo(&pool, &data_dir, &photo.id).await.unwrap();

        assert!(!managed_path.exists());
        assert_eq!(count(&pool).await.unwrap(), 0);
        let _ = fs::remove_dir_all(root).await;
    }

    #[tokio::test]
    async fn photo_on_voided_inspection_is_refused() {
        let pool = test_pool().await;
        let (_colony_id, inspection_id) = seed_inspection(&pool).await;
        sqlx::query("UPDATE inspections SET voided_at = datetime('now','localtime') WHERE id = ?")
            .bind(&inspection_id)
            .execute(&pool)
            .await
            .unwrap();
        let root = temp_root();
        let error = import_photo(
            &pool,
            &root,
            ImportInspectionPhoto {
                inspection_id,
                source_path: root.join("foto.jpg").to_string_lossy().into_owned(),
                captured_at: None,
                notes: None,
            },
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("anulada"), "{error}");
    }

    #[test]
    fn image_magic_must_match_the_extension() {
        assert!(matches_image_magic("jpg", b"\xff\xd8\xff\xe0rest"));
        assert!(matches_image_magic("png", b"\x89PNG\r\n\x1a\nrest"));
        assert!(matches_image_magic("webp", b"RIFF\x00\x00\x00\x00WEBP"));
        // Disguised content: another format, an executable, plain text.
        assert!(!matches_image_magic("jpg", b"\x89PNG\r\n\x1a\nrest"));
        assert!(!matches_image_magic("png", b"MZ\x90\x00programa"));
        assert!(!matches_image_magic("webp", b"RIFF\x00\x00\x00\x00WAVE"));
        assert!(!matches_image_magic("jpg", b""));
        assert!(!matches_image_magic("gif", b"GIF89a"));
    }

    #[tokio::test]
    async fn disguised_photo_content_is_refused_before_copying() {
        let pool = test_pool().await;
        let (_, inspection_id) = seed_inspection(&pool).await;
        let root = temp_root();
        fs::create_dir_all(&root).await.unwrap();
        let source = root.join("foto.jpg");
        fs::write(&source, b"MZ\x90\x00programa disfarcado")
            .await
            .unwrap();
        let data_dir = root.join("data");

        let error = import_photo(
            &pool,
            &data_dir,
            ImportInspectionPhoto {
                inspection_id,
                source_path: source.to_string_lossy().into_owned(),
                captured_at: None,
                notes: None,
            },
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("não corresponde"), "{error}");
        assert_eq!(count(&pool).await.unwrap(), 0);
        assert!(!data_dir.exists());
        let _ = fs::remove_dir_all(root).await;
    }

    #[tokio::test]
    async fn photo_over_the_size_ceiling_is_refused_with_guidance() {
        let pool = test_pool().await;
        let (_, inspection_id) = seed_inspection(&pool).await;
        let root = temp_root();
        fs::create_dir_all(&root).await.unwrap();
        let source = root.join("grande.jpg");
        // Sparse file: over the ceiling without writing 25 MiB.
        let file = fs::File::create(&source).await.unwrap();
        file.set_len(MAX_PHOTO_BYTES + 1).await.unwrap();
        drop(file);
        let data_dir = root.join("data");

        let error = import_photo(
            &pool,
            &data_dir,
            ImportInspectionPhoto {
                inspection_id,
                source_path: source.to_string_lossy().into_owned(),
                captured_at: None,
                notes: None,
            },
        )
        .await
        .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("limite é 25 MiB"), "{message}");
        assert_eq!(count(&pool).await.unwrap(), 0);
        assert!(!data_dir.exists());
        let _ = fs::remove_dir_all(root).await;
    }

    #[test]
    fn photo_size_ceiling_is_25_mib() {
        assert_eq!(MAX_PHOTO_BYTES, 25 * 1024 * 1024);
        assert!(ensure_photo_size(MAX_PHOTO_BYTES).is_ok());
        assert!(ensure_photo_size(MAX_PHOTO_BYTES + 1).is_err());
    }

    #[test]
    fn storage_error_masks_os_detail() {
        // Achado 33: caminho/errno do SO não vazam ao frontend.
        let error = storage_error(
            "Não foi possível copiar a foto",
            std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "/home/usuario/segredo.jpg: Permission denied (os error 13)",
            ),
        );
        let message = error.to_string();
        assert_eq!(message, "Não foi possível copiar a foto.");
        assert!(!message.contains("segredo"));
        assert!(!message.contains("os error"));
    }
}

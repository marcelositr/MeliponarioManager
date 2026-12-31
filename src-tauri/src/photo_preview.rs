use crate::{managed_files, repository::IpcError};
use serde::Serialize;
use sqlx::SqlitePool;
use std::path::Path;
use tauri::{AppHandle, Manager, State};
use tokio::{fs, io::AsyncReadExt};

const MAX_PREVIEW_BYTES: u64 = 384 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionPhotoPreview {
    pub file_exists: bool,
    pub mime_type: Option<String>,
    pub bytes: Option<Vec<u8>>,
    pub preview_limited: bool,
}

/// Reads at most `limit + 1` bytes: the extra byte is how an oversized
/// file is detected, so the whole file is never loaded just to find out
/// it was too big (nor trusted from a size checked before the read, which
/// a growing file could outrun). `Ok(None)` means "over the limit".
async fn read_bounded_preview(path: &Path, limit: u64) -> std::io::Result<Option<Vec<u8>>> {
    let file = fs::File::open(path).await?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).await?;
    if bytes.len() as u64 > limit {
        Ok(None)
    } else {
        Ok(Some(bytes))
    }
}

#[tauri::command]
pub async fn get_inspection_photo_preview(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
    photo_id: String,
) -> Result<InspectionPhotoPreview, IpcError> {
    let row: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT relative_path, mime_type FROM inspection_photos WHERE id = ?")
            .bind(photo_id.trim())
            .fetch_optional(&*pool)
            .await
            .map_err(|_| "Não foi possível consultar a foto.".to_owned())?;
    let (relative_path, mime_type) = row.ok_or_else(|| "Foto não encontrada.".to_owned())?;
    managed_files::ensure_managed_prefix(&relative_path, &["media", "inspections"])
        .map_err(IpcError::from)?;
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "Não foi possível localizar os dados da aplicação.".to_owned())?;
    let path =
        managed_files::absolute_media_path(&data_dir, &relative_path).map_err(IpcError::from)?;
    let metadata = match fs::metadata(&path).await {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => {
            return Ok(InspectionPhotoPreview {
                file_exists: false,
                mime_type,
                bytes: None,
                preview_limited: false,
            });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(InspectionPhotoPreview {
                file_exists: false,
                mime_type,
                bytes: None,
                preview_limited: false,
            });
        }
        Err(_) => {
            return Err("Não foi possível verificar o arquivo da foto."
                .to_owned()
                .into())
        }
    };
    // Fast path only: the bounded read below is the real limit, so a file
    // that grows between this check and the read still cannot blow it.
    if metadata.len() > MAX_PREVIEW_BYTES {
        return Ok(InspectionPhotoPreview {
            file_exists: true,
            mime_type,
            bytes: None,
            preview_limited: true,
        });
    }

    match read_bounded_preview(&path, MAX_PREVIEW_BYTES).await {
        Ok(Some(bytes)) => Ok(InspectionPhotoPreview {
            file_exists: true,
            mime_type,
            bytes: Some(bytes),
            preview_limited: false,
        }),
        Ok(None) => Ok(InspectionPhotoPreview {
            file_exists: true,
            mime_type,
            bytes: None,
            preview_limited: true,
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(InspectionPhotoPreview {
            file_exists: false,
            mime_type,
            bytes: None,
            preview_limited: false,
        }),
        Err(_) => Err("Não foi possível carregar a prévia da foto."
            .to_owned()
            .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_limit_stays_bounded_for_list_usage() {
        assert_eq!(MAX_PREVIEW_BYTES, 384 * 1024);
    }

    #[tokio::test]
    async fn bounded_read_never_loads_more_than_the_limit_plus_one() {
        let root = std::env::temp_dir().join(format!(
            "meliponariomanager-preview-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).await.unwrap();
        let path = root.join("foto.jpg");

        // Exactly at the limit: full bytes come back.
        fs::write(&path, vec![7u8; 16]).await.unwrap();
        let bytes = read_bounded_preview(&path, 16).await.unwrap();
        assert_eq!(bytes.map(|bytes| bytes.len()), Some(16));

        // One byte over: reported as limited, not loaded whole.
        fs::write(&path, vec![7u8; 17]).await.unwrap();
        assert_eq!(read_bounded_preview(&path, 16).await.unwrap(), None);

        // Far over the real preview limit: still just "limited".
        let file = fs::File::create(&path).await.unwrap();
        file.set_len(MAX_PREVIEW_BYTES * 4).await.unwrap();
        drop(file);
        assert_eq!(
            read_bounded_preview(&path, MAX_PREVIEW_BYTES)
                .await
                .unwrap(),
            None
        );

        let _ = fs::remove_dir_all(root).await;
    }
}

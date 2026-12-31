use super::*;

fn write_backup_manifest(
    target_dir: &Path,
    created_at: &str,
    schema_version: i64,
    database_sha256: String,
) -> Result<BackupManifest, String> {
    let media_dir = target_dir.join(MEDIA_ROOT);
    let assets = collect_assets(&media_dir)?
        .into_iter()
        .map(|asset| BackupAsset {
            relative_path: format!("{MEDIA_ROOT}/{}", asset.relative_path),
            byte_size: asset.byte_size,
            sha256: asset.sha256,
        })
        .collect();
    let manifest = BackupManifest {
        format: BACKUP_FORMAT.to_owned(),
        format_version: BACKUP_FORMAT_VERSION,
        created_at: created_at.to_owned(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        schema_version,
        database: DATABASE_FILE.to_owned(),
        database_sha256: Some(database_sha256),
        media_root: MEDIA_ROOT.to_owned(),
        assets,
    };
    let bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|_| "Não foi possível gerar o manifest do backup.".to_owned())?;
    // Manifest é o marcador de conclusão: gravado por último, atomicamente.
    write_file_atomically(&target_dir.join(BACKUP_MANIFEST), &bytes)?;
    Ok(manifest)
}

pub(super) async fn create_backup_at(
    pool: &SqlitePool,
    data_dir: &Path,
    target_dir: &Path,
    created_at: &str,
) -> Result<BackupManifest, String> {
    if target_dir.exists() {
        return Err("O destino do backup já existe.".to_owned());
    }
    let parent = target_dir
        .parent()
        .ok_or_else(|| "Não foi possível criar a pasta do backup.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|_| "Não foi possível criar a pasta do backup.".to_owned())?;

    // Snapshot consistente banco×mídia: enquanto a trava exclusiva estiver
    // tomada, nenhuma foto/anexo entra ou sai (achado 3).
    let _mutation_guard = MEDIA_MUTATION_LOCK.write().await;

    // Monta em diretório temporário irmão e só renomeia no fim: um backup
    // interrompido nunca aparece como backup completo.
    let temp_dir = parent.join(format!(".backup-tmp-{}", Uuid::new_v4()));
    let result = async {
        fs::create_dir_all(&temp_dir)
            .map_err(|_| "Não foi possível criar a pasta do backup.".to_owned())?;
        let target_db = temp_dir.join(DATABASE_FILE);
        let target_db_string = target_db
            .to_str()
            .ok_or_else(|| "O caminho dos dados contém caracteres não suportados.".to_owned())?
            .to_owned();
        sqlx::query("VACUUM INTO ?")
            .bind(target_db_string)
            .execute(pool)
            .await
            .map_err(|_| "Não foi possível criar a cópia consistente do banco.".to_owned())?;
        let schema_version = database_schema_version(pool).await?;
        // Cópia da mídia + hashes fora das threads async (achado 32),
        // ainda sob a trava exclusiva de mutação.
        let manifest = {
            let temp_dir = temp_dir.clone();
            let media_source = data_dir.join(MEDIA_ROOT);
            let created_at = created_at.to_owned();
            blocking(move || {
                let target_db = temp_dir.join(DATABASE_FILE);
                sync_file(&target_db)?;
                copy_tree(&media_source, &temp_dir.join(MEDIA_ROOT))?;
                let database_sha256 = sha256_file(&target_db)?;
                write_backup_manifest(&temp_dir, &created_at, schema_version, database_sha256)
            })
            .await?
        };
        // Valida o backup recém-montado com as mesmas regras da restauração,
        // incluindo referências do banco × manifest, antes de publicá-lo.
        super::restore::validate_restore_source(&temp_dir).await?;
        sync_dir(&temp_dir)?;
        fs::rename(&temp_dir, target_dir)
            .map_err(|_| "Não foi possível concluir a pasta do backup.".to_owned())?;
        sync_dir(parent)?;
        Ok(manifest)
    }
    .await;

    if result.is_err() {
        let _ = fs::remove_dir_all(&temp_dir);
    }
    result
}

pub async fn create_full_backup(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
) -> Result<GeneratedArtifact, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "Não foi possível localizar os dados da aplicação.".to_owned())?;
    let created_at = timestamp(&pool).await?;
    let suffix = Uuid::new_v4().to_string();
    let target_dir = data_dir
        .join("backups")
        .join(format!("backup-{created_at}-{}", &suffix[..8]));
    create_backup_at(&pool, &data_dir, &target_dir, &created_at).await?;
    prune_old_artifacts(&data_dir.join("backups"), "backup-", BACKUP_RETENTION);
    Ok(GeneratedArtifact {
        kind: "backup".to_owned(),
        path: target_dir.to_string_lossy().into_owned(),
        created_at,
    })
}

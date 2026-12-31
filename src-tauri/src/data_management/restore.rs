use super::*;

/// Tabelas esperadas por versão de schema (cumulativo, conforme migrations).
/// A validação exige o conjunto completo da versão declarada (achado 6).
fn expected_tables(schema_version: i64) -> Vec<&'static str> {
    let mut tables = vec!["app_metadata"];
    let by_version: &[(i64, &[&str])] = &[
        (
            2,
            &[
                "meliponaries",
                "species",
                "boxes",
                "colonies",
                "colony_box_occupancies",
            ],
        ),
        (3, &["inspections"]),
        (4, &["colony_events"]),
        (5, &["colony_divisions"]),
        (6, &["feedings"]),
        (7, &["production_records"]),
        (8, &["colony_movements"]),
        (9, &["box_maintenance_records"]),
        (10, &["colony_lifecycle_records"]),
        (11, &["movement_documents"]),
        (12, &["inspection_photos"]),
        (13, &["box_state_records"]),
        (14, &["audit_records"]),
        (15, &["scheduled_tasks"]),
        (16, &["transport_returns"]),
        (17, &["managed_attachments"]),
    ];
    for (version, names) in by_version {
        if schema_version >= *version {
            tables.extend_from_slice(names);
        }
    }
    tables
}

/// Colunas mínimas das tabelas que ligam banco e mídia/identidade.
fn expected_columns(schema_version: i64) -> Vec<(&'static str, &'static str)> {
    let mut columns = vec![
        ("meliponaries", "id"),
        ("species", "id"),
        ("boxes", "id"),
        ("colonies", "id"),
        ("inspections", "id"),
        ("inspection_photos", "id"),
        ("inspection_photos", "inspection_id"),
        ("inspection_photos", "relative_path"),
    ];
    if schema_version >= 17 {
        columns.extend([
            ("managed_attachments", "id"),
            ("managed_attachments", "meliponary_id"),
            ("managed_attachments", "relative_path"),
        ]);
    }
    columns
}

struct DatabaseValidation {
    pub(super) schema_version: i64,
    referenced_assets: BTreeSet<String>,
}

async fn validate_database(path: &Path) -> Result<DatabaseValidation, String> {
    if !path.is_file() {
        return Err("O backup precisa conter um arquivo meliponario.db válido.".to_owned());
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .create_if_missing(false);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|_| "Não foi possível abrir o banco do backup.".to_owned())?;

    let validation = async {
        let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&pool)
            .await
            .map_err(|_| "Não foi possível verificar a integridade do banco do backup.".to_owned())?;
        if !integrity.eq_ignore_ascii_case("ok") {
            return Err("O banco do backup está corrompido ou inconsistente.".to_owned());
        }

        let fk_violations: Vec<(String, i64, String, i64)> =
            sqlx::query_as("PRAGMA foreign_key_check")
                .fetch_all(&pool)
                .await
                .map_err(|_| {
                    "Não foi possível verificar as referências do banco do backup.".to_owned()
                })?;
        if !fk_violations.is_empty() {
            return Err(
                "O banco do backup possui referências quebradas entre registros.".to_owned(),
            );
        }

        // Histórico contíguo 1..=versão, sem migration falha (achado 6).
        let schema_version = database_schema_version(&pool).await?;
        if schema_version > CURRENT_SCHEMA_VERSION {
            return Err(format!(
                "Este backup foi criado por uma versão mais nova do aplicativo (schema {schema_version}; esta versão entende até o schema {CURRENT_SCHEMA_VERSION})."
            ));
        }
        if schema_version < MIN_SUPPORTED_SCHEMA_VERSION {
            return Err(format!(
                "A versão de dados deste backup não é compatível. São aceitos schemas de {MIN_SUPPORTED_SCHEMA_VERSION} a {CURRENT_SCHEMA_VERSION}."
            ));
        }

        for table in expected_tables(schema_version) {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name = ?)",
            )
            .bind(table)
            .fetch_one(&pool)
            .await
            .map_err(|_| "Não foi possível validar a estrutura do banco do backup.".to_owned())?;
            if !exists {
                return Err(
                    "O banco informado não possui a estrutura esperada do MeliponarioManager."
                        .to_owned(),
                );
            }
        }
        for (table, column) in expected_columns(schema_version) {
            // Nomes vêm de constantes internas, nunca do backup.
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?)"
            );
            let exists: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(column)
                .fetch_one(&pool)
                .await
                .map_err(|_| {
                    "Não foi possível validar a estrutura do banco do backup.".to_owned()
                })?;
            if !exists {
                return Err(
                    "O banco informado não possui a estrutura esperada do MeliponarioManager."
                        .to_owned(),
                );
            }
        }

        // Referências banco×mídia e IDs que viram caminho (achados 3 e 6).
        let mut referenced_assets = BTreeSet::new();
        let photos: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT id, inspection_id, relative_path FROM inspection_photos",
        )
        .fetch_all(&pool)
        .await
        .map_err(|_| "Não foi possível validar as fotos do banco do backup.".to_owned())?;
        for (id, inspection_id, relative_path) in photos {
            ensure_safe_id_component(&id)?;
            ensure_safe_id_component(&inspection_id)?;
            ensure_plain_relative_path(&relative_path)?;
            if !relative_path.starts_with("media/") {
                return Err("O banco referencia um arquivo fora da área de mídia.".to_owned());
            }
            referenced_assets.insert(relative_path);
        }
        if schema_version >= 17 {
            let attachments: Vec<(String, String, String)> = sqlx::query_as(
                "SELECT id, meliponary_id, relative_path FROM managed_attachments",
            )
            .fetch_all(&pool)
            .await
            .map_err(|_| "Não foi possível validar os anexos do banco do backup.".to_owned())?;
            for (id, meliponary_id, relative_path) in attachments {
                ensure_safe_id_component(&id)?;
                ensure_safe_id_component(&meliponary_id)?;
                ensure_plain_relative_path(&relative_path)?;
                if !relative_path.starts_with("media/") {
                    return Err(
                        "O banco referencia um arquivo fora da área de mídia.".to_owned()
                    );
                }
                referenced_assets.insert(relative_path);
            }
        }

        Ok(DatabaseValidation {
            schema_version,
            referenced_assets,
        })
    }
    .await;
    pool.close().await;
    validation
}

fn read_manifest(path: &Path) -> Result<BackupManifest, String> {
    let bytes =
        fs::read(path).map_err(|_| "Não foi possível ler o manifest do backup.".to_owned())?;
    serde_json::from_slice(&bytes).map_err(|_| "O manifest do backup é inválido.".to_owned())
}

fn validate_manifest(
    root: &Path,
    manifest: &BackupManifest,
    database_schema: i64,
    database_sha256: &str,
    referenced_assets: &BTreeSet<String>,
) -> Result<(), String> {
    if manifest.format != BACKUP_FORMAT || manifest.format_version != BACKUP_FORMAT_VERSION {
        return Err(
            "O formato deste backup não é compatível com esta versão do aplicativo.".to_owned(),
        );
    }
    if manifest.database != DATABASE_FILE || manifest.media_root != MEDIA_ROOT {
        return Err("O manifest do backup possui estrutura de arquivos incompatível.".to_owned());
    }
    if manifest.schema_version != database_schema {
        return Err(
            "O manifest e o banco do backup declaram versões de schema diferentes.".to_owned(),
        );
    }
    if manifest.schema_version > CURRENT_SCHEMA_VERSION {
        return Err("Este backup foi criado por uma estrutura de dados mais nova.".to_owned());
    }
    if let Some(declared_hash) = &manifest.database_sha256 {
        if declared_hash != database_sha256 {
            return Err(
                "O banco do backup não corresponde ao hash declarado no manifest.".to_owned(),
            );
        }
    }

    let media_root = root.join(MEDIA_ROOT);
    if !media_root.is_dir() {
        return Err("O backup completo não contém a pasta de arquivos gerenciados.".to_owned());
    }

    let mut declared = BTreeSet::new();
    for asset in &manifest.assets {
        ensure_plain_relative_path(&asset.relative_path)?;
        let relative = Path::new(&asset.relative_path);
        if relative
            .components()
            .next()
            .and_then(|component| match component {
                Component::Normal(value) => value.to_str(),
                _ => None,
            })
            != Some(MEDIA_ROOT)
        {
            return Err("O manifest declara um arquivo fora da área de mídia.".to_owned());
        }
        if !declared.insert(asset.relative_path.clone()) {
            return Err("O manifest declara o mesmo arquivo mais de uma vez.".to_owned());
        }
        let full_path = root.join(relative);
        let metadata = fs::metadata(&full_path).map_err(|_| {
            format!(
                "O backup está incompleto: falta o arquivo {}.",
                asset.relative_path
            )
        })?;
        if !metadata.is_file() || metadata.len() != asset.byte_size {
            return Err(format!(
                "O backup está inconsistente: o arquivo {} não corresponde ao manifest.",
                asset.relative_path
            ));
        }
        if sha256_file(&full_path)? != asset.sha256 {
            return Err(format!(
                "O backup está inconsistente: o conteúdo do arquivo {} foi alterado.",
                asset.relative_path
            ));
        }
    }

    let actual = collect_assets(&media_root)?
        .into_iter()
        .map(|asset| format!("{MEDIA_ROOT}/{}", asset.relative_path))
        .collect::<BTreeSet<_>>();
    if actual != declared {
        return Err(
            "O conteúdo da pasta de mídia não corresponde ao manifest do backup.".to_owned(),
        );
    }

    // Cruzamento banco×manifest: toda foto/anexo referenciado precisa
    // estar declarado (e, pelo passo acima, presente e íntegro).
    for referenced in referenced_assets {
        if !declared.contains(referenced) {
            return Err(format!(
                "O backup está incompleto: o banco referencia o arquivo {referenced}, ausente do manifest."
            ));
        }
    }
    Ok(())
}

pub(super) async fn validate_restore_source(
    source: &Path,
) -> Result<ValidatedRestoreSource, String> {
    if source.is_dir() {
        let database = source.join(DATABASE_FILE);
        let validation = validate_database(&database).await?;
        // Hash de banco e mídia fora das threads async (achado 32).
        let database_sha256 = {
            let database = database.clone();
            blocking(move || sha256_file(&database)).await?
        };
        let manifest_path = source.join(BACKUP_MANIFEST);
        if manifest_path.is_file() {
            let manifest = read_manifest(&manifest_path)?;
            {
                let source = source.to_path_buf();
                let manifest = manifest.clone();
                let schema_version = validation.schema_version;
                let database_sha256 = database_sha256.clone();
                let referenced_assets = validation.referenced_assets.clone();
                blocking(move || {
                    validate_manifest(
                        &source,
                        &manifest,
                        schema_version,
                        &database_sha256,
                        &referenced_assets,
                    )
                })
                .await?;
            }
            return Ok(ValidatedRestoreSource {
                database,
                media: Some(source.join(MEDIA_ROOT)),
                schema_version: validation.schema_version,
                manifest: Some(manifest),
                database_sha256,
            });
        }

        // Legado com mídia: sem manifest não há hash, mas as referências do
        // banco ainda precisam existir na árvore.
        let media = source.join(MEDIA_ROOT);
        let media = media.is_dir().then_some(media);
        if let Some(media_root) = &media {
            let actual = {
                let media_root = media_root.clone();
                blocking(move || collect_assets(&media_root)).await?
            }
            .into_iter()
            .map(|asset| format!("{MEDIA_ROOT}/{}", asset.relative_path))
            .collect::<BTreeSet<_>>();
            for referenced in &validation.referenced_assets {
                if !actual.contains(referenced) {
                    return Err(format!(
                        "O backup legado está incompleto: falta o arquivo {referenced} referenciado pelo banco."
                    ));
                }
            }
        }
        return Ok(ValidatedRestoreSource {
            database,
            media,
            schema_version: validation.schema_version,
            manifest: None,
            database_sha256,
        });
    }

    let validation = validate_database(source).await?;
    let database_sha256 = {
        let source = source.to_path_buf();
        blocking(move || sha256_file(&source)).await?
    };
    Ok(ValidatedRestoreSource {
        database: source.to_path_buf(),
        media: None,
        schema_version: validation.schema_version,
        manifest: None,
        database_sha256,
    })
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    if path.is_file()
        || path
            .symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        fs::remove_file(path)
            .map_err(|_| "Não foi possível limpar um arquivo temporário.".to_owned())?;
    } else if path.is_dir() {
        fs::remove_dir_all(path)
            .map_err(|_| "Não foi possível limpar uma pasta temporária.".to_owned())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Journal da restauração (achado 1)
//
// Layout no diretório de dados:
//   restore.pending/            conjunto staged (meliponario.db, media/,
//                               manifest.json quando houver)
//   restore.journal.json        estado da troca, escrito atomicamente
//   restore.rollback.db[-wal/-shm], restore.rollback-media/
//                               estado anterior, mantido até o banco novo
//                               abrir e migrar com sucesso
//
// Fases: staged → safety-done → db-swapped → media-swapped → swapped.
// Cada transição é retomável: crash em qualquer ponto deixa journal +
// arquivos suficientes para a próxima abertura concluir ou reverter.
// ---------------------------------------------------------------------------

const PENDING_DIR: &str = "restore.pending";
const JOURNAL_FILE: &str = "restore.journal.json";
const ROLLBACK_DB: &str = "restore.rollback.db";
const ROLLBACK_MEDIA: &str = "restore.rollback-media";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RestoreJournal {
    pub(super) phase: String,
    pub(super) includes_media: bool,
    pub(super) legacy: bool,
    pub(super) schema_version: i64,
    pub(super) database_sha256: String,
    pub(super) safety_dir: Option<String>,
}

fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join(JOURNAL_FILE)
}

fn read_journal(data_dir: &Path) -> Option<RestoreJournal> {
    let bytes = fs::read(journal_path(data_dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_journal(data_dir: &Path, journal: &RestoreJournal) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(journal)
        .map_err(|_| "Não foi possível registrar o estado da restauração.".to_owned())?;
    write_file_atomically(&journal_path(data_dir), &bytes)
}

fn set_phase(data_dir: &Path, journal: &mut RestoreJournal, phase: &str) -> Result<(), String> {
    journal.phase = phase.to_owned();
    write_journal(data_dir, journal)
}

pub(super) async fn stage_restore_at(
    data_dir: &Path,
    source: &Path,
    allow_legacy: bool,
    confirm: Option<bool>,
) -> Result<RestoreStageResult, String> {
    // Finding 9: refuse before touching anything when the user has not
    // explicitly confirmed preparing the restore in the dialog.
    crate::require_confirmation(
        confirm,
        "Confirmação necessária: preparar a restauração exige confirmação explícita do usuário.",
    )?;
    let validated = validate_restore_source(source).await?;
    if validated.is_legacy() && !allow_legacy {
        return Err(format!(
            "{LEGACY_CONFIRMATION_REQUIRED}: este backup não possui manifest de integridade (formato legado ou incompleto)."
        ));
    }
    fs::create_dir_all(data_dir)
        .map_err(|_| "Não foi possível acessar os dados da aplicação.".to_owned())?;

    let _mutation_guard = MEDIA_MUTATION_LOCK.write().await;

    // Monta o conjunto em diretório temporário; o journal é o marcador de
    // conclusão e só é escrito depois de banco+mídia sincronizados.
    let temp_dir = data_dir.join(format!(".restore-stage-tmp-{}", Uuid::new_v4()));
    // Cópia + hash do conjunto staged fora das threads async (achado 32).
    let staged = {
        let temp_dir = temp_dir.clone();
        let validated = validated.clone();
        blocking(move || -> Result<RestoreJournal, String> {
            fs::create_dir_all(&temp_dir)
                .map_err(|_| "Não foi possível preparar a restauração.".to_owned())?;
            let pending_db = temp_dir.join(DATABASE_FILE);
            fs::copy(&validated.database, &pending_db)
                .map_err(|_| "Não foi possível preparar o banco para restauração.".to_owned())?;
            sync_file(&pending_db)?;
            if sha256_file(&pending_db)? != validated.database_sha256 {
                return Err(
                    "O banco preparado para restauração não confere com a origem.".to_owned(),
                );
            }
            if let Some(media) = validated.media.as_ref() {
                copy_tree(media, &temp_dir.join(MEDIA_ROOT))?;
            }
            if let Some(manifest) = validated.manifest.as_ref() {
                let bytes = serde_json::to_vec_pretty(manifest).map_err(|_| {
                    "Não foi possível preparar o manifest da restauração.".to_owned()
                })?;
                write_file_atomically(&temp_dir.join(BACKUP_MANIFEST), &bytes)?;
            }
            sync_dir(&temp_dir)?;
            Ok(RestoreJournal {
                phase: "staged".to_owned(),
                includes_media: validated.media.is_some(),
                legacy: validated.is_legacy(),
                schema_version: validated.schema_version,
                database_sha256: validated.database_sha256.clone(),
                safety_dir: None,
            })
        })
        .await
    };
    let journal = match staged {
        Ok(journal) => journal,
        Err(error) => {
            let _ = fs::remove_dir_all(&temp_dir);
            return Err(error);
        }
    };

    // Publica: substitui um pending anterior ainda não aplicado e grava o
    // journal por último. Sem journal válido, nada é aplicado no startup.
    let pending_dir = data_dir.join(PENDING_DIR);
    let trash_dir = data_dir.join(format!(".restore-trash-{}", Uuid::new_v4()));
    if pending_dir.exists() {
        fs::rename(&pending_dir, &trash_dir)
            .map_err(|_| "Não foi possível substituir a restauração preparada.".to_owned())?;
    }
    if let Err(error) = fs::rename(&temp_dir, &pending_dir) {
        let _ = fs::rename(&trash_dir, &pending_dir);
        let _ = fs::remove_dir_all(&temp_dir);
        eprintln!("preparar restauração: {error}");
        return Err("Não foi possível preparar a restauração.".to_owned());
    }
    write_journal(data_dir, &journal)?;
    sync_dir(data_dir)?;
    let _ = fs::remove_dir_all(&trash_dir);

    let includes_media = validated.media.is_some();
    let source_description = if validated.manifest.is_some() {
        "backup completo com manifest"
    } else if includes_media {
        "backup legado com mídia"
    } else {
        "banco legado sem mídia"
    };
    Ok(RestoreStageResult {
        source: source.to_string_lossy().into_owned(),
        includes_media,
        message: format!(
            "Restauração validada ({source_description}, schema {}). Feche e abra novamente o aplicativo para aplicá-la; antes da troca o estado atual será preservado em um backup de segurança.",
            validated.schema_version
        ),
    })
}

/// Safety backup consistente do estado atual: VACUUM INTO para o banco
/// (captura o WAL) + cópia da mídia (achado 2).
async fn create_safety_backup(
    data_dir: &Path,
    current_db: &Path,
    current_media: &Path,
) -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "Não foi possível preparar a restauração.".to_owned())?
        .as_secs();
    let safety_dir = data_dir.join("backups").join(format!(
        "pre-restore-{stamp}-{}",
        &Uuid::new_v4().to_string()[..8]
    ));
    fs::create_dir_all(&safety_dir).map_err(|_| {
        "Não foi possível criar o backup de segurança antes da restauração.".to_owned()
    })?;

    if current_db.is_file() {
        let options = SqliteConnectOptions::new()
            .filename(current_db)
            .read_only(true)
            .create_if_missing(false);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|_| {
                "Não foi possível preservar o banco atual antes da restauração.".to_owned()
            })?;
        let target = safety_dir.join(DATABASE_FILE);
        let target_string = target
            .to_str()
            .ok_or_else(|| "O caminho dos dados contém caracteres não suportados.".to_owned())?
            .to_owned();
        let vacuum = sqlx::query("VACUUM INTO ?")
            .bind(target_string)
            .execute(&pool)
            .await;
        pool.close().await;
        if vacuum.is_ok() {
            sync_file(&target)?;
        } else {
            // Banco atual ilegível/corrompido: preserva os bytes crus
            // (banco + WAL/SHM juntos) em vez de bloquear a restauração
            // que justamente pode consertar a instalação.
            let _ = fs::remove_file(&target);
            fs::copy(current_db, &target).map_err(|_| {
                "Não foi possível preservar o banco atual antes da restauração.".to_owned()
            })?;
            sync_file(&target)?;
            for suffix in ["-wal", "-shm"] {
                let sidecar = data_dir.join(format!("{DATABASE_FILE}{suffix}"));
                if sidecar.is_file() {
                    fs::copy(
                        &sidecar,
                        safety_dir.join(format!("{DATABASE_FILE}{suffix}")),
                    )
                    .map_err(|_| {
                        "Não foi possível preservar o banco atual antes da restauração.".to_owned()
                    })?;
                }
            }
        }
    }
    {
        let current_media = current_media.to_path_buf();
        let safety_dir = safety_dir.clone();
        blocking(move || {
            if current_media.is_dir() {
                copy_tree(&current_media, &safety_dir.join(MEDIA_ROOT))?;
            } else {
                fs::create_dir_all(safety_dir.join(MEDIA_ROOT)).map_err(|_| {
                    "Não foi possível preservar a área de arquivos atual.".to_owned()
                })?;
            }
            sync_dir(&safety_dir)
        })
        .await?;
    }
    prune_old_artifacts(
        &data_dir.join("backups"),
        "pre-restore-",
        SAFETY_BACKUP_RETENTION,
    );
    Ok(safety_dir)
}

fn rename_if_exists(from: &Path, to: &Path) -> Result<bool, String> {
    if from.exists() {
        fs::rename(from, to)
            .map_err(|_| "Não foi possível concluir a troca da restauração.".to_owned())?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Move banco atual + WAL/SHM juntos para o rollback (achado 2): o WAL
/// antigo nunca fica ao lado do banco restaurado.
fn move_current_db_to_rollback(data_dir: &Path, current_db: &Path) -> Result<(), String> {
    rename_if_exists(current_db, &data_dir.join(ROLLBACK_DB))?;
    rename_if_exists(
        &data_dir.join(format!("{DATABASE_FILE}-wal")),
        &data_dir.join(format!("{ROLLBACK_DB}-wal")),
    )?;
    rename_if_exists(
        &data_dir.join(format!("{DATABASE_FILE}-shm")),
        &data_dir.join(format!("{ROLLBACK_DB}-shm")),
    )?;
    Ok(())
}

fn quarantine_failed_restore(data_dir: &Path) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let _ = fs::rename(
        data_dir.join(PENDING_DIR),
        data_dir.join(format!("restore.failed-{stamp}")),
    );
    let _ = fs::remove_file(journal_path(data_dir));
    let _ = sync_dir(data_dir);
}

/// Aplica (ou retoma) a restauração preparada. O rollback NÃO é descartado
/// aqui: ele só sai em `confirm_restore_applied`, depois que o banco novo
/// abrir e migrar com sucesso (achado 1).
pub async fn apply_pending_restore(data_dir: &Path) -> Result<(), String> {
    let Some(mut journal) = read_journal(data_dir) else {
        // Sem journal não há restauração completa preparada. Um pending
        // órfão (crash no stage) é ignorado e limpo.
        let _ = remove_if_exists(&data_dir.join(PENDING_DIR));
        return Ok(());
    };
    if journal.phase == "swapped" {
        return Ok(());
    }

    let pending_dir = data_dir.join(PENDING_DIR);
    let current_db = data_dir.join(DATABASE_FILE);
    let current_media = data_dir.join(MEDIA_ROOT);
    let rollback_media = data_dir.join(ROLLBACK_MEDIA);

    // Revalida o conjunto staged antes de qualquer troca: o que foi
    // validado no stage pode ter sido alterado depois (achado 1).
    if journal.phase == "staged" || journal.phase == "safety-done" {
        let revalidated = validate_restore_source(&pending_dir).await;
        let valid = match &revalidated {
            Ok(source) => {
                source.database_sha256 == journal.database_sha256
                    && source.schema_version == journal.schema_version
                    && source.media.is_some() == journal.includes_media
            }
            Err(_) => false,
        };
        if !valid {
            quarantine_failed_restore(data_dir);
            return Err(
                "A restauração preparada não passou na revalidação e foi isolada; o estado atual foi preservado."
                    .to_owned(),
            );
        }
    }

    if journal.phase == "staged" {
        let safety_dir = create_safety_backup(data_dir, &current_db, &current_media).await?;
        journal.safety_dir = Some(safety_dir.to_string_lossy().into_owned());
        set_phase(data_dir, &mut journal, "safety-done")?;
    }

    if journal.phase == "safety-done" {
        let pending_db = pending_dir.join(DATABASE_FILE);
        let rollback_db = data_dir.join(ROLLBACK_DB);
        if rollback_db.exists() || !pending_db.exists() {
            // Crash no meio da troca do banco: o rollback é o estado
            // anterior e nunca é descartado aqui. Só completa o que falta.
            if !current_db.exists() && pending_db.exists() {
                rename_if_exists(&pending_db, &current_db)?;
            }
        } else {
            // Rollback de uma tentativa anterior só é descartado aqui, com
            // o safety backup novo já garantido e a troca ainda não iniciada.
            remove_if_exists(&data_dir.join(format!("{ROLLBACK_DB}-wal")))?;
            remove_if_exists(&data_dir.join(format!("{ROLLBACK_DB}-shm")))?;
            remove_if_exists(&rollback_media)?;
            move_current_db_to_rollback(data_dir, &current_db)?;
            rename_if_exists(&pending_db, &current_db)?;
        }
        sync_dir(data_dir)?;
        set_phase(data_dir, &mut journal, "db-swapped")?;
    }

    if journal.phase == "db-swapped" {
        let pending_media = pending_dir.join(MEDIA_ROOT);
        let media_already_swapped = rollback_media.exists()
            && current_media.exists()
            && (!journal.includes_media || !pending_media.exists());
        if !media_already_swapped {
            if !rollback_media.exists() {
                rename_if_exists(&current_media, &rollback_media)?;
            }
            if journal.includes_media {
                rename_if_exists(&pending_media, &current_media)?;
            } else {
                // Restore só-banco não mistura a mídia atual com o banco
                // restaurado: a mídia anterior fica no rollback/safety backup
                // e a área nova começa vazia (achado 3).
                fs::create_dir_all(&current_media)
                    .map_err(|_| "Não foi possível preparar a área de arquivos.".to_owned())?;
            }
        }
        sync_dir(data_dir)?;
        set_phase(data_dir, &mut journal, "media-swapped")?;
    }

    if journal.phase == "media-swapped" {
        let _ = remove_if_exists(&pending_dir);
        set_phase(data_dir, &mut journal, "swapped")?;
    }
    Ok(())
}

/// Chamado após o banco restaurado abrir e migrar com sucesso: só então o
/// rollback e o journal são descartados.
pub fn confirm_restore_applied(data_dir: &Path) -> Result<(), String> {
    if read_journal(data_dir).is_none() {
        return Ok(());
    }
    remove_if_exists(&data_dir.join(ROLLBACK_DB))?;
    remove_if_exists(&data_dir.join(format!("{ROLLBACK_DB}-wal")))?;
    remove_if_exists(&data_dir.join(format!("{ROLLBACK_DB}-shm")))?;
    remove_if_exists(&data_dir.join(ROLLBACK_MEDIA))?;
    remove_if_exists(&data_dir.join(PENDING_DIR))?;
    let _ = fs::remove_file(journal_path(data_dir));
    sync_dir(data_dir)
}

/// Reverte para o estado anterior quando o banco restaurado não abre/migra.
/// Devolve `true` se havia rollback para restaurar.
pub fn rollback_pending_restore(data_dir: &Path) -> Result<bool, String> {
    if read_journal(data_dir).is_none() {
        return Ok(false);
    }
    let current_db = data_dir.join(DATABASE_FILE);
    let current_media = data_dir.join(MEDIA_ROOT);
    let rollback_db = data_dir.join(ROLLBACK_DB);
    let rollback_media = data_dir.join(ROLLBACK_MEDIA);
    if !rollback_db.exists() && !rollback_media.exists() {
        return Ok(false);
    }
    remove_if_exists(&current_db)?;
    remove_if_exists(&data_dir.join(format!("{DATABASE_FILE}-wal")))?;
    remove_if_exists(&data_dir.join(format!("{DATABASE_FILE}-shm")))?;
    rename_if_exists(&rollback_db, &current_db)?;
    rename_if_exists(
        &data_dir.join(format!("{ROLLBACK_DB}-wal")),
        &data_dir.join(format!("{DATABASE_FILE}-wal")),
    )?;
    rename_if_exists(
        &data_dir.join(format!("{ROLLBACK_DB}-shm")),
        &data_dir.join(format!("{DATABASE_FILE}-shm")),
    )?;
    if rollback_media.exists() {
        remove_if_exists(&current_media)?;
        rename_if_exists(&rollback_media, &current_media)?;
    }
    remove_if_exists(&data_dir.join(PENDING_DIR))?;
    let _ = fs::remove_file(journal_path(data_dir));
    sync_dir(data_dir)?;
    Ok(true)
}

pub async fn stage_restore(
    app: AppHandle,
    backup_path: String,
    allow_legacy: bool,
    confirm: Option<bool>,
) -> Result<RestoreStageResult, String> {
    let trimmed = backup_path.trim();
    if trimmed.is_empty() {
        return Err("Selecione um backup completo ou um banco legado compatível.".to_owned());
    }
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "Não foi possível localizar os dados da aplicação.".to_owned())?;
    stage_restore_at(&data_dir, Path::new(trimmed), allow_legacy, confirm).await
}

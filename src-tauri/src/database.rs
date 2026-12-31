use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    SqlitePool,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Maior versão de schema que esta build sabe abrir. Amarrada ao maior
/// arquivo de `migrations/` por teste (auditoria, achado 7).
pub(crate) const CURRENT_SCHEMA_VERSION: i64 = 17;
pub(crate) const MIN_SUPPORTED_SCHEMA_VERSION: i64 = 12;

fn connect_options(database_path: &Path, create_if_missing: bool) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(database_path)
        .create_if_missing(create_if_missing)
        .foreign_keys(true)
}

/// Versões de migration aplicadas com sucesso, em ordem. Erro se houver
/// migration marcada como falha ou buraco na sequência (achado 6).
pub(crate) async fn applied_migration_versions(pool: &SqlitePool) -> Result<Vec<i64>, String> {
    let has_table: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations')",
    )
    .fetch_one(pool)
    .await
    .map_err(|_| "Não foi possível ler o histórico de schema do banco.".to_owned())?;
    if !has_table {
        return Ok(Vec::new());
    }
    let failed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 0")
        .fetch_one(pool)
        .await
        .map_err(|_| "Não foi possível ler o histórico de schema do banco.".to_owned())?;
    if failed > 0 {
        return Err(
            "O banco possui uma migration que falhou; restaure um backup válido.".to_owned(),
        );
    }
    let versions: Vec<i64> = sqlx::query_scalar(
        "SELECT version FROM _sqlx_migrations WHERE success = 1 ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .map_err(|_| "Não foi possível ler o histórico de schema do banco.".to_owned())?;
    for (index, version) in versions.iter().enumerate() {
        if *version != index as i64 + 1 {
            return Err(
                "O histórico de schema do banco está incompleto ou inconsistente.".to_owned(),
            );
        }
    }
    Ok(versions)
}

pub(crate) async fn schema_version(pool: &SqlitePool) -> Result<i64, String> {
    let versions = applied_migration_versions(pool).await?;
    versions
        .last()
        .copied()
        .ok_or_else(|| "O banco não possui uma versão de schema reconhecida.".to_owned())
}

fn sync_file(path: &Path) -> Result<(), String> {
    let file = fs::File::open(path)
        .map_err(|_| "Não foi possível sincronizar um arquivo do banco.".to_owned())?;
    file.sync_all()
        .map_err(|_| "Não foi possível sincronizar um arquivo do banco.".to_owned())
}

#[cfg(unix)]
fn sync_dir(path: &Path) -> Result<(), String> {
    let dir = fs::File::open(path)
        .map_err(|_| "Não foi possível sincronizar o diretório de dados.".to_owned())?;
    dir.sync_all()
        .map_err(|_| "Não foi possível sincronizar o diretório de dados.".to_owned())
}

#[cfg(not(unix))]
fn sync_dir(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Snapshot consistente (VACUUM INTO) antes de migrar um banco existente,
/// para a migration nunca ser o único caminho de volta (achado 7).
async fn snapshot_before_migration(
    pool: &SqlitePool,
    database_path: &Path,
    from_version: i64,
) -> Result<PathBuf, String> {
    let parent = database_path
        .parent()
        .ok_or_else(|| "Não foi possível localizar o diretório do banco.".to_owned())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "Não foi possível preparar a cópia pré-migration.".to_owned())?
        .as_secs();
    let snapshot = parent.join(format!(
        "meliponario.pre-migration-v{from_version}-{stamp}.db"
    ));
    if snapshot.exists() {
        return Err("Já existe uma cópia pré-migration com este nome.".to_owned());
    }
    let snapshot_string = snapshot.to_string_lossy().into_owned();
    sqlx::query("VACUUM INTO ?")
        .bind(snapshot_string)
        .execute(pool)
        .await
        .map_err(|_| "Não foi possível criar a cópia de segurança pré-migration.".to_owned())?;
    sync_file(&snapshot)?;
    sync_dir(parent)?;
    Ok(snapshot)
}

pub async fn initialize(database_path: &Path) -> Result<SqlitePool, String> {
    let existed = database_path.is_file();
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_options(database_path, true))
        .await
        .map_err(|_| "Não foi possível abrir o banco de dados.".to_owned())?;

    let result = async {
        if existed {
            let versions = applied_migration_versions(&pool).await?;
            if let Some(&version) = versions.last() {
                if version > CURRENT_SCHEMA_VERSION {
                    return Err(format!(
                        "Este banco foi criado por uma versão mais nova do MeliponarioManager (schema {version}; esta versão entende até o schema {CURRENT_SCHEMA_VERSION}). Atualize o aplicativo; nenhum dado foi alterado."
                    ));
                }
                if version < CURRENT_SCHEMA_VERSION {
                    snapshot_before_migration(&pool, database_path, version).await?;
                }
            }
        }
        sqlx::migrate!("../migrations")
            .run(&pool)
            .await
            .map_err(|_| {
                "Não foi possível atualizar a estrutura do banco de dados.".to_owned()
            })?;
        Ok(())
    }
    .await;

    match result {
        Ok(()) => Ok(pool),
        Err(error) => {
            pool.close().await;
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_db(label: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("meliponariomanager-{label}-{}", Uuid::new_v4()))
            .join("meliponario.db")
    }

    #[test]
    fn current_schema_version_matches_highest_migration_file() {
        let migrations = Path::new(env!("CARGO_MANIFEST_DIR")).join("../migrations");
        let highest = fs::read_dir(&migrations)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .split('_')
                    .next()
                    .and_then(|prefix| prefix.parse::<i64>().ok())
            })
            .max()
            .expect("migrations directory must contain numbered files");
        assert_eq!(highest, CURRENT_SCHEMA_VERSION);
    }

    #[tokio::test]
    async fn initialize_runs_real_migrator_and_is_idempotent() {
        let path = temp_db("migrator");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let pool = initialize(&path).await.unwrap();
        assert_eq!(schema_version(&pool).await.unwrap(), CURRENT_SCHEMA_VERSION);
        pool.close().await;

        let pool = initialize(&path).await.unwrap();
        assert_eq!(schema_version(&pool).await.unwrap(), CURRENT_SCHEMA_VERSION);
        pool.close().await;
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[tokio::test]
    async fn initialize_snapshots_before_applying_pending_migration() {
        let path = temp_db("pre-migration");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let pool = initialize(&path).await.unwrap();
        // Simula um banco no schema anterior: desfaz o registro e o efeito
        // da última migration para o migrator real ter o que aplicar.
        sqlx::query("DROP TABLE managed_attachments")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = ?")
            .bind(CURRENT_SCHEMA_VERSION)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let pool = initialize(&path).await.unwrap();
        assert_eq!(schema_version(&pool).await.unwrap(), CURRENT_SCHEMA_VERSION);
        pool.close().await;
        let snapshots: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("meliponario.pre-migration-")
            })
            .collect();
        assert_eq!(snapshots.len(), 1, "snapshot pré-migration deve existir");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[tokio::test]
    async fn initialize_refuses_newer_database_with_clear_error() {
        let path = temp_db("newer-db");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let pool = initialize(&path).await.unwrap();
        sqlx::query(
            "INSERT INTO _sqlx_migrations(version, description, installed_on, success, checksum, execution_time) \
             VALUES(?, 'future', CURRENT_TIMESTAMP, 1, X'00', 0)",
        )
        .bind(CURRENT_SCHEMA_VERSION + 1)
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        let error = match initialize(&path).await {
            Ok(pool) => {
                pool.close().await;
                panic!("banco mais novo deveria ser recusado");
            }
            Err(error) => error,
        };
        assert!(
            error.contains("versão mais nova"),
            "erro inesperado: {error}"
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}

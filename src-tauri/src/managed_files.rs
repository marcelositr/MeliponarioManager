use crate::repository::{AppError, IpcError};
use serde::Serialize;
use sqlx::SqlitePool;
use std::{
    collections::HashSet,
    fs,
    path::{Component, Path, PathBuf},
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFileIssue {
    pub kind: String,
    pub record_id: String,
    pub label: String,
    pub relative_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFilesDiagnostic {
    pub expected_files: usize,
    pub present_files: usize,
    pub missing_files: Vec<ManagedFileIssue>,
    pub orphan_files: Vec<String>,
}

pub(crate) fn absolute_media_path(
    data_dir: &Path,
    relative_path: &str,
) -> Result<PathBuf, AppError> {
    let path = Path::new(relative_path);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(AppError::Validation(
            "O caminho armazenado do arquivo é inválido.".to_owned(),
        ));
    }

    let first = path
        .components()
        .next()
        .and_then(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        });
    if first != Some("media") {
        return Err(AppError::Validation(
            "O arquivo está fora da área gerenciada da aplicação.".to_owned(),
        ));
    }

    let candidate = data_dir.join(path);
    ensure_contained_in_media(data_dir, &candidate)?;
    Ok(candidate)
}

/// Canonical containment: a symlink inside `media/` (file or intermediate
/// directory) must not escape the managed area. A missing path stays
/// lexical, because callers already handle "file not found" for those.
/// The lexical path is returned on purpose: deleting renames the symlink
/// itself instead of its target, and opening follows a link that was just
/// verified to stay inside.
fn ensure_contained_in_media(data_dir: &Path, candidate: &Path) -> Result<(), AppError> {
    let Ok(canonical_candidate) = fs::canonicalize(candidate) else {
        return Ok(());
    };
    let canonical_root = fs::canonicalize(data_dir.join("media")).map_err(|_| {
        AppError::Validation("O arquivo está fora da área gerenciada da aplicação.".to_owned())
    })?;
    if canonical_candidate.starts_with(&canonical_root) {
        Ok(())
    } else {
        Err(AppError::Validation(
            "O arquivo está fora da área gerenciada da aplicação.".to_owned(),
        ))
    }
}

pub(crate) fn ensure_managed_prefix(relative_path: &str, prefix: &[&str]) -> Result<(), AppError> {
    let components: Vec<_> = Path::new(relative_path)
        .components()
        .filter_map(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .collect();
    if components.len() < prefix.len()
        || !prefix
            .iter()
            .zip(components.iter())
            .all(|(expected, actual)| expected == actual)
    {
        return Err(AppError::Validation(
            "O arquivo está fora da área gerenciada esperada.".to_owned(),
        ));
    }
    Ok(())
}

/// The byte count returned by `fs::copy` must match the source size seen
/// before copying; a divergence means the source changed mid-copy or the
/// copy was truncated, and the partial file must not be registered.
/// Returns the size to store in the database.
pub(crate) fn verified_copied_size(
    copied: u64,
    expected: u64,
    message: &str,
) -> Result<i64, AppError> {
    if copied != expected {
        return Err(AppError::Validation(message.to_owned()));
    }
    i64::try_from(copied).map_err(|_| AppError::Validation(message.to_owned()))
}

pub(crate) fn file_exists(data_dir: &Path, relative_path: &str) -> bool {
    absolute_media_path(data_dir, relative_path)
        .ok()
        .is_some_and(|path| path.is_file())
}

/// Extensions that run code when handed to the operating system opener.
/// Importing such an attachment stays allowed; only opening it directly
/// from the app is refused (reveal-in-folder remains available).
const BLOCKED_EXECUTABLE_EXTENSIONS: &[&str] = &[
    "action",
    "air",
    "apk",
    "app",
    "appimage",
    "applescript",
    "bat",
    "bash",
    "bin",
    "class",
    "cmd",
    "com",
    "command",
    "cpl",
    "csh",
    "deb",
    "desktop",
    "dll",
    "dmg",
    "dylib",
    "elf",
    "exe",
    "gadget",
    "hta",
    "inf",
    "ins",
    "ipa",
    "isp",
    "jar",
    "js",
    "jse",
    "ksh",
    "lnk",
    "mjs",
    "cjs",
    "msc",
    "msi",
    "msp",
    "osa",
    "pkg",
    "ps1",
    "psm1",
    "reg",
    "rpm",
    "run",
    "scpt",
    "scr",
    "sh",
    "so",
    "terminal",
    "url",
    "vbe",
    "vbs",
    "workflow",
    "wsh",
    "wsf",
    "xap",
    "xbap",
    "zsh",
];

/// Final extension of a file name, lowercased. Trailing dots/spaces are
/// stripped first (Windows ignores them, so `evil.exe.` still runs), and
/// dotfiles count too (`.desktop` has no extension for `Path::extension`).
fn final_extension(name: &str) -> Option<String> {
    let trimmed = name.trim_end_matches(['.', ' ']);
    let (_, extension) = trimmed.rsplit_once('.')?;
    if extension.is_empty() {
        None
    } else {
        Some(extension.to_ascii_lowercase())
    }
}

fn blocked_executable_extension(name: &str) -> Option<String> {
    let extension = final_extension(name)?;
    BLOCKED_EXECUTABLE_EXTENSIONS
        .contains(&extension.as_str())
        .then_some(extension)
}

/// Executable content sniffed from magic bytes, so renaming `evil.exe` to
/// `evil.pdf` does not slip past the extension check on systems whose
/// opener sniffs content. ZIP-based formats (docx, jar) are not sniffed:
/// jar is already blocked by extension and office files must open.
fn looks_like_executable_content(path: &Path) -> bool {
    use std::io::Read;
    let mut header = [0u8; 4];
    let read = fs::File::open(path)
        .and_then(|mut file| file.read(&mut header))
        .unwrap_or(0);
    let header = &header[..read];
    header.starts_with(b"MZ") // Windows PE
        || header.starts_with(&[0x7f, b'E', b'L', b'F']) // ELF
        || header.starts_with(b"#!") // script with shebang
        || matches!(
            header,
            [0xfe, 0xed, 0xfa, 0xce] // Mach-O 32-bit
                | [0xce, 0xfa, 0xed, 0xfe]
                | [0xfe, 0xed, 0xfa, 0xcf] // Mach-O 64-bit
                | [0xcf, 0xfa, 0xed, 0xfe]
                | [0xca, 0xfe, 0xba, 0xbe] // Mach-O universal / Java class
        )
}

/// Refuses to open an attachment that would execute code. Both the stored
/// name and the original name are checked, plus the content itself.
pub(crate) fn ensure_attachment_openable(path: &Path, original_name: &str) -> Result<(), String> {
    let stored_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if let Some(extension) = blocked_executable_extension(stored_name)
        .or_else(|| blocked_executable_extension(original_name))
    {
        return Err(format!(
            "Este anexo é um arquivo executável (.{extension}) e não será aberto diretamente por segurança. Se precisar dele, use “Mostrar no local” para acessá-lo na pasta."
        ));
    }
    if looks_like_executable_content(path) {
        return Err(
            "O conteúdo deste anexo é de um programa executável, embora o nome não indique isso, e ele não será aberto diretamente por segurança. Se precisar dele, use “Mostrar no local” para acessá-lo na pasta."
                .to_owned(),
        );
    }
    Ok(())
}

fn public_open_error(action: &str) -> String {
    format!(
        "Não foi possível {action} este arquivo. Verifique se ele ainda existe e tente novamente."
    )
}

fn opener_path(path: &Path, action: &str) -> Result<String, String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| public_open_error(action))
}

fn managed_file_path(app: &AppHandle, relative_path: &str) -> Result<PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "Não foi possível localizar os dados da aplicação.".to_owned())?;
    let path = absolute_media_path(&data_dir, relative_path).map_err(|error| error.to_string())?;
    if !path.is_file() {
        return Err("Arquivo não encontrado na área gerenciada da aplicação.".to_owned());
    }
    Ok(path)
}

fn launch_path(app: &AppHandle, path: &Path, reveal: bool) -> Result<(), String> {
    let action = if reveal { "mostrar" } else { "abrir" };
    let path = opener_path(path, action)?;
    if reveal {
        app.opener()
            .reveal_item_in_dir(&path)
            .map_err(|_| public_open_error(action))
    } else {
        app.opener()
            .open_path(path, None::<&str>)
            .map_err(|_| public_open_error(action))
    }
}

fn open_path(app: &AppHandle, relative_path: &str, reveal: bool) -> Result<(), String> {
    let path = managed_file_path(app, relative_path)?;
    launch_path(app, &path, reveal)
}

#[tauri::command]
pub async fn open_managed_attachment(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
    attachment_id: String,
) -> Result<(), IpcError> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT relative_path, original_name FROM managed_attachments WHERE id = ?")
            .bind(attachment_id.trim())
            .fetch_optional(&*pool)
            .await
            .map_err(|_| "Não foi possível consultar o arquivo.".to_owned())?;
    let (relative_path, original_name) = row.ok_or_else(|| "Anexo não encontrado.".to_owned())?;
    ensure_managed_prefix(&relative_path, &["media", "attachments", "meliponaries"])
        .map_err(IpcError::from)?;
    let path = managed_file_path(&app, &relative_path)?;
    // Executables are never launched from the app; reveal stays allowed.
    ensure_attachment_openable(&path, &original_name)?;
    launch_path(&app, &path, false).map_err(IpcError::from)
}

#[tauri::command]
pub async fn reveal_managed_attachment(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
    attachment_id: String,
) -> Result<(), IpcError> {
    let relative_path: Option<String> =
        sqlx::query_scalar("SELECT relative_path FROM managed_attachments WHERE id = ?")
            .bind(attachment_id.trim())
            .fetch_optional(&*pool)
            .await
            .map_err(|_| "Não foi possível consultar o arquivo.".to_owned())?;
    let relative_path = relative_path.ok_or_else(|| "Anexo não encontrado.".to_owned())?;
    ensure_managed_prefix(&relative_path, &["media", "attachments", "meliponaries"])
        .map_err(IpcError::from)?;
    open_path(&app, &relative_path, true).map_err(IpcError::from)
}

#[tauri::command]
pub async fn open_inspection_photo(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
    photo_id: String,
) -> Result<(), IpcError> {
    let relative_path: Option<String> =
        sqlx::query_scalar("SELECT relative_path FROM inspection_photos WHERE id = ?")
            .bind(photo_id.trim())
            .fetch_optional(&*pool)
            .await
            .map_err(|_| "Não foi possível consultar a foto.".to_owned())?;
    let relative_path = relative_path.ok_or_else(|| "Foto não encontrada.".to_owned())?;
    ensure_managed_prefix(&relative_path, &["media", "inspections"]).map_err(IpcError::from)?;
    open_path(&app, &relative_path, false).map_err(IpcError::from)
}

#[tauri::command]
pub async fn reveal_inspection_photo(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
    photo_id: String,
) -> Result<(), IpcError> {
    let relative_path: Option<String> =
        sqlx::query_scalar("SELECT relative_path FROM inspection_photos WHERE id = ?")
            .bind(photo_id.trim())
            .fetch_optional(&*pool)
            .await
            .map_err(|_| "Não foi possível consultar a foto.".to_owned())?;
    let relative_path = relative_path.ok_or_else(|| "Foto não encontrada.".to_owned())?;
    ensure_managed_prefix(&relative_path, &["media", "inspections"]).map_err(IpcError::from)?;
    open_path(&app, &relative_path, true).map_err(IpcError::from)
}

fn collect_files(root: &Path, data_dir: &Path, output: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        // DirEntry::file_type does not follow symlinks: a symlinked
        // directory is never descended into, so the walk cannot escape
        // the managed area or loop through a cycle. A symlinked file is
        // listed as itself, never as its target.
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            collect_files(&path, data_dir, output);
        } else if file_type.is_file() || file_type.is_symlink() {
            if let Ok(relative) = path.strip_prefix(data_dir) {
                output.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn collect_managed_files(data_dir: &Path) -> Vec<String> {
    let mut physical_files = Vec::new();
    collect_files(
        &data_dir.join("media").join("inspections"),
        data_dir,
        &mut physical_files,
    );
    collect_files(
        &data_dir.join("media").join("attachments"),
        data_dir,
        &mut physical_files,
    );
    physical_files.sort();
    physical_files.dedup();
    physical_files
}

#[tauri::command]
pub async fn diagnose_managed_files(
    app: AppHandle,
    pool: State<'_, SqlitePool>,
) -> Result<ManagedFilesDiagnostic, IpcError> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "Não foi possível localizar os dados da aplicação.".to_owned())?;

    let attachments: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, original_name, relative_path FROM managed_attachments ORDER BY created_at, id",
    )
    .fetch_all(&*pool)
    .await
    .map_err(|_| "Não foi possível verificar os anexos registrados.".to_owned())?;
    let photos: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, original_name, relative_path FROM inspection_photos ORDER BY created_at, id",
    )
    .fetch_all(&*pool)
    .await
    .map_err(|_| "Não foi possível verificar as fotos registradas.".to_owned())?;

    // Varredura/stat fora das threads async (achado 32).
    tokio::task::spawn_blocking(move || {
        let mut expected = HashSet::new();
        let mut missing_files = Vec::new();
        let mut present_files = 0usize;

        for (kind, records) in [("Anexo", attachments), ("Foto", photos)] {
            for (record_id, label, relative_path) in records {
                expected.insert(relative_path.clone());
                if file_exists(&data_dir, &relative_path) {
                    present_files += 1;
                } else {
                    missing_files.push(ManagedFileIssue {
                        kind: kind.to_owned(),
                        record_id,
                        label,
                        relative_path,
                    });
                }
            }
        }

        let physical_files = collect_managed_files(&data_dir);

        let orphan_files = physical_files
            .into_iter()
            .filter(|relative_path| !expected.contains(relative_path))
            .collect::<Vec<_>>();

        ManagedFilesDiagnostic {
            expected_files: expected.len(),
            present_files,
            missing_files,
            orphan_files,
        }
    })
    .await
    .map_err(|_| IpcError::from("Não foi possível concluir o diagnóstico de arquivos."))
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFilesSweepReport {
    pub removed_tombstones: usize,
    pub removed_orphans: usize,
}

/// Startup sweep of the managed area: removes `.deleting-*` tombstones
/// left by an interrupted removal and orphan files that have no database
/// row (interrupted import, restored database over older media, ...).
/// Referenced files are never touched. Takes the exclusive media lock so
/// it cannot race an import, a removal or a backup; call it once during
/// startup, before serving commands. Best effort per file: a file that
/// cannot be removed is logged and left for the next sweep/diagnostic.
pub async fn sweep_managed_files(
    pool: &SqlitePool,
    data_dir: &Path,
) -> Result<ManagedFilesSweepReport, AppError> {
    let _mutation_guard = crate::data_management::MEDIA_MUTATION_LOCK.write().await;

    let mut expected: HashSet<String> = HashSet::new();
    for table in ["managed_attachments", "inspection_photos"] {
        let paths: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT relative_path FROM {table}"
        )))
        .fetch_all(pool)
        .await?;
        expected.extend(paths);
    }

    let data_dir = data_dir.to_owned();
    tokio::task::spawn_blocking(move || sweep_managed_files_blocking(&data_dir, &expected))
        .await
        .map_err(|error| {
            eprintln!("varredura de arquivos gerenciados interrompida: {error}");
            AppError::Validation(
                "Não foi possível concluir a limpeza dos arquivos gerenciados.".to_owned(),
            )
        })
}

fn sweep_managed_files_blocking(
    data_dir: &Path,
    expected: &HashSet<String>,
) -> ManagedFilesSweepReport {
    let mut report = ManagedFilesSweepReport::default();
    for relative_path in collect_managed_files(data_dir) {
        let file_name = Path::new(&relative_path)
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        let is_tombstone = file_name.starts_with(".deleting-");
        if !is_tombstone && expected.contains(&relative_path) {
            continue;
        }
        // remove_file on a symlink removes the link, never its target,
        // and collect_managed_files never descends into symlinked dirs,
        // so the sweep cannot delete anything outside the managed area.
        match fs::remove_file(data_dir.join(&relative_path)) {
            Ok(()) => {
                if is_tombstone {
                    report.removed_tombstones += 1;
                } else {
                    report.removed_orphans += 1;
                }
            }
            Err(error) => {
                eprintln!("varredura: não foi possível remover {relative_path}: {error}");
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_absolute_and_traversal_paths() {
        let root = Path::new("/tmp/app");
        assert!(absolute_media_path(root, "/etc/passwd").is_err());
        assert!(absolute_media_path(root, "media/../secret").is_err());
        assert!(absolute_media_path(root, "../media/file").is_err());
    }

    #[test]
    fn accepts_relative_media_paths_only() {
        let root = Path::new("/tmp/app");
        let path = absolute_media_path(root, "media/attachments/meliponaries/a/file.pdf")
            .expect("managed path");
        assert_eq!(path, root.join("media/attachments/meliponaries/a/file.pdf"));
        assert!(ensure_managed_prefix(
            "media/attachments/meliponaries/a/file.pdf",
            &["media", "attachments", "meliponaries"]
        )
        .is_ok());
        assert!(ensure_managed_prefix(
            "media/inspections/a/file.jpg",
            &["media", "attachments", "meliponaries"]
        )
        .is_err());
    }

    #[test]
    fn copied_size_must_match_source_size() {
        assert_eq!(verified_copied_size(42, 42, "incompleta").unwrap(), 42);
        assert!(verified_copied_size(41, 42, "incompleta").is_err());
        assert!(verified_copied_size(43, 42, "incompleta").is_err());
    }

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "meliponariomanager-managed-files-{}",
            uuid::Uuid::new_v4()
        ))
    }

    #[test]
    fn executable_extensions_are_blocked_from_opening() {
        for name in [
            "setup.exe",
            "SETUP.EXE",
            "script.sh",
            "atalho.desktop",
            ".desktop",
            "macro.vbs",
            "app.AppImage",
            "lib.dll",
            "setup.exe.",
            "setup.exe ",
            "documento.pdf.exe",
        ] {
            let path = Path::new("/tmp/app/media/attachments").join(name);
            let error = ensure_attachment_openable(&path, name).unwrap_err();
            assert!(error.contains("executável"), "{name}: {error}");
            assert!(error.contains("Mostrar no local"), "{name}: {error}");
        }
        // Blocked by the original name even if the stored name lost it.
        let stored = Path::new("/tmp/app/media/attachments/uuid-sem-extensao");
        assert!(ensure_attachment_openable(stored, "instalador.msi").is_err());
    }

    #[test]
    fn ordinary_attachments_stay_openable() {
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        for (name, content) in [
            ("documento.pdf", b"%PDF-1.7 conteudo".as_slice()),
            ("planilha.xlsx", b"PK\x03\x04 conteudo".as_slice()),
            ("notas.txt", b"texto simples".as_slice()),
            ("foto.jpg", b"\xff\xd8\xff\xe0 conteudo".as_slice()),
        ] {
            let path = root.join(name);
            fs::write(&path, content).unwrap();
            assert!(ensure_attachment_openable(&path, name).is_ok(), "{name}");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn disguised_executable_content_is_blocked() {
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        for (name, content) in [
            ("documento.pdf", b"MZ\x90\x00 programa".as_slice()),
            ("relatorio.txt", b"\x7fELF programa".as_slice()),
            ("notas.md", b"#!/bin/sh\nrm -rf /".as_slice()),
        ] {
            let path = root.join(name);
            fs::write(&path, content).unwrap();
            let error = ensure_attachment_openable(&path, name).unwrap_err();
            assert!(error.contains("executável"), "{name}: {error}");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escaping_media_is_rejected() {
        let root = temp_root();
        let data_dir = root.join("data");
        let attachments = data_dir.join("media/attachments/meliponaries/a");
        fs::create_dir_all(&attachments).unwrap();
        let outside = root.join("segredo.txt");
        fs::write(&outside, b"fora").unwrap();

        // File symlink pointing outside.
        std::os::unix::fs::symlink(&outside, attachments.join("link.txt")).unwrap();
        assert!(
            absolute_media_path(&data_dir, "media/attachments/meliponaries/a/link.txt").is_err()
        );
        assert!(!file_exists(
            &data_dir,
            "media/attachments/meliponaries/a/link.txt"
        ));

        // Directory symlink pointing outside.
        std::os::unix::fs::symlink(&root, data_dir.join("media/attachments/atalho")).unwrap();
        assert!(absolute_media_path(&data_dir, "media/attachments/atalho/segredo.txt").is_err());

        // Symlink that stays inside the managed area is fine.
        let inside = attachments.join("real.txt");
        fs::write(&inside, b"dentro").unwrap();
        std::os::unix::fs::symlink(&inside, attachments.join("alias.txt")).unwrap();
        assert!(
            absolute_media_path(&data_dir, "media/attachments/meliponaries/a/alias.txt").is_ok()
        );
        assert!(file_exists(
            &data_dir,
            "media/attachments/meliponaries/a/alias.txt"
        ));

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn diagnostic_walk_never_descends_into_symlinked_dirs() {
        let root = temp_root();
        let data_dir = root.join("data");
        let inspections = data_dir.join("media/inspections");
        fs::create_dir_all(&inspections).unwrap();
        fs::write(inspections.join("foto.jpg"), b"foto").unwrap();
        let outside = root.join("fora");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("segredo.txt"), b"fora").unwrap();
        // Escape attempt and a cycle back to the parent directory.
        std::os::unix::fs::symlink(&outside, inspections.join("atalho")).unwrap();
        std::os::unix::fs::symlink(&inspections, inspections.join("ciclo")).unwrap();

        let files = collect_managed_files(&data_dir);
        assert!(files.contains(&"media/inspections/foto.jpg".to_owned()));
        assert!(
            files.iter().all(|path| !path.contains("segredo")),
            "{files:?}"
        );
        // The symlinks themselves are listed, their targets are not walked.
        assert!(
            files.iter().all(|path| !path.contains("ciclo/")),
            "{files:?}"
        );

        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn sweep_removes_tombstones_and_orphans_but_keeps_referenced_files() {
        use crate::{domain::CreateMeliponary, repository};
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../migrations").run(&pool).await.unwrap();
        let meliponary_id = repository::create_meliponary(
            &pool,
            CreateMeliponary {
                name: "Meliponário Varredura".into(),
                responsible_name: None,
                location: None,
                notes: None,
            },
        )
        .await
        .unwrap()
        .id;

        let root = temp_root();
        let data_dir = root.join("data");
        let attachments_dir = data_dir
            .join("media/attachments/meliponaries")
            .join(&meliponary_id);
        fs::create_dir_all(&attachments_dir).unwrap();
        let kept = attachments_dir.join("registrado.pdf");
        fs::write(&kept, b"registrado").unwrap();
        let orphan = attachments_dir.join("orfao.pdf");
        fs::write(&orphan, b"orfao").unwrap();
        let tombstone = attachments_dir.join(".deleting-123");
        fs::write(&tombstone, b"apagando").unwrap();
        let photos_dir = data_dir.join("media/inspections/insp-1");
        fs::create_dir_all(&photos_dir).unwrap();
        let orphan_photo = photos_dir.join("orfao.jpg");
        fs::write(&orphan_photo, b"orfao").unwrap();
        #[cfg(unix)]
        let (link, outside) = {
            let outside = root.join("alvo.txt");
            fs::write(&outside, b"alvo").unwrap();
            let link = attachments_dir.join("link-orfao.txt");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            (link, outside)
        };

        sqlx::query(
            "INSERT INTO managed_attachments (
                id, meliponary_id, original_name, relative_path, extension,
                mime_type, byte_size
             ) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind("anexo-1")
        .bind(&meliponary_id)
        .bind("registrado.pdf")
        .bind(format!(
            "media/attachments/meliponaries/{meliponary_id}/registrado.pdf"
        ))
        .bind("pdf")
        .bind("application/pdf")
        .bind(10_i64)
        .execute(&pool)
        .await
        .unwrap();

        let report = sweep_managed_files(&pool, &data_dir).await.unwrap();

        assert_eq!(report.removed_tombstones, 1);
        #[cfg(unix)]
        assert_eq!(report.removed_orphans, 3);
        #[cfg(not(unix))]
        assert_eq!(report.removed_orphans, 2);
        assert!(kept.is_file());
        assert!(!orphan.exists());
        assert!(!orphan_photo.exists());
        assert!(!tombstone.exists());
        #[cfg(unix)]
        {
            assert!(!link.exists());
            assert!(outside.is_file(), "sweep must not delete a symlink target");
        }

        // Second sweep is a no-op.
        let report = sweep_managed_files(&pool, &data_dir).await.unwrap();
        assert_eq!(report.removed_tombstones, 0);
        assert_eq!(report.removed_orphans, 0);
        assert!(kept.is_file());

        let _ = fs::remove_dir_all(root);
    }
}

use crate::{
    agenda, audit,
    domain::{
        Colony, ColonyBoxOccupancy, CoreSummary, CreateColony, CreateHiveBox, CreateMeliponary,
        CreateSpecies, HiveBox, Meliponary, PlaceColony, Species,
    },
    time,
};
use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    NotFound(String),
    #[error("Não foi possível acessar os dados locais.")]
    Database(#[from] sqlx::Error),
}

/// Finding 35: structured IPC error. The backend emits a stable `code`
/// plus a public Portuguese `message`; the frontend translates by code
/// and never displays a raw error string, so internal paths or driver
/// details cannot leak through a message heuristic. Domain messages
/// (validation / not-found / operation) keep their existing wording;
/// database failures always collapse to the fixed public message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl IpcError {
    pub fn operation(message: String) -> Self {
        Self {
            code: "operation".to_owned(),
            message,
        }
    }
}

impl From<AppError> for IpcError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Validation(message) => Self {
                code: "validation".to_owned(),
                message,
            },
            AppError::NotFound(message) => Self {
                code: "not_found".to_owned(),
                message,
            },
            AppError::Database(_) => Self {
                code: "database".to_owned(),
                message: "Não foi possível acessar os dados locais.".to_owned(),
            },
        }
    }
}

/// Plain-string errors crossing the IPC boundary are already-masked
/// public operation messages (file/backup/import flows); they gain the
/// stable `operation` code instead of reaching the UI as raw text.
impl From<String> for IpcError {
    fn from(message: String) -> Self {
        // Legacy-restore confirmation used to travel as a marker prefix
        // inside the message; it is now a stable code with the public
        // Portuguese message kept intact for display.
        if let Some(rest) = message.strip_prefix("LEGACY_CONFIRMATION_REQUIRED: ") {
            return Self {
                code: "legacy_confirmation_required".to_owned(),
                message: rest.to_owned(),
            };
        }
        Self::operation(message)
    }
}

impl From<&str> for IpcError {
    fn from(message: &str) -> Self {
        Self::operation(message.to_owned())
    }
}

/// Achado 28: teto de tamanho para texto de entrada. Campo curto
/// (nome, código, título) até 500 caracteres; texto longo (notas,
/// motivo, descrição, observações) até 4.000.
pub(crate) fn text_limit(field: &str) -> usize {
    let field = field.to_lowercase();
    if [
        "nota", "motivo", "descri", "observa", "razão", "razao", "detalhe",
    ]
    .iter()
    .any(|marker| field.contains(marker))
    {
        4_000
    } else {
        500
    }
}

pub(crate) fn ensure_text_limit(value: &str, field: &str) -> Result<(), AppError> {
    let limit = text_limit(field);
    if value.chars().count() > limit {
        return Err(AppError::Validation(format!(
            "{field} excede o limite de {limit} caracteres."
        )));
    }
    Ok(())
}

/// Achado 28: paginação das listagens. Default generoso (1.000) para a
/// UI atual não mudar; comandos aceitam limit/offset opcionais.
#[derive(Debug, Clone, Copy)]
pub struct Page {
    pub limit: i64,
    pub offset: i64,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            limit: 1_000,
            offset: 0,
        }
    }
}

impl Page {
    pub fn from_options(limit: Option<i64>, offset: Option<i64>) -> Self {
        Self {
            limit: limit.unwrap_or(1_000).clamp(1, 5_000),
            offset: offset.unwrap_or(0).max(0),
        }
    }
}

fn required(value: &str, field: &str) -> Result<String, AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::Validation(format!("{field} é obrigatório.")));
    }
    ensure_text_limit(value, field)?;
    Ok(value.to_owned())
}

fn optional(value: &Option<String>) -> Result<Option<String>, AppError> {
    let value = value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(value) = value {
        ensure_text_limit(value, "Notas")?;
    }
    Ok(value.map(ToOwned::to_owned))
}

mod entities;
mod occupancy;

pub use entities::{
    core_summary, create_box, create_colony, create_meliponary, create_species, list_boxes,
    list_colonies, list_meliponaries, list_species,
};
pub use occupancy::place_colony;

#[cfg(test)]
mod tests;

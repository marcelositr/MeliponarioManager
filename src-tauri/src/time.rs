use crate::repository::AppError;
use sqlx::{Sqlite, SqlitePool, Transaction};

// Achado 26: nunca fatiar a string por byte sem conferir ASCII antes.
// UTF-8 multibyte na posição certa causava panic por fronteira de char,
// e release é panic="abort" (crash via IPC). Aqui só se fatia depois de
// provar que todos os bytes são ASCII; qualquer outra coisa é erro de
// validação comum.
fn ascii_bytes(value: &str) -> Option<&[u8]> {
    value.is_ascii().then_some(value.as_bytes())
}

fn parse_component(bytes: &[u8], field: &str) -> Result<u32, AppError> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return Err(AppError::Validation(format!(
            "Timestamp inválido: componente {field} inválido."
        )));
    }
    // Só dígitos ASCII: a conversão para str não pode falhar.
    std::str::from_utf8(bytes)
        .unwrap_or_default()
        .parse::<u32>()
        .map_err(|_| {
            AppError::Validation(format!("Timestamp inválido: componente {field} inválido."))
        })
}

fn leap_year(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn validate_date(date: &str) -> Result<(), AppError> {
    let invalid = || AppError::Validation("Data inválida. Use YYYY-MM-DD.".to_owned());
    let bytes = ascii_bytes(date).ok_or_else(invalid)?;
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(invalid());
    }

    let year = parse_component(&bytes[0..4], "ano")?;
    let month = parse_component(&bytes[5..7], "mês")?;
    let day = parse_component(&bytes[8..10], "dia")?;
    if year == 0 || !(1..=12).contains(&month) {
        return Err(AppError::Validation("Data inválida.".to_owned()));
    }

    let max_day = match month {
        2 if leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day == 0 || day > max_day {
        return Err(AppError::Validation("Data inválida.".to_owned()));
    }
    Ok(())
}

fn validate_time(time: &str) -> Result<(), AppError> {
    let invalid = || AppError::Validation("Horário inválido. Use HH:MM:SS.".to_owned());
    let bytes = ascii_bytes(time).ok_or_else(invalid)?;
    if bytes.len() != 8 || bytes[2] != b':' || bytes[5] != b':' {
        return Err(invalid());
    }
    let hour = parse_component(&bytes[0..2], "hora")?;
    let minute = parse_component(&bytes[3..5], "minuto")?;
    let second = parse_component(&bytes[6..8], "segundo")?;
    if hour > 23 || minute > 59 || second > 59 {
        return Err(AppError::Validation("Horário inválido.".to_owned()));
    }
    Ok(())
}

pub fn normalize(value: &str, allow_date: bool) -> Result<String, AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::Validation("Timestamp vazio.".to_owned()));
    }
    // A partir daqui o formato é ASCII puro; multibyte é rejeitado sem panic.
    let bytes = ascii_bytes(value).ok_or_else(|| {
        AppError::Validation(
            "Timestamp inválido. Use YYYY-MM-DDTHH:MM, YYYY-MM-DDTHH:MM:SS ou YYYY-MM-DD HH:MM:SS."
                .to_owned(),
        )
    })?;

    if bytes.len() == 10 {
        if !allow_date {
            return Err(AppError::Validation(
                "Informe data e horário para este registro.".to_owned(),
            ));
        }
        validate_date(value)?;
        return Ok(format!("{value} 00:00:00"));
    }

    let normalized = match bytes.len() {
        16 if bytes[10] == b'T' || bytes[10] == b' ' => {
            format!("{} {}:00", &value[0..10], &value[11..16])
        }
        19 if bytes[10] == b'T' || bytes[10] == b' ' => {
            format!("{} {}", &value[0..10], &value[11..19])
        }
        _ => {
            return Err(AppError::Validation(
                "Timestamp inválido. Use YYYY-MM-DDTHH:MM, YYYY-MM-DDTHH:MM:SS ou YYYY-MM-DD HH:MM:SS."
                    .to_owned(),
            ));
        }
    };

    validate_date(&normalized[0..10])?;
    validate_time(&normalized[11..19])?;
    Ok(normalized)
}

pub fn normalize_optional(
    value: &Option<String>,
    allow_date: bool,
) -> Result<Option<String>, AppError> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| normalize(value, allow_date))
        .transpose()
}

pub async fn local_now(pool: &SqlitePool) -> Result<String, AppError> {
    Ok(
        sqlx::query_scalar::<_, String>("SELECT datetime('now', 'localtime')")
            .fetch_one(pool)
            .await?,
    )
}

pub async fn normalize_or_now(
    pool: &SqlitePool,
    value: &Option<String>,
    allow_date: bool,
) -> Result<String, AppError> {
    match normalize_optional(value, allow_date)? {
        Some(value) => Ok(value),
        None => local_now(pool).await,
    }
}

pub fn ensure_not_before(
    candidate: &Option<String>,
    origin: &str,
    message: &str,
) -> Result<(), AppError> {
    if candidate.as_deref().is_some_and(|value| value < origin) {
        return Err(AppError::Validation(message.to_owned()));
    }
    Ok(())
}

/// Achado 11 (default aprovado): fato no futuro é bloqueado no backend,
/// sem tolerância. `value` já normalizado (YYYY-MM-DD HH:MM:SS local).
pub async fn ensure_not_future(
    pool: &SqlitePool,
    value: &str,
    label: &str,
) -> Result<(), AppError> {
    let now = local_now(pool).await?;
    ensure_not_future_at(value, &now, label)
}

pub async fn local_now_tx(tx: &mut Transaction<'_, Sqlite>) -> Result<String, AppError> {
    Ok(
        sqlx::query_scalar::<_, String>("SELECT datetime('now', 'localtime')")
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Normaliza a data do fato (ou usa agora) e bloqueia futuro, dentro da
/// transação de escrita (achado 11).
pub async fn fact_time_tx(
    tx: &mut Transaction<'_, Sqlite>,
    value: &Option<String>,
    label: &str,
) -> Result<String, AppError> {
    let value = match normalize_optional(value, false)? {
        Some(value) => value,
        None => local_now_tx(tx).await?,
    };
    let now = local_now_tx(tx).await?;
    ensure_not_future_at(&value, &now, label)?;
    Ok(value)
}

pub async fn fact_time(
    pool: &SqlitePool,
    value: &Option<String>,
    label: &str,
) -> Result<String, AppError> {
    let value = normalize_or_now(pool, value, false).await?;
    ensure_not_future(pool, &value, label).await?;
    Ok(value)
}

pub fn ensure_not_future_at(value: &str, now: &str, label: &str) -> Result<(), AppError> {
    if value > now {
        return Err(AppError::Validation(format!(
            "{label} não pode ser registrado no futuro."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    #[test]
    fn normalizes_supported_formats() {
        assert_eq!(
            normalize("2026-08-27T17:42", false).unwrap(),
            "2026-08-27 17:42:00"
        );
        assert_eq!(
            normalize("2026-08-27T17:42:31", false).unwrap(),
            "2026-08-27 17:42:31"
        );
        assert_eq!(
            normalize("2026-08-27 17:42:31", false).unwrap(),
            "2026-08-27 17:42:31"
        );
        assert_eq!(
            normalize("2026-08-27", true).unwrap(),
            "2026-08-27 00:00:00"
        );
    }

    #[test]
    fn multibyte_input_is_validation_error_not_panic() {
        // Cada um destes fatiava no meio de um char na implementação antiga.
        for value in [
            "2026-08-2éT10:00",
            "2026-08-27T10:0é",
            "é026-08-27",
            "2026/08/27T10:00:0é",
            "２０２６-08-27T10:00",
        ] {
            assert!(normalize(value, true).is_err(), "deveria rejeitar: {value}");
        }
    }

    #[test]
    fn future_fact_is_rejected_without_tolerance() {
        assert!(
            ensure_not_future_at("2099-01-01 00:00:00", "2026-12-31 12:00:00", "Inspeção").is_err()
        );
        assert!(
            ensure_not_future_at("2026-12-31 12:00:01", "2026-12-31 12:00:00", "Inspeção").is_err()
        );
        assert!(
            ensure_not_future_at("2026-12-31 12:00:00", "2026-12-31 12:00:00", "Inspeção").is_ok()
        );
    }

    #[test]
    fn rejects_invalid_timestamp() {
        assert!(normalize("2026-02-30T10:00", false).is_err());
        assert!(normalize("2026-08-27T25:00", false).is_err());
        assert!(normalize("banana", false).is_err());
    }

    #[tokio::test]
    async fn local_now_uses_canonical_shape() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let now = local_now(&pool).await.unwrap();
        assert_eq!(now.len(), 19);
        assert_eq!(normalize(&now, false).unwrap(), now);
    }
}

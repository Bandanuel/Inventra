use super::*;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use std::path::{Path as FilePath, PathBuf};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn validate(path: &FilePath) -> anyhow::Result<()> {
    let mut c = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(path)
            .read_only(true)
            .pragma("trusted_schema", "off"),
    )
    .await?;
    let check: String = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_one(&mut c)
        .await?;
    anyhow::ensure!(check == "ok", "Повреждённая копия");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM organization WHERE id=1")
        .fetch_one(&mut c)
        .await?;
    anyhow::ensure!(count == 1, "Не найдена организация Inventra");
    let bad = sqlx::query("PRAGMA foreign_key_check")
        .fetch_optional(&mut c)
        .await?;
    anyhow::ensure!(bad.is_none(), "Нарушены связи между записями");
    sqlx::query("SELECT assets.id,users.id,events.at FROM assets,users,events LIMIT 0")
        .execute(&mut c)
        .await?;
    c.close().await?;
    Ok(())
}
async fn strip_sessions(path: &FilePath) -> anyhow::Result<()> {
    let mut c = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(path)
            .pragma("trusted_schema", "off")
            .pragma("secure_delete", "on"),
    )
    .await?;
    sqlx::query("DELETE FROM sessions").execute(&mut c).await?;
    c.close().await?;
    Ok(())
}
pub async fn export(db: &mut Db) -> Res<Response> {
    let tmp = Scratch(std::env::temp_dir().join(format!("inventra-{}.db", uid())));
    let pages: i64 = sqlx::query_scalar("PRAGMA page_count")
        .fetch_one(&mut *db)
        .await?;
    let size: i64 = sqlx::query_scalar("PRAGMA page_size")
        .fetch_one(&mut *db)
        .await?;
    ensure(
        pages * size <= 256 * 1024 * 1024,
        "Для больших баз закройте клиент и скопируйте папку данных",
    )?;
    sqlx::query("VACUUM INTO $1")
        .bind(tmp.0.to_string_lossy().to_string())
        .execute(db)
        .await?;
    strip_sessions(&tmp.0)
        .await
        .map_err(|_| err("Не удалось исключить сессии"))?;
    validate(&tmp.0)
        .await
        .map_err(|_| err("Копия не прошла проверку"))?;
    let data = tokio::fs::read(&tmp.0)
        .await
        .map_err(|_| err("Чтение копии не удалось"))?;
    Ok(([("Content-Type", "application/octet-stream")], data).into_response())
}
pub async fn restore(from: &FilePath, to: &FilePath) -> anyhow::Result<()> {
    anyhow::ensure!(
        !to.exists(),
        "Файл назначения уже существует. Сохраните текущую базу отдельно."
    );
    validate(from).await?;
    let tmp = Scratch(to.with_extension(format!("{}.tmp", uid())));
    tokio::fs::copy(from, &tmp.0).await?;
    strip_sessions(&tmp.0).await?;
    validate(&tmp.0).await?;
    // Atomically publish the verified database without replacing an existing file.
    std::fs::hard_link(&tmp.0, to)?;
    println!("Копия проверена и восстановлена");
    Ok(())
}

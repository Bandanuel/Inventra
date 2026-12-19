use super::*;
use sqlx::{AnyConnection, Row, any::AnyPoolOptions};
pub type Db = AnyConnection;
pub fn uid() -> String {
    Uuid::new_v4().to_string()
}
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
pub fn epoch() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn digest(b: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(b))
}
pub fn val(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::Number(n) => n.to_string(),
        Value::String(t) => t.trim().to_string(),
        _ => String::new(),
    }
}
pub fn optional(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}
pub fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace('ё', "е")
}
pub async fn connect(url: &str) -> anyhow::Result<sqlx::AnyPool> {
    sqlx::any::install_default_drivers();
    let sqlite = url.starts_with("sqlite:");
    let pool = AnyPoolOptions::new()
        .max_connections(if sqlite { 1 } else { 8 })
        .connect(url)
        .await?;
    if sqlite {
        sqlx::query("PRAGMA foreign_keys=ON").execute(&pool).await?;
    }
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}
#[derive(Clone, Serialize, Debug)]
pub struct User {
    pub id: String,
    pub login: String,
    pub role: String,
    pub scope: String,
    pub extra: Vec<String>,
}
impl User {
    pub fn can(&self, p: &str) -> bool {
        self.role == "admin"
            || self.extra.iter().any(|x| x == p)
            || match self.role.as_str() {
                "manager" => matches!(
                    p,
                    "edit"
                        | "move"
                        | "assign"
                        | "audit"
                        | "approve"
                        | "report"
                        | "cost"
                        | "request"
                        | "retire"
                ),
                "inspector" => matches!(p, "audit" | "report"),
                "owner" => matches!(p, "request" | "approve" | "audit" | "report"),
                "staff" => p == "request",
                _ => false,
            }
    }
    pub fn require(&self, p: &str) -> Res<()> {
        ensure(self.can(p), "Недостаточно прав")
    }
    pub fn inside(&self, path: &str) -> bool {
        self.scope.is_empty()
            || path == self.scope
            || path.starts_with(&(self.scope.clone() + " / "))
    }
    pub fn check(&self, path: &str) -> Res<()> {
        ensure(self.inside(path), "Помещение вне области доступа")
    }
}
pub async fn user(db: &mut Db, token: &str) -> Res<User> {
    let r=sqlx::query("SELECT u.id,login,role,COALESCE(l.path,'') AS path,extra FROM sessions s JOIN users u ON s.uid=u.id LEFT JOIN locations l ON l.id=u.scope WHERE s.digest=$1 AND expires>$2 AND enabled=1")
 .bind(digest(token)).bind(epoch()).fetch_optional(db).await?.ok_or_else(||Error(401,"Войдите в систему".into()))?;
    Ok(User {
        id: r.get("id"),
        login: r.get("login"),
        role: r.get("role"),
        scope: r.get("path"),
        extra: serde_json::from_str(r.get("extra"))?,
    })
}
pub async fn add_user(db: &mut Db, v: &Value, first: bool) -> Res<String> {
    use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
    let login = norm(&val(v, "login"));
    let pw = v["password"].as_str().unwrap_or("").to_string();
    ensure(
        !login.is_empty() && login.len() <= 120 && pw.chars().count() >= 10 && pw.len() <= 512,
        "Укажите логин и пароль от 10 символов",
    )?;
    let hash = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(pw.as_bytes(), &SaltString::generate(&mut rand::rngs::OsRng))
            .map(|h| h.to_string())
            .ok()
    })
    .await?
    .ok_or(err("Не удалось сохранить пароль"))?;
    let role = if first {
        "admin".to_string()
    } else {
        val(v, "role")
    };
    ensure(
        matches!(
            role.as_str(),
            "admin" | "manager" | "inspector" | "owner" | "staff" | "viewer"
        ),
        "Укажите роль",
    )?;
    let path = if role == "admin" {
        String::new()
    } else {
        val(v, "scope")
    };
    let scope = place(db, &path, false, "").await?;
    let extra: Vec<String> = serde_json::from_value(v.get("extra").cloned().unwrap_or(json!([])))?;
    ensure(
        extra.iter().all(|s| {
            matches!(
                s.as_str(),
                "move"
                    | "edit"
                    | "cost"
                    | "request"
                    | "approve"
                    | "audit"
                    | "assign"
                    | "report"
                    | "retire"
            )
        }),
        "Неизвестное право",
    )?;
    let id = uid();
    sqlx::query("INSERT INTO users(id,login,passhash,role,scope,extra) VALUES($1,$2,$3,$4,$5,$6)")
        .bind(&id)
        .bind(login)
        .bind(hash)
        .bind(role)
        .bind(scope)
        .bind(json!(extra).to_string())
        .execute(db)
        .await?;
    Ok(id)
}
pub async fn place(db: &mut Db, path: &str, create: bool, kind: &str) -> Res<Option<String>> {
    if path.is_empty() {
        return Ok(None);
    }
    let mut parent: Option<String> = None;
    let mut full = String::new();
    for name in path.split(" / ") {
        let name = name.trim();
        ensure(
            !name.is_empty() && name.len() < 256 && path.len() < 2048,
            "Проверьте путь помещения",
        )?;
        if !full.is_empty() {
            full.push_str(" / ")
        }
        full.push_str(name);
        let key = norm(&full);
        if create {
            sqlx::query("INSERT INTO locations(id,parent,name,path,kind,normal) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(normal) DO NOTHING").bind(uid()).bind(&parent).bind(name).bind(&full).bind(if kind.is_empty()||full!=path{name.split_whitespace().next().unwrap_or("")}else{kind}).bind(&key).execute(&mut *db).await?;
        }
        let r = sqlx::query("SELECT id,path FROM locations WHERE normal=$1")
            .bind(key)
            .fetch_optional(&mut *db)
            .await?
            .ok_or(err("Неизвестное помещение"))?;
        parent = Some(r.get("id"));
        full = r.get("path");
    }
    Ok(parent)
}
pub async fn directory(db: &mut Db, table: &str, name: &str) -> Res<String> {
    if name.is_empty() {
        return Ok(String::new());
    }
    let key = norm(name);
    sqlx::query(&format!(
        "INSERT INTO {table}(name,normal) VALUES($1,$2) ON CONFLICT(normal) DO NOTHING"
    ))
    .bind(name)
    .bind(&key)
    .execute(&mut *db)
    .await?;
    Ok(
        sqlx::query_scalar(&format!("SELECT name FROM {table} WHERE normal=$1"))
            .bind(key)
            .fetch_one(db)
            .await?,
    )
}
pub async fn event(
    db: &mut Db,
    u: &User,
    action: &str,
    asset: &str,
    batch: &str,
    old: Option<&Value>,
    new: Option<&Value>,
    reason: &str,
) -> Res<()> {
    sqlx::query("INSERT INTO events(id,at,author,action,asset,batch,old_data,new_data,reason) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)").bind(uid()).bind(now()).bind(&u.id).bind(action).bind(optional(asset)).bind(optional(batch)).bind(old.map(Value::to_string)).bind(new.map(Value::to_string)).bind(reason).execute(db).await?;
    Ok(())
}
pub async fn records(db: &mut Db, sql: &str, args: &[&str]) -> Res<Vec<Value>> {
    let mut q = sqlx::query(sql);
    for x in args {
        q = q.bind(*x)
    }
    use sqlx::Column;
    Ok(q.fetch_all(db)
        .await?
        .into_iter()
        .map(|r| {
            let mut v = json!({});
            for c in r.columns() {
                v[c.name()] = json!(r.try_get::<Option<String>, _>(c.name()).ok().flatten());
            }
            v
        })
        .collect())
}

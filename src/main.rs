#![cfg_attr(
    all(feature = "desktop", windows, not(debug_assertions)),
    windows_subsystem = "windows"
)]
mod assets;
mod backup;
mod db;
mod import;
mod operations;
mod reports;
use assets::*;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State, WebSocketUpgrade, ws::Message},
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get as route_get, post},
};
use db::*;
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;
use std::{collections::HashMap, sync::Arc};
use tokio::sync::{Mutex, broadcast};
use uuid::Uuid;

#[derive(Debug)]
struct Error(u16, String);
type Res<T> = Result<T, Error>;
fn err(t: &str) -> Error {
    Error(400, t.into())
}
fn ensure(b: bool, s: &str) -> Res<()> {
    if b { Ok(()) } else { Err(err(s)) }
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        if let Some(s) = e.as_database_error() {
            if s.is_unique_violation() {
                return Error(
                    409,
                    "Запись с таким номером, источником или логином уже существует".into(),
                );
            }
        }
        eprintln!("database: {e}");
        err("Не удалось обработать запись. Проверьте поля и повторите операцию.")
    }
}
impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        err("Проверьте формат полей")
    }
}
impl From<tokio::task::JoinError> for Error {
    fn from(_: tokio::task::JoinError) -> Self {
        err("Не удалось обработать документ")
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (
            StatusCode::from_u16(self.0).unwrap(),
            Json(json!({"error":self.1})),
        )
            .into_response()
    }
}
struct Server {
    smoke: Option<tokio::sync::watch::Sender<bool>>,
    pool: sqlx::AnyPool,
    pg: bool,
    setup: String,
    signal: broadcast::Sender<()>,
    lock: Mutex<()>,
    attempts: Mutex<HashMap<String, Vec<i64>>>,
    previews: Mutex<HashMap<String, Arc<import::Preview>>>,
    parsers: tokio::sync::Semaphore,
}
type App = Arc<Server>;
fn token(h: &HeaderMap) -> &str {
    h.get("authorization")
        .and_then(|x| x.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or("")
}
async fn config(State(s): State<App>) -> Res<Json<Value>> {
    let name: Option<String> = sqlx::query_scalar("SELECT name FROM organization")
        .fetch_optional(&s.pool)
        .await?;
    if let Some(tx) = &s.smoke {
        let _ = tx.send(true);
    }
    Ok(Json(json!({"organization":name,"shared":s.pg})))
}
async fn login(State(s): State<App>, Json(v): Json<Value>) -> Res<Json<Value>> {
    use argon2::{Argon2, PasswordHash, PasswordVerifier};
    let name = norm(&val(&v, "login"));
    ensure(!name.is_empty() && name.len() < 121, "Укажите логин")?;
    {
        let mut m = s.attempts.lock().await;
        m.retain(|_, a| {
            a.retain(|t| *t > epoch() - 60);
            !a.is_empty()
        });
        if m.values().map(Vec::len).sum::<usize>() >= 100
            || m.get(&name).is_some_and(|a| a.len() >= 7)
        {
            return Err(Error(429, "Подождите минуту перед новой попыткой".into()));
        }
        m.entry(name.clone()).or_default().push(epoch());
    }
    let id = if !val(&v, "organization").is_empty() {
        let _guard = s.lock.lock().await;
        let mut tx = s.pool.begin().await?;
        ensure(
            !s.pg || s.setup == val(&v, "code"),
            "Проверьте код первого запуска на сервере",
        )?;
        sqlx::query("INSERT INTO organization(id,name,profile) VALUES(1,$1,$2)")
            .bind(val(&v, "organization"))
            .bind(val(&v, "profile"))
            .execute(&mut *tx)
            .await?;
        let id = add_user(&mut tx, &v, true).await?;
        tx.commit().await?;
        id
    } else {
        let r = sqlx::query("SELECT id,passhash FROM users WHERE login=$1 AND enabled=1")
            .bind(&name)
            .fetch_optional(&s.pool)
            .await?
            .ok_or(err("Неверный логин или пароль"))?;
        let hash: String = r.get("passhash");
        let pw = v["password"].as_str().unwrap_or("").to_string();
        ensure(
            tokio::task::spawn_blocking(move || {
                PasswordHash::new(&hash)
                    .is_ok_and(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
            })
            .await?,
            "Неверный логин или пароль",
        )?;
        r.get("id")
    };
    s.attempts.lock().await.remove(&name);
    let t = hex::encode(rand::random::<[u8; 32]>());
    sqlx::query("DELETE FROM sessions WHERE expires<=$1")
        .bind(epoch())
        .execute(&s.pool)
        .await?;
    sqlx::query("INSERT INTO sessions VALUES($1,$2,$3)")
        .bind(digest(&t))
        .bind(id)
        .bind(epoch() + 43200)
        .execute(&s.pool)
        .await?;
    Ok(Json(json!({"token":t})))
}
async fn logout(State(s): State<App>, h: HeaderMap) -> Res<Json<Value>> {
    sqlx::query("DELETE FROM sessions WHERE digest=$1")
        .bind(digest(token(&h)))
        .execute(&s.pool)
        .await?;
    let _ = s.signal.send(());
    Ok(Json(json!({})))
}
async fn ws(ws: WebSocketUpgrade, State(s): State<App>) -> Response {
    ws.max_message_size(256)
        .on_upgrade(move |mut socket| async move {
            let Ok(Some(Ok(Message::Text(t)))) =
                tokio::time::timeout(std::time::Duration::from_secs(8), socket.recv()).await
            else {
                return;
            };
            let mut rx = s.signal.subscribe();
            let mut timer = tokio::time::interval(std::time::Duration::from_secs(20));
            let mut message = "ready";
            loop {
                let Ok(mut c) = s.pool.acquire().await else {
                    break;
                };
                if user(&mut c, &t).await.is_err() {
                    break;
                }
                drop(c);
                if socket.send(Message::Text(message.into())).await.is_err() {
                    break;
                }
                tokio::select! {
                _=rx.recv()=>message="changed",
                _=timer.tick()=>message="ping",
                z=socket.recv()=>{if !matches!(z,Some(Ok(Message::Text(_)))){break}message="ping"}
                }
            }
        })
}
async fn upload(State(s): State<App>, h: HeaderMap, mut multi: Multipart) -> Res<Json<Value>> {
    let u = user(&mut *s.pool.acquire().await?, token(&h)).await?;
    u.require("admin")?;
    let _slot = s
        .parsers
        .try_acquire()
        .map_err(|_| err("Другой импорт ещё обрабатывается"))?;
    let mut files = vec![];
    while let Some(field) = multi
        .next_field()
        .await
        .map_err(|_| err("Пакет должен быть меньше 32 МБ"))?
    {
        let name = field
            .file_name()
            .unwrap_or("file")
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_string();
        let bytes = field
            .bytes()
            .await
            .map_err(|_| err("Не удалось прочитать файл"))?
            .to_vec();
        files.push(import::File {
            name,
            hash: digest(&bytes),
            bytes,
        });
        ensure(files.len() <= 50, "Не более 50 файлов")?;
    }
    ensure(!files.is_empty(), "Выберите файл")?;
    let p = Arc::new(
        tokio::task::spawn_blocking(move || -> Res<_> {
            let tables = import::parse(&files)?;
            Ok(import::Preview {
                tables,
                files,
                author: u.id,
                created: epoch(),
            })
        })
        .await??,
    );
    let mut out = import::analyze(&mut *s.pool.acquire().await?, &p, &Value::Null).await?;
    let id = uid();
    let mut cache = s.previews.lock().await;
    cache.retain(|_, x| x.created > epoch() - 1800 && x.author != p.author);
    ensure(cache.len() < 4, "Завершите открытые импорты")?;
    cache.insert(id.clone(), p);
    out["preview"] = json!(id);
    Ok(Json(out))
}
async fn preview(s: &App, u: &User, v: &Value) -> Res<Arc<import::Preview>> {
    u.require("admin")?;
    s.previews
        .lock()
        .await
        .get(&val(v, "preview"))
        .filter(|p| p.author == u.id && p.created > epoch() - 1800)
        .cloned()
        .ok_or(err("Загрузите файлы заново. Срок просмотра истёк."))
}
async fn query(
    State(s): State<App>,
    Path(op): Path<String>,
    h: HeaderMap,
    Json(v): Json<Value>,
) -> Res<Response> {
    let mut c = s.pool.acquire().await?;
    let u = user(&mut c, token(&h)).await?;
    let data = match op.as_str() {
        "backup" => {
            u.require("admin")?;
            ensure(
                !s.pg,
                "Для PostgreSQL используйте резервное копирование на сервере",
            )?;
            return backup::export(&mut c).await;
        }
        "list" => list(&mut c, &u, &v, 100, s.pg).await?,
        "get" => get(&mut c, &u, &val(&v, "id")).await?,
        "analyze" => {
            let p = preview(&s, &u, &v).await?;
            import::analyze(&mut c, &p, &v).await?
        }
        "export" => {
            u.require("report")?;
            let out = list(&mut c, &u, &v, 50000, s.pg).await?;
            drop(c);
            return reports::download(out, v).await;
        }
        "file" => {
            let a = val(&v, "asset");
            let sql = if a.is_empty() {
                u.require("admin")?;
                "SELECT content FROM documents WHERE id=$1 AND $2=''"
            } else {
                get(&mut c, &u, &a).await?;
                "SELECT content FROM attachments WHERE id=$1 AND asset=$2"
            };
            let b: Vec<u8> = sqlx::query_scalar(sql)
                .bind(val(&v, "id"))
                .bind(a)
                .fetch_one(&mut *c)
                .await?;
            return Ok((
                [
                    ("Content-Type", "application/octet-stream"),
                    ("Content-Disposition", "attachment"),
                ],
                b,
            )
                .into_response());
        }
        _ => operations::read(&mut c, &u, &op, &v).await?,
    };
    Ok(Json(data).into_response())
}
async fn write(
    State(s): State<App>,
    Path(op): Path<String>,
    h: HeaderMap,
    Json(v): Json<Value>,
) -> Res<Json<Value>> {
    let _guard = s.lock.lock().await;
    let mut tx = s.pool.begin().await?;
    let u = user(&mut tx, token(&h)).await?;
    let key = val(&v, "requestId");
    ensure(Uuid::parse_str(&key).is_ok(), "Нужен идентификатор запроса")?;
    if let Some(r) =
        sqlx::query_scalar::<_, String>("SELECT response FROM receipts WHERE id=$1 AND uid=$2")
            .bind(&key)
            .bind(&u.id)
            .fetch_optional(&mut *tx)
            .await?
    {
        return Ok(Json(serde_json::from_str(&r)?));
    }
    let out = match op.as_str() {
        "save" => edit(&mut tx, &u, &v).await?,
        "move" => transfer(&mut tx, &u, &v, false).await?,
        "decision" => decision(&mut tx, &u, &v).await?,
        "commit" => {
            let p = preview(&s, &u, &v).await?;
            import::commit(&mut tx, &u, &p, &v).await?
        }
        "undo" => import::undo(&mut tx, &u, &val(&v, "id")).await?,
        _ => operations::change(&mut tx, &u, &op, &v).await?,
    };
    sqlx::query("INSERT INTO receipts VALUES($1,$2,$3)")
        .bind(key)
        .bind(&u.id)
        .bind(out.to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    if op == "commit" {
        s.previews.lock().await.remove(&val(&v, "preview"));
    }
    let _ = s.signal.send(());
    Ok(Json(out))
}
#[derive(rust_embed::RustEmbed)]
#[folder = "dist/"]
struct Files;
async fn static_file(uri: Uri) -> Response {
    let p = uri.path().trim_start_matches('/');
    let name = if p.is_empty() { "index.html" } else { p };
    if let Some(file) = Files::get(name) {
        return (
            [(
                "Content-Type",
                mime_guess::from_path(name).first_or_octet_stream().as_ref(),
            )],
            file.data.into_owned(),
        )
            .into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}
async fn server(
    url: &str,
    addr: std::net::SocketAddr,
    smoke: Option<tokio::sync::watch::Sender<bool>>,
) -> anyhow::Result<(tokio::net::TcpListener, Router)> {
    let pg = url.starts_with("postgres");
    anyhow::ensure!(
        pg || addr.ip().is_loopback(),
        "Сетевой режим требует PostgreSQL"
    );
    let pool = db::connect(url).await?;
    if pg {
        sqlx::query("CREATE EXTENSION IF NOT EXISTS pg_trgm")
            .execute(&pool)
            .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS asset_search ON assets USING gin(search gin_trgm_ops)",
        )
        .execute(&pool)
        .await?;
    }
    let setup = std::env::var("INVENTRA_SETUP")
        .ok()
        .filter(|v| v.len() >= 12)
        .unwrap_or_else(uid);
    if pg
        && sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM organization")
            .fetch_one(&pool)
            .await?
            == 0
    {
        println!("Код первого запуска  {setup}")
    }
    let s = Arc::new(Server {
        smoke,
        pool,
        pg,
        setup,
        signal: broadcast::channel(128).0,
        lock: Mutex::new(()),
        attempts: Default::default(),
        previews: Default::default(),
        parsers: tokio::sync::Semaphore::new(2),
    });
    let router=Router::new().route("/api/config",route_get(config)).route("/api/login",post(login)).route("/api/logout",post(logout))
 .route("/api/q/{op}",post(query)).route("/api/do/{op}",post(write)).route("/api/upload",post(upload)).route("/api/ws",route_get(ws))
 .fallback(static_file).layer(DefaultBodyLimit::max(32*1024*1024))
 .layer(axum::middleware::from_fn(|req:axum::extract::Request,next:axum::middleware::Next|async move{
 if req.headers().get("sec-fetch-site").is_some_and(|x|x=="cross-site")&&req.uri().path().starts_with("/api/"){return StatusCode::FORBIDDEN.into_response()}
 let mut r=next.run(req).await;let h=r.headers_mut();
 h.insert("x-content-type-options","nosniff".parse().unwrap());
 h.insert("cache-control","no-store".parse().unwrap());
 h.insert("content-security-policy","default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'".parse().unwrap());r
 })).with_state(s);
    Ok((tokio::net::TcpListener::bind(addr).await?, router))
}
fn main() -> anyhow::Result<()> {
    #[cfg(feature = "desktop")]
    if std::env::args().any(|a| a == "--smoke-desktop") {
        std::panic::set_hook(Box::new(|info| {
            let _ = std::fs::write(
                "desktop-failure.txt",
                format!("{info}\n{}", std::backtrace::Backtrace::force_capture()),
            );
        }));
    }
    #[cfg(feature = "desktop")]
    if !std::env::args().any(|a| a == "--server") {
        use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
        tauri::Builder::default()
            .setup(|app| {
                let test = std::env::args().any(|a| a == "--smoke-desktop");
                let dir = if test {
                    std::env::current_dir()?.join("smoke-data")
                } else {
                    app.path().app_local_data_dir()?
                };
                let (done, mut ready) = tokio::sync::watch::channel(false);
                std::fs::create_dir_all(&dir)?;
                let url = format!(
                    "sqlite:{}?mode=rwc",
                    dir.join("inventory.db")
                        .to_string_lossy()
                        .replace('\\', "/")
                        .replace('%', "%25")
                        .replace('?', "%3F")
                        .replace('#', "%23")
                );
                let (tcp, api) = tauri::async_runtime::block_on(server(
                    &url,
                    "127.0.0.1:0".parse()?,
                    test.then_some(done),
                ))?;
                let addr = tcp.local_addr()?;
                tauri::async_runtime::spawn(async move {
                    let _ = axum::serve(tcp, api).await;
                });
                if test {
                    let handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let ok = matches!(
                            tokio::time::timeout(
                                std::time::Duration::from_secs(20),
                                ready.changed()
                            )
                            .await,
                            Ok(Ok(()))
                        );
                        handle.exit(if ok { 0 } else { 2 });
                    });
                }
                WebviewWindowBuilder::new(
                    app,
                    "main",
                    WebviewUrl::External(format!("http://{addr}").parse()?),
                )
                .title("Inventra")
                .visible(!test)
                .data_directory(dir.join("webview"))
                .inner_size(1370., 850.)
                .min_inner_size(980., 640.)
                .disable_drag_drop_handler()
                .build()?;
                Ok(())
            })
            .run(tauri::generate_context!())?;
        return Ok(());
    }
    tokio::runtime::Runtime::new()?.block_on(async {
        if std::env::args().nth(1).as_deref() == Some("--restore") {
            let a = std::env::args().collect::<Vec<_>>();
            anyhow::ensure!(a.len() == 4, "--restore КОПИЯ НОВЫЙ_ФАЙЛ");
            return backup::restore(std::path::Path::new(&a[2]), std::path::Path::new(&a[3])).await;
        }
        let url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "sqlite://inventory.db?mode=rwc".into());
        let addr = std::env::var("INVENTRA_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());
        let (tcp, api) = server(&url, addr.parse()?, None).await?;
        println!("Inventra  http://{}", tcp.local_addr()?);
        axum::serve(tcp, api).await?;
        Ok(())
    })
}

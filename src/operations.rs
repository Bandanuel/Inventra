use super::*;
pub async fn read(db: &mut Db, u: &User, op: &str, v: &Value) -> Res<Value> {
    let id = val(v, "id");
    match op {
        "meta" => {
            let org = sqlx::query("SELECT * FROM organization")
                .fetch_one(&mut *db)
                .await?;
            let mut places = records(
                db,
                "SELECT name,path,kind FROM locations ORDER BY path",
                &[],
            )
            .await?;
            places.retain(|x| u.inside(&val(x, "path")));
            let people: Vec<String> = if u.scope.is_empty() {
                sqlx::query_scalar("SELECT name FROM employees ORDER BY name")
                    .fetch_all(&mut *db)
                    .await?
            } else {
                sqlx::query_scalar("SELECT DISTINCT owner FROM assets a JOIN locations l ON l.id=a.place WHERE active=1 AND owner IS NOT NULL AND (l.path=$1 OR l.path LIKE $2 ESCAPE '!') ORDER BY owner").bind(&u.scope).bind(path_filter(&u.scope)).fetch_all(&mut *db).await?
            };
            let categories: Vec<String> =
                sqlx::query_scalar("SELECT name FROM categories ORDER BY name")
                    .fetch_all(&mut *db)
                    .await?;
            let rights: Vec<_> = [
                "admin", "edit", "cost", "assign", "retire", "report", "audit", "move", "request",
                "approve",
            ]
            .into_iter()
            .filter(|s| u.can(s))
            .collect();
            Ok(
                json!({"user":u,"rights":rights,"places":places,"people":people,"categories":categories,"name":org.get::<String,_>("name"),"profile":org.get::<String,_>("profile"),"details":serde_json::from_str::<Value>(org.get("details"))?,"approval":org.get::<i64,_>("approval")!=0}),
            )
        }
        "users" => {
            u.require("admin")?;
            Ok(json!(records(db,"SELECT u.id,login,role,l.path,extra,CAST(enabled AS TEXT) AS enabled FROM users u LEFT JOIN locations l ON u.scope=l.id ORDER BY login",&[]).await?))
        }
        "history" => {
            let mut rows=records(db,"SELECT e.id,e.at,u.login,e.action,e.asset,e.old_data,e.new_data,e.reason FROM events e JOIN users u ON u.id=e.author WHERE (e.asset=$1 OR $2='') ORDER BY at DESC LIMIT 500",&[&id,&id]).await?;
            rows.retain_mut(|r| {
                for k in ["old_data", "new_data"] {
                    r[k] = serde_json::from_str(&val(r, k)).unwrap_or(Value::Null);
                    if !u.scope.is_empty() && !r[k].is_null() && !u.inside(&val(&r[k], "path")) {
                        return false;
                    }
                }
                u.scope.is_empty() || !r["asset"].is_null()
            });
            Ok(json!(rows))
        }
        "imports" => {
            u.require("admin")?;
            Ok(
                json!({"batches":records(db,"SELECT b.id,label,created,login,CAST(undone AS TEXT) AS undone,CAST(n AS TEXT) AS n FROM batches b JOIN users u ON u.id=b.author ORDER BY created DESC LIMIT 100",&[]).await?,"files":records(db,"SELECT id,batch,filename FROM documents WHERE batch IN (SELECT id FROM batches ORDER BY created DESC LIMIT 100)",&[]).await?}),
            )
        }
        "files" => {
            get(db, u, &id).await?;
            Ok(json!(
                records(
                    db,
                    "SELECT id,filename FROM attachments WHERE asset=$1",
                    &[&id]
                )
                .await?
            ))
        }
        "transfers" => {
            let mut rows=records(db,"SELECT t.id,t.created,t.author,u.login,t.status,t.payload FROM transfers t JOIN users u ON u.id=t.author ORDER BY created DESC LIMIT 300",&[]).await?;
            rows.retain_mut(|r| {
                r["payload"] = serde_json::from_str(&val(r, "payload")).unwrap_or(Value::Null);
                r["author"] == u.id
                    || u.can("approve")
                        && u.inside(&val(&r["payload"], "path"))
                        && r["payload"]["items"].as_array().is_some_and(|items| {
                            items.iter().all(|item| u.inside(&val(item, "path")))
                        })
            });
            Ok(json!(rows))
        }
        "audits" => {
            u.require("audit")?;
            let mut rows=records(db,"SELECT a.id,a.started,a.closed,a.path,u.login FROM audits a JOIN users u ON u.id=a.author ORDER BY started DESC LIMIT 100",&[]).await?;
            rows.retain(|r| u.inside(&val(r, "path")));
            Ok(json!(rows))
        }
        "checks" => {
            u.require("audit")?;
            let path: String = sqlx::query_scalar("SELECT path FROM audits WHERE id=$1")
                .bind(&id)
                .fetch_one(&mut *db)
                .await?;
            u.check(&path)?;
            let mut rows=records(db,"SELECT c.asset,c.snapshot,c.result,c.note,CAST(c.revision AS TEXT) AS revision,CAST(a.version AS TEXT) AS current_version FROM checks c LEFT JOIN assets a ON a.id=c.asset WHERE audit=$1 ORDER BY c.asset LIMIT 50001",&[&id]).await?;
            for r in &mut rows {
                r["snapshot"] = serde_json::from_str(&val(r, "snapshot"))?
            }
            Ok(json!(rows))
        }
        _ => Err(err("Неизвестный запрос")),
    }
}
pub async fn change(db: &mut Db, u: &User, op: &str, v: &Value) -> Res<Value> {
    let id = val(v, "id");
    let name = val(v, "name");
    let mut path = val(v, "path");
    let mut out = json!({});
    let action = match op {
        "merge" => {
            u.require("admin")?;
            let keep = get(db, u, &id).await?;
            let other = val(v, "other");
            let duplicate = get(db, u, &other).await?;
            ensure(
                id != other && !val(v, "reason").is_empty(),
                "Выберите две карточки и укажите основание",
            )?;
            compare(&keep, v)?;
            if duplicate["version"] != v["otherVersion"] {
                return Err(conflict());
            }
            ensure(
                val(&keep, "kind") != "Запас" && val(&duplicate, "kind") != "Запас",
                "Объединение доступно только для индивидуальных карточек",
            )?;
            let mut archived = duplicate.clone();
            archived["mergedInto"] = json!(id);
            archived["status"] = json!("Архив");
            save(
                db,
                u,
                archived,
                Some(&duplicate),
                "Дубликат объединён",
                "",
                &val(v, "reason"),
            )
            .await?;
            sqlx::query("UPDATE assets SET active=0 WHERE id=$1")
                .bind(&other)
                .execute(&mut *db)
                .await?;
            sqlx::query("UPDATE attachments SET asset=$1 WHERE asset=$2")
                .bind(&id)
                .bind(&other)
                .execute(&mut *db)
                .await?;
            let mut combined = keep.clone();
            for key in [
                "serial",
                "number",
                "model",
                "maker",
                "category",
                "note",
                "custom",
                "unit",
                "cost",
                "purchased",
                "registered",
            ] {
                if val(&keep, key).is_empty() && !val(&duplicate, key).is_empty() {
                    combined[key] = duplicate[key].clone()
                }
            }
            let mut ids = combined["mergedIds"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            ids.push(json!(other));
            combined["mergedIds"] = json!(ids);
            return save(
                db,
                u,
                combined,
                Some(&keep),
                "Объединение дубликатов",
                "",
                &format!("{} · {}", val(v, "reason"), other),
            )
            .await;
        }
        "user" => {
            u.require("admin")?;
            out["id"] = json!(add_user(db, v, false).await?);
            "Создание учётной записи"
        }
        "disable" => {
            u.require("admin")?;
            ensure(id != u.id, "Нельзя заблокировать себя")?;
            sqlx::query("UPDATE users SET enabled=1-enabled WHERE id=$1")
                .bind(&id)
                .execute(&mut *db)
                .await?;
            sqlx::query("DELETE FROM sessions WHERE uid=$1")
                .bind(&id)
                .execute(&mut *db)
                .await?;
            "Изменение доступа"
        }
        "settings" => {
            u.require("admin")?;
            ensure(!name.is_empty(), "Укажите организацию")?;
            sqlx::query("UPDATE organization SET name=$1,profile=$2,approval=$3,details=$4")
                .bind(&name)
                .bind(val(v, "profile"))
                .bind(i64::from(v["approval"] == true))
                .bind(v["details"].to_string())
                .execute(&mut *db)
                .await?;
            "Настройки"
        }
        "location" => {
            u.require("admin")?;
            ensure(!path.is_empty(), "Укажите название")?;
            place(db, &path, true, &val(v, "kind")).await?;
            "Добавление места"
        }
        "employee" | "category" => {
            u.require("admin")?;
            ensure(!name.is_empty(), "Укажите название или ФИО")?;
            directory(
                db,
                if op == "employee" {
                    "employees"
                } else {
                    "categories"
                },
                &name,
            )
            .await?;
            "Справочник"
        }
        "attach" => {
            use base64::Engine;
            u.require("edit")?;
            let a = get(db, u, &id).await?;
            compare(&a, v)?;
            let b = base64::engine::general_purpose::STANDARD
                .decode(val(v, "data"))
                .map_err(|_| err("Неверный формат"))?;
            ensure(
                b.len() < 6 * 1024 * 1024
                    && (b.starts_with(b"%PDF-")
                        || b.starts_with(&[255, 216, 255])
                        || b.starts_with(b"\x89PNG\r\n\x1a\n")),
                "Нужен PDF, PNG или JPEG до 6 МБ",
            )?;
            sqlx::query("INSERT INTO attachments VALUES($1,$2,$3,$4)")
                .bind(uid())
                .bind(&id)
                .bind(&name)
                .bind(b)
                .execute(&mut *db)
                .await?;
            return save(db, u, a.clone(), Some(&a), "Вложение", "", &name).await;
        }
        "start" => {
            u.require("audit")?;
            if path.is_empty() {
                path = u.scope.clone()
            }
            u.check(&path)?;
            let aid = uid();
            sqlx::query("INSERT INTO audits(id,author,started,path) VALUES($1,$2,$3,$4)")
                .bind(&aid)
                .bind(&u.id)
                .bind(now())
                .bind(&path)
                .execute(&mut *db)
                .await?;
            let n=sqlx::query("INSERT INTO checks(audit,asset,snapshot) SELECT $1,a.id,a.data FROM assets a LEFT JOIN locations l ON a.place=l.id WHERE active=1 AND a.status NOT IN ('Списано','Архив') AND (COALESCE(l.path,'')=$2 OR l.path LIKE $3 ESCAPE '!')").bind(&aid).bind(&path).bind(path_filter(&path)).execute(&mut *db).await?.rows_affected();
            ensure(n <= 50000, "Выберите подразделение до 50 000 позиций")?;
            out = json!({"id":aid,"count":n});
            "Начало инвентаризации"
        }
        "check" | "close" | "extra" => {
            u.require("audit")?;
            let scope: String =
                sqlx::query_scalar("SELECT path FROM audits WHERE id=$1 AND closed IS NULL")
                    .bind(&id)
                    .fetch_optional(&mut *db)
                    .await?
                    .ok_or(err("Проверка закрыта"))?;
            u.check(&scope)?;
            if op == "close" {
                sqlx::query("UPDATE audits SET closed=$1 WHERE id=$2")
                    .bind(now())
                    .bind(&id)
                    .execute(&mut *db)
                    .await?;
                "Завершение инвентаризации"
            } else if op == "extra" {
                ensure(!name.is_empty(), "Укажите название")?;
                sqlx::query("INSERT INTO checks(audit,asset,snapshot,result,note) VALUES($1,$2,$3,'Не учтено',$4)").bind(&id).bind(uid()).bind(json!({"name":name,"path":scope}).to_string()).bind(val(v,"note")).execute(&mut *db).await?;
                "Неучтённое имущество"
            } else {
                let result = val(v, "result");
                ensure(
                    matches!(
                        result.as_str(),
                        "" | "Найдено"
                            | "Не найдено"
                            | "В другом помещении"
                            | "Повреждено"
                            | "Требует ремонта"
                            | "Требует уточнения"
                    ),
                    "Проверьте результат",
                )?;
                if sqlx::query("UPDATE checks SET result=$1,note=$2,revision=revision+1 WHERE audit=$3 AND asset=$4 AND revision=$5 AND result<>'Не учтено'").bind(result).bind(val(v,"note")).bind(&id).bind(val(v,"asset")).bind(val(v,"revision").parse::<i64>().unwrap_or(-1)).execute(&mut *db).await?.rows_affected()==0{return Err(conflict())}
                "Проверка позиции"
            }
        }
        _ => return Err(err("Операция не поддерживается")),
    };
    let mut log = v.clone();
    log.as_object_mut().unwrap().remove("password");
    event(db, u, action, "", "", None, Some(&log), &name).await?;
    Ok(out)
}

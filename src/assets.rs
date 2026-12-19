use super::*;
use sqlx::Row;
pub async fn get(db: &mut Db, u: &User, id: &str) -> Res<Value> {
    let s: String = sqlx::query_scalar("SELECT data FROM assets WHERE id=$1 AND active=1")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(err("Карточка не найдена"))?;
    let v: Value = serde_json::from_str(&s)?;
    u.check(&val(&v, "path"))?;
    Ok(v)
}
pub fn version(v: &Value) -> i64 {
    v["version"].as_i64().unwrap_or(0)
}
pub fn compare(a: &Value, b: &Value) -> Res<()> {
    if version(a) != version(b) {
        return Err(conflict());
    }
    Ok(())
}
pub fn conflict() -> Error {
    Error(
        409,
        "Другой сотрудник изменил данные. Сверьте актуальную карточку перед повтором.".into(),
    )
}
pub fn amount(v: &Value) -> Res<i64> {
    val(v, "qty")
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0 && *n <= 1_000_000_000)
        .ok_or(err("Количество должно быть целым и больше нуля"))
}
pub fn kopecks(s: &str) -> Res<Option<i64>> {
    let n = s.replace([' ', '₽', '\u{a0}'], "").replace(',', ".");
    if n.is_empty() {
        return Ok(None);
    }
    let (rub, k) = n.split_once('.').unwrap_or((&n, ""));
    ensure(
        k.len() <= 2
            && n.len() < 17
            && rub.bytes().all(|b| b.is_ascii_digit())
            && k.bytes().all(|b| b.is_ascii_digit()),
        "Проверьте стоимость",
    )?;
    Ok(Some(
        format!("{rub}{k:0<2}")
            .parse::<i64>()
            .map_err(|_| err("Проверьте стоимость"))?,
    ))
}
pub async fn save(
    db: &mut Db,
    u: &User,
    mut v: Value,
    prev: Option<&Value>,
    action: &str,
    batch: &str,
    reason: &str,
) -> Res<Value> {
    let id = prev.map(|x| val(x, "id")).unwrap_or_else(uid);
    let ver = prev.map(version).unwrap_or(0);
    v["id"] = json!(id);
    v["version"] = json!(ver + 1);
    let name = val(&v, "name");
    let number = norm(&val(&v, "number"));
    let qty = amount(&v)?;
    ensure(
        !name.is_empty() && name.len() <= 1024,
        "Укажите наименование",
    )?;
    ensure(
        qty == 1
            || (val(&v, "kind") == "Запас" && number.is_empty() && val(&v, "serial").is_empty()),
        "Для запаса укажите количество без индивидуального номера",
    )?;
    let cost = kopecks(&val(&v, "cost"))?;
    ensure(
        cost.unwrap_or(0)
            .checked_mul(qty)
            .is_some_and(|s| s <= 9_000_000_000_000_000),
        "Сумма позиции превышает допустимый предел",
    )?;
    for field in ["registered", "purchased", "checked"] {
        let d = val(&v, field);
        ensure(
            d.is_empty() || chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").is_ok(),
            "Проверьте дату в карточке",
        )?;
    }
    let path = val(&v, "path");
    u.check(&path)?;
    let loc = place(db, &path, !batch.is_empty(), "").await?;
    if let Some(l) = &loc {
        v["path"] = json!(
            sqlx::query_scalar::<_, String>("SELECT path FROM locations WHERE id=$1")
                .bind(l)
                .fetch_one(&mut *db)
                .await?
        )
    }
    let cat = directory(db, "categories", &val(&v, "category")).await?;
    let owner = directory(db, "employees", &val(&v, "owner")).await?;
    v["name"] = json!(name);
    v["qty"] = json!(qty);
    v["owner"] = json!(owner);
    v["category"] = json!(cat);
    let search = norm(
        &v.as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "raw" | "origin" | "source"))
            .map(|(_, x)| x.to_string())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let origin = val(&v, "origin");
    let sql = if prev.is_none() {
        "INSERT INTO assets(name,number,serial,category,place,owner,qty,cost,state,status,data,search,origin,version,id) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)"
    } else {
        "UPDATE assets SET name=$1,number=$2,serial=$3,category=$4,place=$5,owner=$6,qty=$7,cost=$8,state=$9,status=$10,data=$11,search=$12,origin=$13,version=$14 WHERE id=$15 AND version=$16 AND active=1"
    };
    let mut q = sqlx::query(sql)
        .bind(name)
        .bind(optional(&number))
        .bind(val(&v, "serial"))
        .bind(optional(&cat))
        .bind(loc)
        .bind(optional(&owner))
        .bind(qty)
        .bind(cost)
        .bind(val(&v, "state"))
        .bind(val(&v, "status"))
        .bind(v.to_string())
        .bind(search)
        .bind(optional(&origin))
        .bind(ver + 1)
        .bind(&id);
    if prev.is_some() {
        q = q.bind(ver)
    }
    if q.execute(&mut *db).await?.rows_affected() != 1 {
        return Err(conflict());
    }
    event(db, u, action, &id, batch, prev, Some(&v), reason).await?;
    Ok(v)
}
pub async fn edit(db: &mut Db, u: &User, v: &Value) -> Res<Value> {
    u.require("edit")?;
    let id = val(v, "id");
    let mut x = json!({});
    let old = if id.is_empty() {
        None
    } else {
        let a = get(db, u, &id).await?;
        compare(&a, v)?;
        x = a.clone();
        Some(a)
    };
    for k in [
        "name",
        "number",
        "serial",
        "category",
        "state",
        "status",
        "model",
        "maker",
        "unit",
        "purchased",
        "registered",
        "checked",
        "note",
        "custom",
        "attributes",
        "kind",
        "qty",
        "cost",
        "owner",
        "path",
        "holder",
        "reason",
    ] {
        if v.get(k).is_some() {
            x[k] = v[k].clone()
        }
    }
    let before = old.as_ref().unwrap_or(&Value::Null);
    if val(before, "cost") != val(&x, "cost") {
        u.require("cost")?
    }
    if val(before, "owner") != val(&x, "owner") {
        u.require("assign")?
    }
    if old.is_some() {
        ensure(
            val(before, "path") == val(&x, "path"),
            "Используйте действие «Переместить»",
        )?
    }
    if val(before, "status") != val(&x, "status")
        && [val(before, "status"), val(&x, "status")]
            .iter()
            .any(|s| matches!(s.as_str(), "Списано" | "Архив"))
    {
        u.require("retire")?;
        ensure(!val(v, "reason").is_empty(), "Укажите основание")?;
    }
    if val(&x, "status") == "Выдано" {
        ensure(
            !val(&x, "holder").is_empty(),
            "Для выдачи укажите фактического пользователя",
        )?
    }
    let action = if old.is_none() {
        "Постановка на учёт"
    } else if val(before, "status") != "Выдано" && val(&x, "status") == "Выдано" {
        "Выдача сотруднику"
    } else if val(before, "status") == "Выдано" && val(&x, "status") != "Выдано" {
        "Возврат"
    } else if val(before, "owner") != val(&x, "owner") {
        "Смена ответственного"
    } else {
        "Изменение"
    };
    save(db, u, x, old.as_ref(), action, "", &val(v, "reason")).await
}
pub async fn transfer(db: &mut Db, u: &User, v: &Value, approved: bool) -> Res<Value> {
    let rows = v["items"].as_array().ok_or(err("Выберите имущество"))?;
    ensure(!rows.is_empty(), "Выберите имущество")?;
    let target = val(v, "path");
    u.check(&target)?;
    ensure(!target.is_empty(), "Укажите место назначения")?;
    place(db, &target, false, "").await?;
    let assign = v["assign"] == true;
    let approval: i64 = sqlx::query_scalar("SELECT approval FROM organization")
        .fetch_one(&mut *db)
        .await?;
    let pending = !approved
        && (approval != 0 || !u.can("move") || assign && !u.can("assign") || v["draft"] == true);
    if pending {
        u.require("request")?
    } else if !approved {
        u.require("move")?;
        if assign {
            u.require("assign")?
        }
    }
    let mut proposed = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in rows {
        let id = val(item, "id");
        ensure(seen.insert(id.clone()), "Повтор позиции")?;
        let old = get(db, u, &id).await?;
        compare(&old, item)?;
        ensure(
            !matches!(val(&old, "status").as_str(), "Списано" | "Архив"),
            "Объект выведен из эксплуатации",
        )?;
        let qty = amount(&old)?;
        let n = if item.get("qty").is_some() {
            amount(item)?
        } else {
            qty
        };
        ensure(n <= qty, "Недостаточно остатка")?;
        ensure(
            target != val(&old, "path") || assign && val(v, "owner") != val(&old, "owner"),
            "Укажите другое помещение или ответственного",
        )?;
        if pending {
            proposed.push(json!({"id":id,"version":version(&old),"name":old["name"],"path":old["path"],"qty":n}));
            continue;
        }
        let mut new = old.clone();
        new["path"] = json!(target);
        if assign {
            new["owner"] = json!(val(v, "owner"))
        }
        let reason = val(v, "reason");
        if n < qty {
            ensure(
                val(&old, "kind") == "Запас"
                    && val(&old, "serial").is_empty()
                    && val(&old, "number").is_empty(),
                "Нельзя разделить номерной объект",
            )?;
            let mut left = old.clone();
            left["qty"] = json!(qty - n);
            save(
                db,
                u,
                left,
                Some(&old),
                "Перемещение части запаса",
                "",
                &reason,
            )
            .await?;
            new["qty"] = json!(n);
            new["origin"] = Value::Null;
            new["sourceId"] = json!(id);
            save(db, u, new, None, "Получение части запаса", "", &reason).await?;
        } else {
            save(
                db,
                u,
                new,
                Some(&old),
                if target == val(&old, "path") {
                    "Смена ответственного"
                } else {
                    "Перемещение"
                },
                "",
                &reason,
            )
            .await?;
        }
    }
    if pending {
        let id = uid();
        let status = if v["draft"] == true {
            "Черновик"
        } else {
            "Ожидает"
        };
        sqlx::query("INSERT INTO transfers VALUES($1,$2,$3,$4,$5)")
            .bind(&id)
            .bind(&u.id)
            .bind(now())
            .bind(status)
            .bind(json!({"items":proposed,"path":target,"owner":val(v,"owner"),"assign":assign,"reason":val(v,"reason")}).to_string())
            .execute(db)
            .await?;
        return Ok(json!({"pending":status,"id":id}));
    }
    Ok(json!({"moved":rows.len()}))
}
pub async fn decision(db: &mut Db, u: &User, v: &Value) -> Res<Value> {
    let id = val(v, "id");
    let status = val(v, "status");
    let r = sqlx::query("SELECT * FROM transfers WHERE id=$1")
        .bind(&id)
        .fetch_one(&mut *db)
        .await?;
    let author = r.get::<String, _>("author");
    let prev = r.get::<String, _>("status");
    let data: Value = serde_json::from_str(r.get("payload"))?;
    if matches!(status.as_str(), "Отменена" | "Ожидает") {
        ensure(
            author == u.id || u.role == "admin",
            "Только автор может отправить или отменить заявку",
        )?;
        ensure(
            prev == "Черновик" || prev == "Ожидает" && status == "Отменена",
            "Заявка уже обработана",
        )?;
    } else {
        u.require("approve")?;
        u.check(&val(&data, "path"))?;
        ensure(
            author != u.id
                && prev == "Ожидает"
                && matches!(status.as_str(), "Подтверждена" | "Отклонена"),
            "Для подтверждения нужен другой сотрудник и открытая заявка",
        )?;
        if status == "Подтверждена" {
            if data["assign"] == true {
                u.require("assign")?
            }
            transfer(db, u, &data, true).await?;
        }
    }
    if sqlx::query("UPDATE transfers SET status=$1 WHERE id=$2 AND status=$3")
        .bind(&status)
        .bind(&id)
        .bind(prev)
        .execute(&mut *db)
        .await?
        .rows_affected()
        != 1
    {
        return Err(conflict());
    }
    event(db, u, "Заявка", "", "", None, Some(v), &status).await?;
    Ok(json!({}))
}
pub fn path_filter(path: &str) -> String {
    if path.is_empty() {
        "%".into()
    } else {
        format!("{} / %", escape(path))
    }
}
pub fn escape(s: &str) -> String {
    s.replace('!', "!!").replace('%', "!%").replace('_', "!_")
}
pub async fn list(db: &mut Db, u: &User, v: &Value, max: i64, pg: bool) -> Res<Value> {
    let mut path = val(v, "path");
    if path.is_empty() {
        path = u.scope.clone()
    }
    u.check(&path)?;
    let order = match val(v, "sort").as_str() {
        "number" => "a.number",
        "cost" => "a.cost",
        "qty" => "a.qty",
        "owner" => "a.owner",
        "path" => "l.path",
        "state" => "a.state",
        "category" => "a.category",
        "status" => "a.status",
        "serial" => "a.serial",
        _ => "a.name",
    };
    let dir = if v["desc"] == true { "DESC" } else { "ASC" };
    let needle = norm(&val(v, "q"));
    let q = format!("%{}%", escape(&needle));
    let mut filter = String::from(
        " FROM assets a LEFT JOIN locations l ON l.id=a.place WHERE a.active=1 AND (COALESCE(l.path,'')=$1 OR l.path LIKE $2 ESCAPE '!') AND a.search LIKE $3 ESCAPE '!' AND COALESCE(a.category,'') LIKE $4 ESCAPE '!' AND a.state LIKE $5 ESCAPE '!' AND COALESCE(a.owner,'') LIKE $6 ESCAPE '!' AND a.status LIKE $7 ESCAPE '!'",
    );
    if pg && needle.chars().count() > 3 && v["fuzzy"] == true {
        filter = filter.replace(
            "a.search LIKE $3 ESCAPE '!'",
            "(a.search LIKE $3 ESCAPE '!' OR trim(both '%' from $3) <% a.search)",
        )
    }
    if v["unplaced"] == true {
        filter.push_str(" AND a.place IS NULL")
    }
    let f = |k| {
        let x = val(v, k);
        if x.is_empty() {
            "%".to_string()
        } else {
            escape(&x)
        }
    };
    let args = [
        path.clone(),
        path_filter(&path),
        q,
        f("category"),
        f("state"),
        f("owner"),
        f("status"),
    ];
    let totals = format!(
        "SELECT COUNT(*) AS n,CAST(COALESCE(SUM(a.qty),0) AS BIGINT) AS qty,CAST(COALESCE(SUM(a.cost*a.qty),0) AS BIGINT) AS cost{filter}"
    );
    let mut query = sqlx::query(&totals);
    for arg in &args {
        query = query.bind(arg)
    }
    let r = query.fetch_one(&mut *db).await?;
    let n: i64 = r.get("n");
    let limit = v["limit"].as_i64().unwrap_or(max).clamp(1, max);
    let offset = v["offset"].as_i64().unwrap_or(0).max(0);
    let sql =
        format!("SELECT a.data{filter} ORDER BY {order} {dir},a.id LIMIT {limit} OFFSET {offset}");
    let mut query = sqlx::query(&sql);
    for arg in &args {
        query = query.bind(arg)
    }
    let mut rows = vec![];
    for row in query.fetch_all(db).await? {
        rows.push(serde_json::from_str::<Value>(row.get("data"))?)
    }
    Ok(json!({"rows":rows,"total":n,"cost":r.get::<i64,_>("cost"),"qty":r.get::<i64,_>("qty")}))
}

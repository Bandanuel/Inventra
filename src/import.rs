use super::*;
use calamine::{Data, Reader, open_workbook_auto_from_rs};
use regex::Regex;
use sqlx::Row;
use std::{collections::HashSet, io::Cursor, sync::LazyLock};

pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
    pub hash: String,
}
pub struct Preview {
    pub author: String,
    pub created: i64,
    pub files: Vec<File>,
    pub tables: Vec<Table>,
}
#[derive(Serialize)]
pub struct Table {
    filename: String,
    sheet: String,
    headers: Vec<String>,
    fields: Vec<String>,
    scores: Vec<u8>,
    path: String,
    owner: String,
    signature: String,
    #[serde(skip)]
    rows: Vec<(usize, Vec<String>)>,
    hash: String,
}
const WORDS: &[(&str, &str)] = &[
    (
        "name",
        "наименование|название|наименование ос|наименование имущества|объект|имущество|оборудование|материал|основное средство|наименование объекта|наименование оборудования|товар|name|asset",
    ),
    (
        "number",
        "инв|инв н|инв номер|инв no|инвентарный номер|инвентарный|инвентарник|номер ос|инвентарный н|инвентарный no|инвент номер|inventory number|asset id",
    ),
    (
        "serial",
        "заводской номер|серийный|серийный номер|сер номер|зав номер|сер|sn|s n|serial",
    ),
    (
        "owner",
        "мол|м о л|ответственный|ответственное лицо|материально ответственное лицо|фио мол|ответственный сотрудник",
    ),
    (
        "qty",
        "кол во|количество|кол|остаток|количество шт|шт|кол во шт|qty",
    ),
    ("unit", "ед изм|единица измерения|единица|ед"),
    (
        "cost",
        "первоначальная стоимость|стоимость|цена|стоимость руб|цена руб|стоимость за единицу|балансовая стоимость|стоимость единицы|цена за ед",
    ),
    (
        "category",
        "категория|группа|вид имущества|категория имущества",
    ),
    ("state", "состояние|техническое состояние|тех состояние"),
    (
        "building",
        "корпус|здание|номер корпуса|филиал|строительный объект|предприятие",
    ),
    ("floor", "этаж|цех|отдел|участок"),
    (
        "room",
        "каб|кабинет|аудитория|помещение|склад|номер кабинета|бригада|комната",
    ),
    (
        "path",
        "местоположение|расположение|место нахождения|место хранения|место|подразделение|адрес",
    ),
    ("note", "комментарий|примечания|примечание|комментарии"),
    ("model", "модель"),
    ("custom", "характеристики|дополнительные поля"),
    ("maker", "производитель|изготовитель|бренд"),
    ("purchased", "дата приобретения|дата покупки"),
    ("registered", "дата постановки на учет|дата учета"),
    ("holder", "пользователь|фактический пользователь"),
    ("status", "статус"),
    ("checked", "дата проверки|последняя инвентаризация"),
];
fn clean(s: &str) -> String {
    norm(&s.replace(|c: char| !c.is_alphanumeric(), " "))
}
fn recognize(s: &str) -> (String, u8) {
    let t = clean(s);
    if t.is_empty() {
        return Default::default();
    }
    let mut best = ("", 0);
    for &(k, terms) in WORDS {
        for word in terms.split('|') {
            if word == t {
                return (k.to_string(), 100);
            }
            if t.chars().count() >= 5 && t.len() < 100 && word.len().abs_diff(t.len()) < 5 {
                let score = (100. * strsim::normalized_levenshtein(&t, word)) as u8;
                if score >= 80 && score > best.1 {
                    best = (k, score)
                }
            }
        }
    }
    (best.0.to_string(), best.1)
}
static ROOM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(кабинет[ае]?|каб\.?|аудитори[яи]|комната|склад)\s*№?\s*(\d+[\p{L}-]?)\b")
        .unwrap()
});
static BUILD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:корпус[ае]?\s*№?\s*(\d+)|(\d+)[ -]*(?:го|й)?\s*корпус)").unwrap()
});
static OWNER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:мол|ответственный|материально ответственное лицо)\s*[:\-]\s*([^,;|]+)")
        .unwrap()
});
fn context(s: &str, path: &mut String, owner: &mut String) {
    if let Some(m) = OWNER.captures(s) {
        *owner = m[1].trim().into()
    }
    let mut building = path
        .split(" / ")
        .next()
        .filter(|s| s.starts_with("Корпус "))
        .unwrap_or("")
        .to_string();
    let mut room = path
        .split(" / ")
        .last()
        .filter(|s| !s.starts_with("Корпус "))
        .unwrap_or("")
        .to_string();
    if let Some(m) = BUILD.captures(s) {
        building = format!(
            "Корпус №{}",
            m.get(1).or_else(|| m.get(2)).unwrap().as_str()
        )
    } else if norm(s).contains("второго корпуса") {
        building = "Корпус №2".into()
    }
    if let Some(m) = ROOM.captures(s) {
        let kind = match norm(&m[1]).chars().next().unwrap() {
            'а' => "Аудитория",
            'с' => "Склад",
            _ => "Кабинет",
        };
        room = format!("{kind} {}", &m[2])
    } else if norm(s).starts_with("склад ") && s.len() < 120 {
        room = s.to_string()
    }
    *path = [building, room]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
}
fn detect(file: &File, sheet: &str, rows: Vec<Vec<String>>, start: usize) -> Vec<Table> {
    let mut out: Vec<Table> = vec![];
    let mut path = String::new();
    let mut owner = String::new();
    context(
        file.name.rsplit_once('.').map(|x| x.0).unwrap_or(""),
        &mut path,
        &mut owner,
    );
    context(sheet, &mut path, &mut owner);
    let mut next = 0;
    for (i, row) in rows.iter().enumerate() {
        if i < next || row.iter().all(String::is_empty) {
            continue;
        }
        let mut h = row.clone();
        let mut fields: Vec<_> = h.iter().map(|x| recognize(x)).collect();
        let count = |m: &[(String, u8)]| m.iter().filter(|x| x.1 > 0).count();
        let mut two = false;
        if i + 1 < rows.len()
            && (count(&fields) > 0
                || row.iter().any(|c| {
                    matches!(
                        clean(c).as_str(),
                        "инвентарный" | "серийный" | "материально" | "первоначальная"
                    )
                }))
        {
            let mut hh = h.clone();
            hh.resize(h.len().max(rows[i + 1].len()), String::new());
            let mut ff = fields.clone();
            ff.resize(hh.len(), Default::default());
            for (j, z) in rows[i + 1].iter().enumerate() {
                let pair = format!("{} {}", hh[j], z);
                let candidate = recognize(&pair);
                if !hh[j].is_empty()
                    && !z.is_empty()
                    && candidate.1 >= ff[j].1
                    && candidate.1 == 100
                    && clean(&pair) != clean(&hh[j])
                {
                    ff[j] = candidate;
                    hh[j] = pair;
                }
            }
            if count(&ff) > count(&fields)
                || (ff != fields && count(&ff) >= 2)
                || (hh != h && count(&ff) >= 2)
            {
                h = hh;
                fields = ff;
                two = true
            }
        }
        let nc = row.iter().filter(|x| !x.is_empty()).count();
        if count(&fields) >= 2
            || fields.iter().any(|m| m.0 == "name")
                && (out.is_empty() || nc == 1 && clean(&row.join(" ")) == "наименование")
        {
            let signature = digest(norm(&h.join("|")));
            let (mut f, mut scores): (Vec<_>, Vec<_>) = fields.into_iter().unzip();
            let mut used = HashSet::new();
            for (j, k) in f.iter_mut().enumerate() {
                if !k.is_empty() && !used.insert(k.clone()) {
                    *k = String::new();
                    scores[j] = 0
                }
            }
            out.push(Table {
                filename: file.name.clone(),
                sheet: sheet.into(),
                headers: h,
                fields: f,
                scores,
                path: path.clone(),
                owner: owner.clone(),
                signature,
                rows: vec![],
                hash: file.hash.clone(),
            });
            next = i + 1 + usize::from(two);
            continue;
        }
        let line = row.join("|");
        let txt = norm(line.trim_matches('|'));
        if txt.starts_with("итого")
            || txt.starts_with("всего")
            || txt.starts_with("подпись")
            || txt.starts_with("примечание:")
        {
            continue;
        }
        if out.is_empty()
            || nc <= 1 && (ROOM.is_match(&txt) || BUILD.is_match(&txt) || OWNER.is_match(&txt))
        {
            context(&line.replace('|', " "), &mut path, &mut owner);
            if let Some(t) = out.last_mut() {
                if t.rows.is_empty() {
                    t.path = path.clone();
                    t.owner = owner.clone();
                } else if t.path != path || t.owner != owner {
                    let part = Table {
                        filename: t.filename.clone(),
                        sheet: t.sheet.clone(),
                        headers: t.headers.clone(),
                        fields: t.fields.clone(),
                        scores: t.scores.clone(),
                        path: path.clone(),
                        owner: owner.clone(),
                        signature: t.signature.clone(),
                        rows: vec![],
                        hash: t.hash.clone(),
                    };
                    out.push(part);
                }
            }
            continue;
        }
        if let Some(t) = out.last_mut() {
            if row
                .iter()
                .filter(|v| !v.is_empty())
                .enumerate()
                .all(|(j, c)| c.parse::<usize>() == Ok(j + 1))
                && nc >= 3
            {
                continue;
            }
            t.rows.push((i + start + 1, row.clone()))
        }
    }
    if out.is_empty() && !rows.is_empty() {
        let n = rows.iter().map(Vec::len).max().unwrap_or(0);
        out.push(Table {
            filename: file.name.clone(),
            sheet: sheet.into(),
            headers: (1..=n).map(|i| format!("Столбец {i}")).collect(),
            fields: vec![String::new(); n],
            scores: vec![0; n],
            path,
            owner,
            signature: digest(format!("{}:{}", file.hash, sheet)),
            hash: file.hash.clone(),
            rows: rows
                .into_iter()
                .enumerate()
                .map(|(i, r)| (i + start + 1, r))
                .collect(),
        })
    }
    out.retain(|t| !t.rows.is_empty());
    for t in &mut out {
        for j in 0..t.fields.len() {
            if t.fields[j].is_empty() {
                continue;
            }
            let values: Vec<_> = t
                .rows
                .iter()
                .take(50)
                .filter_map(|(_, r)| r.get(j))
                .filter(|s| !s.is_empty())
                .collect();
            let numeric = values
                .iter()
                .filter(|x| x.replace(',', ".").parse::<f64>().is_ok())
                .count();
            if values.is_empty()
                || (matches!(t.fields[j].as_str(), "qty" | "cost") && numeric * 2 < values.len())
                || (t.fields[j] == "name" && numeric == values.len())
            {
                t.scores[j] = 60
            }
        }
    }
    out
}
pub fn parse(files: &[File]) -> Res<Vec<Table>> {
    let mut tables = vec![];
    let mut total = 0;
    for file in files {
        let ext = file.name.split('.').last().unwrap_or("").to_lowercase();
        let b = &file.bytes;
        ensure(
            !b.is_empty() && b.len() <= 12 * 1024 * 1024,
            "Размер одного файла должен быть от 1 байта до 12 МБ",
        )?;
        let before = tables.len();
        if ext == "csv" || ext == "tsv" {
            ensure(!b.contains(&0), "Используйте CSV в UTF-8 или Windows-1251")?;
            let text = std::str::from_utf8(b)
                .map(std::borrow::Cow::Borrowed)
                .unwrap_or_else(|_| encoding_rs::WINDOWS_1251.decode(b).0);
            let sep = [',', ';', '\t']
                .into_iter()
                .max_by_key(|c| {
                    text.lines()
                        .take(12)
                        .map(|s| s.matches(*c).count())
                        .sum::<usize>()
                })
                .unwrap();
            let mut reader = csv::ReaderBuilder::new()
                .delimiter(sep as u8)
                .has_headers(false)
                .flexible(true)
                .from_reader(text.as_bytes());
            let mut r = vec![];
            for line in reader.records() {
                let line = line.map_err(|_| err("Ошибка CSV"))?;
                ensure(
                    line.len() < 257 && r.len() < 51000,
                    "Слишком большая таблица",
                )?;
                r.push(line.iter().map(|s| s.trim().into()).collect())
            }
            tables.extend(detect(file, "CSV", r, 0))
        } else {
            ensure(
                matches!(ext.as_str(), "xls" | "xlsx" | "xlsm" | "xlsb" | "ods"),
                "Формат не поддерживается",
            )?;
            if ext != "xls" {
                let mut zip =
                    zip::ZipArchive::new(Cursor::new(b)).map_err(|_| err("Повреждённый архив"))?;
                ensure(zip.len() <= 2000, "Слишком много частей архива")?;
                let mut sum = 0u64;
                for i in 0..zip.len() {
                    let z = zip
                        .by_index(i)
                        .map_err(|_| err("Нечитаемая часть архива"))?;
                    sum = sum.saturating_add(z.size());
                    ensure(
                        sum <= 64 * 1024 * 1024 && z.enclosed_name().is_some(),
                        "Небезопасный архив или больше 64 МБ после распаковки",
                    )?
                }
            } else {
                ensure(
                    b.starts_with(&[208, 207, 17, 224]),
                    "Файл не соответствует XLS",
                )?
            }
            let mut book = open_workbook_auto_from_rs(Cursor::new(b.clone()))
                .map_err(|_| err("Книга повреждена или защищена паролем"))?;
            for sheet in book.sheet_names() {
                let range = book
                    .worksheet_range(&sheet)
                    .map_err(|_| err("Не удалось прочитать лист"))?;
                ensure(
                    range.width() <= 256
                        && range.height() <= 51000
                        && range.width() * range.height() <= 2_000_000,
                    "Слишком большой лист",
                )?;
                let start = range.start().unwrap_or_default().0 as usize;
                let rows = range
                    .rows()
                    .map(|r| {
                        r.iter()
                            .map(|c| match c {
                                Data::DateTime(d) => d
                                    .as_datetime()
                                    .map(|d| d.date().to_string())
                                    .unwrap_or_else(|| c.to_string()),
                                _ => c.to_string().trim().into(),
                            })
                            .collect()
                    })
                    .collect();
                tables.extend(detect(file, &sheet, rows, start))
            }
        }
        ensure(
            tables.len() > before,
            &format!("Нет данных в {}", file.name),
        )?;
        total += tables[before..].iter().map(|t| t.rows.len()).sum::<usize>();
        ensure(total <= 50000, "Разделите импорт на части до 50 000 строк")?
    }
    Ok(tables)
}
fn part(s: &str, prefix: &str) -> String {
    if !s.is_empty() && s.chars().next().unwrap().is_ascii_digit() {
        format!("{prefix}{s}")
    } else {
        s.into()
    }
}
pub async fn analyze(db: &mut Db, p: &Preview, params: &Value) -> Res<Value> {
    let mut items = vec![];
    let mut tables = vec![];
    let mut seen = HashSet::new();
    for (ti, t) in p.tables.iter().enumerate() {
        let cfg = &params["tables"][ti];
        let mut meta = json!(t);
        if let Some(s) =
            sqlx::query_scalar::<_, String>("SELECT fields FROM mappings WHERE signature=$1")
                .bind(&t.signature)
                .fetch_optional(&mut *db)
                .await?
        {
            meta["fields"] = serde_json::from_str(&s)?;
            meta["learned"] = json!(true)
        }
        for k in ["fields", "path", "owner"] {
            if cfg.get(k).is_some() {
                meta[k] = cfg[k].clone()
            }
        }
        let fields: Vec<String> = serde_json::from_value(meta["fields"].clone())?;
        let unique = fields
            .iter()
            .filter(|s| !s.is_empty())
            .collect::<HashSet<_>>();
        ensure(
            unique.len() == fields.iter().filter(|x| !x.is_empty()).count(),
            "Два столбца указывают на одно поле",
        )?;
        meta["sample"] = json!(t.rows[0].1);
        tables.push(meta.clone());
        for (line, raw) in &t.rows {
            let mut x = json!({});
            for (j, k) in fields.iter().enumerate() {
                if WORDS.iter().any(|w| w.0 == k)
                    && let Some(s) = raw.get(j)
                    && !s.is_empty()
                {
                    x[k] = json!(s)
                }
            }
            let mut path = val(&meta, "path");
            let room = val(&x, "room");
            let building = val(&x, "building");
            let floor = val(&x, "floor");
            if !building.is_empty() {
                path = part(&building, "Корпус №")
            }
            if !room.is_empty() || !floor.is_empty() {
                if ROOM.is_match(&path) {
                    path = path.rsplit_once(" / ").map(|x| x.0).unwrap_or("").into()
                }
                path = [path, part(&floor, "Этаж "), part(&room, "Кабинет ")]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" / ");
            }
            if val(&x, "path").is_empty() {
                x["path"] = json!(path)
            }
            if val(&x, "owner").is_empty() {
                x["owner"] = meta["owner"].clone()
            }
            let mut issues = vec![];
            if val(&x, "path").starts_with("Кабинет ") && !val(&x, "path").contains(" / ") {
                issues.push("Корпус не определён")
            }
            if val(&x, "name").is_empty() {
                issues.push("Название")
            }
            if val(&x, "path").is_empty() {
                issues.push("Нет места")
            }
            if val(&x, "qty").is_empty() {
                if fields.iter().any(|s| s == "qty") {
                    issues.push("Количество не заполнено")
                } else {
                    x["qty"] = json!(1)
                }
            }
            let n = amount(&x);
            if n.is_err() {
                issues.push("Количество")
            }
            if n.unwrap_or(0) > 1 {
                x["kind"] = json!("Запас");
                if !val(&x, "number").is_empty() {
                    issues.push("Номер у запаса")
                }
            }
            if kopecks(&val(&x, "cost")).is_err() {
                issues.push("Стоимость")
            }
            for k in ["purchased", "registered", "checked"] {
                let s = val(&x, k);
                if !s.is_empty() {
                    if let Some(d) = ["%Y-%m-%d", "%d.%m.%Y", "%d/%m/%Y", "%d-%m-%Y"]
                        .iter()
                        .find_map(|f| chrono::NaiveDate::parse_from_str(&s, f).ok())
                    {
                        x[k] = json!(d.to_string())
                    } else {
                        issues.push("Дата")
                    }
                }
            }
            let origin = format!("{}:{}:{}", t.hash, t.sheet, line);
            let num = norm(&val(&x, "number"));
            let serial = val(&x, "serial");
            let key = if !num.is_empty() {
                format!("n{num}")
            } else if !serial.is_empty() {
                format!("s{serial}")
            } else {
                origin.clone()
            };
            let old=sqlx::query("SELECT data,origin FROM assets WHERE active=1 AND (number=$1 OR origin=$2 OR (serial<>'' AND serial=$3)) LIMIT 2").bind(optional(&num)).bind(&origin).bind(&serial).fetch_all(&mut *db).await?;
            let mut prev = Value::Null;
            let mut mode = "add";
            if let Some(row) = old.first() {
                prev = serde_json::from_str(row.get("data"))?;
                if !fields.iter().any(|s| s == "qty") {
                    x["qty"] = prev["qty"].clone()
                }
                if old.len() > 1 {
                    prev = Value::Null
                }
                mode = "skip";
                issues.push(if old.len() > 1 {
                    "Разные совпадения"
                } else if val(&prev, "origin") == origin {
                    "Повтор файла"
                } else {
                    "Совпадение"
                })
            }
            if !seen.insert(key) {
                issues.push("Повтор в пакете");
                mode = "skip"
            }
            items.push(
                json!({"table":ti,"line":line,"data":x,"old":prev,"mode":mode,"issues":issues}),
            )
        }
    }
    Ok(json!({"tables":tables,"items":items}))
}
pub async fn commit(db: &mut Db, u: &User, p: &Preview, v: &Value) -> Res<Value> {
    u.require("admin")?;
    let id = uid();
    let label = p
        .files
        .iter()
        .map(|f| f.name.clone())
        .collect::<Vec<_>>()
        .join(", ");
    sqlx::query("INSERT INTO batches(id,created,author,label) VALUES($1,$2,$3,$4)")
        .bind(&id)
        .bind(now())
        .bind(&u.id)
        .bind(label)
        .execute(&mut *db)
        .await?;
    for f in &p.files {
        sqlx::query("INSERT INTO documents VALUES($1,$2,$3,$4,$5)")
            .bind(uid())
            .bind(&id)
            .bind(&f.name)
            .bind(&f.hash)
            .bind(&f.bytes)
            .execute(&mut *db)
            .await?;
    }
    let mut n = 0;
    let items = v["items"].as_array().ok_or(err("Нет строк"))?.iter();
    let mut touched = HashSet::new();
    let mut pos = 0;
    for (ti, t) in p.tables.iter().enumerate() {
        for (line, raw) in &t.rows {
            let item = &v["items"][pos];
            pos += 1;
            ensure(
                item["table"] == ti && item["line"] == *line,
                "Состав пакета изменился",
            )?;
            if item["mode"] == "skip" {
                continue;
            }
            let origin = format!("{}:{}:{}", t.hash, t.sheet, line);
            let old = if item["mode"] == "update" {
                let oid = val(&item["old"], "id");
                ensure(touched.insert(oid.clone()), "Два изменения одной карточки")?;
                let o = get(db, u, &oid).await?;
                compare(&o, &item["old"])?;
                Some(o)
            } else {
                None
            };
            let mut x = old.clone().unwrap_or_else(|| json!({}));
            for &(k, _) in WORDS.iter().chain([("kind", "")].iter()) {
                if !val(&item["data"], k).is_empty() {
                    x[k] = item["data"][k].clone()
                }
            }
            if amount(&x)? > 1 && val(&x, "number").is_empty() {
                x["kind"] = json!("Запас")
            }
            if old.is_none() {
                x["origin"] = json!(origin)
            }
            x["source"] = json!({"file":t.filename,"sheet":t.sheet,"line":line,"batch":id,"raw":raw,"headers":t.headers});
            save(
                db,
                u,
                x,
                old.as_ref(),
                if old.is_some() {
                    "Обновление из файла"
                } else {
                    "Импорт"
                },
                &id,
                &format!("{} · {} · {}", t.filename, t.sheet, line),
            )
            .await?;
            n += 1i64;
        }
    }
    ensure(
        items.len() == p.tables.iter().map(|t| t.rows.len()).sum::<usize>() && n > 0,
        "Нет записей для импорта",
    )?;
    for (i, t) in p.tables.iter().enumerate() {
        let fields = &v["tables"][i]["fields"];
        if fields
            .as_array()
            .is_some_and(|a| a.iter().any(|k| k == "name"))
        {
            sqlx::query("INSERT INTO mappings VALUES($1,$2) ON CONFLICT(signature) DO UPDATE SET fields=excluded.fields").bind(&t.signature).bind(fields.to_string()).execute(&mut *db).await?;
        }
    }
    sqlx::query("UPDATE batches SET n=$1 WHERE id=$2")
        .bind(n)
        .bind(&id)
        .execute(db)
        .await?;
    Ok(json!({"id":id,"count":n}))
}
pub async fn undo(db: &mut Db, u: &User, id: &str) -> Res<Value> {
    u.require("admin")?;
    ensure(
        sqlx::query("UPDATE batches SET undone=1 WHERE id=$1 AND undone=0")
            .bind(id)
            .execute(&mut *db)
            .await?
            .rows_affected()
            == 1,
        "Импорт уже отменён",
    )?;
    let rows = records(
        db,
        "SELECT asset,old_data,new_data FROM events WHERE batch=$1",
        &[id],
    )
    .await?;
    for row in &rows {
        let a = val(row, "asset");
        let old = get(db, u, &a).await?;
        let after: Value = serde_json::from_str(&val(row, "new_data"))?;
        if version(&old) != version(&after) {
            return Err(Error(
                409,
                format!(
                    "Пакет сохранён. После импорта изменена карточка «{}».",
                    val(&old, "name")
                ),
            ));
        }
        if row["old_data"].is_null() {
            sqlx::query("UPDATE assets SET active=0,version=version+1 WHERE id=$1")
                .bind(&a)
                .execute(&mut *db)
                .await?;
            event(db, u, "Откат импорта", &a, "", Some(&old), None, id).await?;
        } else {
            save(
                db,
                u,
                serde_json::from_str(&val(row, "old_data"))?,
                Some(&old),
                "Откат импорта",
                "",
                id,
            )
            .await?;
        }
    }
    Ok(json!({"count":rows.len()}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognition() {
        assert_eq!(recognize("ИНВ. №").0, "number");
        assert_eq!(recognize("Наименоване").0, "name");
        assert_eq!(recognize("М.О.Л.").0, "owner");
    }
    #[test]
    fn values() {
        assert_eq!(kopecks("12 300,70").unwrap(), Some(1230070));
        assert!(kopecks("-1").is_err());
    }
    #[test]
    fn two() {
        let f = File {
            name: "Кабинет 33.csv".into(),
            bytes: "Наименование;Инв. №\nКамера;000233\nИтого;1\nНазвание;МОЛ\nСтол;Вера"
                .as_bytes()
                .to_vec(),
            hash: "x".into(),
        };
        let t = parse(&[f]).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].path, "Кабинет 33");
        assert_eq!(t[0].rows.len(), 1)
    }
}

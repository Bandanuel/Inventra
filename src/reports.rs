use super::*;
const COLS: &[(&str, &str)] = &[
    ("name", "Наименование"),
    ("number", "Инв. №"),
    ("serial", "Серийный номер"),
    ("path", "Местоположение"),
    ("owner", "МОЛ"),
    ("category", "Категория"),
    ("qty", "Количество"),
    ("unit", "Ед. изм."),
    ("cost", "Цена"),
    ("state", "Состояние"),
    ("status", "Статус"),
    ("maker", "Производитель"),
    ("model", "Модель"),
    ("purchased", "Дата приобретения"),
    ("registered", "Дата учёта"),
    ("holder", "Пользователь"),
    ("checked", "Дата проверки"),
    ("note", "Примечание"),
    ("custom", "Характеристики"),
    ("id", "UUID"),
];
pub fn safe(s: String) -> String {
    if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']) {
        format!("'{s}")
    } else {
        s
    }
}
pub async fn download(out: Value, v: Value) -> Res<Response> {
    ensure(
        out["total"].as_i64().unwrap_or(0) <= 50000,
        "Сузьте выборку до 50 000 позиций",
    )?;
    let csv = v["format"] == "csv";
    let b = tokio::task::spawn_blocking(move || -> Res<Vec<u8>> {
        let rows = out["rows"].as_array().unwrap();
        let cols = COLS
            .iter()
            .filter(|(k, _)| {
                v["columns"]
                    .as_array()
                    .is_none_or(|a| a.iter().any(|s| s == k))
            })
            .copied()
            .collect::<Vec<_>>();
        ensure(!cols.is_empty(), "Выберите столбцы")?;
        if csv {
            let mut w = csv::WriterBuilder::new()
                .delimiter(b';')
                .from_writer(vec![239, 187, 191]);
            let fail = |_| err("Ошибка CSV");
            w.write_record(cols.iter().map(|c| c.1)).map_err(fail)?;
            for r in rows {
                w.write_record(cols.iter().map(|c| safe(val(r, c.0))))
                    .map_err(fail)?
            }
            return w.into_inner().map_err(|_| err("Ошибка CSV"));
        }
        use rust_xlsxwriter::*;
        let fail = |_| err("Не удалось сформировать XLSX");
        let mut book = Workbook::new();
        let sh = book.add_worksheet();
        let head = Format::new()
            .set_bold()
            .set_font_color(Color::White)
            .set_background_color(0x155F59);
        let currency = Format::new().set_num_format("#,##0.00");
        sh.set_name("Имущество")
            .map_err(fail)?
            .set_freeze_panes(1, 1)
            .map_err(fail)?
            .set_row_height(0, 24)
            .map_err(fail)?;
        for (j, (k, title)) in cols.iter().enumerate() {
            let j = j as u16;
            sh.set_column_width(
                j,
                if matches!(*k, "name" | "path" | "id") {
                    42
                } else {
                    24
                },
            )
            .map_err(fail)?
            .write_string_with_format(0, j, *title, &head)
            .map_err(fail)?;
            for (i, r) in rows.iter().enumerate() {
                let i = i as u32 + 1;
                let mut value = val(r, k);
                if *k == "custom" {
                    if let Some(obj) = r["attributes"].as_object() {
                        for (key, v) in obj {
                            if !value.is_empty() {
                                value.push_str(" · ")
                            }
                            value.push_str(&format!("{} — {}", key, v.as_str().unwrap_or("")));
                        }
                    }
                }
                if *k == "qty" {
                    sh.write_number(i, j, amount(r)? as f64).map_err(fail)?;
                } else if *k == "cost" && !value.is_empty() {
                    sh.write_number_with_format(
                        i,
                        j,
                        kopecks(&value)?.unwrap_or(0) as f64 / 100.,
                        &currency,
                    )
                    .map_err(fail)?;
                } else {
                    sh.write_string(i, j, value).map_err(fail)?;
                }
            }
        }
        sh.autofilter(0, 0, rows.len() as u32, cols.len() as u16 - 1)
            .map_err(fail)?;
        book.save_to_buffer().map_err(fail)
    })
    .await??;
    Ok((
        [(
            "Content-Type",
            if csv {
                "text/csv; charset=utf-8"
            } else {
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            },
        )],
        b,
    )
        .into_response())
}
#[cfg(test)]
mod tests {
    #[test]
    fn unsafe_csv() {
        assert_eq!(super::safe(" =2+2".into()), "' =2+2")
    }
}

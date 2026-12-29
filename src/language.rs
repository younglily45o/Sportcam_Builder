use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

mod excel;

pub fn codes(table: &Value) -> Result<Vec<String>> {
    table["languages"]
        .as_array()
        .context("Missing languages array")?
        .iter()
        .map(|item| {
            let o = item.as_object().context("Expected a language object")?;
            ensure!(o.len() == 1, "Expected one language name per column");
            Ok(o.keys().next().unwrap().clone())
        })
        .collect()
}

/// Import CSV, retaining the project settings for each language.
pub fn import(table: &Value, source: impl Read) -> Result<Value> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(source);
    let mut rows = reader.records();
    let header = rows.next().context("CSV has no header")??;
    import_records(table, header, rows.map(|row| Ok(row?)))
}

fn import_records(
    table: &Value,
    header: csv::StringRecord,
    rows: impl Iterator<Item = Result<csv::StringRecord>>,
) -> Result<Value> {
    ensure!(
        header.len() > 1,
        "Expected a string-ID column followed by language columns"
    );
    let names: Vec<_> = header.iter().skip(1).collect();
    let mut seen = HashSet::new();
    for name in &names {
        ensure!(seen.insert(*name), "Duplicate language column {name:?}");
    }
    let mut columns = vec![Vec::new(); names.len()];
    let mut ids = Vec::new();
    let mut seen_ids = HashSet::new();
    for (line, record) in rows.enumerate() {
        let row = record.with_context(|| format!("Language table record {}", line + 2))?;
        let key = &row[0];
        ensure!(
            !key.is_empty() && seen_ids.insert(key.to_owned()),
            "Empty or duplicate string ID on record {}",
            line + 2
        );
        ids.push(Value::from(key));
        for (column, text) in columns.iter_mut().zip(row.iter().skip(1)) {
            column.push(Value::from(text));
        }
    }
    let old_names = codes(table)?;
    let old_fonts = table["font names"].as_array();
    let old: HashMap<_, _> = old_names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();
    let font_count = table["max font type"].as_u64().unwrap_or(0) as usize;
    ensure!(font_count <= 1024, "Invalid font type count");
    let mut languages = Vec::new();
    let mut fonts = Vec::new();
    for (name, values) in names.into_iter().zip(columns) {
        let mut col = Map::new();
        col.insert(name.to_owned(), Value::Array(values));
        languages.push(Value::Object(col));
        fonts.push(
            old.get(name)
                .and_then(|&i| old_fonts?.get(i))
                .cloned()
                .unwrap_or_else(|| json!(vec![crate::fonts::DEFAULT_FONT; font_count])),
        );
    }
    let mut next = table.clone();
    next["string id"] = Value::Array(ids);
    next["languages"] = Value::Array(languages);
    if old_fonts.is_some() {
        next["font names"] = Value::Array(fonts);
    }
    Ok(next)
}

pub fn write_csv(table: &Value, mut dest: impl Write) -> Result<()> {
    dest.write_all(&[0xef, 0xbb, 0xbf])?;
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(dest);
    write_rows(table, |_, row| Ok(writer.write_record(row)?))?;
    writer.flush()?;
    Ok(())
}

fn write_rows(table: &Value, mut write: impl FnMut(usize, &[&str]) -> Result<()>) -> Result<()> {
    let names = codes(table)?;
    let ids = table["string id"]
        .as_array()
        .context("Missing string IDs")?;
    let mut columns = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let col = table["languages"][i][name]
            .as_array()
            .context("Malformed language column")?;
        ensure!(
            col.len() == ids.len(),
            "Language {name:?} has {} translations for {} IDs",
            col.len(),
            ids.len()
        );
        columns.push(col);
    }
    let header: Vec<_> = std::iter::once("")
        .chain(names.iter().map(String::as_str))
        .collect();
    write(0, &header)?;
    for (i, id) in ids.iter().enumerate() {
        let mut row = vec![id.as_str().context("Invalid string ID")?];
        for col in &columns {
            row.push(col[i].as_str().context("Invalid translation")?);
        }
        write(i + 1, &row)?;
    }
    Ok(())
}

fn is_excel(path: &Path) -> Result<bool> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("xlsx") => Ok(true),
        Some(ext) if ext.eq_ignore_ascii_case("csv") => Ok(false),
        _ => anyhow::bail!("Choose a .xlsx or .csv language table"),
    }
}

pub fn import_file(table: &Value, path: &Path) -> Result<Value> {
    if is_excel(path)? {
        excel::read(table, path)
    } else {
        import(table, File::open(path)?)
    }
}

pub fn write_file(table: &Value, path: &Path, dest: &mut File) -> Result<()> {
    if is_excel(path)? {
        excel::write(table, dest)
    } else {
        write_csv(table, dest)
    }
}

#[test]
fn csv_quotes_lines_empty_language_and_metadata_round_trip() {
    let original = json!({"string id":["HELLO"],"languages":[{"EN":["Say \"Hi\",\nagain"]},{"":[""]}],"font names":[["A"],["B"]],"max font type":1,"other":true});
    let mut csv = Vec::new();
    write_csv(&original, &mut csv).unwrap();
    assert_eq!(import(&original, &csv[..]).unwrap(), original);
    assert!(import(&original, b",EN\na,1\na,2\n".as_slice()).is_err());
}

/// Add a language without shifting existing font slots or translating blank cells.
/// Change only the trailing slot, keeping existing Font_Type indices stable.
pub fn resize_font_types(table: &mut Value, count: usize) -> Result<()> {
    ensure!(
        (1..=255).contains(&count),
        "Font type count must be 1 to 255"
    );
    let previous = table["max font type"].as_u64().unwrap_or(0) as usize;
    ensure!(
        previous.abs_diff(count) == 1,
        "Change one font type at a time"
    );
    let languages = codes(table)?.len();
    let mut columns = match table.get("font names") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => value.as_array().context("Invalid font columns")?.clone(),
    };
    ensure!(columns.len() <= languages, "Invalid font columns");
    columns.resize_with(languages, || json!([]));
    for column in &mut columns {
        let slots = column.as_array_mut().context("Invalid font slots")?;
        ensure!(slots.len() <= previous, "Invalid font type count");
        slots.resize_with(count, || Value::from(crate::fonts::DEFAULT_FONT));
    }
    table["font names"] = Value::Array(columns);
    table["max font type"] = count.into();
    Ok(())
}

#[test]
fn font_types_resize_across_languages_without_renumbering() {
    let mut table =
        json!({"max font type":2,"languages":[{"EN":[]},{"KO":[]}],"font names":[["A","B"],[]]});
    resize_font_types(&mut table, 3).unwrap();
    assert_eq!(
        table["font names"],
        json!([
            ["A", "B", crate::fonts::DEFAULT_FONT],
            vec![crate::fonts::DEFAULT_FONT; 3]
        ])
    );
    resize_font_types(&mut table, 2).unwrap();
    assert_eq!(table["font names"][0], json!(["A", "B"]));
    assert_eq!(table["font names"][1].as_array().unwrap().len(), 2);
    resize_font_types(&mut table, 1).unwrap();
    assert!(resize_font_types(&mut table, 0).is_err());
}

pub fn add_column(table: &mut Value, code: &str) -> Result<()> {
    let code = code.trim();
    ensure!(!code.is_empty(), "Enter a language name");
    ensure!(
        !codes(table)?.iter().any(|c| c.eq_ignore_ascii_case(code)),
        "Language already exists"
    );
    let rows = table["string id"]
        .as_array()
        .context("Missing string IDs")?
        .len();
    let slots = table["max font type"].as_u64().unwrap_or(0);
    ensure!(slots <= 1024, "Invalid font type count");
    let fonts = json!(vec![crate::fonts::DEFAULT_FONT; slots as usize]);
    let mut next = table.clone();
    next["languages"]
        .as_array_mut()
        .context("Missing language columns")?
        .push(json!({code:vec!["";rows]}));
    if let Some(names) = next["font names"].as_array_mut() {
        names.push(fonts);
    }
    *table = next;
    Ok(())
}

pub fn remove_column(table: &mut Value, index: usize) -> Result<()> {
    let names = codes(table)?;
    ensure!(
        index < names.len() && names.len() > 1,
        "Keep at least one language"
    );
    let mut next = table.clone();
    next["languages"].as_array_mut().unwrap().remove(index);
    if let Some(fonts) = next["font names"].as_array_mut() {
        ensure!(fonts.len() == names.len(), "Invalid font columns");
        fonts.remove(index);
    }
    if let Some(fixed) = next["fixed language string id"].as_array_mut() {
        fixed.retain(|v| {
            !v.as_object()
                .is_some_and(|o| o.values().any(|x| x.as_str() == Some(&names[index])))
        });
    }
    *table = next;
    Ok(())
}

pub fn add_id(table: &mut Value, id: &str) -> Result<()> {
    let id = id.trim();
    ensure!(!id.is_empty(), "Enter a string ID");
    let ids = table["string id"]
        .as_array()
        .context("Missing string IDs")?;
    ensure!(!ids.iter().any(|s| s == id), "String ID already exists");
    let rows = ids.len();
    let mut next = table.clone();
    for (i, code) in codes(table)?.iter().enumerate() {
        let values = next["languages"][i][code]
            .as_array_mut()
            .context("Malformed translations")?;
        ensure!(
            values.len() == rows,
            "Language {code:?} has missing translations"
        );
        values.push(json!(""));
    }
    next["string id"].as_array_mut().unwrap().push(json!(id));
    *table = next;
    Ok(())
}

pub fn remove_id(table: &mut Value, index: usize) -> Result<()> {
    let ids = table["string id"]
        .as_array()
        .context("Missing string IDs")?;
    let id = ids
        .get(index)
        .and_then(Value::as_str)
        .context("Select a string ID")?;
    let mut next = table.clone();
    for (i, code) in codes(table)?.iter().enumerate() {
        let values = next["languages"][i][code]
            .as_array_mut()
            .context("Malformed translations")?;
        ensure!(values.len() == ids.len(), "Invalid translation count");
        values.remove(index);
    }
    next["string id"].as_array_mut().unwrap().remove(index);
    if let Some(fixed) = next["fixed language string id"].as_array_mut() {
        fixed.retain(|v| v.get(id).is_none());
    }
    *table = next;
    Ok(())
}

#[test]
fn edit_dimensions_remain_aligned() {
    let mut v = json!({"string id":["A"],"languages":[{"EN":["English"]}],"font names":[["Test"]],"fixed language string id":[{"A":"EN"}],"max font type":1});
    add_column(&mut v, "CHS").unwrap();
    add_id(&mut v, "B").unwrap();
    assert_eq!(v["languages"][1]["CHS"], json!(["", ""]));
    remove_column(&mut v, 0).unwrap();
    assert_eq!(v["fixed language string id"], json!([]));
    remove_id(&mut v, 0).unwrap();
    let mut out = Vec::new();
    write_csv(&v, &mut out).unwrap();
    assert_eq!(v["string id"], json!(["B"]));
}

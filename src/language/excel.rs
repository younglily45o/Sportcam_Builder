use super::{import_records, write_rows};
use anyhow::{Context, Result, bail, ensure};
use calamine::{DataRef, Reader, Xlsx, open_workbook};
use rust_xlsxwriter::{Format, Workbook};
use serde_json::Value;
use std::{fs::File, path::Path};

pub(super) fn write(table: &Value, dest: &mut File) -> Result<()> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Languages")?;
    sheet.set_freeze_panes(1, 1)?;
    let header = Format::new().set_bold();
    let text_format = Format::new().set_num_format("@");
    write_rows(table, |row, values| {
        let row = u32::try_from(row)?;
        for (index, &value) in values.iter().enumerate() {
            let col = u16::try_from(index)?;
            if row == 0 {
                sheet.set_column_width(col, if col == 0 { 32 } else { 24 })?;
                sheet.set_column_format(col, &text_format)?;
                // Formatting also records an empty header for an unnamed language.
                sheet.write_string_with_format(
                    row,
                    col,
                    if col == 0 { "String ID" } else { value },
                    &header,
                )?;
            } else {
                sheet.write_string(row, col, value)?;
            }
        }
        Ok(())
    })?;
    book.save_to_writer(dest)?;
    Ok(())
}

pub(super) fn read(table: &Value, path: &Path) -> Result<Value> {
    let mut book: Xlsx<_> = open_workbook(path).context("Open Excel workbook")?;
    let sheet = book
        .sheet_names()
        .into_iter()
        .next()
        .context("Workbook has no worksheet")?;
    let mut cells = book.worksheet_cells_reader(&sheet)?;
    let mut header = Vec::new();
    let mut rows: Vec<(u32, Vec<String>)> = Vec::new();
    while let Some(cell) = cells.next_cell_with_formula_metadata()? {
        let (row, col) = cell.pos;
        ensure!(
            row < 1_048_576 && col < 16_384,
            "Invalid Excel cell coordinates"
        );
        ensure!(
            cell.formula.is_none(),
            "Formula in {sheet}, row {}, column {}. Paste its value as text before importing.",
            row + 1,
            col + 1
        );
        let text = match cell.value {
            DataRef::Empty if row > 0 => continue,
            DataRef::Empty => String::new(),
            DataRef::String(s) => s,
            DataRef::SharedString(s) => s.to_owned(),
            DataRef::Int(n) => n.to_string(),
            DataRef::Float(n) => n.to_string(),
            DataRef::Bool(b) => if b { "TRUE" } else { "FALSE" }.into(),
            _ => bail!(
                "Expected text in {sheet}, row {}, column {}",
                row + 1,
                col + 1
            ),
        };
        let col = col as usize;
        if row == 0 {
            if header.len() <= col {
                header.resize(col + 1, String::new());
            }
            header[col] = text;
        } else if !text.is_empty() {
            ensure!(
                col < header.len(),
                "Missing language header in column {}",
                col + 1
            );
            if rows.last().is_none_or(|(last, _)| *last != row) {
                rows.push((row, vec![String::new(); header.len()]));
            }
            rows.last_mut().unwrap().1[col] = text;
        }
    }
    let records = rows.into_iter().map(|(row, values)| {
        ensure!(
            !values[0].is_empty(),
            "Missing string ID in {sheet}, row {}",
            row + 1
        );
        Ok(csv::StringRecord::from(values))
    });
    import_records(table, header.into(), records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn literal_translations_and_empty_trailing_language_round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("languages.xlsx");
        let table = json!({
            "string id": ["0001", "TWO"],
            "languages": [{"中文":["  中文\n换行  ", "=1+1"]}, {"":["",""]}],
            "font names": [["A"],["B"]], "max font type":1, "extra":true
        });
        write(&table, &mut File::create(&path)?)?;
        assert_eq!(read(&table, &path)?, table);
        Ok(())
    }

    #[test]
    fn workbook_edits_reorder_font_columns_and_reject_formulas() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("edited.xlsx");
        let table = json!({
            "string id":["OLD"],"languages":[{"EN":["old"]},{"ZH":["旧"]}],
            "font names":[["English"],["中文"]],"max font type":1
        });
        let mut book = Workbook::new();
        let sheet = book.add_worksheet();
        sheet.write_row(0, 0, ["String ID", "ZH", "EN", "JA"])?;
        sheet.write_row(1, 0, ["NEW", "新", "new"])?;
        book.save(&path)?;
        let updated = read(&table, &path)?;
        assert_eq!(updated["string id"], json!(["NEW"]));
        assert_eq!(
            updated["languages"],
            json!([{"ZH":["新"]},{"EN":["new"]},{"JA":[""]}])
        );
        assert_eq!(
            updated["font names"],
            json!([["中文"], ["English"], [crate::fonts::DEFAULT_FONT]])
        );
        book.worksheet_from_index(0)?.write_formula(1, 3, "=1+1")?;
        book.save(&path)?;
        assert!(
            read(&table, &path)
                .unwrap_err()
                .to_string()
                .contains("Formula")
        );
        Ok(())
    }
}

use super::*;
use cpui::{Color, FileDialog, FileDialogOutcome, Rect, TableColumn, Ui};
use sportcam_builder::{language, palette};
use std::path::Path;

fn panel_files<'u>(
    ui: &'u mut Ui<'_>,
    key: impl std::hash::Hash,
    label: &str,
    dialog: impl FnOnce() -> FileDialog,
) -> Result<&'u [PathBuf]> {
    if ui.button(label).clicked() {
        ui.show_file_dialog(&key, dialog());
    }
    match ui.file_dialog_outcome(key) {
        Some(FileDialogOutcome::Chosen(paths)) => Ok(paths),
        Some(FileDialogOutcome::Unavailable) => {
            anyhow::bail!("The system file picker is unavailable for {label}")
        }
        _ => Ok(&[]),
    }
}

fn register_resource(project: &mut Project, file: &Path, image: bool) -> Result<Option<usize>> {
    let name = file
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Expected a UTF-8 file name")?;
    let key = if image { "images" } else { "fonts" };
    let entries = project.manifest[key]
        .as_array()
        .context("Missing resource array")?;
    if image {
        ensure!(
            !entries.iter().any(|v| v["name"] == name),
            "Image name already exists: {name}"
        );
    }
    let path = project.import_resource(file, key)?;
    let entry = if image {
        json!({"name":name, "filename":path, "colorFormat":"Indexed 256 in RGB332"})
    } else {
        json!({"name":name, "file path":path, "bpp":1, "size":24, "compressed":false,
               "include language table":true, "custom code range":"", "unicode range names":["Ascii"]})
    };
    let entries = project.manifest[key].as_array_mut().unwrap();
    if entries.contains(&entry) {
        return Ok(None);
    }
    entries.push(entry);
    Ok(Some(entries.len() - 1))
}

pub(super) struct ResourceSelection {
    lead: usize,
    rows: BTreeSet<usize>,
}

impl ResourceSelection {
    pub(super) fn single(index: usize) -> Self {
        Self {
            lead: index,
            rows: BTreeSet::from([index]),
        }
    }
}

impl Studio {
    pub(super) fn resources(&mut self, ui: &mut Ui<'_>) {
        let mut changed = false;
        let mut message: Option<Result<String>> = None;
        let p = self.project.as_mut().unwrap();
        ui.column().fill().p(16).gap(8).children(|ui| {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                super::panel_heading(ui, IconName::Image, "Project resources");
                let previous = self.asset_kind;
                ui.segmented(&mut self.asset_kind)
                    .aria_label("Resource type")
                    .children(|tabs| {
                        tabs.item(0, "Images");
                        tabs.item(1, "Fonts");
                    });
                if previous != self.asset_kind {
                    self.asset_selection = ResourceSelection::single(0);
                    self.asset_draft = None;
                }
            });
            let is_image = self.asset_kind == 0;
            let (key, file_key) = if is_image {
                ("images", "filename")
            } else {
                ("fonts", "file path")
            };
            let count = p.manifest[key].as_array().map_or(0, Vec::len);
            self.asset_selection.lead = self.asset_selection.lead.min(count.saturating_sub(1));
            if self
                .asset_selection
                .rows
                .last()
                .is_some_and(|&i| i >= count)
            {
                self.asset_selection.rows.split_off(&count);
            }
            ui.flow().w_fill().gap(8).items_center().children(|ui| {
                if !is_image {
                    match panel_files(
                        ui,
                        (&p.manifest_path, "export-bin-fonts"),
                        "Export BIN fonts…",
                        || {
                            FileDialog::save_file()
                                .title("Name a new font output directory")
                                .file_name("font-bin")
                        },
                    ) {
                        Ok([dir]) => message = Some(sportcam_builder::fontbin::export(p, dir)),
                        Err(e) => message = Some(Err(e)),
                        _ => {}
                    }
                }
                match panel_files(
                    ui,
                    (&p.manifest_path, "import-resources", key),
                    "Import files…",
                    || {
                        if is_image {
                            FileDialog::open_files()
                                .filter("Images", &["png", "jpg", "jpeg", "gif", "bmp"])
                        } else {
                            FileDialog::open_files().filter("Fonts", &["ttf", "otf"])
                        }
                    },
                ) {
                    Ok([]) => {}
                    Ok(files) => {
                        let mut added = 0;
                        for file in files {
                            match register_resource(p, file, is_image) {
                                Ok(Some(index)) => {
                                    self.asset_selection = ResourceSelection::single(index);
                                    self.asset_draft = None;
                                    added += 1;
                                    changed = true;
                                }
                                Ok(None) => {}
                                Err(error) => {
                                    message = Some(Err(error));
                                    break;
                                }
                            }
                        }
                        if message.is_none() {
                            message = Some(Ok(format!("Imported {added} resources")));
                        }
                    }
                    Err(e) => message = Some(Err(e)),
                }
                if let Some(entries) = p.manifest[key].as_array_mut().filter(|v| !v.is_empty()) {
                    let selected = &self.asset_selection.rows;
                    if ui
                        .button("Edit registration…")
                        .disabled(selected.len() != 1)
                        .clicked()
                        && let Some(&index) = selected.first()
                    {
                        self.asset_draft = Some(entries[index].clone());
                    }
                    if ui
                        .button("Unregister")
                        .disabled(selected.is_empty())
                        .clicked()
                        && let Some(&first) = selected.first()
                    {
                        let count = selected.len();
                        for &index in selected.iter().rev() {
                            entries.remove(index);
                        }
                        self.asset_selection = ResourceSelection::single(first.saturating_sub(1));
                        if entries.is_empty() {
                            self.asset_selection.rows.clear();
                        }
                        self.asset_draft = None;
                        message = Some(Ok(format!("Unregistered {count} {key}")));
                        changed = true;
                    }
                    if is_image && self.asset_selection.rows.len() > 1 {
                        ui.text(format_args!("{} selected", self.asset_selection.rows.len()));
                    }
                    let clear = ui.button("Clear list…").response();
                    ui.dropdown_menu(&clear).children(|ui| {
                        if ui
                            .menu_item(format!("Unregister all {key}"))
                            .danger()
                            .clicked()
                        {
                            entries.clear();
                            self.asset_selection.rows.clear();
                            self.asset_selection.lead = 0;
                            self.asset_draft = None;
                            changed = true;
                        }
                    });
                }
            });
            ui.separator();
            if let Some(entries) = p.manifest[key].as_array() {
                let mut columns = vec![
                    TableColumn::new("Resource").w(230),
                    TableColumn::new("Project path").w_fill(),
                    TableColumn::new(if is_image {
                        "Color format"
                    } else {
                        "Size / bpp"
                    })
                    .w(195),
                ];
                if is_image {
                    columns.insert(0, TableColumn::new("Preview").w(88));
                }
                let mut selected = (!entries.is_empty()).then_some(self.asset_selection.lead);
                ui.key((&p.manifest_path, key, entries.len()), |ui| {
                    let table = ui.table(&columns, entries.len());
                    let table = if is_image {
                        table
                            .row_height(50)
                            .selection(&mut self.asset_selection.rows)
                    } else {
                        table
                    };
                    table.h_fill().selected(&mut selected).show(|row, i| {
                        let entry = &entries[i];
                        let name = entry["name"].as_str().unwrap_or("?");
                        let path = entry[file_key].as_str().unwrap_or("");
                        if is_image {
                            row.cell(|ui| {
                                ui.row()
                                    .w(64)
                                    .h(40)
                                    .center()
                                    .rounded_sm()
                                    .bg(Color::hex(0x697787))
                                    .children(|ui| {
                                        if let Some(bitmap) = p
                                            .resource_path(path)
                                            .ok()
                                            .as_deref()
                                            .and_then(|file| self.canvas.thumbnail(file))
                                        {
                                            let (w, h) = bitmap.size();
                                            let scale = (56.0 / w as f32).min(36.0 / h as f32);
                                            ui.image(bitmap)
                                                .size(w as f32 * scale, h as f32 * scale)
                                                .alt(format_args!("Preview of {name}"));
                                        } else {
                                            ui.icon(IconName::FileImage)
                                                .size(18)
                                                .tooltip("Image unavailable");
                                        }
                                    });
                            });
                        }
                        row.text(name).truncate();
                        row.text(path).mono().truncate();
                        if is_image {
                            row.text(entry["colorFormat"].as_str().unwrap_or(""))
                                .truncate();
                        } else {
                            row.text(format_args!("{} px / {} bpp", entry["size"], entry["bpp"]));
                        }
                        row.tooltip(format_args!("{name} · {path}"));
                    });
                });
                if let Some(i) = selected
                    && i != self.asset_selection.lead
                {
                    if is_image {
                        self.asset_selection.lead = i;
                    } else {
                        self.asset_selection = ResourceSelection::single(i);
                    }
                    self.asset_draft = None;
                }
            }
            if let Some(draft) = &mut self.asset_draft
                && let Some(&edit_index) = self.asset_selection.rows.first()
            {
                let title = "Resource registration";
                ui.open_dialog(title);
                let (apply, cancel) = ui
                    .dialog(title)
                    .title(title)
                    .children(|ui| {
                        inspector::heading(ui);
                        ui.scroll().w_fill().h(290).gap(3).children(|ui| {
                            if let Some(fields) = draft.as_object_mut() {
                                for (key, value) in fields {
                                    if key == "colorFormat"
                                        && let Value::String(format) = value
                                    {
                                        inspector::select_string(
                                            ui,
                                            key,
                                            format,
                                            [
                                                "Mono",
                                                "RGB332",
                                                "RGB565",
                                                "RGB888",
                                                "RGBA",
                                                "Indexed 256 in RGB332",
                                            ],
                                        );
                                    } else {
                                        inspector::editor(ui, key, value);
                                    }
                                }
                            }
                        });
                        dialog_buttons(ui, "Apply")
                    })
                    .unwrap_or_default();
                let cancel = cancel || ui.dialog_dismissed(title);
                if apply {
                    let registration = (|| -> Result<Value> {
                        let entry = draft.clone();
                        let name = entry["name"].as_str().context("Expected a resource name")?;
                        let path = entry[file_key]
                            .as_str()
                            .with_context(|| format!("Expected {file_key}"))?;
                        p.resource_path(path)?;
                        if is_image {
                            let entries = p.manifest[key]
                                .as_array()
                                .context("Missing resource array")?;
                            ensure!(
                                !entries
                                    .iter()
                                    .enumerate()
                                    .any(|(i, other)| i != edit_index && other["name"] == name),
                                "Duplicate image name"
                            );
                        }
                        Ok(entry)
                    })();
                    match registration {
                        Ok(entry) => {
                            ui.close_dialog(title);
                            p.manifest[key][edit_index] = entry;
                            changed = true;
                            self.asset_draft = None;
                        }
                        Err(error) => message = Some(Err(error)),
                    }
                } else if cancel {
                    ui.close_dialog(title);
                    self.asset_draft = None;
                }
            }
        });
        if changed {
            self.record();
        }
        if let Some(result) = message {
            match result {
                Ok(msg) => self.tell(msg),
                Err(e) => self.fail(e),
            }
        }
    }

    pub(super) fn languages(&mut self, ui: &mut Ui<'_>) {
        let mut changed = false;
        let mut msg = None;
        let p = self.project.as_mut().unwrap();
        ui.column().fill().p(16).gap(8).children(|ui| {
            super::panel_heading(ui, IconName::Globe, "Language table");
            let Some(table) = p.language.as_mut() else {
                ui.text("This project has no language table.");
                return;
            };
            let names = match language::codes(table) {
                Ok(v) => v,
                Err(e) => {
                    ui.text(format!("{e:#}"));
                    return;
                }
            };
            ui.flow().w_fill().gap(8).items_center().children(|ui| {
                match panel_files(
                    ui,
                    (&p.manifest_path, "language-import"),
                    "Import Excel / CSV…",
                    || FileDialog::open_file().filter("Language tables", &["xlsx", "csv"]),
                ) {
                    Ok([path]) => match language::import_file(table, path) {
                        Ok(v) => {
                            *table = v;
                            changed = true;
                            self.language_index = 0;
                        }
                        Err(e) => msg = Some(Err(e)),
                    },
                    Err(e) => msg = Some(Err(e)),
                    _ => {}
                }
                for (label, format, extension) in [
                    ("Export Excel…", "Excel", "xlsx"),
                    ("Export CSV…", "CSV", "csv"),
                ] {
                    match panel_files(
                        ui,
                        (&p.manifest_path, "language-export", extension),
                        label,
                        || {
                            FileDialog::save_file()
                                .filter(format, &[extension])
                                .file_name(format!("languages.{extension}"))
                        },
                    ) {
                        Ok([path]) => {
                            msg = Some((|| -> Result<String> {
                                let mut output = path.to_path_buf();
                                if output.extension().is_none() {
                                    output.set_extension(extension);
                                }
                                let mut f = tempfile::NamedTempFile::new_in(
                                    output.parent().context("Invalid output path")?,
                                )?;
                                language::write_file(table, &output, f.as_file_mut())?;
                                f.persist(&output)?;
                                Ok(format!("Exported {}", output.display()))
                            })());
                        }
                        Err(e) => msg = Some(Err(e)),
                        _ => {}
                    }
                }
                if ui.button("Manage IDs, languages & fonts…").clicked() {
                    self.lang_draft = Some(serde_json::to_string_pretty(table).unwrap());
                }
            });
            ui.collapsible("Languages and string IDs").children(|ui| {
                ui.flow().w_fill().gap(8).items_center().children(|ui| {
                    ui.text("Name");
                    ui.text_input(&mut self.lang_entry)
                        .w(180)
                        .aria_label("Language name or string ID");
                    if ui.button("Add language").clicked() {
                        match language::add_column(table, &self.lang_entry) {
                            Ok(()) => {
                                changed = true;
                                self.language_index = language::codes(table).unwrap().len() - 1;
                                self.lang_entry.clear();
                            }
                            Err(e) => msg = Some(Err(e)),
                        }
                    }
                    if ui.button("Add ID").clicked() {
                        match language::add_id(table, &self.lang_entry) {
                            Ok(()) => {
                                changed = true;
                                self.search = self.lang_entry.trim().into();
                                self.lang_entry.clear();
                            }
                            Err(e) => msg = Some(Err(e)),
                        }
                    }
                    if ui.button("Remove named language").clicked() {
                        if let Some(i) = names.iter().position(|c| c == self.lang_entry.trim()) {
                            match language::remove_column(table, i) {
                                Ok(()) => {
                                    changed = true;
                                    self.language_index = 0;
                                    self.lang_entry.clear();
                                }
                                Err(e) => msg = Some(Err(e)),
                            }
                        } else {
                            msg = Some(Err(anyhow::anyhow!(
                                "Enter the exact language name to remove"
                            )));
                        }
                    }
                    if ui.button("Remove named ID").clicked() {
                        if let Some(i) = table["string id"]
                            .as_array()
                            .and_then(|ids| ids.iter().position(|v| v == self.lang_entry.trim()))
                        {
                            let mut referenced = false;
                            for screen in &p.screens {
                                if let Some(nodes) = screen.data["widgets"].as_array() {
                                    editing::walk(nodes, &mut |w| {
                                        referenced |= w["string id"] == self.lang_entry.trim()
                                    });
                                }
                            }
                            if referenced {
                                msg = Some(Err(anyhow::anyhow!(
                                    "A widget still uses this string ID"
                                )));
                            } else {
                                match language::remove_id(table, i) {
                                    Ok(()) => {
                                        changed = true;
                                        self.lang_entry.clear();
                                    }
                                    Err(e) => msg = Some(Err(e)),
                                }
                            }
                        } else {
                            msg = Some(Err(anyhow::anyhow!("Enter the exact string ID to remove")));
                        }
                    }
                });
                if let Some(fonts) = table["font names"]
                    .get_mut(self.language_index)
                    .and_then(Value::as_array_mut)
                {
                    let count = fonts.len();
                    ui.key(("font-slots", self.language_index), |ui| {
                        ui.list(count)
                            .row_height(34)
                            .h((count.min(3) * 34) as f32)
                            .show(|ui, i| {
                                if let Some(value) = fonts[i].as_str() {
                                    let mut name = value.to_owned();
                                    ui.row().fill().gap(8).items_center().children(|ui| {
                                        ui.text(format_args!("Font {i}")).w(70);
                                        if ui
                                            .text_input(&mut name)
                                            .w(270)
                                            .aria_label(format_args!("Font {i}"))
                                            .changed()
                                        {
                                            fonts[i] = name.into();
                                            changed = true;
                                        }
                                    });
                                }
                            });
                    });
                }
            });
            let names = if changed {
                language::codes(table).unwrap_or_default()
            } else {
                names
            };
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text("Language");
                let options: Vec<_> = names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        (
                            i,
                            if name.is_empty() {
                                "(unnamed)"
                            } else {
                                name.as_str()
                            },
                        )
                    })
                    .collect();
                self.language_index = self.language_index.min(names.len().saturating_sub(1));
                ui.select(&mut self.language_index, &options)
                    .w(170)
                    .aria_label("Language");
                ui.text("Find ID or text");
                ui.text_input(&mut self.search)
                    .w_fill()
                    .aria_label("Find ID or text");
            });
            ui.separator();
            if let Some(code) = names.get(self.language_index)
                && let (Some(ids), Some(column)) = (
                    table["string id"].as_array(),
                    table["languages"][self.language_index][code].as_array(),
                )
            {
                let search = self.search.to_lowercase();
                let filtered: Vec<usize> = ids
                    .iter()
                    .zip(column)
                    .enumerate()
                    .filter(|(_, (id, value))| {
                        search.is_empty()
                            || [id, value]
                                .iter()
                                .any(|v| v.as_str().unwrap_or("").to_lowercase().contains(&search))
                    })
                    .map(|(i, _)| i)
                    .collect();
                ui.text(format_args!("{} strings", filtered.len()));
                let mut edit = None;
                ui.key(("strings", code), |ui| {
                    ui.list(filtered.len())
                        .fill()
                        .scrollbar_gutter()
                        .row_height(36)
                        .row_key(|n| ids[filtered[n]].as_str())
                        .show(|ui, n| {
                            let i = filtered[n];
                            let id = ids[i].as_str().unwrap_or("");
                            ui.row().fill().gap(8).items_center().children(|ui| {
                                ui.text(id).w(245).truncate().tooltip(id);
                                let mut text = column[i].as_str().unwrap_or("").to_owned();
                                if ui.text_input(&mut text).w_fill().aria_label(id).changed() {
                                    edit = Some((i, text));
                                }
                            });
                        });
                });
                if let Some((i, text)) = edit {
                    table["languages"][self.language_index][code][i] = text.into();
                    changed = true;
                }
            }
            if let Some(draft) = &mut self.lang_draft {
                let (ok, cancel) = json_dialog(ui, "Language table JSON", draft);
                if ok {
                    let result = (|| -> Result<Value> {
                        let v = serde_json::from_str(draft)?;
                        language::write_csv(&v, std::io::sink())?;
                        Ok(v)
                    })();
                    match result {
                        Ok(v) => {
                            *table = v;
                            self.language_index = 0;
                            changed = true;
                            self.lang_draft = None;
                        }
                        Err(e) => msg = Some(Err(e)),
                    }
                } else if cancel {
                    self.lang_draft = None;
                }
            }
        });
        if changed {
            self.record();
        }
        if let Some(r) = msg {
            match r {
                Ok(s) => self.tell(s),
                Err(e) => self.fail(e),
            }
        }
    }
    pub(super) fn settings(&mut self, ui: &mut Ui<'_>) {
        let p = self.project.as_mut().unwrap();
        let mut edited = false;
        let mut err = None;
        ui.scroll().fill().p(16).gap(10).children(|ui| {
            super::panel_heading(ui, IconName::Monitor, "Display & project");
            let old = (
                self.preferences.autosave_minutes,
                self.preferences.undo_limit,
            );
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                let options = [
                    (0, "Off"),
                    (1, "1 min"),
                    (2, "2 min"),
                    (3, "3 min"),
                    (4, "4 min"),
                    (5, "5 min"),
                    (6, "6 min"),
                    (7, "7 min"),
                    (8, "8 min"),
                    (9, "9 min"),
                    (10, "10 min"),
                ];
                ui.text("AutoSave");
                ui.select(&mut self.preferences.autosave_minutes, &options)
                    .w(110)
                    .aria_label("AutoSave");
                ui.text("Undo history limit");
                ui.number_input(&mut self.preferences.undo_limit, 2..=128)
                    .w(110)
                    .aria_label("Undo history limit");
            });
            if old
                != (
                    self.preferences.autosave_minutes,
                    self.preferences.undo_limit,
                )
            {
                self.last_autosave = Instant::now();
                if let Err(e) = self.preferences.save() {
                    err = Some(e);
                }
            }
            ui.separator();
            ui.text(p.manifest_path.display()).mono().selectable();
            ui.text(format!(
                "Project format version {}",
                p.manifest["project"]["version"]
                    .as_str()
                    .unwrap_or("unknown")
            ));
            if let Some(n) = p.manifest["project"]["name"].as_str() {
                let mut name = n.to_string();
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text("Project name");
                    if ui
                        .text_input(&mut name)
                        .w(300)
                        .aria_label("Project name")
                        .changed()
                    {
                        p.manifest["project"]["name"] = name.into();
                        edited = true;
                    }
                });
            }
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                for (key, label) in [("width", "Width"), ("height", "Height")] {
                    let mut value = p.manifest["display"]["resolution"][key]
                        .as_u64()
                        .unwrap_or(1);
                    ui.text(label);
                    if ui
                        .number_input(&mut value, 1..=16384)
                        .w(120)
                        .aria_label(label)
                        .changed()
                    {
                        p.manifest["display"]["resolution"][key] = value.into();
                        edited = true;
                    }
                }
            });
            let current = p.manifest["display"]["color depth"].as_u64().unwrap_or(32);
            let mut next = current;
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text("Color depth");
                ui.select(&mut next, &[(8, "8 bpp"), (24, "24 bpp"), (32, "32 bpp")])
                    .w(120)
                    .aria_label("Color depth");
            });
            if current != next {
                p.manifest["display"]["color depth"] = next.into();
                edited = true;
            }
            match panel_files(
                ui,
                (&p.manifest_path, "display-palette"),
                "Import XMC palette…",
                || FileDialog::open_file().filter("UI Designer palette", &["xmc"]),
            ) {
                Ok([path]) => match fs::read_to_string(path)
                    .map_err(anyhow::Error::from)
                    .and_then(|s| palette::parse_palette(&s))
                {
                    Ok(v) => {
                        p.manifest["display"]["palette table"] = v;
                        edited = true;
                    }
                    Err(e) => err = Some(e),
                },
                Err(e) => err = Some(e),
                _ => {}
            }
            if let Some(colors) = p.manifest["display"]["palette table"].as_array() {
                ui.text(format!("{} palette entries", colors.len()));
                palette_grid(ui, colors);
            }
            if ui.button("Edit display JSON…").clicked() {
                self.manifest_draft =
                    Some(serde_json::to_string_pretty(&p.manifest["display"]).unwrap());
            }
            if let Some(draft) = &mut self.manifest_draft {
                let (ok, cancel) = json_dialog(ui, "Display settings JSON", draft);
                if ok {
                    let result = (|| -> Result<Value> {
                        let v: Value = serde_json::from_str(draft)?;
                        ensure!(
                            ["width", "height"].iter().all(|k| v["resolution"][k]
                                .as_u64()
                                .is_some_and(|n| n > 0 && n <= 16384)),
                            "Invalid display resolution"
                        );
                        Ok(v)
                    })();
                    match result {
                        Ok(v) => {
                            p.manifest["display"] = v;
                            self.manifest_draft = None;
                            edited = true;
                        }
                        Err(e) => err = Some(e),
                    }
                } else if cancel {
                    self.manifest_draft = None;
                }
            }
        });
        if edited {
            self.record();
        }
        if let Some(e) = err {
            self.fail(e);
        }
    }
}

fn palette_grid(ui: &mut Ui<'_>, colors: &[Value]) {
    const COLS: usize = 16;
    const DX: usize = 18;
    const DY: usize = 14;
    let rgb = |entry: &Value| {
        let channel = |key: &str| entry["color"][key].as_u64().unwrap_or(0) as u8 as u32;
        (channel("red") << 16) | (channel("green") << 8) | channel("blue")
    };
    let response = ui
        .canvas(
            (COLS * DX) as f32,
            (colors.len().div_ceil(COLS) * DY) as f32,
        )
        .aria_label("Palette colors")
        .track_pointer()
        .paint(|p| {
            for (i, entry) in colors.iter().enumerate() {
                let x = (i % COLS * DX) as f32;
                let y = (i / COLS * DY) as f32;
                p.rect(
                    Rect::new(x, y, DX as f32 - 2.0, DY as f32 - 2.0),
                    Color::hex(rgb(entry)),
                );
            }
        });
    if response.hovered()
        && let Some((x, y)) = ui.pointer()
    {
        let origin = response.rect();
        let i = (y - origin.y) as usize / DY * COLS + (x - origin.x) as usize / DX;
        if let Some(entry) = colors.get(i) {
            ui.tooltip(&response, format_args!("{i}: #{:06X}", rgb(entry)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui::FileDialogKind;
    use cpui_test::{Harness, Role, Setup};
    use tempfile::{TempDir, tempdir};

    fn open_panel(page: Page) -> Result<(TempDir, Harness<Studio>)> {
        let dir = tempdir()?;
        let project = Project::create(&dir.path().join("work/ui.lvglp"), "Camera", 320, 240)?;
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.page = page;
        studio.record();
        studio.saved = Some(studio.serial);
        Ok((dir, Harness::with(Setup::new().size(1024, 720), studio)))
    }

    #[test]
    fn import_resources_select_and_unregister_the_chosen_row() -> Result<()> {
        let (dir, mut h) = open_panel(Page::Resources)?;
        let paths = ["first", "second"].map(|name| dir.path().join(format!("{name}.png")));
        for path in &paths {
            image::RgbaImage::new(1, 1).save(path)?;
        }
        let (id, picker) = h.click(Role::Button, "Import files…").file_dialog.unwrap();
        assert_eq!(picker.kind, FileDialogKind::OpenFiles);
        h.ctx.input.file_dialog = Some((id, paths.to_vec()));
        h.frame();
        assert_eq!(h.app.asset_selection.lead, 1);
        h.get(Role::Image, "Preview of second");
        h.click(Role::Image, "Preview of first");
        assert_eq!(h.app.asset_selection.lead, 0);
        h.click(Role::Button, "Edit registration…");
        h.click(Role::TextInput, "name");
        h.key(cpui::Key::SelectAll);
        h.type_text("cover");
        h.click(Role::Button, "Cancel");
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest["images"][0]["name"],
            "first"
        );
        h.click(Role::Button, "Edit registration…");
        h.click(Role::ComboBox, "colorFormat");
        h.settle();
        h.click(Role::ListBoxOption, "RGB565");
        h.click(Role::Button, "Apply");
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest["images"][0]["colorFormat"],
            "RGB565"
        );
        h.click(Role::Button, "Unregister");
        let images = &h.app.project.as_ref().unwrap().manifest["images"];
        assert_eq!(images.as_array().unwrap().len(), 1);
        assert_eq!(images[0]["name"], "second");
        Ok(())
    }

    #[test]
    fn shift_and_ctrl_select_images_for_one_undoable_unregister() -> Result<()> {
        let (dir, mut h) = open_panel(Page::Resources)?;
        let mut paths = Vec::new();
        for name in ["a", "b", "c", "d", "e", "f"] {
            let file = dir.path().join(format!("{name}.png"));
            image::RgbaImage::new(2, 2).save(&file)?;
            paths.push(file);
        }
        let (id, _) = h.click(Role::Button, "Import files…").file_dialog.unwrap();
        h.ctx.input.file_dialog = Some((id, paths));
        h.frame();
        h.shortcut(Shortcut::command('s'));
        let file = h.app.project.as_ref().unwrap().manifest_path.clone();
        let original = Project::open(&file)?.manifest["images"]
            .as_array()
            .unwrap()
            .clone();
        let click = |h: &mut Harness<Studio>, name: &str, shift, ctrl| {
            h.ctx.input.shift = shift;
            h.ctx.input.command = ctrl;
            h.click(Role::Image, &format!("Preview of {name}"));
            h.ctx.input.shift = false;
            h.ctx.input.command = false;
        };
        click(&mut h, "d", false, false);
        click(&mut h, "b", true, false);
        assert_eq!(h.app.asset_selection.rows, BTreeSet::from([1, 2, 3]));
        click(&mut h, "f", false, true);
        click(&mut h, "c", false, true);
        assert_eq!(h.app.asset_selection.rows, BTreeSet::from([1, 3, 5]));
        let revision = h.app.current;
        h.click(Role::Button, "Unregister");
        assert_eq!(h.app.current, revision + 1);
        h.shortcut(Shortcut::command('s'));
        let saved = Project::open(&file)?;
        assert_eq!(
            saved.manifest["images"],
            json!([original[0], original[2], original[4]])
        );
        for entry in &original {
            assert!(
                saved
                    .resource_path(entry["filename"].as_str().unwrap())?
                    .is_file()
            );
        }
        h.shortcut(Shortcut::command('z'));
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest["images"],
            json!(original)
        );
        click(&mut h, "b", false, false);
        click(&mut h, "b", false, true);
        assert!(h.app.asset_selection.rows.is_empty());
        h.click(Role::Button, "Unregister");
        assert_eq!(h.app.current, revision);
        Ok(())
    }

    #[test]
    fn edit_filtered_translation_and_exchange_csv_and_excel() -> Result<()> {
        let (dir, mut h) = open_panel(Page::Languages)?;
        let source = dir.path().join("source.csv");
        let mut data = String::from(",English\nONE,first\n");
        for i in 0..100 {
            data.push_str(&format!("ID_{i},Value {i}\n"));
        }
        data.push_str("TWO,second\n");
        fs::write(&source, data)?;
        let (id, _) = h
            .click(Role::Button, "Import Excel / CSV…")
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, vec![source]));
        h.frame();
        assert!(h.find(Role::TextInput, "TWO").is_none());
        let list_position = h.get(Role::TextInput, "ONE").center();
        h.scroll_at(list_position, 0.0, 4000.0);
        h.settle();
        assert!(h.find(Role::TextInput, "TWO").is_some());
        h.click(Role::TextInput, "Find ID or text");
        h.type_text("TWO");
        assert!(h.find(Role::TextInput, "ONE").is_none());
        h.click(Role::TextInput, "TWO");
        h.key(cpui::Key::SelectAll);
        h.type_text("changed");
        let path = dir.path().join("output.csv");
        let (id, _) = h.click(Role::Button, "Export CSV…").file_dialog.unwrap();
        h.ctx.input.file_dialog = Some((id, vec![path.clone()]));
        h.frame();
        let csv = fs::read_to_string(path)?;
        assert!(csv.contains("ONE,first\r\n"));
        assert!(csv.ends_with("TWO,changed\r\n"));
        let xlsx = dir.path().join("edited.xlsx");
        let (id, _) = h.click(Role::Button, "Export Excel…").file_dialog.unwrap();
        h.ctx.input.file_dialog = Some((id, vec![xlsx.clone()]));
        h.frame();
        assert!(xlsx.is_file());
        h.click(Role::TextInput, "TWO");
        h.key(cpui::Key::SelectAll);
        h.type_text("temporary");
        let (id, _) = h
            .click(Role::Button, "Import Excel / CSV…")
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, vec![xlsx]));
        h.frame();
        let table = h.app.project.as_ref().unwrap().language.as_ref().unwrap();
        assert_eq!(
            table["languages"][0]["English"]
                .as_array()
                .unwrap()
                .last()
                .unwrap(),
            "changed"
        );
        Ok(())
    }

    #[test]
    fn display_palette_picker_records_import_and_ignores_cancel() -> Result<()> {
        let (dir, mut h) = open_panel(Page::Settings)?;
        let palette = dir.path().join("red.xmc");
        fs::write(
            &palette,
            "<ICON_DB><COUNT>1</COUNT><LIST><COLOR><DATA>R:FF G:00 B:00</DATA></COLOR></LIST></ICON_DB>",
        )?;
        let (id, _) = h
            .click(Role::Button, "Import XMC palette…")
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, Vec::new()));
        h.frame();
        assert!(!h.app.dirty());
        let (id, _) = h
            .click(Role::Button, "Import XMC palette…")
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, vec![palette]));
        h.frame();
        assert!(h.app.dirty());
        let colors = &h.app.project.as_ref().unwrap().manifest["display"]["palette table"];
        assert_eq!(colors.as_array().unwrap().len(), 1);
        assert_eq!(colors[0]["color"]["red"], 255);
        Ok(())
    }
}

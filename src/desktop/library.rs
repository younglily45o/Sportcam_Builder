use super::*;
use cpui::{Color, FileDialog, FileDialogOutcome, Rect, Sort, TableColumn, Ui};
use sportcam_builder::interface_language::translator;
use sportcam_builder::{
    language, palette,
    project::{DEFAULT_SCREEN_COLOR, default_screen_color},
};
use std::path::Path;

pub(super) fn panel_files<'u>(
    ui: &'u mut Ui<'_>,
    key: impl std::hash::Hash,
    label: &str,
    dialog: impl FnOnce() -> FileDialog,
) -> Result<&'u [PathBuf]> {
    let tr = translator(ui);
    if ui.button(tr(label)).clicked() {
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

#[derive(Default)]
pub(super) struct ResourceOrder {
    sort: Option<Sort>,
    cached: Option<(u64, usize, Option<Sort>)>,
    indices: Vec<usize>,
    visible_position: Vec<usize>,
}

impl ResourceOrder {
    fn refresh(&mut self, entries: &[Value], image: bool, revision: u64) {
        let key = (revision, entries.len(), self.sort);
        if self.cached == Some(key) {
            return;
        }
        self.indices.clear();
        self.indices.extend(0..entries.len());
        if let Some(sort) = self.sort {
            let field = match (image, sort.column) {
                (true, 1) | (false, 0) => "name",
                (true, 2) => "filename",
                (false, 1) => "file path",
                (true, 3) => "colorFormat",
                _ => "size",
            };
            if field == "size" {
                let size = |i: usize| (entries[i]["size"].as_u64(), entries[i]["bpp"].as_u64());
                self.indices
                    .sort_by(|&a, &b| sort.order(size(a).cmp(&size(b))));
            } else {
                let text = |i: usize| {
                    entries[i][field]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .flat_map(char::to_lowercase)
                };
                self.indices
                    .sort_by(|&a, &b| sort.order(text(a).cmp(text(b))));
            }
        }
        self.visible_position.resize(entries.len(), 0);
        for (row, &index) in self.indices.iter().enumerate() {
            self.visible_position[index] = row;
        }
        self.cached = Some(key);
    }
}

pub(super) struct ResourceSelection {
    lead: usize,
    anchor: usize,
    rows: BTreeSet<usize>,
}

impl ResourceSelection {
    pub(super) fn single(index: usize) -> Self {
        Self {
            lead: index,
            anchor: index,
            rows: BTreeSet::from([index]),
        }
    }
}

impl Studio {
    pub(super) fn resources(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let mut changed = false;
        let mut message: Option<Result<String>> = None;
        let p = self.project.as_mut().unwrap();
        ui.column().fill().p(16).gap(8).children(|ui| {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                super::panel_heading(ui, IconName::Image, "Project resources");
                let previous = self.asset_kind;
                ui.segmented(&mut self.asset_kind)
                    .aria_label(tr("Resource type"))
                    .children(|tabs| {
                        tabs.item(0, tr("Images"));
                        tabs.item(1, tr("Fonts"));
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
                            FileDialog::open_folder()
                                .title(tr("Choose font output folder (replace matching files)"))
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
                                .filter(tr("Images"), &["png", "jpg", "jpeg", "gif", "bmp"])
                        } else {
                            FileDialog::open_files().filter(tr("Fonts"), &["ttf", "otf"])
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
                        .button(tr("Edit registration…"))
                        .disabled(selected.len() != 1)
                        .clicked()
                        && let Some(&index) = selected.first()
                    {
                        self.asset_draft = Some(entries[index].clone());
                    }
                    if ui
                        .button(tr("Unregister"))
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
                        ui.text(format_args!(
                            "{} {}",
                            self.asset_selection.rows.len(),
                            tr("selected")
                        ));
                    }
                    let clear = ui.button(tr("Clear list…")).response();
                    ui.dropdown_menu(&clear).children(|ui| {
                        if ui
                            .menu_item(tr(if is_image {
                                "Unregister all images"
                            } else {
                                "Unregister all fonts"
                            }))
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
            if !is_image {
                ui.text(format!(
                    "{} · {}",
                    sportcam_builder::fonts::DEFAULT_FONT,
                    tr("Built-in font")
                ));
            }
            if let Some(entries) = p.manifest[key].as_array() {
                let mut columns = vec![
                    TableColumn::new(tr("Resource")).w(230).sortable(),
                    TableColumn::new(tr("Project path")).w_fill().sortable(),
                    TableColumn::new(tr(if is_image {
                        "Color format"
                    } else {
                        "Size / bpp"
                    }))
                    .w(195)
                    .sortable(),
                ];
                if is_image {
                    columns.insert(0, TableColumn::new(tr("Preview")).w(88));
                }
                let order = &mut self.resource_orders[self.asset_kind];
                let revision = self.history.get(self.current).map_or(0, |r| r.id);
                order.refresh(entries, is_image, revision);
                let indices = &order.indices;
                // CPUI selects visible row numbers. The editor keeps manifest indices.
                let selection = &mut self.asset_selection;
                let mut selected = order.visible_position.get(selection.lead).copied();
                let mut visible_rows: BTreeSet<_> = selection
                    .rows
                    .iter()
                    .filter_map(|&i| order.visible_position.get(i).copied())
                    .collect();
                let before_sort = order.sort;
                let response = ui.key((&p.manifest_path, key, entries.len()), |ui| {
                    let table = ui.table(&columns, entries.len()).sort(&mut order.sort);
                    let table = if is_image {
                        table.row_height(50).selection(&mut visible_rows)
                    } else {
                        table
                    };
                    table.h_fill().selected(&mut selected).show(|row, i| {
                        let entry = &entries[indices[i]];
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
                                                .tooltip(tr("Image unavailable"));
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
                    })
                });
                if response.sort_changed() && order.sort.is_none() {
                    order.sort = before_sort.map(|s| Sort::ascending(s.column));
                }
                if response.changed()
                    && let Some(row) = selected
                {
                    let index = indices[row];
                    if is_image {
                        if ui.input().shift
                            && !ui.input().command
                            && let Some(&anchor) = order.visible_position.get(selection.anchor)
                        {
                            selection.rows = indices[anchor.min(row)..=anchor.max(row)]
                                .iter()
                                .copied()
                                .collect();
                        } else {
                            selection.rows = visible_rows.iter().map(|&i| indices[i]).collect();
                            selection.anchor = index;
                        }
                        selection.lead = index;
                    } else {
                        *selection = ResourceSelection::single(index);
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
                    .title(tr(title))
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
        let tr = translator(ui);
        let mut changed = false;
        let mut msg = None;
        let p = self.project.as_mut().unwrap();
        ui.column().fill().p(16).gap(8).children(|ui| {
            super::panel_heading(ui, IconName::Globe, "Language table");
            let Some(table) = p.language.as_mut() else {
                ui.text(tr("This project has no language table."));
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
                    || FileDialog::open_file().filter(tr("Language tables"), &["xlsx", "csv"]),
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
                if ui.button(tr("Manage IDs, languages & fonts…")).clicked() {
                    self.lang_draft = Some(serde_json::to_string_pretty(table).unwrap());
                }
            });
            ui.collapsible(tr("Languages and string IDs"))
                .children(|ui| {
                    ui.flow().w_fill().gap(8).items_center().children(|ui| {
                        ui.text(tr("Name"));
                        ui.text_input(&mut self.lang_entry)
                            .w(180)
                            .aria_label(tr("Language name or string ID"));
                        if ui.button(tr("Add language")).clicked() {
                            match language::add_column(table, &self.lang_entry) {
                                Ok(()) => {
                                    changed = true;
                                    self.language_index = language::codes(table).unwrap().len() - 1;
                                    self.lang_entry.clear();
                                }
                                Err(e) => msg = Some(Err(e)),
                            }
                        }
                        if ui.button(tr("Add ID")).clicked() {
                            match language::add_id(table, &self.lang_entry) {
                                Ok(()) => {
                                    changed = true;
                                    self.search = self.lang_entry.trim().into();
                                    self.lang_entry.clear();
                                }
                                Err(e) => msg = Some(Err(e)),
                            }
                        }
                        if ui.button(tr("Remove named language")).clicked() {
                            if let Some(i) = names.iter().position(|c| c == self.lang_entry.trim())
                            {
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
                        if ui.button(tr("Remove named ID")).clicked() {
                            if let Some(i) = table["string id"].as_array().and_then(|ids| {
                                ids.iter().position(|v| v == self.lang_entry.trim())
                            }) {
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
                                msg = Some(Err(anyhow::anyhow!(
                                    "Enter the exact string ID to remove"
                                )));
                            }
                        }
                    });
                    let slot_count = table["max font type"].as_u64().unwrap_or(0) as usize;
                    ui.row().gap(8).items_center().children(|ui| {
                        if ui
                            .button(tr("Add font type"))
                            .disabled(slot_count >= 255)
                            .clicked()
                        {
                            match language::resize_font_types(table, slot_count + 1) {
                                Ok(()) => changed = true,
                                Err(e) => msg = Some(Err(e)),
                            }
                        }
                        if ui
                            .button(tr("Delete font type"))
                            .disabled(slot_count <= 1)
                            .clicked()
                        {
                            let last = slot_count - 1;
                            let target = format!("Font_Type{last}");
                            let mut used = false;
                            for screen in &p.screens {
                                if let Some(nodes) = screen.data["widgets"].as_array() {
                                    editing::walk(nodes, &mut |widget| {
                                        used |= widget.as_object().is_some_and(|fields| {
                                            fields.iter().any(|(key, value)| {
                                                (key == "font type"
                                                    || key.starts_with("font type("))
                                                    && value.as_str() == Some(target.as_str())
                                            })
                                        });
                                    });
                                }
                            }
                            if used {
                                msg = Some(Err(anyhow::anyhow!(
                                    "{} {target}",
                                    tr("A widget still uses this font type:")
                                )));
                            } else {
                                match language::resize_font_types(table, last) {
                                    Ok(()) => changed = true,
                                    Err(e) => msg = Some(Err(e)),
                                }
                            }
                        }
                        if slot_count > 0 {
                            ui.text(format!(
                                "{} Font_Type{}",
                                tr("Last font type:"),
                                slot_count - 1
                            ));
                        }
                    });
                    if let Some(fonts) = table["font names"]
                        .get_mut(self.language_index)
                        .and_then(Value::as_array_mut)
                    {
                        let names = sportcam_builder::fonts::choices(&p.manifest["fonts"]);
                        let options: Vec<_> =
                            names.iter().map(|s| (s.as_str(), s.as_str())).collect();
                        let count = fonts.len();
                        ui.key(("font-slots", self.language_index), |ui| {
                            ui.list(count)
                                .row_height(34)
                                .h((count.min(5) * 34) as f32)
                                .show(|ui, i| {
                                    if let Some(value) = fonts[i].as_str() {
                                        let mut name = names
                                            .iter()
                                            .find(|s| s.as_str() == value)
                                            .map(String::as_str)
                                            .unwrap_or(sportcam_builder::fonts::DEFAULT_FONT);
                                        ui.row().fill().gap(8).items_center().children(|ui| {
                                            ui.text(format_args!("{} {i}", tr("Font"))).w(70);
                                            if ui
                                                .select(&mut name, &options)
                                                .w(270)
                                                .aria_label(format_args!("{} {i}", tr("Font")))
                                                .changed()
                                            {
                                                fonts[i] = name.to_owned().into();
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
                ui.text(tr("Language"));
                let options: Vec<_> = names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        (
                            i,
                            if name.is_empty() {
                                tr("(unnamed)")
                            } else {
                                name.as_str()
                            },
                        )
                    })
                    .collect();
                self.language_index = self.language_index.min(names.len().saturating_sub(1));
                ui.select(&mut self.language_index, &options)
                    .w(170)
                    .aria_label(tr("Language"));
                ui.text(tr("Find ID or text"));
                ui.text_input(&mut self.search)
                    .w_fill()
                    .aria_label(tr("Find ID or text"));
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
                ui.text(format_args!("{} {}", filtered.len(), tr("strings")));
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
    pub(super) fn settings(&mut self, ui: &mut Ui<'_>, mut tab: SettingsTab) {
        let tr = translator(ui);
        ui.row()
            .w_fill()
            .px(16)
            .py(8)
            .gap(12)
            .items_center()
            .children(|ui| {
                super::panel_heading(ui, IconName::Gear, "Settings");
                ui.segmented(&mut tab)
                    .aria_label(tr("Settings sections"))
                    .children(|tabs| {
                        tabs.item(SettingsTab::General, tr("General"));
                        if self.project.is_some() {
                            tabs.item(SettingsTab::Display, tr("Display & project"));
                        }
                        tabs.item(SettingsTab::About, tr("About"));
                    });
                ui.spacer();
                if self.dirty() {
                    let warning = ui.theme().warning;
                    ui.text(tr("Modified")).text_color(warning);
                }
                // The welcome screen temporarily falls back to General when Display is unavailable.
                let fallback = self.project.is_none()
                    && self.preferences.last_settings_tab == SettingsTab::Display
                    && tab == SettingsTab::General;
                if self.preferences.last_settings_tab != tab && !fallback {
                    self.preferences.last_settings_tab = tab;
                    if let Err(e) = self.preferences.save() {
                        self.fail(e.context("Could not save the settings section"));
                    }
                }
                self.settings_tab = if ui.button(tr("Back")).outline().clicked() {
                    None
                } else {
                    Some(tab)
                };
            });
        ui.separator();
        match tab {
            SettingsTab::General => self.general_settings(ui),
            SettingsTab::Display => self.display_settings(ui),
            SettingsTab::About => self.about(ui),
        }
    }

    fn about(&mut self, ui: &mut Ui<'_>) {
        use super::updates::{RELEASES_PAGE, UpdateStatus};
        self.update_status.poll();
        let tr = translator(ui);
        ui.scroll().fill().p(16).gap(10).children(|ui| {
            super::panel_heading(ui, IconName::Camera, "Sportcam Builder");
            ui.text(format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION")));
            ui.text(tr("Desktop UI editor for LVGL 7 and LVGL 9.6."));
            ui.separator();
            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button(tr("Check for updates"))
                    .primary()
                    .disabled(matches!(self.update_status, UpdateStatus::Checking(_)))
                    .clicked()
                {
                    self.update_status = UpdateStatus::start();
                }
                if ui.button(tr("Open releases page")).outline().clicked()
                    && let Err(e) = open::that_detached(RELEASES_PAGE)
                {
                    self.fail(e.into());
                }
            });
            match &self.update_status {
                UpdateStatus::Idle => {}
                UpdateStatus::Checking(_) => {
                    ui.text(tr("Checking for updates…")).muted();
                    ui.request_repaint_after(Duration::from_millis(150));
                }
                UpdateStatus::Current => {
                    ui.text(tr("No newer version is available."));
                }
                UpdateStatus::Available(version) => {
                    ui.text(format!("{} v{version}", tr("New version available:")))
                        .font_semibold();
                }
                UpdateStatus::Failed(error) => {
                    ui.text(format!("{} {error:#}", tr("Update check failed.")))
                        .selectable();
                }
            }
            ui.collapsible(tr("CPUI license")).children(|ui| {
                ui.text(include_str!("../../assets/CPUI-LICENSE.txt").trim())
                    .selectable();
            });
        });
    }

    fn general_settings(&mut self, ui: &mut Ui<'_>) {
        use sportcam_builder::interface_language::InterfaceLanguage;
        let tr = translator(ui);
        let mut changed = false;
        ui.scroll().fill().p(16).gap(10).children(|ui| {
            super::panel_heading(ui, IconName::Sun, "Appearance");
            ui.row().gap(12).items_center().children(|ui| {
                ui.text(tr("Interface theme"));
                let old = self.preferences.theme;
                ui.segmented(&mut self.preferences.theme)
                    .aria_label(tr("Interface theme"))
                    .children(|tabs| {
                        tabs.item(InterfaceTheme::System, tr("Follow system"));
                        tabs.item(InterfaceTheme::Light, tr("Light"));
                        tabs.item(InterfaceTheme::Dark, tr("Dark"));
                    });
                if old != self.preferences.theme {
                    ui.set_appearance(self.preferences.theme.into());
                    changed = true;
                }
            });
            ui.row().gap(12).items_center().children(|ui| {
                ui.text(tr("Accent color"));
                let previous = self.preferences.accent;
                ui.segmented(&mut self.preferences.accent)
                    .aria_label(tr("Accent color"))
                    .children(|tabs| {
                        tabs.item(AccentColor::Blue, tr("Blue"));
                        tabs.item(AccentColor::Green, tr("Green"));
                        tabs.item(AccentColor::Purple, tr("Purple"));
                        tabs.item(AccentColor::Orange, tr("Orange"));
                    });
                if previous != self.preferences.accent {
                    let (light, dark) = editor_themes(self.preferences.accent);
                    ui.set_themes(light, dark);
                    changed = true;
                }
            });
            ui.separator();
            super::panel_heading(ui, IconName::Globe, "Interface language");
            let old = self.preferences.language;
            ui.segmented(&mut self.preferences.language)
                .aria_label(tr("Interface language"))
                .children(|tabs| {
                    tabs.item(InterfaceLanguage::English, "English");
                    tabs.item(InterfaceLanguage::Chinese, "简体中文");
                });
            if old != self.preferences.language {
                ui.set_locale(self.preferences.language.locale());
                changed = true;
            }
            ui.separator();
            super::panel_heading(ui, IconName::History, "Startup & recent projects");
            changed |= ui
                .checkbox(
                    &mut self.preferences.reopen_last,
                    tr("Open the last project on startup"),
                )
                .changed();
            ui.flow().gap(12).items_center().children(|ui| {
                ui.text(format!(
                    "{} ({})",
                    tr("Recent projects"),
                    self.preferences.recent.len()
                ));
                if ui
                    .button(tr("Clear recent list"))
                    .outline()
                    .disabled(self.preferences.recent.is_empty())
                    .clicked()
                {
                    self.preferences.recent.clear();
                    self.preferences.positions.clear();
                    changed = true;
                }
            });
            ui.separator();
            super::panel_heading(ui, IconName::Save, "Saving & undo");
            let old_interval = self.preferences.autosave_minutes;
            ui.row().gap(12).items_center().children(|ui| {
                ui.text(tr("Auto-save interval"));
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
                let options = options.map(|(n, label)| (n, tr(label)));
                ui.select(&mut self.preferences.autosave_minutes, &options)
                    .w(110)
                    .aria_label(tr("Auto-save interval"));
            });
            if old_interval != self.preferences.autosave_minutes {
                self.last_autosave = Instant::now();
                changed = true;
            }
            ui.row().gap(12).items_center().children(|ui| {
                ui.text(tr("Undo history limit"));
                if ui
                    .number_input(&mut self.preferences.undo_limit, 2..=128)
                    .w(110)
                    .aria_label(tr("Undo history limit"))
                    .changed()
                {
                    let limit = self.preferences.undo_limit;
                    let excess = self.history.len().saturating_sub(limit).min(self.current);
                    self.history.drain(..excess);
                    self.current -= excess;
                    self.history.truncate(limit);
                    changed = true;
                }
            });
            ui.separator();
            super::panel_heading(ui, IconName::Image, "Design canvas");
            changed |= ui
                .checkbox(
                    &mut self.preferences.canvas.limit_position,
                    tr("Keep widget positions within the canvas"),
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.preferences.canvas.limit_parent_position,
                    tr("Keep child widget positions within their parent"),
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.preferences.canvas.limit_resize,
                    tr("Keep resizing within the canvas"),
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.preferences.canvas.snap_alignment,
                    tr("Snap to alignment guides when moving or resizing"),
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.preferences.canvas.disable_wheel_zoom,
                    tr("Disable mouse wheel zoom"),
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.preferences.canvas.wheel_resize_selected,
                    tr("Proportionally resize the selected widget with the mouse wheel"),
                )
                .changed();
            ui.separator();
            super::panel_heading(ui, IconName::Settings, "Inspector");
            changed |= ui
                .checkbox(
                    &mut self.preferences.pin_properties_header,
                    tr("Pin properties header"),
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.preferences.pin_styles_header,
                    tr("Pin styles header"),
                )
                .changed();
        });
        if changed && let Err(e) = self.preferences.save() {
            self.fail(e.context("Could not save preferences"));
        }
    }

    fn display_settings(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let Some(p) = self.project.as_mut() else {
            return;
        };
        let mut edited = false;
        let mut err = None;
        ui.scroll().fill().p(16).gap(10).children(|ui| {
            super::panel_heading(ui, IconName::File, "Project");
            ui.text(p.manifest_path.display()).mono().selectable();
            let version = p.lvgl_version().unwrap_or_default();
            ui.text(format!(
                "{}: LVGL {}",
                tr("Target LVGL version"),
                version.as_str()
            ));
            if let Some(n) = p.manifest["project"]["name"].as_str() {
                let mut name = n.to_string();
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text(tr("Project name"));
                    if ui
                        .text_input(&mut name)
                        .w(300)
                        .aria_label(tr("Project name"))
                        .changed()
                    {
                        p.manifest["project"]["name"] = name.into();
                        edited = true;
                    }
                });
            }
            if !p.screens.is_empty() {
                let pages: Vec<_> = p
                    .screens
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (i, s.data["name"].as_str().unwrap_or(&s.path)))
                    .collect();
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text(tr("Current screen"));
                    if ui
                        .select(&mut self.screen, &pages)
                        .aria_label(tr("Current screen"))
                        .changed()
                    {
                        self.selection = None;
                        self.raw = None;
                        self.open_layers = BTreeSet::from([vec![]]);
                    }
                    if ui.button(tr("Permanently delete page…")).clicked()
                        && let Some(screen) = p.screens.get(self.screen)
                    {
                        self.delete_screen = Some(screen.path.clone());
                    }
                });
            }
            if ui.button(tr("Restore removed page…")).clicked() {
                match p.recoverable_screens() {
                    Ok(paths) => self.restore_pages = Some((paths, 0)),
                    Err(error) => err = Some(error),
                }
            }
            ui.separator();
            super::panel_heading(ui, IconName::Monitor, "Display");
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                let title = tr("Simulated viewfinder background");
                ui.text(title);
                let mut options = vec![("", tr("None"))];
                options.extend(
                    p.manifest["images"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|image| image["name"].as_str())
                        .map(|name| (name, name)),
                );
                let mut selection = p.manifest["display"]["preview viewfinder"]
                    .as_str()
                    .unwrap_or("");
                if ui
                    .select(&mut selection, &options)
                    .w(260)
                    .aria_label(title)
                    .changed()
                {
                    p.manifest["display"]["preview viewfinder"] = selection.to_owned().into();
                    edited = true;
                }
            });
            let mut locked = p.manifest["display"]["lock canvas size"] == true;
            if ui.checkbox(&mut locked, tr("Lock canvas size")).changed() {
                p.manifest["display"]["lock canvas size"] = locked.into();
                edited = true;
            }
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                for (key, label) in [("width", "Width"), ("height", "Height")] {
                    let mut value = p.manifest["display"]["resolution"][key]
                        .as_u64()
                        .unwrap_or(1);
                    ui.text(tr(label));
                    if locked {
                        ui.text(value.to_string());
                        continue;
                    }
                    if ui
                        .number_input(&mut value, 1..=16384)
                        .w(120)
                        .aria_label(tr(label))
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
                ui.text(tr("Color depth"));
                let depths: &[(u64, &str)] = if version == super::LvglVersion::V9_6 {
                    &[(8, "8 bpp"), (16, "16 bpp"), (24, "24 bpp"), (32, "32 bpp")]
                } else {
                    &[(8, "8 bpp"), (24, "24 bpp"), (32, "32 bpp")]
                };
                ui.select(&mut next, depths)
                    .w(120)
                    .aria_label(tr("Color depth"));
            });
            if current != next {
                p.manifest["display"]["color depth"] = next.into();
                edited = true;
            }
            let color = self.page_color_draft.get_or_insert_with(|| {
                Value::String(
                    default_screen_color(&p.manifest["display"])
                        .unwrap_or_else(|_| DEFAULT_SCREEN_COLOR.to_owned()),
                )
            });
            inspector::editor(ui, "Change page color", color);
            if ui.button(tr("Apply to all pages")).clicked() {
                for screen in &mut p.screens {
                    if screen.data["screen color"] != *color {
                        screen.data["screen color"] = color.clone();
                        edited = true;
                    }
                }
                if p.manifest["display"]["default screen color"] != *color {
                    p.manifest["display"]["default screen color"] = color.clone();
                    edited = true;
                }
            }
            ui.separator();
            if version == super::LvglVersion::V7 {
                super::panel_heading(ui, IconName::Image, "Palette");
                match panel_files(
                    ui,
                    (&p.manifest_path, "display-palette"),
                    "Import XMC palette…",
                    || FileDialog::open_file().filter(tr("UI Designer palette"), &["xmc"]),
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
                    ui.text(format!("{} {}", colors.len(), tr("palette entries")));
                    palette_grid(ui, colors);
                }
            }
            ui.separator();
            ui.collapsible(tr("Advanced")).children(|ui| {
                if ui.button(tr("Edit display JSON…")).clicked() {
                    self.manifest_draft =
                        Some(serde_json::to_string_pretty(&p.manifest["display"]).unwrap());
                }
            });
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
                        ensure!(
                            !locked || v["resolution"] == p.manifest["display"]["resolution"],
                            "Unlock the canvas size before changing its resolution"
                        );
                        ensure!(
                            v.get("lock canvas size").is_none_or(Value::is_boolean),
                            "Expected a boolean canvas size lock"
                        );
                        default_screen_color(&v)?;
                        Ok(v)
                    })();
                    match result {
                        Ok(v) => {
                            p.manifest["display"] = v;
                            self.page_color_draft = None;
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
    let tr = translator(ui);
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
        .aria_label(tr("Palette colors"))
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
        h.click(Role::ColumnHeader, "Resource");
        h.click(Role::ColumnHeader, "Resource");
        h.settle();
        assert_eq!(h.app.resource_orders[0].indices, [5, 4, 3, 2, 1, 0]);
        assert_eq!(h.app.asset_selection.rows, BTreeSet::from([3]));
        assert!(!h.app.dirty());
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
    fn font_headers_sort_paths_names_and_numeric_size_then_depth() -> Result<()> {
        let (_dir, mut h) = open_panel(Page::Resources)?;
        h.app.project.as_mut().unwrap().manifest["fonts"] = json!([
            {"name":"Gamma","file path":"a.ttf","size":24,"bpp":1},
            {"name":"beta","file path":"c.ttf","size":8,"bpp":4},
            {"name":"Alpha","file path":"b.ttf","size":8,"bpp":2}
        ]);
        h.app.record();
        h.click(Role::RadioButton, "Fonts");
        for (label, expected) in [
            ("Resource", [2, 1, 0]),
            ("Project path", [0, 2, 1]),
            ("Size / bpp", [2, 1, 0]),
            ("Size / bpp", [0, 1, 2]),
            ("Size / bpp", [2, 1, 0]),
        ] {
            h.click(Role::ColumnHeader, label);
            h.settle();
            assert_eq!(h.app.resource_orders[1].indices, expected);
        }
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
    fn settings_can_restore_the_only_removed_page_and_undo() -> Result<()> {
        let (_dir, mut h) = open_panel(Page::Design)?;
        let project = h.app.project.as_mut().unwrap();
        let page = project.screens.remove(0);
        h.app.record();
        assert!(h.app.save(None));
        h.click(Role::Button, "Settings");
        h.click(Role::RadioButton, "Display & project");
        h.click(Role::Button, "Restore removed page…");
        h.click(Role::Button, "Cancel");
        assert!(h.app.project.as_ref().unwrap().screens.is_empty());
        h.click(Role::Button, "Restore removed page…");
        h.click(Role::Button, "Restore page");
        assert_eq!(h.app.project.as_ref().unwrap().screens[0].data, page.data);
        h.app.undo(false);
        assert!(h.app.project.as_ref().unwrap().screens.is_empty());
        h.app.undo(true);
        assert!(h.app.save(None));
        let reopened = Project::open(&h.app.project.as_ref().unwrap().manifest_path)?;
        assert_eq!(reopened.screens[0].path, page.path);
        Ok(())
    }

    #[test]
    fn permanently_delete_selected_page_requires_confirmation_and_survives_undo() -> Result<()> {
        let (_dir, mut h) = open_panel(Page::Design)?;
        h.app.new_page("Second", None)?;
        assert!(h.app.save(None));
        let project = h.app.project.as_ref().unwrap();
        let path = project.manifest_path.clone();
        let page = project.screens[1].path.clone();
        h.click(Role::Button, "Settings");
        h.click(Role::RadioButton, "Display & project");
        h.click(Role::Button, "Permanently delete page…");
        h.click(Role::Button, "Cancel");
        assert_eq!(Project::open(&path)?.screens.len(), 2);
        h.click(Role::Button, "Permanently delete page…");
        h.click(Role::Button, "Confirm deletion");
        let remaining = Project::open(&path)?.screens;
        assert_eq!(remaining.len(), 1);
        assert!(!path.parent().unwrap().join(page).exists());
        h.app.undo(false);
        h.app.undo(true);
        assert_eq!(h.app.project.as_ref().unwrap().screens.len(), 1);
        Ok(())
    }

    #[test]
    fn apply_page_color_updates_all_pages_in_one_edit_and_survives_save_as() -> Result<()> {
        for version in [LvglVersion::V7, LvglVersion::V9_6] {
            let dir = tempdir()?;
            let path = dir.path().join("Camera.lvglp");
            let project = Project::create_with_options(
                &path,
                "Camera",
                320,
                240,
                NewProjectOptions {
                    lvgl_version: version,
                    ..Default::default()
                },
            )?;
            let mut studio = Studio::new();
            studio.project = Some(project);
            studio.record();
            studio.saved = Some(studio.serial);
            let mut h = Harness::with(Setup::new().size(1080, 900), studio);
            h.click(Role::Button, "Settings");
            h.click(Role::RadioButton, "Display & project");
            h.click(Role::CheckBox, "Lock canvas size");
            h.app.new_page("Existing", None)?;
            h.app.project.as_mut().unwrap().screens[1].data["screen color"] = "0x123456".into();
            h.app.record();
            h.app.saved = Some(h.app.serial);
            h.click(Role::ComboBox, "Change page color");
            h.settle();
            assert!(!h.app.dirty());
            let hex = h
                .all(Role::TextInput)
                .into_iter()
                .find(|field| {
                    field
                        .node
                        .value()
                        .is_some_and(|text| text.eq_ignore_ascii_case("#000000"))
                })
                .context("Missing RGB hex input in the open color picker")?;
            h.click_at(hex.center());
            h.shortcut(Shortcut::command('a'));
            h.type_text("#386ca2");
            assert!(!h.app.dirty());
            h.key(cpui::Key::Escape);
            h.click(Role::Button, "Apply to all pages");
            assert_eq!(
                h.app.project.as_ref().unwrap().manifest["display"]["default screen color"],
                "0x386ca2"
            );
            h.app.undo(false);
            assert!(
                h.app.project.as_ref().unwrap().manifest["display"]
                    .get("default screen color")
                    .is_none()
            );
            assert_eq!(
                h.app.project.as_ref().unwrap().screens[1].data["screen color"],
                "0x123456"
            );
            h.app.undo(true);
            h.app.new_page("Blank", None)?;
            if version == LvglVersion::V9_6 {
                h.app.new_page("Styled", Some(OfficialExample::Span))?;
            }
            let p = h.app.project.as_mut().unwrap();
            p.save()?;
            let db = dir.path().join("Camera.sqlite");
            Project::open(&path)?.save_as(&db)?;
            let saved = Project::open(&db)?;
            assert_eq!(
                default_screen_color(&saved.manifest["display"])?,
                "0x386ca2"
            );
            assert_eq!(saved.manifest["display"]["lock canvas size"], true);
            for page in &saved.screens {
                assert_eq!(page.data["screen color"], "0x386ca2");
            }
            let out = dir.path().join("export");
            export::export(&saved, &out)?;
            let name = saved.screens[1].data["name"].as_str().unwrap();
            assert!(
                fs::read_to_string(out.join(format!("LVGL_SPORTCAM/UIFlowLVGL/{name}/{name}.c")))?
                    .contains("0x386ca2")
            );
        }
        Ok(())
    }

    #[test]
    fn display_palette_picker_records_import_and_ignores_cancel() -> Result<()> {
        let (dir, mut h) = open_panel(Page::Design)?;
        h.click(Role::Button, "Settings");
        h.click(Role::RadioButton, "Display & project");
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
        h.shortcut(Shortcut::command('s'));
        assert!(!h.app.dirty());
        let saved = Project::open(&h.app.project.as_ref().unwrap().manifest_path)?;
        assert_eq!(
            saved.manifest["display"]["palette table"][0]["color"]["red"],
            255
        );
        Ok(())
    }
}

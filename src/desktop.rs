use sportcam_builder::interface_language::translator;
mod design;
mod inspector;
mod library;
mod preferences;
mod updates;
use preferences::{AccentColor, InterfaceTheme, Preferences};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use cpui::{App, Color, FileDialog, FileDialogOutcome, IconName, Options, Shortcut, Theme, Ui};
use serde_json::{Value, json};
use sportcam_builder::{
    canvas::Canvas,
    editing, export,
    official_examples::OfficialExample,
    project::{LvglVersion, NewProjectOptions, Project, Screen},
};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

#[derive(Copy, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Page {
    Design,
    Resources,
    Languages,
}

#[derive(Copy, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum SettingsTab {
    General,
    Display,
    About,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct WorkspacePosition {
    screen: Option<String>,
    page: Page,
    settings: Option<SettingsTab>,
}

struct Revision {
    id: u64,
    manifest: Value,
    screens: Vec<Screen>,
    language: Option<Value>,
}
impl Revision {
    fn capture(p: &Project, id: u64) -> Self {
        Self {
            id,
            manifest: p.manifest.clone(),
            screens: p.screens.clone(),
            language: p.language.clone(),
        }
    }
    fn restore(&self, p: &mut Project) {
        p.manifest = self.manifest.clone();
        p.screens = self.screens.clone();
        p.language = self.language.clone();
    }
}

enum Action {
    Open(PathBuf),
    New(PathBuf, String, u32, u32),
    Close,
    Quit,
}

#[derive(Clone, Copy)]
enum ProjectFormat {
    Sqlite,
    Lvglp,
}

impl ProjectFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Lvglp => "lvglp",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Sqlite => "SQLite single file (.sqlite)",
            Self::Lvglp => "Directory project (.lvglp)",
        }
    }
}

enum Picker {
    Open,
    SaveAs(ProjectFormat),
    Export(export::Scope),
    UIFlowOutput,
    NewParent,
    Palette,
}

pub struct Studio {
    picker: Option<Picker>,
    project: Option<Project>,
    screen: usize,
    selection: Option<Vec<usize>>,
    page: Page,
    settings_tab: Option<SettingsTab>,
    update_status: updates::UpdateStatus,
    canvas: Canvas,
    history: VecDeque<Revision>,
    current: usize,
    serial: u64,
    saved: Option<u64>,
    preferences: Preferences,
    last_autosave: Instant,
    status: String,
    error: bool,
    pending: Option<Action>,
    quitting: bool,
    save_after_edit: bool,
    choosing_save_format: bool,
    export_after_edit: Option<export::Scope>,
    preview: bool,
    new_dialog: bool,
    new_name: String,
    first_screen: String,
    new_lvgl_version: LvglVersion,
    new_depth: u32,
    new_font_slots: usize,
    new_palette: Option<(String, Value)>,
    new_width: u32,
    new_height: u32,
    clipboard: Option<Vec<Value>>,
    layer_selection: BTreeSet<Vec<usize>>,
    style_selection: Option<Vec<usize>>,
    style_selector: Option<(u64, u64)>,
    new_screen: Option<(String, bool, OfficialExample)>,
    lang_entry: String,
    widget_filter: String,
    toolbox_open: [bool; 3],
    selected_tool: Option<&'static str>,
    open_layers: BTreeSet<Vec<usize>>,
    show_styles: bool,
    as_child: bool,
    remove_screen: bool,
    delete_screen: Option<String>,
    restore_pages: Option<(Vec<String>, usize)>,
    raw: Option<(usize, Option<Vec<usize>>, String)>,
    language_index: usize,
    search: String,
    asset_selection: library::ResourceSelection,
    resource_orders: [library::ResourceOrder; 2],
    asset_kind: usize,
    asset_draft: Option<Value>,
    lang_draft: Option<String>,
    manifest_draft: Option<String>,
    page_color_draft: Option<Value>,
}

fn editor_themes(accent: AccentColor) -> (Theme, Theme) {
    let (light_accent, dark_accent) = match accent {
        AccentColor::Blue => (0x1766a3, 0x81caff),
        AccentColor::Green => (0x15734d, 0x79d9ad),
        AccentColor::Purple => (0x7048ad, 0xc5a5f8),
        AccentColor::Orange => (0xa94e16, 0xffb481),
    };
    let light = Theme {
        background: Color::hex(0xf1f5f9),
        surface: Color::hex(0xffffff),
        foreground: Color::hex(0x17283b),
        muted_foreground: Color::hex(0x475b70),
        muted: Color::hex(0xe7eef5),
        secondary: Color::hex(0xdeebf6),
        secondary_foreground: Color::hex(0x223b53),
        border: Color::hex(0xc8d5e1),
        border_strong: Color::hex(0x8297ae),
        radius: 6.0,
        ..Theme::light()
            .with_accent(Color::hex(light_accent))
            .with_font_size(14)
    };
    let dark = Theme {
        background: Color::hex(0x111924),
        foreground: Color::hex(0xe8eff7),
        surface: Color::hex(0x1a2533),
        muted_foreground: Color::hex(0xa1b2c6),
        muted: Color::hex(0x253448),
        secondary: Color::hex(0x28394c),
        secondary_foreground: Color::hex(0xdce9f5),
        border: Color::hex(0x344559),
        border_strong: Color::hex(0x63809b),
        radius: 6.0,
        ..Theme::dark()
            .with_accent(Color::hex(dark_accent))
            .with_font_size(14)
    };
    (light, dark)
}

pub fn run(initial: Option<PathBuf>) -> Result<()> {
    let mut studio = Studio::new();
    let (light, dark) = editor_themes(studio.preferences.accent);
    let pixels =
        image::load_from_memory(include_bytes!("../assets/sportcam-builder.png"))?.into_rgba8();
    let icon = cpui::Bitmap::from_rgba(pixels.width(), pixels.height(), pixels.into_raw())
        .context("Invalid Sportcam Builder window icon")?;
    let options = Options::new("Sportcam Builder")
        .icon(icon)
        .size(1360, 850)
        .min_size(860, 560)
        .appearance(studio.preferences.theme.into())
        .locale(studio.preferences.language.locale())
        .themes(light, dark)
        .fonts(sportcam_builder::canvas::base_fonts());
    studio.open_at_startup(initial);
    cpui::run(options, studio).map_err(|error| anyhow::anyhow!("{error}"))
}

impl Studio {
    fn new() -> Self {
        Self {
            picker: None,
            project: None,
            screen: 0,
            selection: None,
            page: Page::Design,
            settings_tab: None,
            update_status: updates::UpdateStatus::Idle,
            canvas: Canvas::default(),
            history: VecDeque::new(),
            current: 0,
            serial: 0,
            saved: None,
            preferences: Preferences::load(),
            last_autosave: Instant::now(),
            status: String::new(),
            error: false,
            pending: None,
            quitting: false,
            save_after_edit: false,
            choosing_save_format: false,
            export_after_edit: None,
            preview: false,
            new_dialog: false,
            new_name: "CameraUI".into(),
            first_screen: "Screen_1".into(),
            new_lvgl_version: LvglVersion::V7,
            new_depth: 8,
            new_font_slots: 5,
            new_palette: None,
            new_width: 320,
            new_height: 240,
            clipboard: None,
            layer_selection: BTreeSet::new(),
            style_selection: None,
            style_selector: None,
            new_screen: None,
            lang_entry: String::new(),
            widget_filter: String::new(),
            toolbox_open: [true, false, false],
            selected_tool: None,
            open_layers: BTreeSet::from([vec![]]),
            show_styles: false,
            as_child: false,
            remove_screen: false,
            delete_screen: None,
            restore_pages: None,
            raw: None,
            language_index: 0,
            search: String::new(),
            asset_selection: library::ResourceSelection::single(0),
            resource_orders: Default::default(),
            asset_kind: 0,
            asset_draft: None,
            lang_draft: None,
            manifest_draft: None,
            page_color_draft: None,
        }
    }
    fn open_at_startup(&mut self, initial: Option<PathBuf>) {
        let path = initial.or_else(|| {
            self.preferences
                .recent
                .first()
                .filter(|_| self.preferences.reopen_last)
                .cloned()
        });
        if let Some(path) = path {
            self.perform(Action::Open(path));
        }
    }

    fn dirty(&self) -> bool {
        self.project.is_some() && self.history.get(self.current).map(|r| r.id) != self.saved
    }
    fn tell(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.error = false;
    }
    fn fail(&mut self, e: anyhow::Error) {
        self.status = format!("{e:#}");
        self.error = true;
    }
    fn active_style_preview(&self) -> Option<(u64, u64)> {
        if self.show_styles && !self.preview && self.selection == self.style_selection {
            self.style_selector
        } else {
            None
        }
    }
    fn clear_selection(&mut self) {
        self.layer_selection.clear();
        self.style_selection = None;
        self.style_selector = None;
        self.selection = None;
        self.open_layers = BTreeSet::from([vec![]]);
        self.raw = None;
        self.asset_draft = None;
        self.lang_draft = None;
        self.manifest_draft = None;
        self.page_color_draft = None;
    }
    fn record(&mut self) {
        if let Some(p) = &mut self.project {
            p.sync_image_sizes();
            if (self.preferences.canvas.limit_position
                || self.preferences.canvas.limit_parent_position)
                && let Some(screen) = p.screens.get(self.screen)
                && let Some(previous) = self
                    .history
                    .get(self.current)
                    .and_then(|revision| revision.screens.iter().find(|s| s.path == screen.path))
            {
                self.canvas.constrain_position_edits(
                    p,
                    self.screen,
                    &previous.data,
                    self.preferences.canvas,
                );
            }
            self.history.truncate(self.current + 1);
            self.serial += 1;
            self.history.push_back(Revision::capture(p, self.serial));
            while self.history.len() > self.preferences.undo_limit {
                self.history.pop_front();
            }
            self.current = self.history.len() - 1;
        }
    }
    fn remember_position(&mut self) {
        if let Some(p) = &self.project
            && self.preferences.recent.contains(&p.manifest_path)
        {
            self.preferences.positions.insert(
                p.manifest_path.clone(),
                WorkspacePosition {
                    screen: p.screens.get(self.screen).map(|s| s.path.clone()),
                    page: self.page,
                    settings: self.settings_tab,
                },
            );
        }
    }

    fn save_position(&mut self) {
        if self.project.is_some() {
            self.remember_position();
            if let Err(e) = self.preferences.save() {
                self.fail(e.context("Could not save the last workspace position"));
            }
        }
    }
    fn replace(&mut self, p: Project) {
        self.remember_position();
        self.preferences.opened(&p.manifest_path);
        let prefs_result = self.preferences.save();
        let position = self.preferences.positions.get(&p.manifest_path);
        self.screen = position
            .and_then(|pos| pos.screen.as_ref())
            .and_then(|path| p.screens.iter().position(|s| &s.path == path))
            .unwrap_or(0);
        self.page = position.map_or(Page::Design, |pos| pos.page);
        self.settings_tab = position.and_then(|pos| pos.settings);
        self.project = Some(p);
        self.clear_selection();
        self.canvas = Canvas::default();
        self.asset_selection = library::ResourceSelection::single(0);
        self.language_index = 0;
        self.history.clear();
        self.current = 0;
        self.record();
        self.saved = Some(self.serial);
        self.tell("Project opened");
        self.last_autosave = Instant::now();
        if let Err(e) = prefs_result {
            self.fail(e.context("Project opened, but recent list could not be written"));
        }
    }
    fn undo(&mut self, redo: bool) {
        let next = if redo {
            self.current.checked_add(1)
        } else {
            self.current.checked_sub(1)
        };
        if let (Some(n), Some(p)) = (next, &mut self.project)
            && let Some(rev) = self.history.get(n)
        {
            rev.restore(p);
            self.asset_selection = library::ResourceSelection::single(0);
            self.current = n;
            self.screen = self.screen.min(p.screens.len().saturating_sub(1));
            self.clear_selection();
        }
    }
    fn perform(&mut self, action: Action) {
        let result = match action {
            Action::Open(p) => Project::open(&p),
            Action::New(path, name, w, h) => Project::create_with_options(
                &path,
                &name,
                w,
                h,
                NewProjectOptions {
                    lvgl_version: self.new_lvgl_version,
                    screen_name: self.first_screen.trim(),
                    color_depth: self.new_depth,
                    max_font_types: self.new_font_slots,
                    palette: self.new_palette.as_ref().map(|(_, v)| v),
                },
            ),
            Action::Close => {
                self.save_position();
                *self = Self::new();
                return;
            }
            Action::Quit => {
                self.save_position();
                self.quitting = true;
                return;
            }
        };
        match result {
            Ok(p) => self.replace(p),
            Err(e) => self.fail(e),
        }
    }
    fn request(&mut self, act: Action) {
        if self.dirty() {
            self.pending = Some(act)
        } else {
            self.perform(act)
        }
    }
    fn save(&mut self, destination: Option<&Path>) -> bool {
        if destination.is_some() {
            self.remember_position();
        }
        let Some(p) = &mut self.project else {
            return false;
        };
        let copy = destination.is_some();
        let result = if let Some(path) = destination {
            p.save_as(path)
        } else {
            p.save()
        };
        match result {
            Ok(()) => {
                if let Some(rev) = self.history.get_mut(self.current) {
                    *rev = Revision::capture(p, rev.id);
                    self.saved = Some(rev.id);
                }
                let msg = format!("Saved {}", p.manifest_path.display());
                if copy {
                    self.preferences.opened(&p.manifest_path);
                    self.remember_position();
                }
                self.tell(msg);
                self.last_autosave = Instant::now();
                if copy && let Err(e) = self.preferences.save() {
                    self.fail(e.context("Project saved, but recent list could not be written"));
                }
                true
            }
            Err(e) => {
                self.fail(e);
                false
            }
        }
    }
    fn new_page(&mut self, name: &str, example: Option<OfficialExample>) -> Result<()> {
        ensure!(
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Use letters, numbers and underscores"
        );
        let p = self.project.as_mut().context("Open a project first")?;
        let manifest = p.working_manifest();
        let prefix = manifest
            .file_stem()
            .context("Missing manifest filename")?
            .to_string_lossy();
        let path = format!("{prefix}.{name}.lvglscr");
        ensure!(
            !p.screens.iter().any(|s| s.path.eq_ignore_ascii_case(&path)
                || s.data["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))),
            "A screen already uses this name"
        );
        ensure!(
            !manifest.parent().unwrap().join(&path).exists(),
            "An unregistered screen already uses that filename"
        );
        let mut screen = Screen::blank(path, name, &p.manifest["display"])?;
        if let Some(example) = example {
            example.populate(p, &mut screen.data)?;
        }
        p.screens.push(screen);
        self.screen = p.screens.len() - 1;
        self.clear_selection();
        self.record();
        Ok(())
    }
    fn pick(&mut self, ui: &mut Ui<'_>, operation: Picker) {
        let tr = translator(ui);
        if self.picker.is_some() {
            return;
        }
        let dialog = match &operation {
            Picker::Open => {
                FileDialog::open_file().filter(tr("Sportcam project"), &["sqlite", "lvglp"])
            }
            Picker::Palette => FileDialog::open_file().filter(tr("XMC palette"), &["xmc"]),
            Picker::NewParent => FileDialog::open_folder().title(tr("Choose parent folder")),
            Picker::SaveAs(format) => FileDialog::save_file()
                .title(tr(format.label()))
                .filter(tr(format.label()), &[format.extension()])
                .file_name(format!(
                    "{}-copy.{}",
                    self.project
                        .as_ref()
                        .and_then(|p| p.manifest_path.file_stem())
                        .and_then(|s| s.to_str())
                        .unwrap_or("CameraUI"),
                    format.extension()
                )),
            Picker::UIFlowOutput => {
                FileDialog::open_folder().title(tr("Choose LVGL_SPORTCAM or its parent folder"))
            }
            Picker::Export(_) => FileDialog::open_folder()
                .title(tr("Choose C output folder (replace matching files)")),
        };
        self.picker = Some(operation);
        ui.show_file_dialog("studio-file-picker", dialog);
    }

    fn finish_picker(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let Some(outcome) = ui.file_dialog_outcome("studio-file-picker") else {
            return;
        };
        let Some(operation) = self.picker.take() else {
            return;
        };
        let path = match outcome {
            FileDialogOutcome::Chosen([path]) => path.clone(),
            FileDialogOutcome::Unavailable => {
                self.fail(anyhow::anyhow!(
                    "The system file dialog could not be opened"
                ));
                return;
            }
            _ => return,
        };
        match operation {
            Picker::Open => self.request(Action::Open(path)),
            Picker::SaveAs(format) => {
                let mut path = path;
                if path.extension().is_none() {
                    path.set_extension(format.extension());
                } else if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(format.extension()))
                {
                    self.fail(anyhow::anyhow!(
                        "{} .{}",
                        tr("Expected filename extension:"),
                        format.extension()
                    ));
                    return;
                }
                self.save(Some(&path));
            }
            Picker::UIFlowOutput => {
                if let Some(project) = self.project.as_ref() {
                    match export::uiflow::export(project, &path) {
                        Ok(msg) => self.tell(msg),
                        Err(err) => self.fail(err),
                    }
                }
            }
            Picker::Export(scope) => {
                if let Some(project) = self.project.as_ref() {
                    match export::export_scope(project, &path, scope) {
                        Ok(msg) => self.tell(msg),
                        Err(err) => self.fail(err),
                    }
                }
            }
            Picker::NewParent => {
                let name = self.new_name.trim().to_owned();
                ui.close_dialog("new-project");
                self.new_dialog = false;
                self.request(Action::New(
                    path.join(format!("{name}.sqlite")),
                    name,
                    self.new_width,
                    self.new_height,
                ));
            }
            Picker::Palette => {
                match fs::read_to_string(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|s| sportcam_builder::palette::parse_palette(&s))
                {
                    Ok(palette) => {
                        self.new_palette = Some((
                            path.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                            palette,
                        ))
                    }
                    Err(err) => self.fail(err),
                }
            }
        }
    }

    fn welcome(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let theme = ui.theme();
        ui.column()
            .fill()
            .items_center()
            .justify_center()
            .p(24)
            .children(|ui| {
                ui.column()
                    .w(458)
                    .p(26)
                    .gap(16)
                    .bg(theme.surface)
                    .bordered()
                    .rounded_lg()
                    .children(|ui| {
                        ui.icon(IconName::FolderOpen)
                            .size(32)
                            .text_color(theme.accent);
                        ui.heading(tr("Open a project")).text_size(23);
                        ui.row().gap(8).children(|ui| {
                            if ui
                                .button(tr("Open project…"))
                                .primary()
                                .icon(IconName::FolderOpen)
                                .clicked()
                            {
                                self.pick(ui, Picker::Open);
                            }
                            if ui
                                .button(tr("Create project…"))
                                .outline()
                                .icon(IconName::FilePlus)
                                .clicked()
                            {
                                self.new_dialog = true;
                            }
                        });
                        if !self.preferences.recent.is_empty() {
                            ui.separator();
                            ui.text(tr("Recent projects")).font_semibold().muted();
                            let mut chosen = None;
                            for path in self.preferences.recent.iter().take(4) {
                                let name = path.file_name().unwrap_or_default().to_string_lossy();
                                if ui.key(path, |ui| {
                                    ui.button(&name)
                                        .ghost()
                                        .icon(IconName::File)
                                        .tooltip(path.display())
                                        .clicked()
                                }) {
                                    chosen = Some(path.clone());
                                }
                            }
                            if let Some(path) = chosen {
                                self.request(Action::Open(path));
                            }
                        }
                    });
            });
    }

    fn toolbar(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let theme = ui.theme();
        let has_project = self.project.is_some();
        let compact = ui.available_width() < 980.;
        ui.row()
            .w_fill()
            .px(14)
            .py(8)
            .gap(5)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                ui.row().p(5).bg(theme.accent).rounded_md().children(|ui| {
                    ui.icon(IconName::Camera)
                        .size(19)
                        .text_color(theme.accent_foreground);
                });
                ui.heading("Sportcam Builder").text_size(17);
                ui.vertical_separator();
                if ui
                    .button(tr("New"))
                    .ghost()
                    .icon(IconName::FilePlus)
                    .clicked()
                {
                    self.new_dialog = true;
                }
                if ui
                    .button(tr("Open…"))
                    .ghost()
                    .icon(IconName::FolderOpen)
                    .clicked()
                {
                    self.pick(ui, Picker::Open);
                }
                let recent = ui
                    .button(tr("Recent"))
                    .icon(IconName::History)
                    .ghost()
                    .disabled(self.preferences.recent.is_empty());
                let recent = if compact {
                    recent.icon_only().tooltip(tr("Recent projects"))
                } else {
                    recent
                }
                .response();
                let choice = ui
                    .dropdown_menu(&recent)
                    .children(|ui| {
                        self.preferences.recent.iter().find_map(|path| {
                            ui.menu_item(path.display()).clicked().then(|| path.clone())
                        })
                    })
                    .flatten();
                if let Some(path) = choice {
                    self.request(Action::Open(path));
                }
                if has_project {
                    ui.vertical_separator();
                    if ui
                        .button(tr("Save"))
                        .primary()
                        .icon(IconName::Save)
                        .tooltip("Ctrl+S")
                        .clicked()
                    {
                        self.save_after_edit = true;
                    }
                    if ui.button(tr("Save as…")).ghost().clicked() {
                        self.choosing_save_format = true;
                    }
                    let trigger = ui
                        .button(tr("Export C…"))
                        .outline()
                        .icon(IconName::Code)
                        .response();
                    ui.dropdown_menu(&trigger).children(|ui| {
                        let camera_export =
                            self.project.as_ref().is_some_and(export::uiflow::available);
                        let label = if camera_export {
                            "Export as LVGL_SPORTCAM…"
                        } else {
                            "LVGL_SPORTCAM (requires LVGL 9.6)"
                        };
                        if ui.menu_item(tr(label)).disabled(!camera_export).clicked() {
                            self.pick(ui, Picker::UIFlowOutput);
                        }
                        for (label, scope) in [
                            ("Screens", export::Scope::Screens),
                            ("Images", export::Scope::Images),
                            ("Fonts", export::Scope::Fonts),
                            ("Palette", export::Scope::Palette),
                            ("Languages", export::Scope::Languages),
                        ] {
                            if scope == export::Scope::Palette
                                && self.project.as_ref().is_some_and(|p| {
                                    p.lvgl_version().ok() == Some(LvglVersion::V9_6)
                                })
                            {
                                continue;
                            }
                            if ui.menu_item(tr(label)).clicked() {
                                self.export_after_edit = Some(scope);
                            }
                        }
                    });
                }
                ui.spacer();
                let (next, icon, label) = if theme.is_dark() {
                    (
                        InterfaceTheme::Light,
                        IconName::Sun,
                        "Switch to light theme",
                    )
                } else {
                    (InterfaceTheme::Dark, IconName::Moon, "Switch to dark theme")
                };
                if ui
                    .button(tr(label))
                    .ghost()
                    .icon(icon)
                    .icon_only()
                    .tooltip(tr(label))
                    .clicked()
                {
                    self.preferences.theme = next;
                    ui.set_appearance(next.into());
                    if let Err(e) = self.preferences.save() {
                        self.fail(e.context("Could not save the interface theme"));
                    }
                }
                if ui
                    .button(tr("Settings"))
                    .ghost()
                    .icon(IconName::Gear)
                    .icon_only()
                    .tooltip(tr("Settings"))
                    .clicked()
                {
                    self.settings_tab = if self.settings_tab.is_some() {
                        None
                    } else {
                        let tab = self.preferences.last_settings_tab;
                        Some(if tab == SettingsTab::Display && !has_project {
                            SettingsTab::General
                        } else {
                            tab
                        })
                    };
                }
                if has_project {
                    let close = ui
                        .button(tr("Close project"))
                        .ghost()
                        .icon(IconName::LogOut);
                    let close = if compact {
                        close.icon_only().tooltip(tr("Close project"))
                    } else {
                        close
                    };
                    if close.clicked() {
                        self.request(Action::Close);
                    }
                }
            });
        let dirty = self.dirty();
        if let Some(p) = &self.project
            && self.settings_tab.is_none()
        {
            ui.row()
                .w_fill()
                .px(14)
                .py(6)
                .items_center()
                .gap(8)
                .children(|ui| {
                    ui.segmented(&mut self.page)
                        .aria_label(tr("Workspace"))
                        .children(|tabs| {
                            tabs.item(Page::Design, tr("Design"))
                                .icon(IconName::PenTool);
                            tabs.item(Page::Resources, tr("Resources"))
                                .icon(IconName::Image);
                            tabs.item(Page::Languages, tr("Languages"))
                                .icon(IconName::Globe);
                        });
                    ui.spacer();
                    ui.icon(IconName::File)
                        .size(14)
                        .text_color(theme.muted_foreground);
                    ui.text(
                        p.manifest_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy(),
                    )
                    .muted();
                    if dirty {
                        ui.text(tr("Modified")).text_color(theme.warning);
                    }
                });
        }
    }

    fn dialogs(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        if self.pending.is_some() {
            let key = "confirm-unsaved";
            ui.open_dialog(key);
            let choice = ui
                .dialog(key)
                .title(tr("Save project changes?"))
                .children(|ui| {
                    ui.row().gap(8).children(|ui| {
                        if ui.button(tr("Save")).primary().clicked() {
                            return Some(true);
                        }
                        if ui.button(tr("Discard changes")).outline().clicked() {
                            return Some(false);
                        }
                        if ui.button(tr("Cancel")).ghost().clicked() {
                            ui.close_dialog(key);
                            self.pending = None;
                        }
                        None
                    })
                })
                .flatten();
            if ui.dialog_dismissed(key) {
                self.pending = None;
            }
            if let Some(save) = choice
                && (!save || self.save(None))
                && let Some(action) = self.pending.take()
            {
                ui.close_dialog(key);
                self.perform(action);
            }
            return;
        }
        if self.choosing_save_format {
            let key = "choose-save-format";
            ui.open_dialog(key);
            let choice = ui
                .dialog(key)
                .title(tr("Save as…"))
                .children(|ui| {
                    ui.text(tr("Choose the project format"));
                    for format in [ProjectFormat::Sqlite, ProjectFormat::Lvglp] {
                        if ui.button(tr(format.label())).outline().clicked() {
                            return Some(format);
                        }
                    }
                    ui.text(tr(
                        "Matching project files in the selected folder will be replaced.",
                    ))
                    .muted();
                    if ui.button(tr("Cancel")).ghost().clicked() {
                        self.choosing_save_format = false;
                    }
                    None
                })
                .flatten();
            if choice.is_some() || !self.choosing_save_format || ui.dialog_dismissed(key) {
                self.choosing_save_format = false;
                ui.close_dialog(key);
            }
            if let Some(format) = choice {
                self.pick(ui, Picker::SaveAs(format));
            }
            return;
        }
        if self.new_dialog {
            self.new_project_dialog(ui);
        }
        if let Some((name, from_example, example)) = &mut self.new_screen {
            let modern = self.project.as_ref().and_then(|p| p.lvgl_version().ok())
                == Some(LvglVersion::V9_6);
            let key = "add-screen";
            ui.open_dialog(key);
            let add = ui
                .dialog(key)
                .title(tr("Add screen"))
                .children(|ui| {
                    if modern {
                        ui.segmented(from_example)
                            .aria_label(tr("Page source"))
                            .children(|tabs| {
                                tabs.item(false, tr("Blank page"));
                                tabs.item(true, tr("Create from official example"));
                            });
                        if *from_example {
                            let choices = OfficialExample::ALL.map(|item| {
                                let (class, _) = item.source().split_once('/').unwrap_or_default();
                                (item, format!("{} · lv_{class}", tr(item.label())))
                            });
                            ui.combobox(example, &choices)
                                .w_fill()
                                .aria_label(tr("Official example"));
                            let (widget, demo) =
                                example.source().split_once('/').unwrap_or_default();
                            ui.text(format!("lv_example_{widget}_{demo}"))
                                .text_sm()
                                .muted()
                                .selectable();
                        }
                    }
                    ui.text(tr("Screen name"));
                    ui.text_input(name)
                        .aria_label(tr("Screen name"))
                        .autofocus();
                    dialog_buttons(ui, "Add screen")
                })
                .unwrap_or_default();
            if add.0 {
                let name = name.trim().to_owned();
                let template = (modern && *from_example).then_some(*example);
                match self.new_page(&name, template) {
                    Ok(()) => {
                        self.new_screen = None;
                        ui.close_dialog(key);
                    }
                    Err(err) => self.fail(err),
                }
            } else if add.1 || ui.dialog_dismissed(key) {
                self.new_screen = None;
                ui.close_dialog(key);
            }
        }
        if let Some((paths, selected)) = &mut self.restore_pages {
            let key = "restore-page";
            ui.open_dialog(key);
            let (restore, cancel) = ui
                .dialog(key)
                .title(tr("Restore removed page"))
                .children(|ui| {
                    if paths.is_empty() {
                        ui.text(tr("No retained page files found."));
                        return (false, ui.button(tr("Close")).clicked());
                    }
                    let choices: Vec<_> = paths
                        .iter()
                        .enumerate()
                        .map(|(i, p)| (i, p.as_str()))
                        .collect();
                    ui.select(selected, &choices)
                        .w_fill()
                        .aria_label(tr("Page file"));
                    dialog_buttons(ui, "Restore page")
                })
                .unwrap_or_default();
            if restore {
                let path = paths[*selected].clone();
                if let Some(p) = &mut self.project {
                    match p.restore_screen(&path) {
                        Ok(index) => {
                            self.screen = index;
                            self.clear_selection();
                            self.canvas = Canvas::default();
                            self.record();
                            self.tell(tr("Page restored"));
                            self.restore_pages = None;
                            ui.close_dialog(key);
                        }
                        Err(e) => {
                            self.restore_pages = None;
                            ui.close_dialog(key);
                            self.fail(e);
                        }
                    }
                }
            } else if cancel || ui.dialog_dismissed(key) {
                self.restore_pages = None;
                ui.close_dialog(key);
            }
        }
        if let Some(path) = self.delete_screen.clone() {
            let key = "delete-page-permanently";
            ui.open_dialog(key);
            let (confirm, cancel) = ui.dialog(key).title(tr("Permanently delete page?")).children(|ui| {
                ui.text(&path);
                ui.text(tr("The page and its widgets will be deleted from the saved project immediately. This cannot be undone."));
                dialog_buttons(ui, "Confirm deletion")
            }).unwrap_or_default();
            if confirm || cancel || ui.dialog_dismissed(key) {
                self.delete_screen = None;
                ui.close_dialog(key);
            }
            if confirm && let Some(p) = &mut self.project {
                match p.delete_screen(&path) {
                    Ok(()) => {
                        for revision in &mut self.history {
                            revision.screens.retain(|s| s.path != path);
                            if let Some(list) = revision.manifest["screens"].as_array_mut() {
                                list.retain(|s| s.as_str() != Some(&path));
                            }
                        }
                        self.screen = self.screen.min(p.screens.len().saturating_sub(1));
                        self.clear_selection();
                        self.canvas = Canvas::default();
                        self.tell(tr("Page deleted"));
                    }
                    Err(error) => self.fail(error),
                }
            }
        }
        if self.remove_screen {
            let key = "remove-screen";
            ui.open_dialog(key);
            let remove = ui
                .dialog(key)
                .title(tr("Remove screen from project?"))
                .children(|ui| {
                    ui.text(tr(
                        "The existing screen file stays in the project directory.",
                    ));
                    dialog_buttons(ui, "Remove")
                })
                .unwrap_or_default();
            if remove.0 || remove.1 || ui.dialog_dismissed(key) {
                ui.close_dialog(key);
                self.remove_screen = false;
            }
            if remove.0
                && let Some(p) = &mut self.project
                && self.screen < p.screens.len()
            {
                p.screens.remove(self.screen);
                self.screen = self.screen.min(p.screens.len().saturating_sub(1));
                self.clear_selection();
                self.record();
            }
        }
        if let Some((_, _, draft)) = &mut self.raw {
            let (accept, cancel) = json_dialog(ui, "Widget or screen properties", draft);
            if cancel {
                self.raw = None;
            }
            if accept && let Some((index, path, draft)) = self.raw.as_ref() {
                let parsed = serde_json::from_str::<Value>(draft)
                    .map_err(anyhow::Error::from)
                    .and_then(|val| {
                        ensure!(val.is_object(), "Expected a JSON object");
                        if path.is_none() {
                            ensure!(
                                val["widgets"].is_array(),
                                "Screen must contain a widgets array"
                            );
                        } else {
                            ensure!(val["class"].is_string(), "Widget must contain a class");
                        }
                        Ok(val)
                    });
                match parsed {
                    Ok(val) => {
                        if let Some(s) = self
                            .project
                            .as_mut()
                            .and_then(|p| p.screens.get_mut(*index))
                        {
                            if let Some(path) = path {
                                if let Some(w) = editing::widget_mut(&mut s.data, path) {
                                    *w = val;
                                }
                            } else {
                                s.data = val;
                            }
                            self.raw = None;
                            self.record();
                        }
                    }
                    Err(err) => self.fail(err),
                }
            }
        }
    }

    fn new_project_dialog(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let key = "new-project";
        ui.open_dialog(key);
        let (create, cancel) = ui
            .dialog(key)
            .title(tr("New project"))
            .children(|ui| {
                ui.text(tr("Project name"));
                ui.text_input(&mut self.new_name)
                    .aria_label(tr("Project name"))
                    .autofocus();
                ui.text(tr("First screen"));
                ui.text_input(&mut self.first_screen)
                    .aria_label(tr("First screen"));
                ui.text(tr("Target LVGL version"));
                let previous = self.new_lvgl_version;
                ui.segmented(&mut self.new_lvgl_version)
                    .aria_label(tr("Target LVGL version"))
                    .children(|group| {
                        group.item(LvglVersion::V7, "LVGL 7 (Novatek)");
                        group.item(LvglVersion::V9_6, "LVGL 9.6");
                    });
                if previous != self.new_lvgl_version {
                    self.new_depth = if self.new_lvgl_version == LvglVersion::V9_6 {
                        16
                    } else {
                        8
                    };
                }
                ui.text(tr("Color depth"));
                ui.segmented(&mut self.new_depth)
                    .aria_label(tr("Color depth"))
                    .children(|group| {
                        for &depth in if self.new_lvgl_version == LvglVersion::V9_6 {
                            &[8, 16, 24, 32][..]
                        } else {
                            &[8, 24, 32][..]
                        } {
                            group.item(depth, format!("{depth} bpp"));
                        }
                    });
                if self.new_depth == 8 && self.new_lvgl_version == LvglVersion::V7 {
                    ui.row().gap(8).children(|ui| {
                        ui.text(
                            self.new_palette
                                .as_ref()
                                .map(|(s, _)| s.as_str())
                                .unwrap_or("Sportcam RGB332"),
                        );
                        if ui.button(tr("Choose XMC…")).outline().clicked() {
                            self.pick(ui, Picker::Palette);
                        }
                    });
                }
                ui.row().gap(12).children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        ui.text(tr("Width"));
                        ui.number_input(&mut self.new_width, 1..=16384)
                            .aria_label(tr("Width"));
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text(tr("Height"));
                        ui.number_input(&mut self.new_height, 1..=16384)
                            .aria_label(tr("Height"));
                    });
                    ui.column().w_fill().children(|ui| {
                        ui.text(tr("Font types"));
                        ui.number_input(&mut self.new_font_slots, 1..=255)
                            .aria_label(tr("Font types"));
                    });
                });
                dialog_buttons(ui, "Choose parent folder…")
            })
            .unwrap_or_default();
        if create {
            let name = self.new_name.trim();
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                self.fail(anyhow::anyhow!(
                    "Use letters, numbers, hyphens or underscores for the project name"
                ));
            } else {
                self.pick(ui, Picker::NewParent);
            }
        }
        if cancel || ui.dialog_dismissed(key) {
            self.new_dialog = false;
            ui.close_dialog(key);
        }
    }

    fn modal_open(&self) -> bool {
        self.pending.is_some()
            || self.new_dialog
            || self.choosing_save_format
            || self.restore_pages.is_some()
            || self.delete_screen.is_some()
            || self.remove_screen
            || self.new_screen.is_some()
            || self.raw.is_some()
            || self.asset_draft.is_some()
            || self.lang_draft.is_some()
            || self.manifest_draft.is_some()
            || self.picker.is_some()
    }

    fn shortcuts(&mut self, ui: &mut Ui<'_>) {
        let pressed = |key| ui.shortcut_pressed(Shortcut::command(key));
        if pressed('n') || pressed('f') {
            self.new_dialog = true;
        } else if pressed('o') || pressed('w') {
            self.pick(ui, Picker::Open);
        } else if self.project.is_some() {
            if pressed('s') {
                self.save_after_edit = true;
            } else if ui.shortcut_pressed(Shortcut::command('s').shift()) {
                self.choosing_save_format = true;
            } else if pressed('e') {
                self.export_after_edit = Some(export::Scope::All);
            } else if pressed('z') {
                self.undo(false);
            } else if pressed('y') || ui.shortcut_pressed(Shortcut::command('z').shift()) {
                self.undo(true);
            } else if self.page == Page::Design && self.settings_tab.is_none() {
                if pressed('c') {
                    self.widget_action(design::WidgetAction::Copy);
                } else if pressed('x') {
                    self.widget_action(design::WidgetAction::Cut);
                } else if pressed('v') {
                    self.widget_action(design::WidgetAction::Paste);
                } else if ui.shortcut_pressed(Shortcut::new(cpui::Key::Delete)) {
                    self.widget_action(design::WidgetAction::Remove);
                }
            }
        }
    }
}

fn panel_heading(ui: &mut Ui<'_>, icon: IconName, title: &str) {
    let tr = translator(ui);
    let accent = ui.theme().accent;
    ui.row().items_center().gap(7).children(|ui| {
        ui.icon(icon).size(16).text_color(accent);
        ui.heading(tr(title)).text_size(15);
    });
}

fn dialog_buttons(ui: &mut Ui<'_>, accept: &str) -> (bool, bool) {
    let tr = translator(ui);
    ui.row().gap(8).children(|ui| {
        (
            ui.button(tr(accept)).primary().clicked(),
            ui.button(tr("Cancel")).outline().clicked(),
        )
    })
}

fn json_dialog(ui: &mut Ui<'_>, title: &str, text: &mut String) -> (bool, bool) {
    let tr = translator(ui);
    ui.open_dialog(title);
    let (accept, cancel) = ui
        .dialog(title)
        .title(tr(title))
        .children(|ui| {
            ui.textarea(text).multiline(14).aria_label(title);
            dialog_buttons(ui, "Apply JSON")
        })
        .unwrap_or_default();
    let cancel = cancel || ui.dialog_dismissed(title);
    if accept || cancel {
        ui.close_dialog(title);
    }
    (accept, cancel)
}

// Windows uses separate icons for the title bar and the task switcher.
#[cfg(windows)]
fn set_window_icons(ui: &mut Ui<'_>) {
    use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};

    let Ok(window) = ui.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(window) = window.as_raw() else {
        return;
    };
    let hwnd = window.hwnd.get();
    ui.local_mut(
        "icon-window",
        || None,
        |installed| {
            if *installed == Some(hwnd) {
                return;
            }
            // The live HWND belongs to this UI thread. LR_SHARED keeps the resource icons
            // valid for the module lifetime without transferring ownership to this window.
            unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                for (kind, w, h) in [
                    (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
                    (ICON_BIG, SM_CXICON, SM_CYICON),
                ] {
                    let icon = LoadImageW(
                        module,
                        1 as *const u16,
                        IMAGE_ICON,
                        GetSystemMetrics(w),
                        GetSystemMetrics(h),
                        LR_SHARED,
                    );
                    if !icon.is_null() {
                        PostMessageW(hwnd as _, WM_SETICON, kind as usize, icon as isize);
                    }
                }
            }
            *installed = Some(hwnd);
        },
    );
}

impl App for Studio {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        #[cfg(windows)]
        set_window_icons(ui);
        self.finish_picker(ui);
        let modal = self.modal_open();
        if !modal
            && let Some(path) = ui
                .dropped_files()
                .iter()
                .find(|p| Project::is_project_path(p))
                .cloned()
        {
            self.request(Action::Open(path));
        }
        let interval = Duration::from_secs(u64::from(self.preferences.autosave_minutes) * 60);
        if !interval.is_zero() && self.project.is_some() {
            if self.last_autosave.elapsed() >= interval {
                self.last_autosave = Instant::now();
                if self.dirty() && !modal {
                    self.save_after_edit = true;
                }
            }
            ui.request_repaint_after(interval.saturating_sub(self.last_autosave.elapsed()));
        }
        ui.column()
            .fill()
            .disabled(self.picker.is_some())
            .children(|ui| {
                self.toolbar(ui);
                ui.column().fill().children(|ui| {
                    if let Some(tab) = self.settings_tab {
                        self.settings(ui, tab);
                    } else if self.project.is_some() {
                        match self.page {
                            Page::Design => self.design(ui),
                            Page::Resources => self.resources(ui),
                            Page::Languages => self.languages(ui),
                        }
                    } else {
                        self.welcome(ui);
                    }
                });
                if !self.status.is_empty() {
                    let theme = ui.theme();
                    ui.row()
                        .w_fill()
                        .bg(theme.surface)
                        .px(12)
                        .py(4)
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            ui.icon(if self.error {
                                IconName::Warning
                            } else {
                                IconName::Info
                            })
                            .size(13)
                            .text_color(if self.error {
                                theme.danger
                            } else {
                                theme.accent
                            });
                            ui.text(tr(&self.status))
                                .text_sm()
                                .text_color(if self.error {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                });
                        });
                }
            });
        if !modal && !self.modal_open() {
            self.shortcuts(ui);
        }
        self.dialogs(ui);
        if self.quitting {
            ui.quit();
            return;
        }
        // Wait for the focused CPUI field to apply all input in this frame.
        if std::mem::take(&mut self.save_after_edit) {
            self.save(None);
        }
        if let Some(scope) = self.export_after_edit.take() {
            self.pick(ui, Picker::Export(scope));
        }
    }

    fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: cpui::Rect) {
        if tag == sportcam_builder::canvas::CANVAS_TAG
            && let Some(project) = &self.project
        {
            self.canvas.style_preview = self.active_style_preview();
            self.canvas
                .paint(frame, rect, project, self.screen, &self.selection);
        }
    }

    fn close_requested(&mut self, _: cpui::Window) -> bool {
        if self.quitting {
            true
        } else if !self.dirty() {
            self.save_position();
            true
        } else {
            self.pending = Some(Action::Quit);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    #[test]
    fn toolbar_toggles_theme_in_one_click_and_saves_the_user_preference() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let prefs_file = dir.path().join("settings.json");
        let mut studio = Studio::new();
        // Settings from older versions have no theme.
        studio.preferences = serde_json::from_str(r#"{"undo_limit":32}"#)?;
        studio.preferences.file = Some(prefs_file.clone());
        assert_eq!(studio.preferences.theme, InterfaceTheme::Dark);
        let mut h = Harness::with(Setup::new().size(860, 560), studio);
        let (light, dark) = editor_themes(h.app.preferences.accent);
        h.ctx.set_themes(light, dark);
        h.ctx.set_appearance(cpui::Appearance::Dark);
        h.settle();
        h.click(Role::Button, "Switch to light theme");
        h.settle();
        assert_eq!(h.ctx.theme().background, light.background);
        let saved: Preferences = serde_json::from_slice(&fs::read(&prefs_file)?)?;
        assert_eq!(saved.theme, InterfaceTheme::Light);
        assert_eq!(saved.undo_limit, 32);

        h.get(Role::Button, "Switch to dark theme");
        let db = dir.path().join("Camera.sqlite");
        h.app.replace(Project::create(&db, "Camera", 320, 240)?);
        h.settle();
        let before = fs::read(&db)?;
        h.click(Role::Button, "Switch to dark theme");
        h.settle();
        assert_eq!(h.ctx.theme().background, dark.background);
        let saved: Preferences = serde_json::from_slice(&fs::read(&prefs_file)?)?;
        assert_eq!(saved.theme, InterfaceTheme::Dark);
        assert!(!h.app.dirty());
        assert_eq!(fs::read(db)?, before);
        Ok(())
    }

    #[test]
    fn system_appearance_tracks_os_changes_and_keeps_the_selected_accent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let mut studio = Studio::new();
        studio.preferences = Preferences {
            file: Some(path.clone()),
            ..Default::default()
        };
        let mut h = Harness::with(Setup::new().size(860, 560), studio);
        h.ctx.set_appearance(cpui::Appearance::Dark);
        h.click(Role::Button, "Settings");
        h.click(Role::RadioButton, "Follow system");
        h.click(Role::RadioButton, "Purple");
        let saved: Preferences = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(saved.theme, InterfaceTheme::System);
        assert_eq!(saved.accent, AccentColor::Purple);
        let (light, dark) = editor_themes(saved.accent);
        assert_eq!(h.ctx.appearance(), cpui::Appearance::System);
        for (system_dark, expected) in [(false, light), (true, dark)] {
            h.ctx.set_system_dark(system_dark);
            h.settle();
            assert_eq!(h.ctx.theme().accent, expected.accent);
            assert_eq!(h.ctx.theme().background, expected.background);
        }
        h.click(Role::Button, "Switch to light theme");
        h.settle();
        assert_eq!(h.ctx.appearance(), cpui::Appearance::Light);
        assert_eq!(h.ctx.theme().accent, light.accent);
        assert!(!h.app.dirty());
        Ok(())
    }

    #[test]
    fn general_settings_are_available_before_open_and_preserve_the_workspace() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let prefs_file = dir.path().join("settings.json");
        let project = Project::create(&dir.path().join("Camera.sqlite"), "Camera", 320, 240)?;
        let project_path = project.manifest_path.clone();
        let mut studio = Studio::new();
        studio.preferences = Preferences {
            file: Some(prefs_file.clone()),
            reopen_last: false,
            recent: vec![project_path.clone()],
            ..Default::default()
        };
        let mut h = Harness::with(Setup::new().size(860, 560), studio);
        h.click(Role::Button, "Settings");
        assert!(h.find(Role::RadioButton, "Display & project").is_none());
        h.click(Role::CheckBox, "Open the last project on startup");
        h.click(Role::RadioButton, "Light");
        let saved: Preferences = serde_json::from_slice(&fs::read(&prefs_file)?)?;
        assert!(saved.reopen_last);
        assert_eq!(saved.theme, InterfaceTheme::Light);
        h.click(Role::Button, "Clear recent list");
        let saved: Preferences = serde_json::from_slice(&fs::read(&prefs_file)?)?;
        assert!(saved.recent.is_empty());
        assert!(project_path.is_file());
        h.click(Role::Button, "Back");
        h.get(Role::Button, "Create project…");
        h.app.replace(project);
        h.settle();
        h.click(Role::RadioButton, "Resources");
        h.click(Role::Button, "Settings");
        h.click(Role::RadioButton, "Dark");
        assert!(!h.app.dirty());
        h.click(Role::Button, "Back");
        h.get(Role::Button, "Import files…");
        Ok(())
    }

    #[test]
    fn canvas_settings_default_on_for_existing_preferences_and_save_independently() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("settings.json");
        let mut studio = Studio::new();
        studio.preferences = serde_json::from_str(r#"{"undo_limit":32}"#)?;
        assert!(studio.preferences.canvas.limit_resize && studio.preferences.canvas.snap_alignment);
        studio.preferences.file = Some(file.clone());
        let mut h = Harness::with(Setup::new().size(1000, 950), studio);
        h.click(Role::Button, "Settings");
        h.click(Role::CheckBox, "Keep resizing within the canvas");
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(!saved.canvas.limit_resize && saved.canvas.snap_alignment);
        h.click(
            Role::CheckBox,
            "Snap to alignment guides when moving or resizing",
        );
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(!saved.canvas.limit_resize && !saved.canvas.snap_alignment);
        assert!(!saved.canvas.limit_position);
        h.click(Role::CheckBox, "Keep widget positions within the canvas");
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(saved.canvas.limit_position);
        assert!(!saved.canvas.limit_parent_position);
        h.click(
            Role::CheckBox,
            "Keep child widget positions within their parent",
        );
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(saved.canvas.limit_parent_position);
        assert!(!saved.canvas.disable_wheel_zoom);
        h.click(Role::CheckBox, "Disable mouse wheel zoom");
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(saved.canvas.disable_wheel_zoom);
        assert!(!saved.canvas.wheel_resize_selected);
        h.click(
            Role::CheckBox,
            "Proportionally resize the selected widget with the mouse wheel",
        );
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(saved.canvas.wheel_resize_selected);
        assert!(saved.pin_properties_header && saved.pin_styles_header);
        h.click(Role::CheckBox, "Pin properties header");
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(!saved.pin_properties_header && saved.pin_styles_header);
        h.click(Role::CheckBox, "Pin styles header");
        let saved: Preferences = serde_json::from_slice(&fs::read(&file)?)?;
        assert!(!saved.pin_properties_header && !saved.pin_styles_header);
        Ok(())
    }

    #[test]
    fn settings_language_switches_live_and_about_works_without_a_project() -> Result<()> {
        use sportcam_builder::interface_language::InterfaceLanguage;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("prefs.json");
        let mut studio = Studio::new();
        studio.preferences = serde_json::from_str(r#"{"undo_limit":32}"#)?;
        studio.preferences.file = Some(path.clone());
        let mut h = Harness::with(Setup::new().size(860, 560), studio);
        h.click(Role::Button, "Settings");
        assert!(h.find(Role::RadioButton, "Language").is_none());
        h.click(Role::RadioButton, "简体中文");
        h.settle();
        assert_eq!(h.ctx.locale(), cpui::Locale::zh_cn());
        let saved: Preferences = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(saved.language, InterfaceLanguage::Chinese);
        assert_eq!(saved.undo_limit, 32);
        h.click(Role::RadioButton, "关于");
        h.get(Role::Button, "检查更新");
        assert!(h.find(Role::Button, "复制链接").is_none());
        h.click(Role::Button, "返回");
        h.get(Role::Button, "打开工程…");

        let project = Project::create(&dir.path().join("Camera.sqlite"), "Camera", 320, 240)?;
        let translations = project.language.clone();
        h.app.replace(project);
        h.settle();
        h.get(Role::RadioButton, "设计");
        h.click(Role::RadioButton, "语言表");
        h.get(Role::Button, "导出 Excel…");
        h.click(Role::Button, "设置");
        h.get(Role::Button, "检查更新");
        h.click(Role::RadioButton, "常规");
        h.click(Role::RadioButton, "English");
        h.settle();
        h.click(Role::Button, "Back");
        h.get(Role::Button, "Export Excel…");
        assert_eq!(h.ctx.locale(), cpui::Locale::en());
        assert_eq!(h.app.project.as_ref().unwrap().language, translations);
        assert!(!h.app.dirty());
        Ok(())
    }

    #[test]
    fn settings_restore_the_last_section_after_restart_and_project_open() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("settings.json");
        let mut studio = Studio::new();
        studio.preferences = Preferences {
            file: Some(file.clone()),
            ..Default::default()
        };
        let path = dir.path().join("Camera.sqlite");
        studio.replace(Project::create(&path, "Camera", 320, 240)?);
        let mut h = Harness::with(Setup::new().size(1000, 850), studio);
        h.click(Role::Button, "Settings");
        h.click(Role::RadioButton, "Display & project");
        h.click(Role::Button, "Settings");
        assert!(h.app.settings_tab.is_none());
        h.click(Role::Button, "Settings");
        assert!(h.app.settings_tab == Some(SettingsTab::Display));
        h.click(Role::Button, "Back");

        let mut studio = Studio::new();
        studio.preferences = serde_json::from_slice(&fs::read(&file)?)?;
        studio.preferences.file = Some(file);
        let mut h = Harness::with(Setup::new().size(1000, 850), studio);
        h.click(Role::Button, "Settings");
        assert!(h.app.settings_tab == Some(SettingsTab::General));
        h.click(Role::Button, "Back");
        h.app.perform(Action::Open(path));
        h.settle();
        h.click(Role::Button, "Settings");
        assert!(h.app.settings_tab == Some(SettingsTab::Display));
        assert!(!h.app.dirty());
        Ok(())
    }

    #[test]
    fn disabling_reopen_shows_welcome_and_an_explicit_path_takes_priority() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let first =
            Project::create(&dir.path().join("First.sqlite"), "First", 320, 240)?.manifest_path;
        let second =
            Project::create(&dir.path().join("Second.sqlite"), "Second", 320, 240)?.manifest_path;
        let mut studio = Studio::new();
        studio.preferences = Preferences {
            file: Some(dir.path().join("settings.json")),
            reopen_last: false,
            recent: vec![first.clone()],
            ..Default::default()
        };
        studio.open_at_startup(None);
        assert!(studio.project.is_none());
        studio.preferences.reopen_last = true;
        studio.open_at_startup(None);
        assert_eq!(studio.project.as_ref().unwrap().manifest_path, first);
        studio.open_at_startup(Some(second.clone()));
        assert_eq!(studio.project.as_ref().unwrap().manifest_path, second);
        Ok(())
    }

    #[test]
    fn restart_restores_the_screen_by_path_and_workspace_tab() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("settings.json");
        let path = dir.path().join("Camera.sqlite");
        let mut first = Studio::new();
        first.preferences = Preferences {
            file: Some(file.clone()),
            ..Default::default()
        };
        first.replace(Project::create(&path, "Camera", 320, 240)?);
        first.new_page("Playback", None)?;
        first.new_page("Menu", None)?;
        assert!(first.save(None));
        first.screen = 1;
        first.page = Page::Languages;
        assert!(first.close_requested(cpui::Window::MAIN));

        let mut p = Project::open(&path)?;
        p.screens.swap(1, 2);
        p.save()?;
        let mut second = Studio::new();
        second.preferences = serde_json::from_slice(&fs::read(&file)?)?;
        second.preferences.file = Some(file.clone());
        second.open_at_startup(None);
        assert_eq!(second.screen, 2);
        assert!(second.page == Page::Languages && !second.dirty());
        second.perform(Action::Quit);

        let mut p = Project::open(&path)?;
        p.screens.pop();
        p.save()?;
        second.perform(Action::Open(path));
        assert_eq!(second.screen, 0);
        Ok(())
    }

    #[test]
    fn narrow_workspace_shares_one_dock_and_keeps_selection_on_resize() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut project =
            Project::create(&dir.path().join("Camera/Camera.lvglp"), "Camera", 320, 240)?;
        editing::add(&mut project.screens[0].data, &[], "lv_label", 240)?;
        let mut studio = Studio::new();
        studio.project = Some(project);
        let mut h = Harness::with(Setup::new().size(860, 560), studio);
        h.settle();
        h.get(Role::Button, "Label");
        assert!(h.get(Role::Image, "Screen canvas").rect().w > 500.);
        h.click(Role::RadioButton, "Layers");
        h.click(Role::TreeItem, "label_1");
        h.click(Role::RadioButton, "Inspector");
        h.get(Role::ComboBox, "Long mode");
        h.resize(1360, 850);
        h.settle();
        assert!(h.find(Role::RadioGroup, "Design panels").is_none());
        h.get(Role::TreeItem, "label_1");
        h.get(Role::Button, "Label");
        h.get(Role::ComboBox, "Long mode");
        assert_eq!(h.app.selection, Some(vec![0]));
        Ok(())
    }

    #[test]
    fn widget_box_retains_collapsed_groups_after_filtering() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut studio = Studio::new();
        studio.project = Some(Project::create(
            &dir.path().join("ui/Camera.lvglp"),
            "Camera",
            320,
            240,
        )?);
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        h.click(Role::Button, "Display");
        h.settle();
        assert!(h.find(Role::Button, "Label").is_none());
        h.click(Role::TextInput, "Filter widgets");
        h.type_text("label");
        h.settle();
        h.get(Role::Button, "Label");
        h.key(cpui::Key::SelectAll);
        h.key(cpui::Key::Delete);
        h.settle();
        assert!(h.find(Role::Button, "Label").is_none());
        h.click(Role::Button, "Input");
        h.settle();
        h.get(Role::Button, "Slider");
        Ok(())
    }

    #[test]
    fn toolbox_double_click_creates_one_widget_and_reveals_its_layer() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("UI/Camera.lvglp");
        let mut studio = Studio::new();
        studio.project = Some(Project::create(&file, "Camera", 320, 240)?);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        let initial = h.app.current;
        h.double_click(Role::Button, "Label");
        assert_eq!(h.app.current, initial + 1);
        assert_eq!(h.app.selection, Some(vec![0]));
        h.get(Role::TreeItem, "label_1");
        h.click(Role::CheckBox, "Add inside selection");
        h.double_click(Role::Button, "Arc");
        assert_eq!(h.app.current, initial + 2);
        assert_eq!(h.app.selection, Some(vec![0, 0]));
        h.get(Role::TreeItem, "arc_1");
        h.shortcut(Shortcut::command('s'));
        assert_eq!(
            Project::open(&file)?.screens[0].data["widgets"][0]["children"][0]["class"],
            "lv_arc"
        );
        h.shortcut(Shortcut::command('z'));
        assert!(
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["children"].is_null()
        );
        Ok(())
    }

    #[test]
    fn toolbox_drop_uses_the_frontmost_visible_widget_and_local_coordinates() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("UI/Camera.lvglp");
        let mut p = Project::create(&file, "Camera", 320, 240)?;
        let screen = &mut p.screens[0].data;
        screen["widgets"] = json!([
            {"name":"back","widget":"Container","class":"lv_cont","geometry":{"x":70,"y":70,"width":180,"height":110}},
            {"name":"window","widget":"Window","class":"lv_win","header height":24,"geometry":{"x":80,"y":60,"width":150,"height":120},"children":[
                {"name":"button","widget":"Button","class":"lv_btn","geometry":{"x":55,"y":20,"width":60,"height":48}}
            ]},
            {"name":"locked","locked":true,"geometry":{"x":20,"y":20,"width":30,"height":30}},
            {"name":"hidden","hidden":true,"geometry":{"x":0,"y":0,"width":320,"height":240}}
        ]);
        let mut studio = Studio::new();
        studio.project = Some(p);
        studio.selection = Some(vec![0]);
        studio.as_child = true;
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        let source = h.get(Role::Button, "Label").center();
        let viewport = h.get(Role::Image, "Screen canvas").rect();
        let scale = ((viewport.w - 32.) / 320.).min((viewport.h - 32.) / 240.);
        let at = |x: f32, y: f32| {
            (
                viewport.x + viewport.w * 0.5 + (x - 160.) * scale,
                viewport.y + viewport.h * 0.5 + (y - 120.) * scale,
            )
        };
        let outlined = |h: &Harness<Studio>, x, y| {
            let (left, top) = at(x, y);
            let image = h.snapshot();
            let index = (top.floor() as usize + 1) * image.width as usize + left.round() as usize;
            image.pixels[index] & 0x00ff_ffff == 0x44edba
        };
        let revision = h.app.current;
        h.press_at(source);
        h.move_to(at(10., 10.));
        assert!(outlined(&h, 80., 0.));
        h.move_to(at(30., 30.));
        assert!(!outlined(&h, 80., 0.) && !outlined(&h, 35., 20.));
        h.move_to(at(90., 95.));
        assert!(outlined(&h, 120., 60.));
        let target = at(160., 120.);
        h.move_to(target);
        assert!(!outlined(&h, 120., 60.) && outlined(&h, 150., 104.));
        h.move_to(source);
        assert!(!outlined(&h, 150., 104.));
        h.move_to(target);
        assert!(outlined(&h, 150., 104.));
        assert_eq!(h.app.current, revision);
        h.release_at(target);
        assert!(!outlined(&h, 150., 104.));
        assert_eq!(h.app.selection, Some(vec![1, 0, 0]));
        h.get(Role::TreeItem, "label_1");
        h.shortcut(Shortcut::command('s'));
        let saved = Project::open(&file)?;
        let geometry =
            &saved.screens[0].data["widgets"][1]["children"][0]["children"][0]["geometry"];
        assert!((geometry["x"].as_i64().unwrap() - 25).abs() <= 1);
        assert!((geometry["y"].as_i64().unwrap() - 16).abs() <= 1);
        Ok(())
    }

    #[test]
    fn widget_shortcuts_edit_the_selection_and_leave_text_fields_in_charge() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("Camera/Camera.lvglp");
        let mut studio = Studio::new();
        studio.project = Some(Project::create(&path, "Camera", 320, 240)?);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        let widgets = |h: &Harness<Studio>| {
            h.app.project.as_ref().unwrap().screens[0].data["widgets"].clone()
        };
        let source = h.get(Role::Button, "Label").center();
        let revision = h.app.current;
        h.click_at(source);
        assert_eq!(h.app.selected_tool, Some("lv_label"));
        assert_eq!(h.app.current, revision);
        assert!(widgets(&h).as_array().unwrap().is_empty());
        let target = h.get(Role::Image, "Screen canvas").center();
        h.drag_at(source, target);
        let geometry = &widgets(&h)[0]["geometry"];
        assert!((geometry["x"].as_i64().unwrap() - 160).abs() <= 1);
        assert!((geometry["y"].as_i64().unwrap() - 120).abs() <= 1);
        h.shortcut(Shortcut::command('c'));
        h.shortcut(Shortcut::command('v'));
        assert_eq!(widgets(&h)[1]["name"], "label_1_2");
        assert_eq!(h.app.selection.as_deref(), Some(&[1][..]));
        h.click(Role::TextInput, "text");
        h.key(cpui::Key::SelectAll);
        h.shortcut(Shortcut::command('c'));
        assert_eq!(h.app.clipboard.as_ref().unwrap()[0]["name"], "label_1");
        h.key(cpui::Key::Delete);
        h.ctx.input.text.push_str("New caption");
        h.shortcut(Shortcut::command('v'));
        assert_eq!(widgets(&h)[1]["text"], "New caption");
        assert_eq!(widgets(&h).as_array().unwrap().len(), 2);
        h.click(Role::TreeItem, "label_1_2");
        h.key(cpui::Key::Delete);
        assert_eq!(widgets(&h).as_array().unwrap().len(), 1);
        h.shortcut(Shortcut::command('z'));
        assert_eq!(widgets(&h)[1]["text"], "New caption");
        h.click(Role::Button, "Run");
        h.shortcut(Shortcut::command('v'));
        assert_eq!(widgets(&h).as_array().unwrap().len(), 2);
        Ok(())
    }

    #[test]
    fn position_limit_commits_inspector_coordinates_to_sqlite_and_undo() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("limit.sqlite");
        let mut p = Project::create(&path, "limit", 100, 100)?;
        editing::add(&mut p.screens[0].data, &[], "lv_switch", 100)?;
        let mut studio = Studio::new();
        studio.project = Some(p);
        studio.preferences.canvas.limit_position = true;
        studio.record();
        let edit = |studio: &mut Studio, x: i64| {
            studio.project.as_mut().unwrap().screens[0].data["widgets"][0]["geometry"]["x"] =
                x.into();
            studio.record();
        };
        edit(&mut studio, 150);
        studio.project.as_mut().unwrap().save()?;
        assert_eq!(
            Project::open(&path)?.screens[0].data["widgets"][0]["geometry"]["x"],
            30
        );
        studio.undo(false);
        assert_eq!(
            studio.project.as_ref().unwrap().screens[0].data["widgets"][0]["geometry"]["x"],
            0
        );
        studio.preferences.canvas.limit_position = false;
        edit(&mut studio, -30);
        assert_eq!(
            studio.project.as_ref().unwrap().screens[0].data["widgets"][0]["geometry"]["x"],
            -30
        );
        Ok(())
    }

    #[test]
    fn locked_cover_clicks_through_and_can_be_unlocked_in_layers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut project = Project::create(&dir.path().join("cover.sqlite"), "cover", 100, 100)?;
        let screen = &mut project.screens[0].data;
        let behind = editing::add(screen, &[], "lv_label", 100)?;
        let parent = editing::add(screen, &[], "lv_cont", 100)?;
        let cover = editing::add(screen, &parent, "lv_img", 100)?;
        for path in [&behind, &parent, &cover] {
            let g = &mut editing::widget_mut(screen, path).unwrap()["geometry"];
            let origin = if path == &cover { 0 } else { 20 };
            *g = json!({"x":origin,"y":origin,"width":60,"height":60});
        }
        editing::widget_mut(screen, &cover).unwrap()["locked"] = true.into();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.open_layers.insert(parent.clone());
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        let center = h.get(Role::Image, "Screen canvas").center();
        h.click_at(center);
        assert_eq!(h.app.selection, Some(parent.clone()));
        h.drag_at(center, (center.0 + 32., center.1));
        let widgets = &h.app.project.as_ref().unwrap().screens[0].data["widgets"];
        assert!(widgets[1]["geometry"]["x"].as_i64().unwrap() > 20);
        assert_eq!(widgets[1]["children"][0]["geometry"]["x"], 0);
        h.click(Role::TreeItem, "image_1");
        assert_eq!(h.app.selection, Some(cover.clone()));
        h.click(Role::CheckBox, "locked");
        h.click_at(center);
        assert_eq!(h.app.selection, Some(cover));
        h.click(Role::TreeItem, "container_1");
        h.click(Role::CheckBox, "locked");
        h.click_at(center);
        assert_eq!(h.app.selection, Some(behind));
        h.click(Role::CheckBox, "locked");
        h.click_at(center);
        assert_eq!(h.app.selection, None);
        Ok(())
    }

    #[test]
    fn canvas_nudge_can_be_undone_and_leaves_text_input_in_charge() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut p = Project::create(&tmp.path().join("demo.sqlite"), "demo", 320, 240)?;
        editing::add(&mut p.screens[0].data, &[], "lv_label", 240)?;
        p.screens[0].data["widgets"][0]["geometry"] =
            json!({"x":130,"y":100,"width":60,"height":40});
        let mut studio = Studio::new();
        studio.project = Some(p);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        let y = |h: &Harness<Studio>| {
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["geometry"]["y"]
                .as_i64()
                .unwrap()
        };
        let center = h.get(Role::Image, "Screen canvas").center();
        h.click_at(center);
        h.key(cpui::Key::Down);
        assert_eq!(y(&h), 101);
        h.click(Role::TextInput, "text");
        h.key(cpui::Key::Down);
        assert_eq!(y(&h), 101);
        h.click_at(center);
        h.shortcut(Shortcut::command('z'));
        assert_eq!(y(&h), 100);
        Ok(())
    }

    #[test]
    fn layers_context_menu_copies_and_moves_whole_branches_to_the_clicked_target() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("UI/Camera.lvglp");
        let mut project = Project::create(&file, "Camera", 320, 240)?;
        let screen = &mut project.screens[0].data;
        let root = screen["name"].as_str().unwrap().to_owned();
        let source = editing::add(screen, &[], "lv_btn", 240)?;
        editing::add(screen, &source, "lv_label", 240)?;
        let dest = editing::add(screen, &[], "lv_cont", 240)?;
        let original = screen["widgets"].clone();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(dest);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 950), studio);
        let choose = |h: &mut Harness<Studio>, row: &str, command: &str| {
            h.secondary_click(Role::TreeItem, row);
            h.settle();
            h.click(Role::MenuItem, command);
            h.settle();
        };
        choose(&mut h, "button_1", "Copy");
        assert_eq!(h.app.selection, Some(vec![0]));
        choose(&mut h, "container_1", "Paste inside");
        assert_eq!(h.app.selection, Some(vec![1, 0]));
        choose(&mut h, "button_1_2", "Paste as sibling");
        assert_eq!(h.app.selection, Some(vec![1, 1]));
        h.get(Role::TreeItem, "button_1_3");
        choose(&mut h, "button_1", "Cut");
        choose(&mut h, "container_1", "Paste inside");
        assert_eq!(h.app.selection, Some(vec![0, 2]));
        h.shortcut(Shortcut::command('s'));
        let saved = Project::open(&file)?;
        let branches = &saved.screens[0].data["widgets"][0]["children"];
        assert_eq!(branches[0]["children"][0]["name"], "label_1_2");
        assert_eq!(branches[2], original[0]);
        choose(&mut h, "button_1", "Cut");
        choose(&mut h, &root, "Paste to screen");
        assert_eq!(h.app.selection, Some(vec![1]));
        h.shortcut(Shortcut::command('z'));
        h.shortcut(Shortcut::command('z'));
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[0].data,
            saved.screens[0].data
        );
        Ok(())
    }

    #[test]
    fn layer_multiselect_copies_pastes_and_moves_in_visible_order() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut p = Project::create(&tmp.path().join("UI/test.lvglp"), "test", 320, 240)?;
        let screen = &mut p.screens[0].data;
        for name in ["A", "B", "C", "D", "E"] {
            let path = editing::add(screen, &[], "lv_cont", 240)?;
            editing::widget_mut(screen, &path).unwrap()["name"] = name.into();
        }
        let mut studio = Studio::new();
        studio.project = Some(p);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1400, 1000), studio);
        let click = |h: &mut Harness<Studio>, name: &str, shift, ctrl| {
            h.ctx.input.shift = shift;
            h.ctx.input.command = ctrl;
            h.click(Role::TreeItem, name);
            h.ctx.input.shift = false;
            h.ctx.input.command = false;
            h.settle();
        };
        click(&mut h, "A", false, false);
        click(&mut h, "C", true, false);
        click(&mut h, "B", false, true);
        click(&mut h, "D", false, true);
        assert_eq!(
            h.app.layer_selection,
            BTreeSet::from([vec![0], vec![2], vec![3]])
        );
        h.secondary_click(Role::TreeItem, "C");
        h.click(Role::MenuItem, "Copy");
        assert_eq!(h.app.clipboard.as_ref().unwrap().len(), 3);
        h.secondary_click(Role::TreeItem, "E");
        h.click(Role::MenuItem, "Paste inside");
        h.settle();
        let children = |h: &Harness<Studio>| {
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][4]["children"].clone()
        };
        let copies = children(&h);
        assert_eq!(
            [&copies[0]["name"], &copies[1]["name"], &copies[2]["name"]],
            [&json!("A_2"), &json!("C_2"), &json!("D_2")]
        );
        let revision = h.app.current;
        let from = h.get(Role::TreeItem, "C_2").center();
        let to = h.get(Role::TreeItem, "B").center();
        h.drag_at(from, to);
        h.settle();
        assert_eq!(h.app.current, revision + 1);
        assert!(children(&h).as_array().unwrap().is_empty());
        assert_eq!(
            h.app.layer_selection,
            BTreeSet::from([vec![1, 0], vec![1, 1], vec![1, 2]])
        );
        h.shortcut(Shortcut::command('z'));
        assert_eq!(children(&h), copies);
        Ok(())
    }

    #[test]
    fn layer_tree_drag_reparents_reorders_and_saves() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("UI/Camera.lvglp");
        let mut project = Project::create(&file, "Camera", 320, 240)?;
        let screen = &mut project.screens[0].data;
        let root_name = screen["name"].as_str().unwrap().to_owned();
        editing::add(screen, &[], "lv_label", 240)?;
        editing::add(screen, &[], "lv_cont", 240)?;
        let container = screen["widgets"][1]["name"].as_str().unwrap().to_owned();
        screen["widgets"][0]["geometry"]["x"] = 25.into();
        screen["widgets"][1]["geometry"]["x"] = 10.into();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1360, 950), studio);
        let drag = |h: &mut Harness<Studio>, source: &str, target: &str, fraction: f32| {
            h.settle();
            let a = h.get(Role::TreeItem, source).center();
            let b = h.get(Role::TreeItem, target).rect();
            h.drag_at(a, (b.x + b.w / 2., b.y + b.h * fraction));
            h.settle();
        };
        drag(&mut h, "label_1", &container, 0.5);
        assert_eq!(h.app.selection, Some(vec![0, 0]));
        h.shortcut(Shortcut::command('s'));
        let stored = Project::open(&file)?;
        let child = &stored.screens[0].data["widgets"][0]["children"][0];
        assert_eq!(child["name"], "label_1");
        assert_eq!(child["geometry"]["x"], 15);
        drag(&mut h, &container, "label_1", 0.5);
        assert_eq!(h.app.current, 1);
        drag(&mut h, "label_1", &root_name, 0.5);
        assert_eq!(h.app.selection, Some(vec![1]));
        drag(&mut h, "label_1", &container, 0.1);
        assert_eq!(h.app.selection, Some(vec![0]));
        drag(&mut h, "label_1", &container, 0.9);
        assert_eq!(h.app.selection, Some(vec![1]));
        h.shortcut(Shortcut::command('z'));
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["name"],
            "label_1"
        );
        Ok(())
    }

    #[test]
    fn styles_tab_returns_to_edited_row_after_visiting_properties() -> Result<()> {
        for pinned in [true, false] {
            let dir = tempfile::tempdir()?;
            let mut project = Project::create(
                &dir.path().join(format!("scroll-{pinned}.lvglp")),
                "scroll",
                320,
                240,
            )?;
            let selection = editing::add(&mut project.screens[0].data, &[], "lv_slider", 240)?;
            let mut studio = Studio::new();
            studio.project = Some(project);
            studio.selection = Some(selection);
            studio.show_styles = true;
            studio.preferences.pin_styles_header = pinned;
            let mut h = Harness::with(Setup::new().size(1400, 900), studio);
            h.click(Role::Button, "Mix");
            h.settle();
            let point = h.get(Role::Button, "Set radius").center();
            let before = h.get(Role::Button, "Set transform_height").rect().y;
            h.scroll_at(point, 0., 100.);
            h.settle();
            let y = h.get(Role::Button, "Set transform_height").rect().y;
            assert!(y < before - 20.);
            h.click(Role::Button, "Set transform_height");
            h.settle();
            let y = h.get(Role::Button, "Reset transform_height").rect().y;
            if pinned {
                h.click(Role::RadioButton, "Properties");
            } else {
                h.app.show_styles = false;
            }
            h.settle();
            h.click(Role::RadioButton, "Styles");
            h.settle();
            let after = h.get(Role::Button, "Reset transform_height").rect().y;
            assert!((after - y).abs() < 2., "pinned={pinned}: {y} -> {after}");
        }
        Ok(())
    }

    #[test]
    fn inspector_headers_follow_their_own_scroll_preference() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut project = Project::create(&tmp.path().join("UI/Test.lvglp"), "Test", 320, 240)?;
        let selection = editing::add(&mut project.screens[0].data, &[], "lv_slider", 240)?;
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(selection);
        let mut h = Harness::with(Setup::new().size(1400, 780), studio);
        for (styles, pinned) in [(false, true), (true, false), (true, true), (false, false)] {
            h.app.show_styles = styles;
            h.app.preferences.pin_properties_header = if styles { !pinned } else { pinned };
            h.app.preferences.pin_styles_header = !h.app.preferences.pin_properties_header;
            h.settle();
            let (role, label) = if styles {
                (Role::ComboBox, "Style state")
            } else {
                (Role::RadioButton, "Properties")
            };
            let at = h.get(role, label).rect();
            h.scroll_at((at.x + 10., at.y + at.h + 65.), 0., 300.);
            h.settle();
            assert_eq!(
                h.find(role, label)
                    .is_some_and(|item| (item.rect().y - at.y).abs() < 1.),
                pinned,
                "styles={styles}"
            );
        }
        Ok(())
    }

    #[test]
    fn selecting_a_widget_starts_on_its_main_default_style() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut project = Project::create(&dir.path().join("demo.lvglp"), "demo", 320, 240)?;
        let screen = &mut project.screens[0].data;
        let slider = editing::add(screen, &[], "lv_slider", 240)?;
        let label = editing::add(screen, &[], "lv_label", 240)?;
        screen["widgets"][1]["styles"]
            .as_array_mut()
            .unwrap()
            .reverse();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(slider);
        studio.show_styles = true;
        let mut h = Harness::with(Setup::new().size(1400, 1000), studio);
        h.click(Role::ComboBox, "Style part");
        h.click(Role::ListBoxOption, "SLIDER_PART_KNOB");
        h.click(Role::ComboBox, "Style state");
        h.click(Role::ListBoxOption, "LV_STATE_DISABLED");
        h.settle();
        assert_eq!(
            h.get(Role::ComboBox, "Style state").node.value(),
            Some("LV_STATE_DISABLED")
        );
        h.app.selection = Some(label);
        h.settle();
        assert_eq!(
            h.get(Role::ComboBox, "Style state").node.value(),
            Some("LV_STATE_DEFAULT")
        );
        Ok(())
    }

    #[test]
    fn wheel_size_edits_can_be_saved_and_undone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("wheel.sqlite");
        let mut project = Project::create(&path, "wheel", 320, 240)?;
        let selected = editing::add(&mut project.screens[0].data, &[], "lv_label", 240)?;
        let initial = json!({"x":10,"y":20,"width":80,"height":40});
        project.screens[0].data["widgets"][0]["geometry"] = initial.clone();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(selected);
        studio.preferences.canvas.wheel_resize_selected = true;
        studio.record();
        let mut h = Harness::with(Setup::new().size(1400, 1000), studio);
        let at = h.get(Role::Image, "Screen canvas").center();
        h.scroll_at(at, 0., -100.);
        let resized =
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["geometry"].clone();
        assert!(resized["width"].as_i64().unwrap() > 80);
        h.shortcut(Shortcut::command('s'));
        assert_eq!(
            Project::open(&path)?.screens[0].data["widgets"][0]["geometry"],
            resized
        );
        h.shortcut(Shortcut::command('z'));
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["geometry"],
            initial
        );
        Ok(())
    }

    #[test]
    fn restore_defaults_affects_only_the_active_tab_and_is_undoable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("reset.sqlite");
        let mut project = Project::create(&path, "reset", 320, 240)?;
        let screen = &mut project.screens[0].data;
        let selected = editing::add(screen, &[], "lv_switch", 240)?;
        editing::add(screen, &selected, "lv_label", 240)?;
        let w = editing::widget_mut(screen, &selected).unwrap();
        let defaults = w["styles"].clone();
        w["state"] = true.into();
        w["geometry"] = json!({"x":13,"y":42,"width":140,"height":70});
        w["styles"][1]["Shadow"] = json!({"shadow_width":7});
        let original = w.clone();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(selected.clone());
        studio.record();
        let mut h = Harness::with(Setup::new().size(1400, 1000), studio);
        h.click(Role::Button, "Restore defaults");
        h.settle();
        let w = &h.app.project.as_ref().unwrap().screens[0].data["widgets"][0];
        assert_eq!(w["state"], false);
        assert_eq!(w["geometry"], json!({"x":13,"y":42,"width":70,"height":35}));
        for key in ["name", "children", "styles"] {
            assert_eq!(w[key], original[key]);
        }
        let revision = h.app.serial;
        h.click(Role::Button, "Restore defaults");
        assert_eq!(h.app.serial, revision);
        h.shortcut(Shortcut::command('z'));
        h.app.selection = Some(selected);
        h.settle();
        h.click(Role::RadioButton, "Styles");
        h.settle();
        h.click(Role::Button, "Restore defaults");
        h.shortcut(Shortcut::command('s'));
        let mut expected = original.clone();
        expected["styles"] = defaults;
        assert_eq!(
            Project::open(&path)?.screens[0].data["widgets"][0],
            expected
        );
        h.shortcut(Shortcut::command('z'));
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0],
            original
        );
        Ok(())
    }

    #[test]
    fn switch_style_tab_follows_the_property_and_allows_explicit_preview() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut project = Project::create(&dir.path().join("demo.lvglp"), "demo", 320, 240)?;
        let path = editing::add(&mut project.screens[0].data, &[], "lv_switch", 240)?;
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(path);
        let mut h = Harness::with(Setup::new().size(1400, 1100), studio);
        for (checked, expected) in [(true, "LV_STATE_CHECKED"), (false, "LV_STATE_DEFAULT")] {
            h.click(Role::CheckBox, "state");
            h.click(Role::RadioButton, "Styles");
            h.settle();
            assert_eq!(
                h.get(Role::ComboBox, "Style state").node.value(),
                Some(expected)
            );
            assert_eq!(h.app.active_style_preview(), Some((0, u64::from(checked))));
            h.click(Role::ComboBox, "Style state");
            h.click(
                Role::ListBoxOption,
                if checked {
                    "LV_STATE_DEFAULT"
                } else {
                    "LV_STATE_CHECKED"
                },
            );
            h.settle();
            assert_eq!(h.app.active_style_preview(), Some((0, u64::from(!checked))));
            assert_eq!(
                h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["state"],
                checked
            );
            h.click(Role::RadioButton, "Properties");
            h.settle();
        }
        Ok(())
    }

    #[test]
    fn inspector_state_changes_canvas_pixels_without_changing_widget_state() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut project = Project::create(&dir.path().join("demo.lvglp"), "demo", 160, 120)?;
        let screen = &mut project.screens[0].data;
        let path = editing::add(screen, &[], "lv_slider", 120)?;
        let w = editing::widget_mut(screen, &path).unwrap();
        w["geometry"] = json!({"x":20,"y":30,"width":100,"height":20});
        w["value"] = 75.into();
        let disabled = w["styles"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|s| s["part"] == 1 && s["state"] == 6)
            .unwrap();
        disabled["Background"] = json!({"bg_color":"0xf30957","bg_opa":255});
        let original = screen.clone();
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(path);
        studio.show_styles = true;
        let mut h = Harness::with(Setup::new().size(1400, 1000), studio);
        let colored = |h: &Harness<Studio>| {
            h.snapshot()
                .pixels
                .iter()
                .filter(|p| **p & 0xffffff == 0xf30957)
                .count()
        };
        assert_eq!(colored(&h), 0);
        h.click(Role::ComboBox, "Style part");
        h.click(Role::ListBoxOption, "SLIDER_PART_INDIC");
        h.click(Role::ComboBox, "Style state");
        h.click(Role::ListBoxOption, "LV_STATE_DISABLED");
        h.settle();
        assert!(colored(&h) > 50);
        h.click(Role::RadioButton, "Properties");
        h.settle();
        assert_eq!(colored(&h), 0);
        assert_eq!(h.app.project.as_ref().unwrap().screens[0].data, original);
        Ok(())
    }

    #[test]
    fn style_list_edits_only_the_selected_part_and_state() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("UI/Camera.lvglp");
        let mut p = Project::create(&path, "Camera", 320, 240)?;
        let screen = &mut p.screens[0].data;
        let selection = editing::add(screen, &[], "lv_bar", 240)?;
        let data = &mut screen["widgets"][0]["styles"];
        data[7]["Background"]["bg_grad_dir"] = 2.into();
        data[7]["Vendor"] = json!({"keep": 42});
        let original = data.clone();
        p.save()?;
        let mut studio = Studio::new();
        studio.project = Some(p);
        studio.selection = Some(selection);
        studio.show_styles = true;
        studio.record();
        studio.saved = Some(studio.serial);
        let mut h = Harness::with(Setup::new().size(1400, 1400), studio);
        for (field, choice) in [
            ("Style part", "BAR_PART_INDIC"),
            ("Style state", "LV_STATE_CHECKED"),
        ] {
            h.click(Role::ComboBox, field);
            h.settle();
            h.click(Role::ListBoxOption, choice);
            h.settle();
        }
        assert!(!h.app.dirty());
        h.click(Role::Button, "Background");
        h.settle();
        h.click(Role::Button, "Set bg_grad_dir");
        h.settle();
        assert_eq!(
            h.get(Role::ComboBox, "bg_grad_dir").node.value(),
            Some("Horizontal")
        );
        h.click(Role::ComboBox, "bg_grad_dir");
        h.settle();
        h.click(Role::ListBoxOption, "Vertical");
        h.settle();
        h.shortcut(Shortcut::command('s'));
        let mut expected = original.clone();
        expected[8]["Background"]["bg_grad_dir"] = 1.into();
        assert_eq!(
            Project::open(&path)?.screens[0].data["widgets"][0]["styles"],
            expected
        );
        h.click(Role::Button, "Reset bg_grad_dir");
        h.settle();
        h.shortcut(Shortcut::command('s'));
        assert_eq!(
            Project::open(&path)?.screens[0].data["widgets"][0]["styles"],
            original
        );
        Ok(())
    }

    #[test]
    fn legacy_checkbox_can_style_the_bullet_without_changing_it_on_selection() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("UI/Camera.lvglp");
        let mut project = Project::create(&path, "Camera", 320, 240)?;
        let selection = editing::add(&mut project.screens[0].data, &[], "lv_checkbox", 240)?;
        let styles = project.screens[0].data["widgets"][0]["styles"]
            .as_array_mut()
            .unwrap();
        styles.retain(|s| s["part"] == 0);
        let original = styles.clone();
        project.save()?;
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(selection);
        studio.show_styles = true;
        studio.record();
        studio.saved = Some(studio.serial);
        let mut h = Harness::with(Setup::new().size(1400, 1400), studio);
        h.click(Role::ComboBox, "Style part");
        h.settle();
        h.click(Role::ListBoxOption, "CHECKBOX_PART_BULLET");
        h.settle();
        assert!(!h.app.dirty());
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["styles"],
            Value::Array(original)
        );
        h.click(Role::Button, "Background");
        h.settle();
        h.click(Role::Button, "Set bg_color");
        h.settle();
        h.shortcut(Shortcut::command('s'));
        let saved = Project::open(&path)?;
        assert_eq!(
            saved.screens[0].data["widgets"][0]["styles"][7]["Background"]["bg_color"],
            "0xffffff"
        );
        Ok(())
    }

    #[test]
    fn label_dropdowns_use_project_font_slots_and_save_the_selected_values() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("Camera/Camera.lvglp");
        let mut project = Project::create(&path, "Camera", 320, 240)?;
        project.language.as_mut().unwrap()["max font type"] = 3.into();
        let screen = &mut project.screens[0].data;
        let selection = sportcam_builder::editing::add(screen, &[], "lv_label", 240)?;
        screen["widgets"][0]["font type"] = "Font_Type8".into();
        project.save()?;

        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.selection = Some(selection);
        studio.record();
        studio.saved = Some(studio.serial);
        let mut h = Harness::with(Setup::new().size(1400, 1200), studio);
        h.settle();
        assert_eq!(
            h.get(Role::ComboBox, "Font Type").node.value(),
            Some("Font_Type8")
        );
        assert!(!h.app.dirty());
        for (field, choices, pick) in [
            (
                "Font Type",
                &["Font_Type0", "Font_Type1", "Font_Type2", "Font_Type8"][..],
                "Font_Type2",
            ),
            ("Align", &["Left", "Center", "Right", "Auto"][..], "Center"),
            (
                "Long mode",
                &["Expand", "Break", "Dot", "Roll", "Roll Circularly", "Crop"][..],
                "Roll Circularly",
            ),
        ] {
            h.click(Role::ComboBox, field);
            h.settle();
            let options = h.all(Role::ListBoxOption);
            assert_eq!(
                options
                    .iter()
                    .map(|o| o.name().unwrap())
                    .collect::<Vec<_>>(),
                choices
            );
            h.click(Role::ListBoxOption, pick);
            h.settle();
            assert_eq!(h.get(Role::ComboBox, field).node.value(), Some(pick));
        }
        h.click(Role::Button, "Undo");
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[0].data["widgets"][0]["long mode"],
            "Expand"
        );
        h.click(Role::Button, "Redo");
        h.shortcut(Shortcut::command('s'));
        assert!(!h.app.dirty());
        let reopened = Project::open(&path)?;
        let label = &reopened.screens[0].data["widgets"][0];
        assert_eq!(label["align"], "Center");
        assert_eq!(label["font type"], "Font_Type2");
        assert_eq!(label["long mode"], "Roll Circularly");
        Ok(())
    }

    #[test]
    fn example_dialog_creates_editable_pages_and_undoes_resource_registration() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut studio = Studio::new();
        let path = tmp.path().join("Camera.sqlite");
        studio.project = Some(Project::create_with_options(
            &path,
            "Camera",
            320,
            240,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                color_depth: 16,
                ..Default::default()
            },
        )?);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1440, 1050), studio);
        h.click(Role::Button, "Add screen");
        h.click(Role::RadioButton, "Create from official example");
        h.get(Role::ComboBox, "Official example");
        h.click(Role::TextInput, "Screen name");
        h.type_text("Frames");
        h.click(Role::Button, "Add screen");
        h.settle();
        assert!(h.app.new_screen.is_none());
        assert_eq!(h.app.screen, 1);
        assert_eq!(
            h.app.project.as_ref().unwrap().screens[1].data["widgets"][0]["frames"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        h.app.undo(false);
        let project = h.app.project.as_ref().unwrap();
        assert_eq!(project.screens.len(), 1);
        assert_eq!(project.manifest["images"], json!([]));
        h.app.undo(true);
        h.app
            .new_page("Frames2", Some(OfficialExample::Animation))?;
        assert!(
            h.app
                .new_page("Frames", Some(OfficialExample::Lottie))
                .is_err()
        );
        h.app.new_page("Approve", Some(OfficialExample::Lottie))?;
        h.app.new_page("Styled", Some(OfficialExample::Span))?;
        h.app.new_page("Blank", None)?;
        let project = h.app.project.as_mut().unwrap();
        assert_eq!(project.screens[5].data["widgets"], json!([]));
        assert_eq!(project.manifest["images"].as_array().unwrap().len(), 3);
        project.screens[4].data["widgets"][0]["spans"][0]["text"] = "Edited ".into();
        project.save()?;
        let mut reopened = Project::open(&path)?;
        let copy = tmp.path().join("native");
        fs::create_dir(&copy)?;
        let native = copy.join("Copy.lvglp");
        reopened.save_as(&native)?;
        let reopened = Project::open(&native)?;
        assert_eq!(
            reopened.screens[4].data["widgets"][0]["spans"][0]["text"],
            "Edited "
        );
        let out = tmp.path().join("export");
        export::export(&reopened, &out)?;
        for (i, needle) in [
            (1, "lv_animimg_set_src"),
            (3, "lv_lottie_set_src_data"),
            (4, "LV_TEXT_DECOR_STRIKETHROUGH"),
            (4, "Edited "),
            (4, "LV_SPAN_OVERFLOW_ELLIPSIS"),
        ] {
            assert!(
                fs::read_to_string(out.join(format!("ui/screens/screen_{i}.c")))?.contains(needle)
            );
        }
        Ok(())
    }

    #[test]
    fn find_and_insert_the_table_example_by_its_lvgl_name() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut studio = Studio::new();
        studio.project = Some(Project::create_with_options(
            &dir.path().join("Camera.sqlite"),
            "Camera",
            320,
            240,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                color_depth: 16,
                ..Default::default()
            },
        )?);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1440, 1050), studio);
        h.click(Role::Button, "Add screen");
        h.click(Role::RadioButton, "Create from official example");
        h.click(Role::ComboBox, "Official example");
        h.type_text("lv_table");
        h.settle();
        h.click(Role::ListBoxOption, "Table · lv_table");
        h.click(Role::TextInput, "Screen name");
        h.type_text("TableDemo");
        h.click(Role::Button, "Add screen");
        h.settle();
        let p = h.app.project.as_ref().unwrap();
        assert_eq!(
            p.screens[1].data["widgets"][0]["cells"][4]["text"],
            "last row"
        );
        Ok(())
    }

    #[test]
    fn official_page_templates_require_a_modern_project() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut studio = Studio::new();
        studio.project = Some(Project::create(
            &tmp.path().join("Old.lvglp"),
            "Old",
            320,
            240,
        )?);
        let mut h = Harness::with(Setup::new().size(1440, 1050), studio);
        h.click(Role::Button, "Add screen");
        assert!(
            h.find(Role::RadioButton, "Create from official example")
                .is_none()
        );
        assert!(
            h.app
                .new_page("OldExample", Some(OfficialExample::Animation))
                .is_err()
        );
        assert_eq!(h.app.project.as_ref().unwrap().screens.len(), 1);
        h.app.new_page("Blank", None)?;
        Ok(())
    }

    #[test]
    fn media_widgets_edit_and_embed_lottie_through_the_inspector() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("Camera.sqlite");
        let mut project = Project::create_with_options(
            &path,
            "Camera",
            160,
            100,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                color_depth: 16,
                ..Default::default()
            },
        )?;
        let image = temp.path().join("frame.png");
        image::RgbaImage::new(2, 2).save(&image)?;
        let filename = project.import_resource(&image, "images")?;
        project.manifest["images"] =
            json!([{"name":"first","filename":filename},{"name":"second","filename":filename}]);
        let mut studio = Studio::new();
        studio.project = Some(project);
        studio.record();
        let mut h = Harness::with(Setup::new().size(1440, 1200), studio);
        h.double_click(Role::Button, "Animation Image");
        h.click(Role::Button, "Add frame");
        h.click(Role::ComboBox, "Image");
        h.settle();
        h.click(Role::ListBoxOption, "second");
        h.click(Role::Button, "Add frame");
        h.click(Role::Button, "Move down 1");
        h.click(Role::CheckBox, "Auto width and height from image");
        h.double_click(Role::Button, "Span");
        h.click(Role::Button, "Add text run");
        h.double_click(Role::Button, "Lottie");
        let data = r#"{"v":"5.7","w":16,"h":16,"fr":24,"ip":0,"op":24,"layers":[]}"#;
        let file = temp.path().join("logo.json");
        fs::write(&file, data)?;
        let (id, _) = h
            .click(Role::Button, "Import Lottie JSON…")
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, vec![file.clone()]));
        h.frame();
        h.shortcut(Shortcut::command('s'));
        fs::remove_file(file)?;
        let mut loaded = Project::open(&path)?;
        let widgets = &loaded.screens[0].data["widgets"];
        assert_eq!(widgets[0]["frames"], json!(["first", "second"]));
        assert_eq!(widgets[0]["fit image size"], true);
        assert_eq!(widgets[0]["geometry"]["width"], 2);
        assert_eq!(widgets[0]["geometry"]["height"], 2);
        assert_eq!(widgets[1]["spans"].as_array().unwrap().len(), 2);
        assert_eq!(widgets[2]["animation json"], data);
        let directory = temp.path().join("copy/Camera.lvglp");
        loaded.save_as(&directory)?;
        let loaded = Project::open(&directory)?;
        assert_eq!(loaded.screens[0].data["widgets"][2]["animation json"], data);
        let out = temp.path().join("export");
        export::export(&loaded, &out)?;
        let c = fs::read_to_string(out.join("ui/screens/screen_0.c"))?;
        for api in [
            "lv_animimg_start",
            "lv_lottie_set_src_data",
            "lv_spangroup_add_span",
        ] {
            assert!(c.contains(api));
        }
        Ok(())
    }
    #[test]
    fn cpui_pickers_create_edit_and_convert_sqlite_projects() {
        let temp = tempfile::tempdir().unwrap();
        let mut studio = Studio::new();
        studio.preferences = Preferences {
            file: Some(temp.path().join("preferences.json")),
            ..Default::default()
        };
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        h.click(Role::Button, "Create project…");
        h.click(Role::RadioButton, "LVGL 9.6");
        let (id, _) = h
            .click(Role::Button, "Choose parent folder…")
            .file_dialog
            .unwrap();
        h.ctx.input.file_dialog = Some((id, vec![temp.path().to_owned()]));
        h.frame();
        let original = temp.path().join("CameraUI.sqlite");
        assert_eq!(
            Project::open(&original).unwrap().lvgl_version().unwrap(),
            LvglVersion::V9_6
        );
        assert!(h.find(Role::Button, "Color picker").is_none());
        h.get(Role::Button, "Scale");
        h.double_click(Role::Button, "Label");
        h.shortcut(Shortcut::command('s'));
        assert_eq!(
            Project::open(&original).unwrap().screens[0].data["widgets"][0]["class"],
            "lv_label"
        );
        assert!(h.find(Role::Dialog, "New project").is_none());
        h.click(Role::Button, "Save as…");
        let (id, picker) = h
            .click(Role::Button, "Directory project (.lvglp)")
            .file_dialog
            .unwrap();
        assert_eq!(picker.file_name.as_deref(), Some("CameraUI-copy.lvglp"));
        let copy = temp.path().join("copy/CameraUI.lvglp");
        h.ctx.input.file_dialog = Some((id, vec![copy.with_extension("")]));
        h.frame();
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest_path,
            copy.canonicalize().unwrap()
        );
        h.shortcut(Shortcut::command('s').shift());
        h.click(Role::Button, "Cancel");
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest_path,
            copy.canonicalize().unwrap()
        );
        h.shortcut(Shortcut::command('s').shift());
        let (id, picker) = h
            .click(Role::Button, "SQLite single file (.sqlite)")
            .file_dialog
            .unwrap();
        assert_eq!(picker.file_name.as_deref(), Some("CameraUI-copy.sqlite"));
        let database = temp.path().join("portable.sqlite");
        h.ctx.input.file_dialog = Some((id, vec![database.with_extension("")]));
        h.frame();
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest_path,
            database.canonicalize().unwrap()
        );
        assert_eq!(&fs::read(&database).unwrap()[..16], b"SQLite format 3\0");
        assert_eq!(
            Project::open(&database).unwrap().screens[0].data["widgets"][0]["class"],
            "lv_label"
        );
        assert_eq!(
            Project::open(&database).unwrap().lvgl_version().unwrap(),
            LvglVersion::V9_6
        );
        let (id, _) = h.shortcut(Shortcut::command('o')).file_dialog.unwrap();
        h.ctx.input.file_dialog = Some((id, vec![original.clone()]));
        h.frame();
        assert_eq!(
            h.app.project.as_ref().unwrap().manifest_path,
            original.canonicalize().unwrap()
        );
        assert!(!h.app.dirty());
    }

    #[test]
    fn uiflow_exports_to_one_folder() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut studio = Studio::new();
        studio.project = Some(Project::create_with_options(
            &temp.path().join("Camera.sqlite"),
            "Camera",
            720,
            540,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                color_depth: 32,
                ..Default::default()
            },
        )?);
        let screen = &mut studio.project.as_mut().unwrap().screens[0].data;
        editing::add(screen, &[], "lv_label", 240)?;
        screen["widgets"][0]["styles"] = json!([
            {"part":0, "state":0, "Text":{"text_color":"0x123456"},
             "Mix":{"transform_zoom":320}, "Patter":{"pattern_recolor":"0x123456","pattern_recolor_opa":127}},
            {"part":0, "state":5, "Text":{"text_color":"0xabcdef"}}
        ]);
        let mut h = Harness::with(Setup::new().size(1360, 850), studio);
        h.click(Role::Button, "Export C…");
        let (id, _) = h.click(Role::MenuItem, "Export as LVGL_SPORTCAM…").file_dialog.unwrap();
        let out = temp.path().join("output");
        h.ctx.input.file_dialog = Some((id, vec![out.clone()]));
        h.frame();
        assert!(
            out.join("LVGL_SPORTCAM/UIFlowLVGL/UIFlowLVGL.c").is_file(),
            "{}",
            h.app.status
        );
        let camera = out.join("LVGL_SPORTCAM");
        let project = h.app.project.as_ref().unwrap();
        let page = project.screens[0].data["name"].as_str().unwrap();
        let folder = camera.join("UIFlowLVGL").join(page);
        assert!(!folder.join("builder_widgets.inc").exists());
        let source = std::fs::read_to_string(folder.join(format!("{page}.c")))?;
        assert!(source.contains("static void init_styles(void)"));
        assert!(source.contains("static lv_style_t "));
        assert!(source.contains("lv_style_set_text_color("));
        for prop in [
            "TRANSFORM_SCALE_X",
            "TRANSFORM_SCALE_Y",
            "BG_IMAGE_RECOLOR",
            "BG_IMAGE_RECOLOR_OPA",
        ] {
            assert!(source.contains(&format!("LV_STYLE_{prop},")), "{prop}");
        }
        assert!(source.contains("lv_obj_add_style(") && source.contains("LV_STATE_PRESSED"));
        let constructor = source
            .split_once(&format!("lv_obj_t *{page}_create(void)"))
            .unwrap()
            .1;
        assert!(
            constructor.contains("init_styles();")
                && constructor.contains("lv_plugin_scr_create()")
        );
        assert!(source.contains("lv_obj_t *builder_screen_0("));
        assert!(
            std::fs::read_to_string(folder.join(format!("{page}.h")))?
                .contains(&format!("{page}_create(void)"))
        );
        for file in [
            "Resource/Plugin/lvgl_plugin.h",
            "Resource/Plugin/lv_plugin_common.c",
            "Resource/Plugin/lv_plugin_menu.c",
            "Resource/Plugin/lv_ui_scale.c",
            "Resource/Images/images.c",
            "Resource/Fonts/fonts.c",
            "Resource/Languages/languages.c",
            "builder_ui.h",
        ] {
            assert!(camera.join(file).is_file(), "{file}");
        }
        let layout = std::fs::read_to_string(camera.join("Resource/Plugin/lv_ui_layout.h"))?;
        assert!(
            layout
                .lines()
                .any(|line| line == "#define LV_UI_DESIGN_WIDTH 720")
        );
        assert!(
            layout
                .lines()
                .any(|line| line == "#define LV_UI_DESIGN_HEIGHT 540")
        );
        let callback = folder.join(format!("{page}EventCallback.c"));
        std::fs::write(&callback, "/* application callback */")?;
        export::uiflow::export(project, &camera)?;
        assert_eq!(
            std::fs::read_to_string(callback)?,
            "/* application callback */"
        );
        assert!(!camera.join("LVGL_SPORTCAM").exists());
        assert!(!out.join("ui").exists() && !out.join("firmware").exists());
        Ok(())
    }

    #[test]
    fn project_dialogs_cancel_without_replacing_the_loaded_project() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("camera").join("Camera.lvglp");
        let mut studio = Studio::new();
        studio.project = Some(Project::create(&path, "Camera", 320, 240).unwrap());
        studio.record();
        studio.saved = Some(studio.serial);
        let mut harness = Harness::with(Setup::new().size(1360, 850), studio);
        harness.shortcut(Shortcut::command('n'));
        harness.frame();
        assert!(harness.find(Role::Dialog, "New project").is_some());
        harness.key(cpui::Key::Escape);
        harness.frame();
        assert!(!harness.app.new_dialog);
        let screen = &mut harness.app.project.as_mut().unwrap().screens[0].data;
        screen["event callback"] = "Capture".into();
        harness.app.record();
        assert!(!harness.app.close_requested(cpui::Window::MAIN));
        harness.frame();
        harness.frame();
        harness.click(Role::Button, "Cancel");
        assert!(harness.app.pending.is_none());
        assert!(harness.app.dirty());
        harness.shortcut(Shortcut::command('s'));
        assert!(!harness.app.dirty());
        assert_eq!(
            Project::open(&path).unwrap().screens[0].data["event callback"],
            "Capture"
        );
        assert!(harness.app.close_requested(cpui::Window::MAIN));
    }
}

//! Lossless editing of native LVGLBuilder and SQLite projects.
mod sqlite;
use crate::publish::{self, Pending, commit};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    ffi::OsStr,
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use tempfile::TempPath;

#[derive(Clone, Debug)]
pub struct Screen {
    /// The spelling and separators recorded in the manifest.
    pub path: String,
    pub data: Value,
}

pub const DEFAULT_SCREEN_COLOR: &str = "0xffffff";

pub fn default_screen_color(display: &Value) -> Result<String> {
    let Some(value) = display.get("default screen color") else {
        return Ok(DEFAULT_SCREEN_COLOR.to_owned());
    };
    let raw = value
        .as_str()
        .context("Expected an RGB default screen color")?;
    let hex = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix('#'))
        .unwrap_or(raw);
    ensure!(
        hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid default screen color: {raw}"
    );
    Ok(format!("0x{}", hex.to_ascii_lowercase()))
}

impl Screen {
    pub fn blank(path: String, name: &str, display: &Value) -> Result<Self> {
        Ok(Self {
            path,
            data: json!({"event callback":"","name":name,"screen color":default_screen_color(display)?,"widgets":[]}),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LvglVersion {
    #[default]
    V7,
    V9_6,
}

impl LvglVersion {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "7" => Ok(Self::V7),
            "9.6" => Ok(Self::V9_6),
            _ => bail!("Unsupported LVGL version {s:?}. Choose 7 or 9.6."),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::V7 => "7",
            Self::V9_6 => "9.6",
        }
    }

    fn from_manifest(manifest: &Value) -> Result<Self> {
        match manifest["project"].get("lvgl version") {
            None => Ok(Self::V7),
            Some(v) => Self::parse(v.as_str().context("Invalid LVGL version")?),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct NewProjectOptions<'a> {
    pub lvgl_version: LvglVersion,
    pub screen_name: &'a str,
    pub color_depth: u32,
    pub max_font_types: usize,
    /// A palette table returned by `palette::parse_palette` for 8-bit displays.
    pub palette: Option<&'a Value>,
}

impl Default for NewProjectOptions<'_> {
    fn default() -> Self {
        Self {
            lvgl_version: LvglVersion::V7,
            screen_name: "Screen_1",
            color_depth: 8,
            max_font_types: 5,
            palette: None,
        }
    }
}

#[derive(Clone, Debug)]
struct Original {
    value: Value,
    bytes: Vec<u8>,
}

#[derive(Debug)]
pub struct Project {
    pub manifest_path: PathBuf,
    pub manifest: Value,
    pub screens: Vec<Screen>,
    pub language: Option<Value>,
    database: Option<sqlite::Database>,
    root: PathBuf,
    manifest_file: PathBuf,
    originals: BTreeMap<PathBuf, Original>,
    imports: BTreeMap<PathBuf, TempPath>,
}

pub(crate) fn normal_relative(name: &str) -> Result<PathBuf> {
    let name = name.replace('\\', "/");
    ensure!(!name.starts_with('/'), "absolute project path: {name}");
    let mut result = PathBuf::new();
    for part in name.split('/').filter(|s| !s.is_empty() && *s != ".") {
        ensure!(
            part != ".."
                && !part.ends_with([' ', '.'])
                && !part.contains(|c: char| c.is_control() || "<>:\"|?*".contains(c)),
            "invalid project path: {name}"
        );
        let stem = part.split('.').next().unwrap().to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix)
                    .is_some_and(|n| n.len() == 1 && "123456789".contains(n))
            });
        ensure!(!device, "reserved device name in {name}");
        result.push(part);
    }
    ensure!(!result.as_os_str().is_empty(), "empty project path");
    Ok(result)
}

fn path_text(path: &Path) -> Result<&str> {
    path.to_str().context("project paths must be UTF-8")
}

fn extension_is(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
}

pub(crate) fn entry_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| path.display().to_string()),
    }
}

pub(crate) fn file_type(path: &Path) -> Result<fs::FileType> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "reparse point in project: {}",
            path.display()
        );
    }
    ensure!(
        !metadata.file_type().is_symlink(),
        "symbolic link in project: {}",
        path.display()
    );
    Ok(metadata.file_type())
}

/// Return the actual disk spelling where components exist. Never follow symlinks
/// from inside a project. Windows projects may contain backslashes and changed case.
fn resolve(root: &Path, name: &str) -> Result<PathBuf> {
    let mut parent = root.to_owned();
    for component in normal_relative(name)?.iter() {
        let mut next = parent.join(component);
        if !entry_exists(&next)? && parent.is_dir() {
            let wanted = path_text(Path::new(component))?;
            let mut matching = None;
            for item in fs::read_dir(&parent)? {
                let item = item?;
                if item
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(wanted))
                {
                    ensure!(matching.is_none(), "ambiguous file name: {name}");
                    matching = Some(item.path());
                }
            }
            if let Some(path) = matching {
                next = path;
            }
        }
        if entry_exists(&next)? {
            file_type(&next)?;
            #[cfg(windows)]
            {
                next = next.canonicalize()?;
            }
        }
        parent = next;
    }
    Ok(parent)
}

fn read_document(path: &Path) -> Result<Original> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    let value: Value =
        serde_json::from_slice(data).with_context(|| format!("parse JSON {}", path.display()))?;
    ensure!(
        value.is_object(),
        "expected a JSON object in {}",
        path.display()
    );
    Ok(Original { value, bytes })
}

fn json_bytes(value: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn screen_names(manifest: &Value) -> Result<Vec<&str>> {
    manifest["screens"]
        .as_array()
        .context("screens must be an array")?
        .iter()
        .map(|entry| entry.as_str().context("screen reference must be a string"))
        .collect()
}

fn language_name(manifest: &Value) -> Result<Option<&str>> {
    match manifest.get("language table") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let name = value
                .as_str()
                .context("language table must be a filename")?;
            Ok((!name.is_empty()).then_some(name))
        }
    }
}

// Native Save As can point to outside images/fonts either by drive path or by
// ../. Only declared, typed, read-only asset sources use this path parser.
fn external_asset(name: &str) -> Result<Option<PathBuf>> {
    let normalized = name.replace('\\', "/");
    let normalized = normalized.strip_prefix("//?/").unwrap_or(&normalized);
    ensure!(
        !normalized.starts_with("//"),
        "network asset path is unsupported: {name}"
    );
    let bytes = normalized.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":/";
    let absolute = if drive {
        Some(&normalized[3..])
    } else {
        normalized.strip_prefix('/')
    };
    if let Some(tail) = absolute {
        normal_relative(tail)?;
        return Ok(Some(PathBuf::from(normalized)));
    }
    if normalized.split('/').any(|part| part == "..") {
        let leaf = normalized
            .rsplit('/')
            .next()
            .context("missing asset filename")?;
        normal_relative(leaf)?;
        for part in normalized
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".." && *p != ".")
        {
            normal_relative(part)?;
        }
        return Ok(Some(PathBuf::from(normalized)));
    }
    Ok(None)
}

fn asset_names(manifest: &Value) -> Result<Vec<&str>> {
    let mut paths = Vec::new();
    for (list, key) in [("images", "filename"), ("fonts", "file path")] {
        if let Some(items) = manifest.get(list) {
            for item in items
                .as_array()
                .with_context(|| format!("{list} must be an array"))?
            {
                if let Some(value) = item.get(key) {
                    let name = value
                        .as_str()
                        .with_context(|| format!("{list}: invalid {key}"))?;
                    if !name.is_empty() {
                        if let Some(path) = external_asset(name)? {
                            let formats: &[&str] = if list == "fonts" {
                                &["ttf", "otf", "ttc", "woff", "woff2"]
                            } else {
                                &["png", "jpg", "jpeg", "gif", "bmp"]
                            };
                            ensure!(
                                formats.iter().any(|ext| extension_is(&path, ext)),
                                "unsupported external {list} file: {name}"
                            );
                        } else {
                            normal_relative(name)?;
                        }
                        paths.push(name);
                    }
                }
            }
        }
    }
    Ok(paths)
}

fn checked_doc_path(root: &Path, name: &str, ext: &str) -> Result<PathBuf> {
    let path = resolve(root, name)?;
    ensure!(extension_is(&path, ext), "expected .{ext} document: {name}");
    Ok(path.strip_prefix(root)?.to_path_buf())
}

fn project_location(path: &Path, create_parent: bool) -> Result<(PathBuf, PathBuf)> {
    let file = path.file_name().context("select a project filename")?;
    ensure!(
        extension_is(path, "lvglp"),
        "expected a .lvglp filename: {}",
        path.display()
    );
    normal_relative(path_text(Path::new(file))?)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if create_parent {
        fs::create_dir_all(parent)?;
    }
    let root = parent
        .canonicalize()
        .with_context(|| parent.display().to_string())?;
    let actual = resolve(&root, path_text(Path::new(file))?)?;
    Ok((root.clone(), actual.strip_prefix(root)?.to_owned()))
}

impl Project {
    pub fn lvgl_version(&self) -> Result<LvglVersion> {
        LvglVersion::from_manifest(&self.manifest)
    }

    pub fn is_project_path(path: &Path) -> bool {
        extension_is(path, "lvglp") || extension_is(path, "sqlite")
    }

    pub fn working_manifest(&self) -> PathBuf {
        self.root.join(&self.manifest_file)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if extension_is(path, "sqlite") {
            return sqlite::open(path).with_context(|| format!("open {}", path.display()));
        }
        let (root, manifest_file) = project_location(path, false)?;
        let manifest_path = root.join(&manifest_file);
        let doc = read_document(&manifest_path)?;
        let manifest = doc.value.clone();
        LvglVersion::from_manifest(&manifest)?;
        let mut originals = BTreeMap::from([(manifest_file.clone(), doc)]);
        let mut screens = Vec::new();
        for name in screen_names(&manifest)? {
            let rel = checked_doc_path(&root, name, "lvglscr")?;
            let doc = read_document(&root.join(&rel))?;
            screens.push(Screen {
                path: name.to_string(),
                data: doc.value.clone(),
            });
            ensure!(
                originals.insert(rel, doc).is_none(),
                "duplicate screen reference: {name}"
            );
        }
        let language = if let Some(name) = language_name(&manifest)? {
            let rel = checked_doc_path(&root, name, "lvgllang")?;
            let doc = read_document(&root.join(&rel))?;
            let data = doc.value.clone();
            originals.insert(rel, doc);
            Some(data)
        } else {
            None
        };
        asset_names(&manifest)?;
        Ok(Self {
            manifest_path,
            manifest,
            screens,
            language,
            root,
            manifest_file,
            originals,
            imports: BTreeMap::new(),
            database: None,
        })
    }

    pub fn create(path: &Path, name: &str, width: u32, height: u32) -> Result<Self> {
        Self::create_with_options(path, name, width, height, NewProjectOptions::default())
    }

    pub fn create_with_options(
        path: &Path,
        name: &str,
        width: u32,
        height: u32,
        options: NewProjectOptions<'_>,
    ) -> Result<Self> {
        ensure!(
            width > 0 && height > 0,
            "display dimensions must be positive"
        );
        ensure!(
            matches!(options.color_depth, 8 | 24 | 32)
                || (options.lvgl_version == LvglVersion::V9_6 && options.color_depth == 16),
            "unsupported display color depth for this LVGL version"
        );
        ensure!(
            (1..=255).contains(&options.max_font_types),
            "font type count must be between 1 and 255"
        );
        for component in [name, options.screen_name] {
            ensure!(
                !component.contains(['/', '\\'])
                    && normal_relative(component)?.as_os_str() == OsStr::new(component),
                "invalid project or screen name: {component}"
            );
        }
        if extension_is(path, "sqlite") {
            let work = tempfile::tempdir()?;
            let mut project = Self::create_with_options(
                &work.path().join(format!("{name}.lvglp")),
                name,
                width,
                height,
                options,
            )?;
            project.save_as_to(path, false)?;
            return Ok(project);
        }
        let screen = format!("{name}.{}.lvglscr", options.screen_name);
        let mut display =
            json!({"color depth":options.color_depth,"resolution":{"width":width,"height":height}});
        if options.color_depth == 8 && options.lvgl_version == LvglVersion::V7 {
            let palette = match options.palette {
                None => {
                    crate::palette::parse_palette(include_str!("../assets/Sportcam_RGB332.xmc"))?
                }
                Some(table) => {
                    let entries = table.as_array().context("palette must be an array")?;
                    ensure!(
                        (1..=256).contains(&entries.len()),
                        "palette must contain 1 to 256 entries"
                    );
                    for (index, row) in entries.iter().enumerate() {
                        ensure!(
                            row["index"].as_u64() == Some(index as u64),
                            "palette indices must be consecutive starting at zero"
                        );
                        for key in ["alpha", "red", "green", "blue"] {
                            ensure!(
                                row["color"][key].as_u64().is_some_and(|value| value <= 255),
                                "invalid {key} in palette entry {index}"
                            );
                        }
                    }
                    table.clone()
                }
            };
            display["palette table"] = palette;
        }
        let (root, manifest_file) = project_location(path, true)?;
        let manifest = json!({
            "display":display, "fonts": [], "images": [], "language table": format!("{name}.lvgllang"),
            "project": {"name": name, "version": "2.0.6", "lvgl version": options.lvgl_version.as_str()}, "screens": [screen],
        });
        let first = Screen::blank(screen, options.screen_name, &manifest["display"])?;
        let mut project = Self {
            manifest_path: root.join(&manifest_file),
            manifest,
            root,
            manifest_file,
            screens: vec![first],
            // Native New writes five initial font names even when the selected
            // max font type differs (verified with both 3 and 7).
            language: Some(json!({"fixed language string id": [],
                "font names": [vec!["montserrat 16 4bpp";5]],
                "languages": [{"English":[""]}], "max font type": options.max_font_types, "string id": ["STRING_1"]})),
            originals: BTreeMap::new(),
            imports: BTreeMap::new(),
            database: None,
        };
        project.save()?;
        Ok(project)
    }

    pub fn resource_path(&self, name: &str) -> Result<PathBuf> {
        if let Some(path) = external_asset(name)? {
            ensure!(
                asset_names(&self.manifest)?.contains(&name),
                "unlisted external resource: {name}"
            );
            let path = if path.is_absolute() {
                path
            } else {
                ensure!(
                    path.components()
                        .any(|c| c == std::path::Component::ParentDir),
                    "resource path is not available on this host: {name}"
                );
                self.root.join(path)
            };
            ensure!(path.is_file(), "missing external resource: {name}");
            return Ok(path.canonicalize()?);
        }
        let path = resolve(&self.root, name)?;
        if let Some(staged) = self.imports.get(path.strip_prefix(&self.root)?) {
            return Ok(staged.to_path_buf());
        }
        ensure!(
            path.is_file(),
            "resource file is missing: {}",
            path.display()
        );
        Ok(path)
    }

    /// Keep an imported asset private to the editor until Save. On a name
    /// collision reuse identical bytes, otherwise allocate a new resource name.
    pub fn import_resource(&mut self, source: &Path, folder: &str) -> Result<String> {
        let file_name = source.file_name().context("select a resource file")?;
        ensure!(source.is_file(), "not a file: {}", source.display());
        let source = source.canonicalize()?;
        if let Ok(rel) = source.strip_prefix(&self.root) {
            let name = path_text(rel)?.replace('\\', "/");
            self.resource_path(&name)?;
            return Ok(name);
        }
        self.stage_resource(file_name, folder, File::open(source)?)
    }

    pub(crate) fn stage_resource(
        &mut self,
        file_name: &OsStr,
        folder: &str,
        mut source: impl io::Read,
    ) -> Result<String> {
        let parent = resolve(&self.root, folder)?;
        if entry_exists(&parent)? {
            ensure!(parent.is_dir(), "{} is not a directory", parent.display());
        }
        let base = Path::new(file_name);
        normal_relative(path_text(base)?)?;
        let stem = path_text(Path::new(base.file_stem().context("resource filename")?))?;
        let suffix = base
            .extension()
            .and_then(OsStr::to_str)
            .map_or(String::new(), |s| format!(".{s}"));
        let mut temp = tempfile::Builder::new().suffix(&suffix).tempfile()?;
        io::copy(&mut source, &mut temp)?;
        temp.flush()?;
        for sequence in 1.. {
            let name = if sequence == 1 {
                format!("{stem}{suffix}")
            } else {
                format!("{stem}_{sequence}{suffix}")
            };
            let candidate = parent.strip_prefix(&self.root)?.join(name);
            let actual = resolve(&self.root, path_text(&candidate)?)?;
            let rel = actual.strip_prefix(&self.root)?.to_owned();
            let staged = self
                .imports
                .keys()
                .find(|key| {
                    path_text(key)
                        .unwrap_or("")
                        .eq_ignore_ascii_case(path_text(&rel).unwrap_or(""))
                })
                .cloned();
            let occupied = staged
                .as_ref()
                .map(|key| self.imports[key].to_path_buf())
                .or_else(|| actual.exists().then_some(actual));
            if let Some(existing) = occupied {
                if existing.is_file() && same_bytes(temp.path(), &existing)? {
                    return Ok(path_text(staged.as_ref().unwrap_or(&rel))?.replace('\\', "/"));
                }
            } else {
                let name = path_text(&rel)?.replace('\\', "/");
                self.imports.insert(rel, temp.into_temp_path());
                return Ok(name);
            }
        }
        unreachable!()
    }

    fn active_imports(&self, manifest: &Value) -> Result<HashSet<PathBuf>> {
        let mut active = HashSet::new();
        if !self.imports.is_empty() {
            for name in asset_names(manifest)? {
                if external_asset(name)?.is_none() {
                    let path = resolve(&self.root, name)?;
                    let rel = path.strip_prefix(&self.root)?;
                    if self.imports.contains_key(rel) {
                        active.insert(rel.to_owned());
                    }
                }
            }
        }
        Ok(active)
    }

    fn manifest_to_save(&self) -> Result<Value> {
        self.lvgl_version()?;
        ensure!(
            self.manifest_path
                == self
                    .database
                    .as_ref()
                    .map_or_else(|| self.working_manifest(), |db| db.path.clone()),
            "use Save As to change the project path"
        );
        let mut manifest = self.manifest.clone();
        let model: Vec<_> = self.screens.iter().map(|s| s.path.as_str()).collect();
        if screen_names(&manifest)? != model {
            let old = self
                .originals
                .get(&self.manifest_file)
                .context("inconsistent screen references")?;
            ensure!(
                screen_names(&manifest)? == screen_names(&old.value)?,
                "manifest screen references disagree with the editor's screen list"
            );
            manifest["screens"] = json!(model);
        }
        asset_names(&manifest)?;
        Ok(manifest)
    }

    /// Maps actual on-disk spelling to the document that will be written.
    fn documents<'a>(&'a self, manifest: &'a Value) -> Result<BTreeMap<PathBuf, &'a Value>> {
        let mut docs = BTreeMap::from([(self.manifest_file.clone(), manifest)]);
        let mut names = HashSet::new();
        for item in &self.screens {
            let rel = checked_doc_path(&self.root, &item.path, "lvglscr")?;
            ensure!(item.data.is_object(), "invalid screen {}", item.path);
            ensure!(
                names.insert(path_text(&rel)?.to_lowercase()),
                "duplicate screen {}",
                item.path
            );
            docs.insert(rel, &item.data);
        }
        match (language_name(manifest)?, &self.language) {
            (Some(name), Some(data)) => {
                ensure!(data.is_object(), "language table must be an object");
                docs.insert(checked_doc_path(&self.root, name, "lvgllang")?, data);
            }
            (None, None) => {}
            _ => bail!("language table reference disagrees with language data"),
        }
        Ok(docs)
    }

    fn check_originals(&self, docs: &BTreeMap<PathBuf, &Value>) -> Result<()> {
        for rel in docs.keys() {
            let Some(old) = self.originals.get(rel) else {
                continue;
            };
            let path = resolve(&self.root, path_text(rel)?)?;
            ensure!(
                path == self.root.join(rel)
                    && fs::read(&path).with_context(|| format!("recheck {}", path.display()))?
                        == old.bytes,
                "file changed since opening: {}",
                path.display()
            );
        }
        Ok(())
    }

    /// Find retained page files in the working directory (also used by SQLite).
    pub fn recoverable_screens(&self) -> Result<Vec<String>> {
        let mut registered = HashSet::new();
        for screen in &self.screens {
            registered.insert(checked_doc_path(&self.root, &screen.path, "lvglscr")?);
        }
        let mut shared = false;
        for entry in fs::read_dir(&self.root)? {
            let path = entry?.path();
            if extension_is(&path, "lvglp") && path != self.working_manifest() {
                shared = true;
                file_type(&path)?;
                for page in screen_names(&read_document(&path)?.value)? {
                    registered.insert(checked_doc_path(&self.root, page, "lvglscr")?);
                }
            }
        }
        let prefixes: Vec<_> = [
            self.manifest_file.file_stem().and_then(OsStr::to_str),
            self.manifest["project"]["name"].as_str(),
        ]
        .into_iter()
        .flatten()
        .map(|name| format!("{}.", name.to_lowercase()))
        .collect();
        let mut pages = Vec::new();
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            let entries = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
            if dir != self.root && entries.iter().any(|e| extension_is(&e.path(), "lvglp")) {
                continue;
            }
            for entry in entries {
                let path = entry.path();
                let ty = entry.file_type()?;
                if ty.is_dir()
                    && !entry.file_name().to_string_lossy().starts_with('.')
                    && file_type(&path).is_ok()
                {
                    dirs.push(path);
                } else if ty.is_file() && extension_is(&path, "lvglscr") && file_type(&path).is_ok()
                {
                    let rel = path.strip_prefix(&self.root)?;
                    if !registered.contains(rel)
                        && (!shared
                            || self.originals.contains_key(rel)
                            || prefixes.iter().any(|p| {
                                entry
                                    .file_name()
                                    .to_string_lossy()
                                    .to_lowercase()
                                    .starts_with(p)
                            }))
                    {
                        pages.push(path_text(rel)?.replace('\\', "/"));
                    }
                }
            }
        }
        pages.sort();
        Ok(pages)
    }

    pub fn restore_screen(&mut self, path: &str) -> Result<usize> {
        let _lock = publish::lock(&self.root)?;
        if let Some(db) = &self.database {
            db.check_source()?;
        }
        ensure!(
            self.recoverable_screens()?.iter().any(|p| p == path),
            "Page is no longer available: {path}"
        );
        let rel = checked_doc_path(&self.root, path, "lvglscr")?;
        let doc = read_document(&self.root.join(&rel))?;
        let name = doc.value["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("Missing page name")?;
        ensure!(doc.value["widgets"].is_array(), "Missing page widgets");
        ensure!(
            !self.screens.iter().any(|s| s.data["name"]
                .as_str()
                .is_some_and(|existing| existing.eq_ignore_ascii_case(name))),
            "A page named {name} already exists"
        );
        let index = self.screens.len();
        self.screens.push(Screen {
            path: path.into(),
            data: doc.value.clone(),
        });
        // Register the original bytes so Save preserves the file and detects later edits.
        self.originals.insert(rel, doc);
        Ok(index)
    }

    /// Delete just this page from the saved project and from the working model.
    pub fn delete_screen(&mut self, name: &str) -> Result<()> {
        let index = self
            .screens
            .iter()
            .position(|s| s.path == name)
            .context("Unknown page")?;
        let _lock = publish::lock(&self.root)?;
        let rel = checked_doc_path(&self.root, name, "lvglscr")?;
        if let Some(old) = self.originals.get(&rel) {
            let manifest = &self.originals[&self.manifest_file];
            let docs = BTreeMap::from([
                (self.manifest_file.clone(), &manifest.value),
                (rel.clone(), &old.value),
            ]);
            self.check_originals(&docs)?;
            if self.database.is_none() {
                for entry in fs::read_dir(&self.root)? {
                    let path = entry?.path();
                    if extension_is(&path, "lvglp") && path != self.working_manifest() {
                        let other = read_document(&path)?;
                        for page in screen_names(&other.value)? {
                            ensure!(
                                checked_doc_path(&self.root, page, "lvglscr")? != rel,
                                "Page is also used by {}",
                                path.display()
                            );
                        }
                    }
                }
            }
            let mut saved = manifest.value.clone();
            let mut writes = vec![Pending::remove(self.root.join(&rel))?];
            let mut updated = None;
            if let Some(list) = saved["screens"].as_array_mut() {
                list.retain(|s| s.as_str() != Some(name));
            }
            if saved != manifest.value {
                let bytes = json_bytes(&saved)?;
                writes.push(Pending::new(self.working_manifest(), true, |f| {
                    Ok(f.write_all(&bytes)?)
                })?);
                updated = Some(Original {
                    value: saved,
                    bytes,
                });
            }
            self.check_originals(&docs)?;
            if let Some(db) = &mut self.database {
                db.save(&self.root, writes)?;
            } else {
                commit(writes, || Ok(()))?;
            }
            if let Some(updated) = updated {
                self.originals.insert(self.manifest_file.clone(), updated);
            }
            self.originals.remove(&rel);
        }
        self.screens.remove(index);
        if let Some(list) = self.manifest["screens"].as_array_mut() {
            list.retain(|s| s.as_str() != Some(name));
        }
        Ok(())
    }

    pub fn save(&mut self) -> Result<()> {
        let manifest = self.manifest_to_save()?;
        let documents = self.documents(&manifest)?;
        let mut originals = BTreeMap::new();
        let mut writes = Vec::new();
        let _lock = publish::lock(&self.root)?;
        self.check_originals(&documents)?;
        let active_imports = self.active_imports(&manifest)?;
        for rel in &active_imports {
            let source = &self.imports[rel];
            let target = resolve(&self.root, path_text(rel)?)?;
            if entry_exists(&target)? {
                ensure!(
                    target.is_file() && same_bytes(&target, source)?,
                    "another file now occupies {}",
                    target.display()
                );
            } else {
                writes.push(Pending::new(target, false, |file| {
                    io::copy(&mut File::open(source)?, file)?;
                    Ok(())
                })?);
            }
        }
        for (rel, &value) in &documents {
            let old = self.originals.get(rel);
            let bytes = if let Some(old) = old.filter(|v| v.value == *value) {
                old.bytes.clone()
            } else {
                let bytes = json_bytes(value)?;
                let target = resolve(&self.root, path_text(rel)?)?;
                writes.push(Pending::new(target, old.is_some(), |file| {
                    Ok(file.write_all(&bytes)?)
                })?);
                bytes
            };
            originals.insert(
                rel.clone(),
                Original {
                    value: value.clone(),
                    bytes,
                },
            );
        }
        self.check_originals(&documents)?;
        writes.sort_by_key(|p| p.target == self.root.join(&self.manifest_file));
        if self.database.is_some() {
            sqlite::validate_assets(self, &manifest)?;
        }
        if let Some(db) = self.database.as_mut() {
            db.save(&self.root, writes)?;
        } else {
            commit(writes, || Ok(()))?;
        }
        self.manifest = manifest;
        // Keep baselines for unregistered screens so undo can restore and edit
        // their retained sidecars without treating them as new files.
        self.originals.extend(originals);
        self.imports.retain(|rel, _| !active_imports.contains(rel));
        Ok(())
    }

    /// Publish a portable database or overlay a native project in the chosen directory.
    pub fn save_as(&mut self, path: &Path) -> Result<()> {
        self.save_as_to(path, true)
    }

    fn save_as_to(&mut self, path: &Path, overwrite: bool) -> Result<()> {
        ensure!(
            Self::is_project_path(path),
            "expected a .sqlite or .lvglp filename"
        );
        let db_target = extension_is(path, "sqlite");
        let requested = path.file_name().context("choose a project filename")?;
        normal_relative(path_text(Path::new(requested))?)?;
        let file = if db_target {
            self.manifest_file.as_os_str()
        } else {
            requested
        };
        let absolute = std::path::absolute(path)?;
        let destination = if db_target {
            absolute.as_path()
        } else {
            absolute.parent().context("missing directory")?
        };
        let parent = destination.parent().context("choose a project directory")?;
        fs::create_dir_all(parent)?;
        let parent = parent.canonicalize()?;
        let destination = parent.join(destination.file_name().context("choose a project name")?);
        if entry_exists(&absolute)? {
            ensure!(
                overwrite && file_type(&absolute)?.is_file(),
                "expected a project file at {}",
                absolute.display()
            );
            if absolute.canonicalize()? == self.manifest_path {
                return self.save();
            }
        }
        if !db_target && entry_exists(&destination)? {
            ensure!(
                file_type(&destination)?.is_dir(),
                "expected a project directory"
            );
        }
        if let Some(db) = &self.database {
            db.check_source()?;
        }
        let manifest = self.manifest_to_save()?;
        let docs = self.documents(&manifest)?;
        let _lock = publish::lock(&self.root)?;
        for rel in docs.keys() {
            if !self.originals.contains_key(rel) {
                ensure!(
                    !entry_exists(&self.root.join(rel))?,
                    "file already exists: {}",
                    rel.display()
                );
            }
        }
        self.check_originals(&docs)?;
        let stage = if db_target {
            tempfile::tempdir()?
        } else {
            publish::stage(&destination)?
        };
        self.copy_assets(&manifest, &docs, stage.path())?;
        for (rel, &value) in &docs {
            let target = stage.path().join(if rel == &self.manifest_file {
                Path::new(file)
            } else {
                rel
            });
            fs::create_dir_all(target.parent().context("document parent")?)?;
            if let Some(original) = self.originals.get(rel).filter(|v| v.value == *value) {
                fs::write(target, &original.bytes)?;
            } else {
                fs::write(target, json_bytes(value)?)?;
            }
        }
        let active_imports = self.active_imports(&manifest)?;
        for rel in &active_imports {
            let imported = &self.imports[rel];
            let target = stage.path().join(rel);
            fs::create_dir_all(target.parent().context("import parent")?)?;
            if entry_exists(&target)? {
                ensure!(
                    same_bytes(imported, &target)?,
                    "resource conflict: {}",
                    target.display()
                );
            } else {
                fs::copy(imported, target)?;
            }
        }
        // Validate the complete staged snapshot before its name becomes visible.
        let mut saved = Self::open(&stage.path().join(file))?;
        saved.copy_external_assets_into_project(self)?;
        for (rel, old) in &self.originals {
            if rel != &self.manifest_file && !docs.contains_key(rel) {
                let sidecar = stage.path().join(rel);
                if sidecar.is_file() && fs::read(sidecar)? == old.bytes {
                    saved.originals.insert(rel.clone(), old.clone());
                }
            }
        }
        self.check_originals(&docs)?;
        if db_target {
            saved.database = Some(sqlite::publish(&destination, &saved, stage, overwrite)?);
            saved.manifest_path = destination;
        } else {
            if self.root == destination {
                publish::directory_locked(stage.path(), &destination)?;
            } else {
                publish::directory(stage.path(), &destination)?;
            }
            saved.root = destination;
            saved.manifest_path = saved.root.join(&saved.manifest_file);
        }
        self.imports.retain(|rel, _| !active_imports.contains(rel));
        // Undo can later re-register an unpublished file in the copied project.
        saved.imports = std::mem::take(&mut self.imports);
        *self = saved;
        Ok(())
    }

    /// Called on the unpublished staging project only. Regular Save preserves
    /// external references, while Save As produces a portable copy.
    fn copy_external_assets_into_project(&mut self, source: &Self) -> Result<()> {
        let mut external = Vec::new();
        for (list, key) in [("images", "filename"), ("fonts", "file path")] {
            if let Some(items) = self.manifest[list].as_array() {
                for (i, item) in items.iter().enumerate() {
                    if let Some(name) = item[key].as_str()
                        && external_asset(name)?.is_some()
                    {
                        external.push((list, i, key, source.resource_path(name)?));
                    }
                }
            }
        }
        if external.is_empty() {
            return Ok(());
        }
        for (list, index, key, path) in external {
            self.manifest[list][index][key] = Value::String(self.import_resource(&path, list)?);
        }
        self.save()
    }

    fn copy_assets(
        &self,
        manifest: &Value,
        docs: &BTreeMap<PathBuf, &Value>,
        stage: &Path,
    ) -> Result<()> {
        let mut resources = HashSet::new();
        let mut dirs = HashSet::new();
        let entries = fs::read_dir(&self.root)?.collect::<io::Result<Vec<_>>>()?;
        if self.database.is_some() {
            // This private workspace contains only entries from the SQLite project.
            for entry in entries {
                let rel = PathBuf::from(entry.file_name());
                if !docs.contains_key(&rel) {
                    copy_tree(&entry.path(), &stage.join(&rel), stage)?;
                }
            }
            return Ok(());
        }
        let dedicated = !entries.iter().any(|e| {
            let path = e.path();
            (extension_is(&path, "lvglp") && path != self.working_manifest())
                || extension_is(&path, "exe")
                || path.ends_with(".git")
        });
        let mut refs = asset_names(manifest)?;
        if let Some(old) = self.originals.get(&self.manifest_file) {
            // Preserve source material that the user just removed from the editor.
            refs.extend(asset_names(&old.value)?);
        }
        for name in refs {
            if external_asset(name)?.is_some() {
                continue;
            }
            let path = resolve(&self.root, name)?;
            let relative = path.strip_prefix(&self.root)?;
            if self.imports.contains_key(relative) {
                continue;
            }
            ensure!(path.is_file(), "missing project asset: {}", path.display());
            if dedicated && relative.components().count() > 1 {
                dirs.insert(PathBuf::from(relative.iter().next().unwrap()));
            } else {
                resources.insert(relative.to_owned());
            }
        }
        if dedicated {
            for name in ["language_table", "fonts", "images", "icons"] {
                let directory = resolve(&self.root, name)?;
                if directory.is_dir() {
                    dirs.insert(directory.strip_prefix(&self.root)?.to_owned());
                }
            }
        }
        // Unlisted .lvglscr files are retained as sidecars, never implicitly added
        // to the manifest. In a shared directory use the creator's project prefix.
        let prefixes: Vec<_> = [
            self.manifest_file.file_stem().and_then(OsStr::to_str),
            manifest["project"]["name"].as_str(),
        ]
        .into_iter()
        .flatten()
        .map(|name| format!("{}.", name.to_lowercase()))
        .collect();
        for entry in entries {
            let path = entry.path();
            if extension_is(&path, "lvglscr") || extension_is(&path, "lvgllang") {
                let name = entry.file_name();
                if dedicated
                    || prefixes
                        .iter()
                        .any(|p| name.to_string_lossy().to_lowercase().starts_with(p))
                {
                    resources.insert(PathBuf::from(name));
                }
            }
        }
        for rel in self.originals.keys() {
            if rel != &self.manifest_file
                && !docs.contains_key(rel)
                && entry_exists(&self.root.join(rel))?
            {
                resources.insert(rel.clone());
            }
        }
        resources.retain(|rel| !docs.contains_key(rel));
        for relative in dirs.into_iter().chain(resources) {
            let source = resolve(&self.root, path_text(&relative)?)?;
            copy_tree(&source, &stage.join(&relative), stage)?;
        }
        Ok(())
    }
}

fn copy_tree(source: &Path, target: &Path, stage: &Path) -> Result<()> {
    let ty = file_type(source)?;
    if ty.is_dir() {
        let actual = source.canonicalize()?;
        ensure!(
            !stage.starts_with(&actual),
            "destination is inside source asset directory {}",
            source.display()
        );
        fs::create_dir_all(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let child = entry.path();
            ensure!(
                child.canonicalize()?.starts_with(&actual),
                "asset escapes {}",
                source.display()
            );
            copy_tree(&child, &target.join(entry.file_name()), stage)?;
        }
    } else {
        ensure!(ty.is_file(), "unsupported asset type: {}", source.display());
        fs::create_dir_all(target.parent().context("asset parent")?)?;
        fs::copy(source, target).with_context(|| format!("copy {}", source.display()))?;
    }
    Ok(())
}

pub(crate) fn same_bytes(a: &Path, b: &Path) -> Result<bool> {
    let a = File::open(a)?;
    let b = File::open(b)?;
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (BufReader::new(a), BufReader::new(b));
    loop {
        let (left, right) = (a.fill_buf()?, b.fill_buf()?);
        let len = left.len().min(right.len());
        if len == 0 {
            return Ok(left.is_empty() && right.is_empty());
        }
        if left[..len] != right[..len] {
            return Ok(false);
        }
        a.consume(len);
        b.consume(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{TempDir, tempdir};

    const SCREEN: &[u8] = br#"{  "name":"Preview","widgets":[],"vendor":{"a":1} }
"#;

    fn fixture() -> Result<(TempDir, PathBuf)> {
        let temp = tempdir()?;
        let dir = temp.path().join("camera");
        fs::create_dir_all(dir.join("icons"))?;
        fs::create_dir_all(dir.join("fonts/used"))?;
        fs::create_dir(dir.join("language_table"))?;
        fs::write(dir.join("Camera.lvglp"), br#"{"screens":["Camera.Preview.lvglscr"],"language table":"Camera.lvgllang","fonts":[{"file path":"fonts/used/pixel.ttf"}],"images":[{"filename":"ICONS\\spot_miss.png"}],"project":{"name":"Camera","version":"1.13.1"},"new setting":123}"#)?;
        fs::write(dir.join("Camera.Preview.lvglscr"), SCREEN)?;
        fs::write(dir.join("Camera.Retired.lvglscr"), b"retired sidecar")?;
        fs::write(
            dir.join("Camera.lvgllang"),
            b"\xef\xbb\xbf{ \"future\": true }\r\n",
        )?;
        fs::write(dir.join("icons/Spot_Miss.png"), b"png")?;
        fs::write(dir.join("icons/new.png"), b"unlisted image")?;
        fs::write(dir.join("fonts/used/pixel.ttf"), b"font")?;
        fs::write(dir.join("fonts/LICENSE"), b"license")?;
        fs::write(dir.join("language_table/source.xlsx"), b"source sheet")?;
        Ok((temp, dir.join("Camera.lvglp")))
    }

    #[test]
    fn removed_screen_can_be_restored_after_reopening_without_rewriting_its_file() -> Result<()> {
        for sqlite in [false, true] {
            let (temp, native) = fixture()?;
            let mut project = Project::open(&native)?;
            if sqlite {
                project.save_as(&temp.path().join("camera.sqlite"))?;
            }
            let page = project.screens.remove(0);
            project.save()?;
            let mut project = Project::open(&project.manifest_path)?;
            assert!(project.recoverable_screens()?.contains(&page.path));
            assert_eq!(project.restore_screen(&page.path)?, 0);
            assert_eq!(project.screens[0].data, page.data);
            assert!(project.restore_screen(&page.path).is_err());
            project.save()?;
            let mut reopened = Project::open(&project.manifest_path)?;
            assert_eq!(reopened.screens[0].data, page.data);
            assert_eq!(fs::read(reopened.root.join(&page.path))?, SCREEN);
            reopened.delete_screen(&page.path)?;
            assert!(!reopened.recoverable_screens()?.contains(&page.path));
        }
        Ok(())
    }

    #[test]
    fn restore_skips_other_projects_and_rejects_invalid_or_conflicting_pages() -> Result<()> {
        let (_temp, path) = fixture()?;
        let mut project = Project::open(&path)?;
        let root = &project.root;
        fs::copy(
            root.join("Camera.Preview.lvglscr"),
            root.join("Camera.Duplicate.lvglscr"),
        )?;
        fs::write(
            root.join("Other.lvglp"),
            br#"{"screens":["Camera.Shared.lvglscr"]}"#,
        )?;
        fs::write(root.join("Camera.Shared.lvglscr"), SCREEN)?;
        assert!(
            !project
                .recoverable_screens()?
                .contains(&"Camera.Shared.lvglscr".to_string())
        );
        assert!(project.restore_screen("Camera.Duplicate.lvglscr").is_err());
        assert!(project.restore_screen("Camera.Retired.lvglscr").is_err());
        assert!(project.restore_screen("../Camera.Preview.lvglscr").is_err());
        assert_eq!(project.screens.len(), 1);
        Ok(())
    }

    #[test]
    fn permanent_deletion_removes_only_the_page_in_both_formats() -> Result<()> {
        for sqlite in [false, true] {
            let (temp, path) = fixture()?;
            let mut project = Project::open(&path)?;
            if sqlite {
                project.save_as(&temp.path().join("camera.sqlite"))?;
            }
            project.manifest["project"]["name"] = json!("Unsaved name");
            let page = project.screens[0].path.clone();
            project.delete_screen(&page)?;
            assert!(project.screens.is_empty());
            assert_eq!(project.manifest["project"]["name"], "Unsaved name");
            let reopened = Project::open(&project.manifest_path)?;
            assert!(reopened.screens.is_empty());
            assert_ne!(reopened.manifest["project"]["name"], "Unsaved name");
            assert!(!reopened.root.join(&page).exists());
            assert!(reopened.root.join("Camera.Retired.lvglscr").exists());
            project.save_as(&temp.path().join("copy/Camera.lvglp"))?;
            assert!(!project.root.join(&page).exists());
            assert!(project.root.join("Camera.Retired.lvglscr").exists());
        }
        Ok(())
    }

    #[test]
    fn failed_page_deletion_keeps_the_page_and_project_intact() -> Result<()> {
        let (temp, path) = fixture()?;
        let mut project = Project::open(&path)?;
        let page = project.screens[0].path.clone();
        let other = project.root.join("Other.lvglp");
        fs::copy(&path, &other)?;
        assert!(project.delete_screen(&page).is_err());
        assert_eq!(fs::read(project.root.join(&page))?, SCREEN);
        fs::remove_file(other)?;
        project.save_as(&temp.path().join("camera.sqlite"))?;
        let db = rusqlite::Connection::open(&project.manifest_path)?;
        db.execute_batch("CREATE TRIGGER prevent_manifest_update BEFORE UPDATE ON files WHEN NEW.path LIKE '%.lvglp' BEGIN SELECT RAISE(ABORT, 'busy'); END;")?;
        assert!(project.delete_screen(&page).is_err());
        assert_eq!(project.screens.len(), 1);
        assert_eq!(fs::read(project.root.join(&page))?, SCREEN);
        assert_eq!(Project::open(&project.manifest_path)?.screens.len(), 1);
        Ok(())
    }

    #[test]
    fn portable_database_keeps_native_documents_assets_and_sidecars() -> Result<()> {
        let (temp, native) = fixture()?;
        let db = temp.path().join("portable.sqlite");
        let external = temp.path().join("extra.png");
        fs::write(&external, b"outside")?;
        let mut project = Project::open(&native)?;
        project.manifest["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({"filename":"../extra.png"}));
        project.save_as(&db)?;
        drop(project);
        fs::rename(native.parent().unwrap(), temp.path().join("moved"))?;
        fs::remove_file(external)?;
        let mut project = Project::open(&db)?;
        assert_eq!(
            fs::read(project.resource_path("ICONS\\spot_miss.png")?)?,
            b"png"
        );
        let imported = project.manifest["images"][1]["filename"].as_str().unwrap();
        assert_eq!(fs::read(project.resource_path(imported)?)?, b"outside");
        project.screens[0].data["name"] = json!("Edited");
        let new_image = temp.path().join("new-image.png");
        fs::write(&new_image, b"new asset")?;
        let asset = project.import_resource(&new_image, "images")?;
        project.manifest["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({"filename":asset}));
        project.save()?;
        let mut reopened = Project::open(&db)?;
        assert_eq!(reopened.screens[0].data["name"], "Edited");
        assert_eq!(fs::read(reopened.resource_path(&asset)?)?, b"new asset");
        let copy = temp.path().join("restored");
        reopened.save_as(&copy.join("Old.lvglp"))?;
        for name in [
            "Camera.Retired.lvglscr",
            "icons/new.png",
            "Camera.lvgllang",
            "fonts/LICENSE",
            "language_table/source.xlsx",
        ] {
            assert_eq!(
                fs::read(copy.join(name))?,
                fs::read(temp.path().join("moved").join(name))?
            );
        }
        assert_eq!(reopened.screens.len(), 1);
        Ok(())
    }

    #[test]
    fn save_as_overwrites_sqlite_in_wal_mode_and_respects_existing_writers() -> Result<()> {
        let temp = tempdir()?;
        let source = temp.path().join("source/Source.lvglp");
        let target = temp.path().join("Target.sqlite");
        let mut original = Project::create(&source, "Source", 320, 240)?;
        let mut other = Project::create(&target, "Target", 320, 240)?;
        let conn = rusqlite::Connection::open(&target)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; BEGIN IMMEDIATE")?;
        assert!(original.save_as(&target).is_err());
        assert_eq!(original.manifest_path, source.canonicalize()?);
        assert_eq!(
            Project::open(&target)?.manifest["project"]["name"],
            "Target"
        );
        conn.execute_batch("ROLLBACK")?;
        original.screens[0].data["name"] = json!("Replaced");
        original.save_as(&target)?;
        assert_eq!(Project::open(&target)?.screens[0].data["name"], "Replaced");
        assert!(other.save().is_err());
        original.screens[0].data["name"] = json!("Saved again");
        original.save_as(&target)?;
        assert!(Project::create(&target, "New", 100, 100).is_err());
        assert_eq!(
            Project::open(&target)?.screens[0].data["name"],
            "Saved again"
        );
        Ok(())
    }

    #[test]
    fn database_save_is_atomic_and_detects_stale_editors() -> Result<()> {
        let temp = tempdir()?;
        let path = temp.path().join("Camera.sqlite");
        let mut project = Project::create(&path, "Camera", 320, 240)?;
        let mut stale = Project::open(&path)?;
        let conn = rusqlite::Connection::open(&path)?;
        conn.execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE ON files WHEN NEW.path LIKE '%.lvglscr'
            BEGIN SELECT RAISE(ABORT,'failed page write'); END;",
        )?;
        project.screens[0].data["name"] = json!("Retried");
        project.manifest["new field"] = json!(1);
        assert!(project.save().is_err());
        let original = Project::open(&path)?;
        assert!(original.manifest.get("new field").is_none());
        assert_eq!(original.screens[0].data["name"], "Screen_1");
        conn.execute_batch("DROP TRIGGER refuse")?;
        project.save()?;
        stale.screens[0].data["name"] = json!("Stale");
        assert!(stale.save().is_err());
        assert!(stale.save_as(&path).is_err());
        assert_eq!(Project::open(&path)?.screens[0].data["name"], "Retried");
        conn.execute("INSERT INTO files VALUES('../escape',x'00')", [])?;
        assert!(Project::open(&path).is_err());
        Ok(())
    }

    #[test]
    fn untouched_clone_keeps_exact_bytes_and_case() -> Result<()> {
        let (temp, path) = fixture()?;
        let mut project = Project::open(&path)?;
        let src = path.parent().unwrap();
        assert_eq!(project.screens.len(), 1);
        assert_eq!(
            project.resource_path("ICONS\\spot_miss.png")?,
            src.join("icons/Spot_Miss.png").canonicalize()?
        );
        project.save()?;
        let dst = temp.path().join("clone");
        fs::create_dir(&dst)?;
        project.save_as(&dst.join("New.lvglp"))?;
        assert_eq!(project.manifest_path, dst.join("New.lvglp").canonicalize()?);
        assert_eq!(
            fs::read(src.join("Camera.lvglp"))?,
            fs::read(dst.join("New.lvglp"))?
        );
        assert!(!dst.join("Camera.lvglp").exists());
        for file in [
            "Camera.Preview.lvglscr",
            "Camera.Retired.lvglscr",
            "Camera.lvgllang",
            "icons/Spot_Miss.png",
            "icons/new.png",
            "fonts/used/pixel.ttf",
            "fonts/LICENSE",
            "language_table/source.xlsx",
        ] {
            assert_eq!(fs::read(src.join(file))?, fs::read(dst.join(file))?);
        }
        Ok(())
    }

    #[test]
    fn save_preserves_unknown_fields_and_unedited_documents() -> Result<()> {
        let (_temp, path) = fixture()?;
        let root = path.parent().unwrap();
        let mut p = Project::open(&path)?;
        let lang = fs::read(root.join("Camera.lvgllang"))?;
        p.manifest["project"]["name"] = json!("Camera Pro");
        p.screens[0].data["name"] = json!("Main");
        p.screens.push(Screen {
            path: "Camera.Options.lvglscr".into(),
            data: json!({"name":"Options","widgets":[]}),
        });
        p.save()?;
        let mut p = Project::open(&path)?;
        assert_eq!(p.manifest["new setting"], 123);
        assert_eq!(p.screens.len(), 2);
        assert_eq!(p.screens[0].data["vendor"]["a"], 1);
        assert_eq!(p.screens[0].data["name"], "Main");
        assert_eq!(fs::read(root.join("Camera.lvgllang"))?, lang);
        p.screens.pop();
        p.save()?;
        assert_eq!(Project::open(&path)?.screens.len(), 1);
        assert!(root.join("Camera.Options.lvglscr").is_file());
        p.screens.push(Screen {
            path: "Camera.Options.lvglscr".into(),
            data: json!({"name":"Restored","widgets":[]}),
        });
        p.save()?;
        assert_eq!(Project::open(&path)?.screens[1].data["name"], "Restored");
        Ok(())
    }

    #[test]
    fn imports_use_private_snapshot_and_handle_name_collisions() -> Result<()> {
        let (temp, path) = fixture()?;
        let root = path.parent().unwrap();
        let mut p = Project::open(&path)?;
        let incoming = temp.path().join("Spot_Miss.png");
        fs::write(&incoming, b"png")?;
        assert_eq!(
            p.import_resource(&incoming, "icons")?,
            "icons/Spot_Miss.png"
        );
        fs::write(&incoming, b"different")?;
        let name = p.import_resource(&incoming, "icons")?;
        assert_eq!(name, "icons/Spot_Miss_2.png");
        assert_eq!(p.import_resource(&incoming, "icons")?, name);
        assert!(!root.join(&name).exists());
        fs::remove_file(&incoming)?;
        assert_eq!(fs::read(p.resource_path(&name)?)?, b"different");
        p.manifest["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({"filename":name}));
        let dst = temp.path().join("output/Camera.lvglp");
        p.save_as(&dst)?;
        assert_eq!(fs::read(p.resource_path(&name)?)?, b"different");
        assert!(!root.join(&name).exists());
        fs::write(&incoming, b"third photo")?;
        let next = p.import_resource(&incoming, "icons")?;
        p.manifest["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({"filename":next}));
        p.save()?;
        assert_eq!(fs::read(dst.parent().unwrap().join(next))?, b"third photo");
        Ok(())
    }

    #[test]
    fn undo_then_save_does_not_publish_assets_and_redo_after_save_as_works() -> Result<()> {
        let (temp, src) = fixture()?;
        let mut p = Project::open(&src)?;
        let asset = temp.path().join("draft.png");
        fs::write(&asset, b"snapshot")?;
        let name = p.import_resource(&asset, "icons")?;
        let row = json!({"filename":name});
        p.manifest["images"]
            .as_array_mut()
            .unwrap()
            .push(row.clone());
        p.manifest["images"].as_array_mut().unwrap().pop();
        let removed = p.screens.pop().unwrap();
        p.save()?;
        assert!(!src.parent().unwrap().join(&name).exists());
        let out = temp.path().join("copy/Camera.lvglp");
        p.save_as(&out)?;
        assert!(!out.parent().unwrap().join(&name).exists());
        p.manifest["images"].as_array_mut().unwrap().push(row);
        p.screens.push(removed);
        p.screens[0].data["name"] = json!("Restored after Save As");
        assert_eq!(fs::read(p.resource_path(&name)?)?, b"snapshot");
        p.save()?;
        let reopened = Project::open(&out)?;
        assert_eq!(reopened.screens[0].data["name"], "Restored after Save As");
        assert_eq!(fs::read(reopened.resource_path(&name)?)?, b"snapshot");
        Ok(())
    }

    #[test]
    fn absolute_assets_round_trip_and_become_portable_on_save_as() -> Result<()> {
        let (temp, path) = fixture()?;
        let outside = temp.path().join("pixel.ttf");
        fs::write(&outside, b"external font")?;
        let mut p = Project::open(&path)?;
        fs::write(
            path.parent().unwrap().join("fonts/pixel.ttf"),
            b"local font",
        )?;
        let native_name = outside.to_str().unwrap();
        p.manifest["fonts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"file path":native_name}));
        p.save()?;
        assert_eq!(
            Project::open(&path)?.manifest["fonts"][1]["file path"],
            native_name
        );
        assert_eq!(p.resource_path(native_name)?, outside.canonicalize()?);
        assert!(p.resource_path(path.to_str().unwrap()).is_err());
        let dst = temp.path().join("portable/Camera.lvglp");
        p.save_as(&dst)?;
        assert_eq!(p.manifest["fonts"][1]["file path"], "fonts/pixel_2.ttf");
        assert_eq!(
            fs::read(p.resource_path("fonts/pixel_2.ttf")?)?,
            b"external font"
        );
        assert_eq!(
            fs::read(p.resource_path("fonts/pixel.ttf")?)?,
            b"local font"
        );
        assert_eq!(fs::read(&outside)?, b"external font");
        assert_eq!(
            Project::open(&path)?.manifest["fonts"][1]["file path"],
            native_name
        );
        Ok(())
    }

    #[test]
    fn external_relative_image_is_resolved_from_original_project_in_save_as() -> Result<()> {
        let (temp, path) = fixture()?;
        let source_asset = temp.path().join("separate.png");
        fs::write(&source_asset, b"PNG bytes")?;
        let mut project = Project::open(&path)?;
        project.manifest["images"][0]["filename"] = Value::from("../separate.png");
        project.save()?;
        assert_eq!(
            project.resource_path("../separate.png")?,
            source_asset.canonicalize()?
        );
        assert!(project.resource_path("../unlisted.png").is_err());
        let target = temp.path().join("several/levels/deep/Camera.lvglp");
        project.save_as(&target)?;
        assert_eq!(
            project.manifest["images"][0]["filename"],
            "images/separate.png"
        );
        assert_eq!(
            fs::read(project.resource_path("images/separate.png")?)?,
            b"PNG bytes"
        );
        assert_eq!(fs::read(source_asset)?, b"PNG bytes");
        Ok(())
    }

    #[test]
    fn competing_save_does_not_clobber_later_edits() -> Result<()> {
        let (temp, path) = fixture()?;
        let mut first = Project::open(&path)?;
        let mut second = Project::open(&path)?;
        first.screens[0].data["name"] = json!("First");
        second.screens[0].data["name"] = json!("Second");
        first.save()?;
        assert!(second.save().is_err());
        let dst = temp.path().join("copy/Camera.lvglp");
        assert!(second.save_as(&dst).is_err());
        assert!(!dst.exists());
        assert_eq!(Project::open(&path)?.screens[0].data["name"], "First");
        Ok(())
    }

    #[test]
    fn shared_directory_excludes_other_projects_and_tools() -> Result<()> {
        let (temp, path) = fixture()?;
        let root = path.parent().unwrap();
        fs::write(root.join("Other.lvglp"), b"{}")?;
        fs::write(root.join("Other.Screen.lvglscr"), b"{}")?;
        fs::write(root.join("builder.exe"), b"unrelated")?;
        let mut p = Project::open(&path)?;
        let dst = temp.path().join("copy");
        p.save_as(&dst.join("Camera.lvglp"))?;
        for name in [
            "Other.lvglp",
            "Other.Screen.lvglscr",
            "builder.exe",
            "icons/new.png",
            "fonts/LICENSE",
        ] {
            assert!(!dst.join(name).exists());
        }
        assert!(dst.join("Camera.Retired.lvglscr").is_file());
        assert!(dst.join("icons/Spot_Miss.png").is_file());
        Ok(())
    }

    #[test]
    fn failed_save_prepares_all_paths_before_overwriting_any() -> Result<()> {
        let (_temp, path) = fixture()?;
        let dir = path.parent().unwrap();
        let manifest = fs::read(&path)?;
        let mut p = Project::open(&path)?;
        p.screens[0].data["name"] = json!("Changed");
        p.screens.push(Screen {
            path: "Camera.Retired.lvglscr".into(),
            data: json!({}),
        });
        assert!(p.save().is_err());
        assert_eq!(fs::read(&path)?, manifest);
        assert_eq!(fs::read(dir.join("Camera.Preview.lvglscr"))?, SCREEN);
        assert_eq!(
            fs::read(dir.join("Camera.Retired.lvglscr"))?,
            b"retired sidecar"
        );
        Ok(())
    }

    #[test]
    fn rejects_escaping_paths_and_preserves_unrelated_files() -> Result<()> {
        let (temp, path) = fixture()?;
        let mut p = Project::open(&path)?;
        for name in [
            "../outside",
            "C:\\outside.png",
            "/outside",
            "\\\\server\\file",
            ".. /x",
        ] {
            assert!(p.resource_path(name).is_err(), "{name}");
        }
        let occupied = temp.path().join("occupied");
        fs::create_dir(&occupied)?;
        fs::write(occupied.join("keep"), b"keep")?;
        p.save_as(&occupied.join("Camera.lvglp"))?;
        assert_eq!(fs::read(occupied.join("keep"))?, b"keep");
        p = Project::open(&path)?;
        p.screens[0].path = "../outside.lvglscr".into();
        assert!(p.save().is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(temp.path(), path.parent().unwrap().join("outside"))?;
            assert!(p.resource_path("outside/occupied/keep").is_err());
        }
        Ok(())
    }

    #[test]
    fn create_with_settings_matches_native_nondefault_screen_and_font_metadata() -> Result<()> {
        let temp = tempdir()?;
        let path = temp.path().join("Custom.lvglp");
        let options = NewProjectOptions {
            lvgl_version: LvglVersion::V7,
            screen_name: "Landing",
            color_depth: 24,
            max_font_types: 3,
            palette: None,
        };
        let p = Project::create_with_options(&path, "Custom", 580, 600, options)?;
        assert_eq!(
            p.manifest["display"],
            json!({"color depth":24,"resolution":{"width":580,"height":600}})
        );
        assert_eq!(p.screens[0].path, "Custom.Landing.lvglscr");
        assert_eq!(
            p.screens[0].data,
            json!({"name":"Landing","event callback":"","screen color":"0xffffff","widgets":[]})
        );
        let lang = p.language.unwrap();
        assert_eq!(lang["max font type"], 3);
        assert_eq!(lang["font names"], json!([vec!["montserrat 16 4bpp"; 5]]));
        let palette = json!([{"color":{"alpha":255,"red":32,"green":64,"blue":128},"index":0}]);
        let opts = NewProjectOptions {
            palette: Some(&palette),
            ..Default::default()
        };
        let custom =
            Project::create_with_options(&temp.path().join("pal/P.lvglp"), "P", 10, 20, opts)?;
        assert_eq!(custom.manifest["display"]["palette table"], palette);
        let invalid = NewProjectOptions {
            screen_name: "../X",
            ..options
        };
        let dest = temp.path().join("reject/R.lvglp");
        assert!(Project::create_with_options(&dest, "R", 10, 20, invalid).is_err());
        assert!(!dest.exists());
        Ok(())
    }

    #[test]
    fn create_uses_versioned_palette_and_refuses_existing_files() -> Result<()> {
        let temp = tempdir()?;
        let path = temp.path().join("new/New.lvglp");
        let p = Project::create(&path, "New", 1136, 640)?;
        assert_eq!(p.manifest["project"]["version"], "2.0.6");
        assert_eq!(
            p.manifest["display"]["palette table"]
                .as_array()
                .unwrap()
                .len(),
            256
        );
        assert_eq!(
            p.manifest["display"]["resolution"],
            json!({"width":1136,"height":640})
        );
        assert_eq!(Project::open(&path)?.screens[0].data["name"], "Screen_1");
        assert!(Project::create(&path, "New", 100, 100).is_err());
        Ok(())
    }
}

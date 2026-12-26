use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sportcam_builder::interface_language::InterfaceLanguage;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum InterfaceTheme {
    System,
    Light,
    #[default]
    Dark,
}

impl From<InterfaceTheme> for cpui::Appearance {
    fn from(theme: InterfaceTheme) -> Self {
        match theme {
            InterfaceTheme::System => Self::System,
            InterfaceTheme::Light => Self::Light,
            InterfaceTheme::Dark => Self::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum AccentColor {
    #[default]
    Blue,
    Green,
    Purple,
    Orange,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    #[serde(skip)]
    pub(super) file: Option<PathBuf>,
    pub pin_properties_header: bool,
    pub pin_styles_header: bool,
    pub canvas: sportcam_builder::canvas::CanvasEditing,
    pub theme: InterfaceTheme,
    pub accent: AccentColor,
    pub language: InterfaceLanguage,
    pub recent: Vec<PathBuf>,
    pub(super) positions: BTreeMap<PathBuf, super::WorkspacePosition>,
    pub(super) last_settings_tab: super::SettingsTab,
    pub reopen_last: bool,
    pub autosave_minutes: u8,
    pub undo_limit: usize,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            file: None,
            pin_properties_header: true,
            pin_styles_header: true,
            canvas: Default::default(),
            theme: InterfaceTheme::default(),
            accent: AccentColor::default(),
            language: InterfaceLanguage::default(),
            recent: vec![],
            positions: BTreeMap::new(),
            last_settings_tab: super::SettingsTab::General,
            reopen_last: true,
            autosave_minutes: 0,
            undo_limit: 24,
        }
    }
}
impl Preferences {
    fn path() -> Option<PathBuf> {
        let config = if cfg!(windows) {
            env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")))
        };
        config.map(|p| p.join("sportcam-builder").join("settings.json"))
    }
    pub fn load() -> Self {
        let path = Self::path();
        let mut s: Self = path
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.file = path;
        s.undo_limit = s.undo_limit.clamp(2, 128);
        s.autosave_minutes = s.autosave_minutes.min(10);
        s.recent.truncate(10);
        s
    }
    pub fn save(&self) -> Result<()> {
        let path = self
            .file
            .as_ref()
            .context("No user configuration directory available")?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(file.as_file_mut(), self)?;
        file.persist(path)?;
        Ok(())
    }
    pub fn opened(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.into());
        self.recent.truncate(10);
        self.positions.retain(|key, _| self.recent.contains(key));
    }
}

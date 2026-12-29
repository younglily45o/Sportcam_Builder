//! Editable page templates based on the LVGL v9.6.0 widget examples.
use crate::{
    editing,
    project::{LvglVersion, Project},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::LazyLock};

const FRAMES: [(&str, &[u8]); 3] = [
    (
        "animimg001",
        include_bytes!("../assets/examples/lvgl96/animimg001.png"),
    ),
    (
        "animimg002",
        include_bytes!("../assets/examples/lvgl96/animimg002.png"),
    ),
    (
        "animimg003",
        include_bytes!("../assets/examples/lvgl96/animimg003.png"),
    ),
];
const APPROVE: &str = include_str!("../assets/examples/lvgl96/lv_example_lottie_approve.json");

const LOGO: &[(&str, &[u8])] = &[(
    "img_example_lvgl_logo",
    include_bytes!("../assets/examples/lvgl96/img_example_lvgl_logo.png"),
)];
const BUTTON_IMAGES: &[(&str, &[u8])] = &[
    (
        "imgbtn_left",
        include_bytes!("../assets/examples/lvgl96/imgbtn_left.png"),
    ),
    (
        "imgbtn_mid",
        include_bytes!("../assets/examples/lvgl96/imgbtn_mid.png"),
    ),
    (
        "imgbtn_right",
        include_bytes!("../assets/examples/lvgl96/imgbtn_right.png"),
    ),
];

#[derive(Deserialize)]
struct Template {
    source: String,
    nodes: Vec<TemplateNode>,
}

#[derive(Deserialize)]
struct TemplateNode {
    widget: String,
    rect: [i32; 4],
    #[serde(default)]
    properties: BTreeMap<String, Value>,
    #[serde(default)]
    style: BTreeMap<String, Value>,
    #[serde(default)]
    children: Vec<TemplateNode>,
}

static TEMPLATES: LazyLock<BTreeMap<String, Template>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/examples/lvgl96/widgets.json"))
        .expect("bundled widget templates")
});

impl TemplateNode {
    fn insert(
        &self,
        screen: &mut Value,
        parent: &[usize],
        height: u32,
        scale: f64,
        offset: [i32; 2],
        images: &BTreeMap<&str, String>,
    ) -> Result<()> {
        let path = editing::add(screen, parent, &self.widget, height)?;
        let node = editing::widget_mut(screen, &path).context("Missing example widget")?;
        let [x, y, w, h] = self.rect.map(|n| (f64::from(n) * scale).round() as i32);
        node["geometry"] =
            json!({"x":x+offset[0],"y":y+offset[1],"width":w.max(1),"height":h.max(1)});
        for (key, value) in &self.properties {
            node[key] = if let Some(name) = value.as_str().and_then(|s| images.get(s)) {
                json!(name)
            } else {
                value.clone()
            };
        }
        for (group, value) in &self.style {
            node["styles"][0][group] = value.clone();
        }
        for child in &self.children {
            child.insert(screen, &path, height, scale, [0, 0], images)?;
        }
        Ok(())
    }
}

// Register all images together. Reusing a template must preserve user-owned names and files.
fn register_images<'a>(
    project: &mut Project,
    assets: &[(&'a str, &[u8])],
) -> Result<BTreeMap<&'a str, String>> {
    let mut images = project.manifest["images"]
        .as_array()
        .context("Missing images")?
        .clone();
    let mut names = BTreeMap::new();
    for &(stem, bytes) in assets {
        let path = project.stage_resource(format!("{stem}.png").as_ref(), "images", bytes)?;
        let existing = images.iter().find(|im| im["filename"] == path);
        let name = if let Some(name) = existing.and_then(|im| im["name"].as_str()) {
            name.to_owned()
        } else {
            let mut name = stem.to_owned();
            for suffix in 2.. {
                if !images.iter().any(|im| {
                    im["name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&name))
                }) {
                    break;
                }
                name = format!("{stem}_{suffix}");
            }
            images.push(json!({"name":name,"filename":path,"colorFormat":"RGBA"}));
            name
        };
        names.insert(stem, name);
    }
    project.manifest["images"] = Value::Array(images);
    Ok(names)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OfficialExample {
    Animation,
    Lottie,
    Span,
    Widget(&'static str),
}

impl OfficialExample {
    pub const ALL: [Self; 32] = [
        Self::Animation,
        Self::Lottie,
        Self::Span,
        Self::Widget("lv_arc"),
        Self::Widget("lv_bar"),
        Self::Widget("lv_btn"),
        Self::Widget("lv_btnmatrix"),
        Self::Widget("lv_calendar"),
        Self::Widget("lv_canvas"),
        Self::Widget("lv_chart"),
        Self::Widget("lv_checkbox"),
        Self::Widget("lv_dropdown"),
        Self::Widget("lv_img"),
        Self::Widget("lv_imgbtn"),
        Self::Widget("lv_kb"),
        Self::Widget("lv_label"),
        Self::Widget("lv_led"),
        Self::Widget("lv_line"),
        Self::Widget("lv_list"),
        Self::Widget("lv_menu"),
        Self::Widget("lv_msgbox"),
        Self::Widget("lv_roller"),
        Self::Widget("lv_scale"),
        Self::Widget("lv_slider"),
        Self::Widget("lv_spinbox"),
        Self::Widget("lv_spinner"),
        Self::Widget("lv_switch"),
        Self::Widget("lv_table"),
        Self::Widget("lv_tabview"),
        Self::Widget("lv_textarea"),
        Self::Widget("lv_tileview"),
        Self::Widget("lv_win"),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Animation => "Frame animation",
            Self::Lottie => "Lottie approval animation",
            Self::Span => "Styled rich text",
            Self::Widget(class) => crate::widget_catalog::WIDGETS
                .iter()
                .chain(crate::widget_catalog::LVGL96_ONLY)
                .find(|(id, _)| *id == class)
                .map_or(class, |(_, label)| *label),
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::Animation => "animimg/play",
            Self::Lottie => "lottie/from_data",
            Self::Span => "span/styling",
            Self::Widget(class) => TEMPLATES.get(class).map_or("", |t| t.source.as_str()),
        }
    }

    pub fn populate(self, project: &mut Project, screen: &mut Value) -> Result<()> {
        ensure!(
            project.lvgl_version()? == LvglVersion::V9_6,
            "Official examples require LVGL 9.6"
        );
        let resolution = &project.manifest["display"]["resolution"];
        let dimension = |key: &str| {
            resolution[key]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v > 0)
                .with_context(|| format!("Invalid display {key}"))
        };
        let (width, height) = (dimension("width")?, dimension("height")?);
        if let Self::Widget(class) = self {
            let template = TEMPLATES.get(class).context("Missing widget template")?;
            let images = match class {
                "lv_img" => register_images(project, LOGO)?,
                "lv_imgbtn" => register_images(project, BUTTON_IMAGES)?,
                _ => BTreeMap::new(),
            };
            let scale = (width as f64 / 320.).min(height as f64 / 240.).min(1.);
            let offset = [
                ((width as f64 - 320. * scale) / 2.).round() as i32,
                ((height as f64 - 240. * scale) / 2.).round() as i32,
            ];
            for node in &template.nodes {
                node.insert(screen, &[], height, scale, offset, &images)?;
            }
            return Ok(());
        }
        let (class, w, h) = match self {
            Self::Widget(_) => unreachable!(),
            Self::Animation => ("lv_animimg", 130, 170),
            Self::Lottie => ("lv_lottie", 64, 64),
            Self::Span => ("lv_span", 260, 78),
        };
        let path = editing::add(screen, &[], class, height)?;
        let node = editing::widget_mut(screen, &path).context("Missing example widget")?;
        let (w, h) = (w.min(width), h.min(height));
        node["geometry"] = json!({"x":(width-w)/2,"y":(height-h)/2,"width":w,"height":h});
        match self {
            Self::Animation => {
                let names = register_images(project, &FRAMES)?;
                node["frames"] = json!(FRAMES.map(|(stem, _)| names[stem].clone()));
            }
            Self::Widget(_) => unreachable!(),
            Self::Lottie => {
                node["animation file"] = "lv_example_lottie_approve.json".into();
                node["animation json"] = APPROVE.into();
            }
            Self::Span => {
                node["indent"] = 20.into();
                node["max lines"] = 4.into();
                node["overflow"] = "Ellipsis".into();
                node["content height"] = true.into();
                node["styles"][0]["Border"] = json!({"border_width":1,"border_color":"0xf59e0b"});
                node["styles"][0]["Padding"] =
                    json!({"pad_left":6,"pad_right":6,"pad_top":6,"pad_bottom":6});
                node["spans"] = json!([
                    {"text":"LVGL ","text_color":"0x1d4ed8","text_decor":"Underline"},
                    {"text":"renders rich text ","text_color":"0x111827"},
                    {"text":"with per-span color, ","text_color":"0xdc2626"},
                    {"text":"underline, ","text_color":"0x059669","text_decor":"Underline"},
                    {"text":"and strikethrough decoration.","text_color":"0x6b7280","text_decor":"Strikethrough"}
                ]);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::NewProjectOptions;

    #[test]
    fn all_official_pages_round_trip_and_export_native_widgets() -> Result<()> {
        use crate::{export, project::Screen, widget_catalog::lvgl96_constructor};
        let dir = tempfile::tempdir()?;
        let db = dir.path().join("Examples.sqlite");
        let mut p = Project::create_with_options(
            &db,
            "Examples",
            320,
            240,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                color_depth: 16,
                ..Default::default()
            },
        )?;
        let mut classes = std::collections::BTreeSet::new();
        for example in OfficialExample::ALL {
            let class = match example {
                OfficialExample::Widget(c) => c,
                OfficialExample::Span => "lv_span",
                OfficialExample::Lottie => "lv_lottie",
                OfficialExample::Animation => "lv_animimg",
            };
            assert!(classes.insert(class));
            let mut page = Screen::blank(
                format!("Examples.{class}.lvglscr"),
                class,
                &p.manifest["display"],
            )?;
            example.populate(&mut p, &mut page.data)?;
            assert!(
                page.data["widgets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|w| w["class"] == class)
            );
            p.screens.push(page);
        }
        assert_eq!(classes.len(), 32);
        p.save()?;
        let mut saved = Project::open(&db)?;
        let native = dir.path().join("copy");
        std::fs::create_dir(&native)?;
        let manifest = native.join("Copy.lvglp");
        saved.save_as(&manifest)?;
        let saved = Project::open(&manifest)?;
        let out = dir.path().join("out");
        export::export(&saved, &out)?;
        for page in saved.screens.iter().skip(1) {
            let class = page.data["name"].as_str().unwrap();
            let symbol = export::uiflow::screen_symbol(class);
            let source = std::fs::read_to_string(
                out.join(format!("LVGL_SPORTCAM/UIFlowLVGL/{symbol}/{symbol}.c")),
            )?;
            assert!(
                source.contains(&format!("{}_create(", lvgl96_constructor(class).unwrap())),
                "{class}"
            );
            let expected = match class {
                "lv_tileview" => "LV_DIR_TOP | LV_DIR_RIGHT",
                "lv_chart" => "LV_CHART_AXIS_SECONDARY_Y",
                "lv_menu" => "lv_menu_set_load_page_event(",
                "lv_canvas" => "lv_canvas_finish_layer(",
                "lv_table" => "last row",
                "lv_imgbtn" => "lv_imagebutton_set_src_left(",
                "lv_win" => "LV_SYMBOL_CLOSE",
                "lv_kb" => "lv_keyboard_set_textarea(",
                _ => continue,
            };
            assert!(source.contains(expected), "{class}: {expected}");
        }
        Ok(())
    }

    #[test]
    fn frame_names_and_files_do_not_overwrite_existing_images() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut project = Project::create_with_options(
            &temp.path().join("Camera.lvglp"),
            "Camera",
            320,
            240,
            NewProjectOptions {
                lvgl_version: LvglVersion::V9_6,
                ..Default::default()
            },
        )?;
        let occupied = project.stage_resource("animimg001.png".as_ref(), "images", FRAMES[2].1)?;
        project.manifest["images"] =
            json!([{"name":"AnimImg001","filename":occupied,"colorFormat":"RGBA"}]);
        let mut screen = project.screens[0].data.clone();
        OfficialExample::Animation.populate(&mut project, &mut screen)?;
        assert_eq!(screen["widgets"][0]["frames"][0], "animimg001_2");
        let images = project.manifest["images"].clone();
        assert_eq!(
            std::fs::read(project.resource_path(&occupied)?)?,
            FRAMES[2].1
        );
        assert_eq!(
            std::fs::read(project.resource_path(images[1]["filename"].as_str().unwrap())?)?,
            FRAMES[0].1
        );
        OfficialExample::Animation.populate(&mut project, &mut screen)?;
        assert_eq!(images, project.manifest["images"]);
        assert_eq!(
            screen["widgets"][0]["frames"],
            screen["widgets"][1]["frames"]
        );
        Ok(())
    }
}

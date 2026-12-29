//! Resolve widget geometry from the project's registered image resources.
use crate::project::Project;
use serde_json::Value;
use std::collections::HashMap;

const BUTTON_STATES: [&str; 6] = [
    "source released",
    "source pressed",
    "source checked released",
    "source checked pressed",
    "source disabled",
    "source checked disabled",
];

fn name(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|s| !matches!(*s, "" | "None" | "default"))
}

fn backgrounds(w: &Value) -> impl Iterator<Item = &str> {
    w["styles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|style| name(&style["Patter"]["pattern_image"]))
}

pub fn option(w: &Value) -> Option<&'static str> {
    match w["class"].as_str()? {
        "lv_img" => Some("auto size"),
        "lv_imgbtn" | "lv_animimg" | "lv_list" => Some("fit image size"),
        _ if backgrounds(w).next().is_some() || w.get("fit image size").is_some() => {
            Some("fit image size")
        }
        _ => None,
    }
}

pub fn enabled(w: &Value) -> bool {
    if w["class"] == "lv_img" {
        w["auto size"] == true
    } else {
        w["fit image size"] == true
    }
}

pub(crate) struct ImageSizes<'a> {
    project: &'a Project,
    sizes: HashMap<String, Option<(u32, u32)>>,
}

impl<'a> ImageSizes<'a> {
    pub fn new(project: &'a Project) -> Self {
        Self {
            project,
            sizes: HashMap::new(),
        }
    }

    fn lookup(&mut self, name: &str) -> Option<(u32, u32)> {
        if let Some(size) = self.sizes.get(name) {
            return *size;
        }
        let size = (|| {
            let image = self.project.manifest["images"]
                .as_array()?
                .iter()
                .find(|im| im["name"] == name)?;
            let path = self
                .project
                .resource_path(image["filename"].as_str()?)
                .ok()?;
            image::ImageReader::open(path)
                .ok()?
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()
        })();
        self.sizes.insert(name.to_owned(), size);
        size
    }

    fn size(&mut self, w: &Value) -> Option<(u32, u32)> {
        let size = match w["class"].as_str()? {
            "lv_img" => name(&w["source"]).and_then(|s| self.lookup(s)),
            "lv_animimg" => w["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(name)
                .find_map(|s| self.lookup(s)),
            "lv_imgbtn" => {
                let parts = ["released left", "source released", "released right"];
                let released = parts
                    .iter()
                    .filter_map(|k| name(&w[k]))
                    .filter_map(|s| self.lookup(s))
                    .reduce(|(x, y), (a, b)| (x.saturating_add(a), y.max(b)));
                released.or_else(|| {
                    BUTTON_STATES[1..]
                        .iter()
                        .filter_map(|k| name(&w[k]))
                        .find_map(|s| self.lookup(s))
                })
            }
            "lv_list" => w["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| name(&item["img"]))
                .find_map(|s| self.lookup(s)),
            _ => None,
        };
        size.or_else(|| backgrounds(w).find_map(|s| self.lookup(s)))
    }

    pub fn apply(&mut self, nodes: &mut Value) {
        for node in nodes.as_array_mut().into_iter().flatten() {
            if enabled(node)
                && let Some((width, height)) = self.size(node)
                && let Some(g) = node.get_mut("geometry").and_then(Value::as_object_mut)
            {
                g.insert("width".into(), width.into());
                g.insert("height".into(), height.into());
            }
            if let Some(children) = node.get_mut("children") {
                self.apply(children);
            }
        }
    }
}

impl Project {
    pub fn sync_image_sizes(&mut self) {
        let mut screens = std::mem::take(&mut self.screens);
        let mut sizes = ImageSizes::new(self);
        for screen in &mut screens {
            if let Some(nodes) = screen.data.get_mut("widgets") {
                sizes.apply(nodes);
            }
        }
        self.screens = screens;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_exporters_resolve_current_image_dimensions() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut p = Project::create(&tmp.path().join("Camera.lvglp"), "Camera", 320, 240)?;
        image::RgbaImage::new(27, 13).save(tmp.path().join("icon.png"))?;
        p.manifest["images"] = json!([{"name":"icon","filename":"icon.png"}]);
        crate::editing::add(&mut p.screens[0].data, &[], "lv_imgbtn", 240)?;
        let widget = &mut p.screens[0].data["widgets"][0];
        widget["fit image size"] = true.into();
        widget["source released"] = "icon".into();
        for version in ["7", "9.6"] {
            p.manifest["project"]["lvgl version"] = version.into();
            let out = tmp.path().join(version);
            crate::export::export(&p, &out)?;
            let c =
                std::fs::read_to_string(out.join("LVGL_SPORTCAM/UIFlowLVGL/Screen_1/Screen_1.c"))?;
            assert!(
                c.lines()
                    .any(|l| l.contains("lv_obj_set_size(") && l.contains(", 27, 13);")),
                "{version}"
            );
        }
        Ok(())
    }

    #[test]
    fn fitted_geometry_tracks_registered_assets_and_preserves_manual_geometry() -> anyhow::Result<()>
    {
        let temp = tempfile::tempdir()?;
        let mut project = Project::create(&temp.path().join("Camera.lvglp"), "Camera", 320, 240)?;
        for (name, width, height) in [("small", 13, 7), ("large", 28, 19)] {
            image::RgbaImage::new(width, height).save(temp.path().join(format!("{name}.png")))?;
        }
        project.manifest["images"] = json!([{"name":"small","filename":"small.png"},{"name":"large","filename":"large.png"}]);
        let g = json!({"x":5,"y":9,"width":60,"height":40});
        let pattern = json!([{"part":0,"state":0,"Patter":{"pattern_image":"large"}}]);
        project.screens[0].data["widgets"] = json!([{
            "class":"lv_img","auto size":true,"source":"small","geometry":g,
            "children":[
                {"class":"lv_imgbtn","fit image size":true,"source released":"large","released left":"small","geometry":g},
                {"class":"lv_animimg","fit image size":true,"frames":["small","large"],"geometry":g},
                {"class":"lv_btn","fit image size":true,"styles":pattern,"geometry":g},
                {"class":"lv_list","fit image size":true,"items":[{"img":"LV_SYMBOL_HOME"},{"img":"large"}],"geometry":g}
            ]
        }]);
        project.sync_image_sizes();
        let widget = &mut project.screens[0].data["widgets"][0];
        let geometry = |w, h| json!({"x":5,"y":9,"width":w,"height":h});
        assert_eq!(widget["geometry"], geometry(13, 7));
        for (i, (w, h)) in [(41, 19), (13, 7), (28, 19), (28, 19)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(widget["children"][i]["geometry"], geometry(w, h));
        }
        widget["source"] = "large".into();
        widget["children"][0]["fit image size"] = false.into();
        widget["children"][0]["geometry"] = g.clone();
        widget["children"][1]["frames"] = json!(["missing"]);
        project.sync_image_sizes();
        let widget = &project.screens[0].data["widgets"][0];
        assert_eq!(widget["geometry"], geometry(28, 19));
        assert_eq!(widget["children"][0]["geometry"], g);
        assert_eq!(widget["children"][1]["geometry"], geometry(13, 7));
        Ok(())
    }
}

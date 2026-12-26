//! Fonts shipped with the editor and faces registered in a project.
use serde_json::Value;

pub const DEFAULT_FONT: &str = "montserrat 16 4bpp";
pub const MONTSERRAT: &[u8] = include_bytes!("../assets/fonts/Montserrat-Regular.ttf");
pub(crate) const LICENSE: &[u8] = include_bytes!("../assets/fonts/OFL.txt");

pub(crate) fn registered_name(font: &Value) -> Option<String> {
    let name = font["name"].as_str()?;
    let size = font["size"].as_u64()?;
    let bpp = font["bpp"].as_u64()?;
    let suffix = if font["compressed"] == true {
        " compressed"
    } else {
        ""
    };
    Some(format!("{name} {size} {bpp}bpp{suffix}"))
}

pub fn choices(registrations: &Value) -> Vec<String> {
    let mut choices = vec![DEFAULT_FONT.to_owned()];
    for name in registrations
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(registered_name)
    {
        if !choices.contains(&name) {
            choices.push(name);
        }
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picker_only_lists_the_default_and_registered_faces() {
        let imported = json!({"name":"Camera 2", "size":24, "bpp":2, "compressed":true});
        let list = json!([imported, imported, {"name":"montserrat","size":16,"bpp":4}]);
        assert_eq!(
            choices(&list),
            [DEFAULT_FONT, "Camera 2 24 2bpp compressed"]
        );
    }
}

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

/// Convert a UI Designer Studio .xmc palette into the v2 display palette array.
pub fn parse_palette(input: &str) -> Result<Value> {
    let doc = roxmltree::Document::parse(input.trim_start_matches('\u{feff}'))?;
    let db = doc
        .descendants()
        .find(|n| n.has_tag_name("ICON_DB"))
        .context("Missing ICON_DB")?;
    let list = db
        .children()
        .find(|n| n.has_tag_name("LIST"))
        .context("Missing color list")?;
    let count: usize = db
        .children()
        .find(|n| n.has_tag_name("COUNT"))
        .and_then(|n| n.text())
        .context("Missing palette count")?
        .trim()
        .parse()?;
    ensure!(count > 0 && count <= 256, "Expected 1 to 256 colors");
    let mut entries = Vec::new();
    for row in list.children().filter(|n| n.has_tag_name("COLOR")) {
        let data = row
            .children()
            .find(|n| n.has_tag_name("DATA"))
            .and_then(|n| n.text())
            .context("Missing COLOR/DATA")?;
        let mut channels = [None; 3];
        for field in data.split_whitespace() {
            let (key, val) = field
                .split_once(':')
                .context("Malformed palette component")?;
            let i = ["R", "G", "B"]
                .iter()
                .position(|&s| s == key)
                .context("Unexpected palette component")?;
            ensure!(channels[i].is_none(), "Duplicate {key} component");
            channels[i] = Some(u8::from_str_radix(val, 16)?);
        }
        let [Some(red), Some(green), Some(blue)] = channels else {
            anyhow::bail!("Missing RGB component in {data}");
        };
        entries.push(json!({"index":entries.len(),"color":{"alpha":255,"red":red,"green":green,"blue":blue}}));
    }
    ensure!(
        entries.len() == count,
        "COUNT specifies {count} colors, found {}",
        entries.len()
    );
    Ok(Value::Array(entries))
}

#[test]
fn bundled_palette_has_all_rgb332_indices() {
    let palette = parse_palette(include_str!("../assets/Sportcam_RGB332.xmc")).unwrap();
    let entries = palette.as_array().unwrap();
    assert_eq!(entries.len(), 256);
    for (i, entry) in entries.iter().enumerate() {
        let levels = [0, 36, 73, 109, 146, 182, 219, 255];
        assert_eq!(
            *entry,
            json!({"index":i,"color":{
                "alpha":255,"red":levels[i >> 5],"green":levels[(i >> 2) & 7],"blue":(i & 3) * 85
            }})
        );
    }
}

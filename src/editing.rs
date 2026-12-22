use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub use crate::widget_catalog::WIDGETS;

pub fn widget<'a>(screen: &'a Value, path: &[usize]) -> Option<&'a Value> {
    let (&first, rest) = path.split_first()?;
    let mut node = screen.get("widgets")?.get(first)?;
    for &i in rest {
        node = node.get("children")?.get(i)?;
    }
    Some(node)
}

pub fn widget_mut<'a>(screen: &'a mut Value, path: &[usize]) -> Option<&'a mut Value> {
    let (&first, rest) = path.split_first()?;
    let mut node = screen.get_mut("widgets")?.get_mut(first)?;
    for &i in rest {
        node = node.get_mut("children")?.get_mut(i)?;
    }
    Some(node)
}

fn children_mut<'a>(screen: &'a mut Value, parent: &[usize]) -> Result<&'a mut Vec<Value>> {
    if parent.is_empty() {
        return screen["widgets"]
            .as_array_mut()
            .context("Missing widgets array");
    }
    let node = widget_mut(screen, parent).context("Parent widget no longer exists")?;
    ensure!(node.is_object(), "Invalid parent layer");
    if node.get("children").is_none_or(Value::is_null) {
        node["children"] = json!([]);
    }
    node["children"]
        .as_array_mut()
        .context("Invalid children array")
}

pub fn walk<'a>(nodes: &'a [Value], visit: &mut impl FnMut(&'a Value)) {
    for n in nodes {
        visit(n);
        if let Some(children) = n["children"].as_array() {
            walk(children, visit);
        }
    }
}

fn names(screen: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Some(nodes) = screen["widgets"].as_array() {
        walk(nodes, &mut |w| {
            if let Some(name) = w["name"].as_str() {
                out.insert(name.into());
            }
        });
    }
    out
}

fn available_name(used: &mut HashSet<String>, stem: &str) -> String {
    if used.insert(stem.to_string()) {
        return stem.into();
    }
    for i in 2.. {
        let s = format!("{stem}_{i}");
        if used.insert(s.clone()) {
            return s;
        }
    }
    unreachable!()
}

fn rename(node: &mut Value, used: &mut HashSet<String>, text_areas: &mut HashMap<String, String>) {
    let stem = node["name"].as_str().unwrap_or("widget");
    let name = available_name(used, stem);
    if node["class"] == "lv_textarea" && name != stem {
        text_areas.insert(stem.to_owned(), name.clone());
    }
    node["name"] = name.into();
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            rename(child, used, text_areas);
        }
    }
}

fn rebind_keyboards(node: &mut Value, text_areas: &HashMap<String, String>) {
    if node["class"] == "lv_kb"
        && let Some(name) = node["assign text area"]
            .as_str()
            .and_then(|n| text_areas.get(n))
    {
        node["assign text area"] = name.clone().into();
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            rebind_keyboards(child, text_areas);
        }
    }
}

fn copy_branch(screen: &Value, widget: &Value) -> Value {
    let mut copy = widget.clone();
    let mut text_areas = HashMap::new();
    rename(&mut copy, &mut names(screen), &mut text_areas);
    if !text_areas.is_empty() {
        rebind_keyboards(&mut copy, &text_areas);
    }
    copy
}

pub fn paste(screen: &mut Value, parent: &[usize], clipboard: &Value) -> Result<Vec<usize>> {
    layer_origin(screen, parent, true)?;
    let copy = copy_branch(screen, clipboard);
    let children = children_mut(screen, parent)?;
    let mut path = parent.to_vec();
    path.push(children.len());
    children.push(copy);
    Ok(path)
}

pub fn duplicate(screen: &mut Value, path: &[usize]) -> Result<Vec<usize>> {
    let copy = copy_branch(screen, widget(screen, path).context("Select a widget")?);
    let (&i, parent) = path.split_last().context("Empty selection")?;
    children_mut(screen, parent)?.insert(i + 1, copy);
    let mut next = parent.to_vec();
    next.push(i + 1);
    Ok(next)
}

pub fn cut(screen: &mut Value, path: &[usize]) -> Result<Value> {
    let (&index, parent) = path.split_last().context("Select a widget to cut")?;
    layer_origin(screen, path, false)?;
    Ok(children_mut(screen, parent)?.remove(index))
}

pub fn remove(screen: &mut Value, path: &[usize]) -> Result<()> {
    let (&i, parent) = path.split_last().context("Select a widget")?;
    ensure!(widget(screen, path).is_some(), "Widget no longer exists");
    children_mut(screen, parent)?.remove(i);
    Ok(())
}

pub fn reorder(screen: &mut Value, path: &[usize], delta: isize) -> Result<Vec<usize>> {
    let (&index, parent) = path.split_last().context("Select a widget")?;
    let list = children_mut(screen, parent)?;
    let next = index
        .checked_add_signed(delta)
        .filter(|&i| i < list.len())
        .context("Already at the edge of this layer")?;
    ensure!(index < list.len(), "Widget no longer exists");
    list.swap(index, next);
    let mut path = parent.to_vec();
    path.push(next);
    Ok(path)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Before,
    Inside,
    After,
}

/// Offset from the outer widget to coordinates used by its children.
pub fn content_offset(w: &Value) -> [i64; 2] {
    match w["class"].as_str() {
        Some("lv_win") => [0, w["header height"].as_i64().unwrap_or(32).clamp(1, 31768)],
        Some("lv_tileview") => {
            let offset = |axis: &str, size: &str| {
                -w[axis].as_i64().unwrap_or(0).clamp(0, 31768)
                    * w["geometry"][size].as_i64().unwrap_or(0).clamp(0, 31768)
            };
            [offset("active x", "width"), offset("active y", "height")]
        }
        _ => [0, 0],
    }
}

fn layer_origin(screen: &Value, path: &[usize], content: bool) -> Result<[i64; 2]> {
    let mut origin = [0_i64; 2];
    let mut nodes = &screen["widgets"];
    for (depth, &index) in path.iter().enumerate() {
        let node = nodes.get(index).context("Layer no longer exists")?;
        ensure!(node["locked"] != true, "Layer is locked");
        for (total, key) in origin.iter_mut().zip(["x", "y"]) {
            let v = &node["geometry"][key];
            if !v.is_null() {
                *total = total
                    .checked_add(v.as_i64().context("Invalid layer position")?)
                    .context("Layer position is out of range")?;
            }
        }
        if content || depth + 1 < path.len() {
            for (total, offset) in origin.iter_mut().zip(content_offset(node)) {
                *total = total
                    .checked_add(offset)
                    .context("Layer position is out of range")?;
            }
        }
        nodes = &node["children"];
    }
    Ok(origin)
}

/// Move the whole subtree. All paths supplied by the tree refer to the pre-move screen.
pub fn move_layer(
    screen: &mut Value,
    from: &[usize],
    target: &[usize],
    placement: Placement,
) -> Result<Vec<usize>> {
    let (&old_index, old_parent) = from.split_last().context("Select a widget to move")?;
    let node = widget(screen, from).context("Layer no longer exists")?;
    ensure!(node.is_object(), "Invalid layer");
    let origin = layer_origin(screen, from, false)?;
    let (parent, mut slot) = match placement {
        Placement::Inside => {
            let children = if target.is_empty() {
                &screen["widgets"]
            } else {
                let parent = widget(screen, target).context("Parent no longer exists")?;
                ensure!(parent.is_object(), "Invalid parent layer");
                &parent["children"]
            };
            ensure!(
                children.is_null() || children.is_array(),
                "Invalid children array"
            );
            (target, children.as_array().map_or(0, Vec::len))
        }
        Placement::Before | Placement::After => {
            let (&index, parent) = target.split_last().context("Select a sibling layer")?;
            ensure!(widget(screen, target).is_some(), "Target no longer exists");
            (parent, index + usize::from(placement == Placement::After))
        }
    };
    ensure!(
        !parent.starts_with(from),
        "Cannot move a layer inside its own subtree"
    );
    let parent_origin = layer_origin(screen, parent, true)?;
    let mut new_parent = parent.to_vec();
    let mut position = None;
    if parent == old_parent {
        if old_index < slot {
            slot -= 1;
        }
        if old_index == slot {
            return Ok(from.to_vec());
        }
    } else {
        ensure!(
            node["geometry"].is_null() || node["geometry"].is_object(),
            "Invalid layer geometry"
        );
        let x = origin[0]
            .checked_sub(parent_origin[0])
            .context("Layer x is out of range")?;
        let y = origin[1]
            .checked_sub(parent_origin[1])
            .context("Layer y is out of range")?;
        ensure!(
            i16::try_from(x).is_ok() && i16::try_from(y).is_ok(),
            "Position outside LVGL coordinate range"
        );
        position = Some([x, y]);
        // Removing an earlier sibling also shifts every path below that sibling.
        if new_parent.starts_with(old_parent)
            && let Some(i) = new_parent.get_mut(old_parent.len())
            && *i > old_index
        {
            *i -= 1;
        }
    }
    let mut moved = children_mut(screen, old_parent)?.remove(old_index);
    if let Some([x, y]) = position {
        moved["geometry"]["x"] = x.into();
        moved["geometry"]["y"] = y.into();
    }
    children_mut(screen, &new_parent)?.insert(slot, moved);
    new_parent.push(slot);
    Ok(new_parent)
}

pub fn add(
    screen: &mut Value,
    parent: &[usize],
    class: &str,
    display_height: u32,
) -> Result<Vec<usize>> {
    layer_origin(screen, parent, true)?;
    let (_, kind) = WIDGETS
        .iter()
        .chain(crate::widget_catalog::LVGL96_ONLY)
        .find(|(c, _)| *c == class)
        .context("Unknown widget class")?;
    let stem = kind.to_ascii_lowercase().replace(' ', "_");
    let used = names(screen);
    let name = (1..)
        .map(|i| format!("{stem}_{i}"))
        .find(|n| !used.contains(n))
        .unwrap();
    let mut w = crate::widget_catalog::properties_for_display(class, display_height)
        .context("Missing widget defaults")?;
    if let Some(parent) = widget(screen, parent).filter(|w| w["class"] == "lv_tileview") {
        let [x, y] = content_offset(parent);
        w["geometry"]["x"] = (-x).into();
        w["geometry"]["y"] = (-y).into();
    }
    let fields = w.as_object_mut().unwrap();
    fields.entry("click").or_insert(Value::Bool(false));
    fields.extend(json!({"class":class,"widget":kind,"name":name,"drag":false,"hidden":false,"locked":false,"event callback":""}).as_object().unwrap().clone());
    let list = children_mut(screen, parent)?;
    let mut path = parent.to_vec();
    path.push(list.len());
    list.push(w);
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pasted_leaves_and_legacy_null_children_accept_new_widgets() {
        let mut screen = json!({"widgets": [{"name": "group", "children": null}]});
        let path = paste(&mut screen, &[], &json!({"name":"leaf"})).unwrap();
        assert!(widget(&screen, &path).unwrap().get("children").is_none());
        for parent in [vec![0], path] {
            let child = add(&mut screen, &parent, "lv_label", 240).unwrap();
            assert_eq!(widget(&screen, &child).unwrap()["class"], "lv_label");
        }
    }
    #[test]
    fn subtree_moves_preserve_descendants_and_rejected_moves_leave_screen_intact() {
        let mut screen = json!({"widgets":[{"name":"a","geometry":{"x":55,"y":12},
            "children":[{"name":"child","vendor":23}]},
            {"name":"b","geometry":{"x":70,"y":8},"children":null},{"name":"locked","locked":true},
            {"name":"bad","children":"invalid"}]});
        let original = screen.clone();
        for (source, target) in [
            (&[0][..], &[0, 0][..]),
            (&[0], &[0]),
            (&[0], &[2]),
            (&[2], &[]),
            (&[0], &[3]),
        ] {
            assert!(move_layer(&mut screen, source, target, Placement::Inside).is_err());
            assert_eq!(screen, original);
        }
        assert_eq!(
            move_layer(&mut screen, &[0], &[1], Placement::Inside).unwrap(),
            [0, 0]
        );
        let moved = widget(&screen, &[0, 0]).unwrap();
        assert_eq!(moved["geometry"], json!({"x":-15,"y":4}));
        assert_eq!(moved["children"], original["widgets"][0]["children"]);
        assert_eq!(
            move_layer(&mut screen, &[0, 0], &[0], Placement::Before).unwrap(),
            [0]
        );
        assert_eq!(screen["widgets"][0], original["widgets"][0]);
    }
    #[test]
    fn paste_rebinds_keyboards_only_to_text_areas_in_the_copied_branch() {
        let branch = json!({"name":"group","children":[
            {"class":"lv_kb","name":"internal","assign text area":"entry"},
            {"class":"lv_kb","name":"external","assign text area":"outside"},
            {"class":"lv_textarea","name":"entry"}
        ]});
        let mut screen = json!({"widgets":[branch,{"class":"lv_textarea","name":"outside"}]});
        let path = paste(&mut screen, &[], &branch).unwrap();
        let children = &widget(&screen, &path).unwrap()["children"];
        assert_eq!(children[0]["assign text area"], children[2]["name"]);
        assert_eq!(children[1]["assign text area"], "outside");
        assert_eq!(screen["widgets"][0], branch);
    }

    #[test]
    fn nested_edit_does_not_rename_the_original_or_duplicate_names() {
        let mut s = json!({"widgets":[]});
        let a = add(&mut s, &[], "lv_cont", 600).unwrap();
        let child = add(&mut s, &a, "lv_label", 600).unwrap();
        let dup = duplicate(&mut s, &a).unwrap();
        assert_eq!(widget(&s, &child).unwrap()["name"], "label_1");
        assert_eq!(widget(&s, &[1, 0]).unwrap()["name"], "label_1_2");
        let moved = reorder(&mut s, &dup, -1).unwrap();
        remove(&mut s, &moved).unwrap();
        assert_eq!(widget(&s, &[0, 0]).unwrap()["name"], "label_1");
    }
}

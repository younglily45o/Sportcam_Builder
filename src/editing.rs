use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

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

pub fn selected_roots(selection: &BTreeSet<Vec<usize>>) -> Vec<Vec<usize>> {
    let mut roots: Vec<Vec<usize>> = Vec::new();
    for path in selection {
        if !path.is_empty() && !roots.last().is_some_and(|root| path.starts_with(root)) {
            roots.push(path.clone());
        }
    }
    roots
}

/// Move the selected roots together by one pixel in their parent coordinates.
pub fn nudge(
    screen: &mut Value,
    selected: &[usize],
    layers: &BTreeSet<Vec<usize>>,
    axis: &str,
    delta: i64,
) -> bool {
    let roots = if layers.contains(selected) {
        selected_roots(layers)
    } else {
        vec![selected.to_vec()]
    };
    let mut positions = Vec::with_capacity(roots.len());
    for path in roots {
        let Some(w) = widget(screen, &path) else {
            return false;
        };
        if (1..=path.len()).any(|depth| {
            widget(screen, &path[..depth])
                .is_some_and(|w| w["locked"] == true || w["hidden"] == true)
        }) {
            return false;
        }
        let Some(position) = w["geometry"][axis]
            .as_i64()
            .and_then(|v| v.checked_add(delta))
            .filter(|v| (-32768..=32767).contains(v))
        else {
            return false;
        };
        positions.push((path, position));
    }
    for (path, position) in positions {
        widget_mut(screen, &path).unwrap()["geometry"][axis] = position.into();
    }
    true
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

/// Express a copied selection relative to its nearest shared parent so that
/// pasting branches from different containers preserves their arrangement.
pub fn copy_layers(screen: &Value, paths: &[Vec<usize>]) -> Result<Vec<Value>> {
    let first = paths
        .first()
        .and_then(|p| p.split_last())
        .context("Select a widget")?;
    let mut common = first.1;
    for p in paths {
        let (_, parent) = p.split_last().context("Select a widget")?;
        common = &common[..common
            .iter()
            .zip(parent)
            .take_while(|(a, b)| a == b)
            .count()];
    }
    let base = read_layer_origin(screen, common, true, false)?;
    paths
        .iter()
        .map(|path| {
            let mut branch = widget(screen, path)
                .context("Layer no longer exists")?
                .clone();
            if &path[..path.len() - 1] != common {
                let origin = read_layer_origin(screen, path, false, false)?;
                for (axis, key) in ["x", "y"].into_iter().enumerate() {
                    let offset = origin[axis]
                        .checked_sub(base[axis])
                        .context("Layer position is out of range")?;
                    ensure!(
                        i16::try_from(offset).is_ok(),
                        "Position outside LVGL coordinate range"
                    );
                    ensure!(
                        branch["geometry"].is_object() || branch["geometry"].is_null(),
                        "Invalid layer geometry"
                    );
                    branch["geometry"][key] = offset.into();
                }
            }
            Ok(branch)
        })
        .collect()
}

fn copied_branches(screen: &Value, widgets: &[Value]) -> Vec<Value> {
    let mut copies = widgets.to_vec();
    let mut used = names(screen);
    let mut text_areas = HashMap::new();
    for node in &mut copies {
        rename(node, &mut used, &mut text_areas);
    }
    for node in &mut copies {
        rebind_keyboards(node, &text_areas);
    }
    copies
}

pub fn paste_branches(
    screen: &mut Value,
    parent: &[usize],
    widgets: &[Value],
) -> Result<Vec<Vec<usize>>> {
    layer_origin(screen, parent, true)?;
    let copies = copied_branches(screen, widgets);
    let children = children_mut(screen, parent)?;
    let start = children.len();
    children.extend(copies);
    Ok((start..children.len())
        .map(|i| [parent, &[i]].concat())
        .collect())
}

pub fn paste(screen: &mut Value, parent: &[usize], widget: &Value) -> Result<Vec<usize>> {
    Ok(paste_branches(screen, parent, std::slice::from_ref(widget))?.remove(0))
}

pub fn duplicate_branches(screen: &mut Value, paths: &[Vec<usize>]) -> Result<Vec<Vec<usize>>> {
    // Capture all roots before inserting so references across branches can be rebound.
    let branches = paths
        .iter()
        .map(|p| widget(screen, p).cloned().context("Select a widget"))
        .collect::<Result<Vec<_>>>()?;
    let copies = copied_branches(screen, &branches);
    let mut draft = screen.clone();
    let mut inserted: Vec<Vec<usize>> = Vec::new();
    for (path, copy) in paths.iter().zip(copies).rev() {
        let (&i, parent) = path.split_last().context("Empty selection")?;
        let slot = i + 1;
        children_mut(&mut draft, parent)?.insert(slot, copy);
        for other in &mut inserted {
            if other.starts_with(parent)
                && let Some(n) = other.get_mut(parent.len())
                && *n >= slot
            {
                *n += 1;
            }
        }
        inserted.push([parent, &[slot]].concat());
    }
    inserted.reverse();
    *screen = draft;
    Ok(inserted)
}

pub fn duplicate(screen: &mut Value, path: &[usize]) -> Result<Vec<usize>> {
    Ok(duplicate_branches(screen, &[path.to_vec()])?.remove(0))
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
    read_layer_origin(screen, path, content, true)
}

fn read_layer_origin(
    screen: &Value,
    path: &[usize],
    content: bool,
    check_lock: bool,
) -> Result<[i64; 2]> {
    let mut origin = [0_i64; 2];
    let mut nodes = &screen["widgets"];
    for (depth, &index) in path.iter().enumerate() {
        let node = nodes.get(index).context("Layer no longer exists")?;
        ensure!(!check_lock || node["locked"] != true, "Layer is locked");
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

fn widget_defaults(class: &str, display_height: u32) -> Option<Value> {
    let mut widget = crate::widget_catalog::properties_for_display(class, display_height)?;
    let fields = widget.as_object_mut()?;
    fields.entry("click").or_insert(false.into());
    for key in ["drag", "hidden", "locked"] {
        fields.insert(key.into(), false.into());
    }
    fields.insert("event callback".into(), "".into());
    Some(widget)
}

/// Restore the inspector tab from the same template used to create this widget.
pub fn reset_defaults(widget: &mut Value, display_height: u32, styles: bool) -> bool {
    let Some(class) = widget["class"].as_str() else {
        return false;
    };
    let Some(Value::Object(mut defaults)) = widget_defaults(class, display_height) else {
        return false;
    };
    let default_styles = defaults.remove("styles").unwrap();
    if styles {
        if widget["styles"] == default_styles {
            return false;
        }
        widget["styles"] = default_styles;
        return true;
    }

    // Version-specific options use implicit defaults when absent.
    let optional = crate::widget_catalog::lvgl96_options(class);
    let span = class == "lv_span";
    let fields = widget.as_object_mut().unwrap();
    let mut changed = false;
    for key in optional
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, _)| k.as_str())
        .chain(["fit image size"])
        .chain(
            ["indent", "max lines", "overflow", "content height"]
                .into_iter()
                .filter(|_| span),
        )
    {
        if !defaults.contains_key(key) {
            changed |= fields.remove(key).is_some();
        }
    }
    for axis in ["x", "y"] {
        if let Some(position) = fields.get("geometry").and_then(|g| g.get(axis)) {
            defaults["geometry"][axis] = position.clone();
        }
    }
    for (key, value) in defaults {
        if fields.get(&key) != Some(&value) {
            fields.insert(key, value);
            changed = true;
        }
    }
    changed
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
    let mut w = widget_defaults(class, display_height).context("Missing widget defaults")?;
    if let Some(parent) = widget(screen, parent).filter(|w| w["class"] == "lv_tileview") {
        let [x, y] = content_offset(parent);
        w["geometry"]["x"] = (-x).into();
        w["geometry"]["y"] = (-y).into();
    }
    let fields = w.as_object_mut().unwrap();
    fields.extend(
        json!({"class":class,"widget":kind,"name":name})
            .as_object()
            .unwrap()
            .clone(),
    );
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
    fn batch_copy_preserves_layout_references_and_nested_selection() {
        let mut screen = json!({"widgets":[
            {"name":"group","geometry":{"x":30,"y":10},"children":[
                {"name":"entry","class":"lv_textarea","geometry":{"x":5,"y":2},"children":[{"name":"caption"}]}]},
            {"name":"keyboard","class":"lv_kb","assign text area":"entry","geometry":{"x":80,"y":20}}]});
        let roots = selected_roots(&BTreeSet::from([vec![0, 0], vec![0, 0, 0], vec![1]]));
        let copies = copy_layers(&screen, &roots).unwrap();
        assert_eq!(copies.len(), 2);
        assert_eq!(copies[0]["geometry"], json!({"x":35,"y":12}));
        let pasted = paste_branches(&mut screen, &[], &copies).unwrap();
        assert_eq!(pasted, [vec![2], vec![3]]);
        assert_eq!(
            screen["widgets"][3]["assign text area"],
            screen["widgets"][2]["name"]
        );
        assert_eq!(screen["widgets"][1]["assign text area"], "entry");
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

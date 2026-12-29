use super::{OfficialExample, Page, Studio, inspector};
use cpui::{Bitmap, IconName, Response, TreeUi, Ui};
use serde_json::Value;
use sportcam_builder::interface_language::translator;
use sportcam_builder::{canvas::ToolboxWidget, editing};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq)]
enum SidePanel {
    Widgets,
    Layers,
    Inspector,
}

impl Studio {
    pub(super) fn design(&mut self, ui: &mut Ui<'_>) {
        if self.project.is_none() {
            return;
        }
        let mut widths = ui.local("design-pane-widths", || (204., 308., 325.));
        if self.preview {
            self.design_canvas(ui);
        } else if ui.available_width() < 204. + 308. + 520. {
            // Below the width needed by both docks and the canvas, share one dock.
            let mut width = ui.local("compact-dock-width", || 260.);
            ui.resizable(&mut width)
                .min(224)
                .max(380)
                .min_rest(440)
                .first(|ui| self.compact_dock(ui))
                .second(|ui| self.design_canvas(ui));
            ui.local_mut("compact-dock-width", || width, |saved| *saved = width);
        } else {
            ui.resizable(&mut widths.0)
                .min(175)
                .max(440)
                .min_rest(520)
                .first(|ui| self.toolbox(ui))
                .second(|ui| {
                    ui.resizable(&mut widths.1)
                        .size_second()
                        .min(220)
                        .max(520)
                        .min_rest(295)
                        .first(|ui| self.design_canvas(ui))
                        .second(|ui| {
                            ui.resizable(&mut widths.2)
                                .vertical()
                                .min(110)
                                .min_rest(210)
                                .first(|ui| self.scene_tree(ui))
                                .second(|ui| self.inspector_panel(ui));
                        });
                });
        }
        ui.local_mut("design-pane-widths", || widths, |kept| *kept = widths);
    }

    fn inspector_panel(&mut self, ui: &mut Ui<'_>) {
        let surface = ui.theme().surface;
        let styles = self.selection.is_some() && self.show_styles;
        let pinned = if styles {
            self.preferences.pin_styles_header
        } else {
            self.preferences.pin_properties_header
        };
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let key = (
            project.manifest_path.clone(),
            self.screen,
            self.selection.clone(),
        );
        ui.key(("inspector-view", key), |ui| {
            let mut view = ui.local("view", inspector::InspectorView::default);
            let mut area = None;
            ui.key((styles, pinned), |ui| {
                if pinned {
                    ui.column()
                        .fill()
                        .p(12)
                        .bg(surface)
                        .gap(6)
                        .children(|ui| self.inspector(ui, styles, pinned, &mut area, &mut view));
                } else {
                    area = Some(
                        ui.scroll()
                            .fill()
                            .p(12)
                            .bg(surface)
                            .gap(6)
                            .children_with_response(|ui| {
                                self.inspector(ui, styles, pinned, &mut None, &mut view)
                            })
                            .1,
                    );
                }
            });
            if let Some(area) = area {
                let offset = &mut view.offsets[usize::from(styles)][usize::from(pinned)];
                if view.active != Some((styles, pinned)) {
                    ui.set_scroll_offset(&area, *offset);
                } else {
                    *offset = ui.scroll_offset(&area);
                }
                view.active = Some((styles, pinned));
            }
            ui.local_mut("view", inspector::InspectorView::default, |saved| {
                *saved = view
            });
        });
    }

    fn compact_dock(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let mut panel = ui.local("compact-dock-tab", || SidePanel::Widgets);
        let surface = ui.theme().surface;
        ui.column().fill().bg(surface).children(|ui| {
            ui.row().w_fill().p(8).children(|ui| {
                ui.segmented(&mut panel)
                    .small()
                    .aria_label(tr("Design panels"))
                    .children(|tabs| {
                        tabs.item(SidePanel::Widgets, tr("Widgets"));
                        tabs.item(SidePanel::Layers, tr("Layers"));
                        tabs.item(SidePanel::Inspector, tr("Inspector"));
                    });
            });
            ui.separator();
            match panel {
                SidePanel::Widgets => ui.key("tools", |ui| self.toolbox(ui)),
                SidePanel::Layers => ui.key("scene", |ui| self.scene_tree(ui)),
                SidePanel::Inspector => ui.key("inspector", |ui| self.inspector_panel(ui)),
            }
        });
        ui.local_mut("compact-dock-tab", || panel, |saved| *saved = panel);
    }

    fn toolbox(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let surface = ui.theme().surface;
        ui.column().fill().bg(surface).p(10).gap(8).children(|ui| {
            super::panel_heading(ui, IconName::Modules, "Widget box");
            ui.text_input(&mut self.widget_filter)
                .icon(IconName::Search)
                .placeholder(tr("Filter widgets"))
                .aria_label(tr("Filter widgets"));
            let query = self.widget_filter.trim().to_lowercase();
            let modern = self
                .project
                .as_ref()
                .is_some_and(|p| p.lvgl_version().ok() == Some(super::LvglVersion::V9_6));
            let can_add = !self.canvas.is_running()
                && self
                    .project
                    .as_ref()
                    .is_some_and(|p| self.screen < p.screens.len());
            ui.scroll().fill().gap(4).children(|ui| {
                for (index, group) in ["Display", "Input", "Layout"].into_iter().enumerate() {
                    let mut widgets = editing::WIDGETS
                        .iter()
                        .chain(if modern {
                            sportcam_builder::widget_catalog::LVGL96_ONLY
                        } else {
                            &[]
                        })
                        .copied()
                        .filter(|&(class, name)| {
                            let section = match class {
                                "lv_tileview" | "lv_win" | "lv_cont" | "lv_page" | "lv_tabview"
                                | "lv_list" | "lv_table" | "lv_menu" => "Layout",
                                "lv_btn" | "lv_btnmatrix" | "lv_imgbtn" | "lv_textarea"
                                | "lv_checkbox" | "lv_cpicker" | "lv_dropdown" | "lv_kb"
                                | "lv_roller" | "lv_slider" | "lv_spinbox" | "lv_switch" => "Input",
                                _ => "Display",
                            };
                            (!modern
                                || sportcam_builder::widget_catalog::lvgl96_constructor(class)
                                    .is_some())
                                && section == group
                                && (name.to_lowercase().contains(&query)
                                    || tr(name).to_lowercase().contains(&query)
                                    || class.contains(&query))
                        })
                        .peekable();
                    if widgets.peek().is_some() {
                        let searching = !query.is_empty();
                        let mut expanded = self.toolbox_open[index];
                        ui.key((group, query.as_str()), |ui| {
                            let section = ui.collapsible(tr(group));
                            let section = if searching {
                                section.default_open(true)
                            } else {
                                section.open(&mut expanded)
                            };
                            section.children(|ui| {
                                ui.column().w_fill().items_start().gap(1).children(|ui| {
                                    for (class, name) in widgets {
                                        ui.key(class, |ui| {
                                            self.tool_button(ui, class, name, can_add);
                                        });
                                    }
                                })
                            });
                        });
                        if !searching {
                            self.toolbox_open[index] = expanded;
                        }
                    }
                }
                let mut matches = sportcam_builder::widget_catalog::LVGL96_ONLY
                    .iter()
                    .map(|&(class, name)| (name, class))
                    .filter(|(_, class)| {
                        !modern
                            || sportcam_builder::widget_catalog::lvgl96_constructor(class).is_none()
                    })
                    .filter(|(name, class)| {
                        name.to_lowercase().contains(&query)
                            || tr(name).to_lowercase().contains(&query)
                            || class.contains(&query)
                    })
                    .peekable();
                if matches.peek().is_some() {
                    ui.key(("newer widgets", query.as_str()), |ui| {
                        ui.collapsible(tr(if modern {
                            "Unavailable in this editor"
                        } else {
                            "Requires newer LVGL"
                        }))
                        .default_open(!query.is_empty())
                        .children(|ui| {
                            for (name, class) in matches {
                                ui.text(format_args!("{} ({class})", tr(name))).muted();
                            }
                        });
                    });
                }
            });
            ui.checkbox(&mut self.as_child, tr("Add inside selection"));
            ui.separator();
            ui.row().gap(4).children(|ui| {
                for (kind, label) in ["Images", "Fonts"].into_iter().enumerate() {
                    if ui.button(tr(label)).small().clicked() {
                        self.asset_kind = kind;
                        self.asset_selection = super::library::ResourceSelection::single(0);
                        self.page = Page::Resources;
                    }
                }
            });
        });
    }

    fn tool_button(&mut self, ui: &mut Ui<'_>, class: &'static str, name: &str, can_add: bool) {
        let tr = translator(ui);
        let picture: cpui::IconSource = match class {
            "lv_animimg" => widget_icon("lv_img").into(),
            "lv_lottie" => IconName::Play.into(),
            "lv_span" => widget_icon("lv_label").into(),
            "lv_menu" => widget_icon("lv_list").into(),
            "lv_scale" => widget_icon("lv_lmeter").into(),
            "lv_canvas" => IconName::Brush.into(),
            "lv_tileview" => IconName::Modules.into(),
            "lv_win" => IconName::FloatingWindow.into(),
            _ => widget_icon(class).into(),
        };
        let name = tr(name);
        let button = ui.button(name);
        let button = if self.selected_tool == Some(class) {
            button.primary()
        } else {
            button.ghost()
        }
        .icon(picture.clone())
        .disabled(!can_add)
        .tooltip(format_args!(
            "{name} · {}",
            tr("Double-click to add, or drag onto the canvas.")
        ))
        .response();
        if can_add && ui.drag_source(&button, || ToolboxWidget { class }) {
            self.selected_tool = Some(class);
            ui.drag_preview(|ui| {
                ui.button(name).ghost().icon(picture);
            });
        }
        if button.clicked() {
            self.selected_tool = Some(class);
            if can_add && button.double_clicked() {
                self.widget_action(WidgetAction::Add(class));
            }
        }
    }

    fn scene_tree(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        let surface = ui.theme().surface;
        ui.column().fill().bg(surface).p(10).gap(5).children(|ui| {
            ui.row().w_fill().gap(4).children(|ui| {
                super::panel_heading(ui, IconName::Monitor, "Screens");
                ui.spacer();
                let add = ui
                    .button(tr("Add screen"))
                    .tooltip(tr("Add screen"))
                    .icon(IconName::Plus)
                    .icon_only()
                    .small()
                    .response();
                if add.clicked() {
                    self.new_screen = Some((String::new(), false, OfficialExample::Animation));
                }
                let remove = ui
                    .button(tr("Unregister selected screen"))
                    .tooltip(tr("Unregister selected screen"))
                    .icon(IconName::Minus)
                    .icon_only()
                    .small()
                    .disabled(self.project.as_ref().is_none_or(|p| p.screens.is_empty()))
                    .response();
                if remove.clicked() {
                    self.remove_screen = true;
                }
            });
            let project = self.project.as_ref().unwrap();
            let screens: Vec<_> = project
                .screens
                .iter()
                .enumerate()
                .map(|(i, screen)| (i, screen.data["name"].as_str().unwrap_or(&screen.path)))
                .collect();
            if ui
                .select(&mut self.screen, &screens)
                .w_fill()
                .small()
                .aria_label(tr("Current screen"))
                .changed()
            {
                self.clear_selection();
            }
            ui.separator();
            super::panel_heading(ui, IconName::ListTree, "Layers");
            let Some(screen) = self
                .project
                .as_ref()
                .and_then(|p| p.screens.get(self.screen))
            else {
                return;
            };
            if let Some(lead) = &self.selection
                && !self.layer_selection.contains(lead)
            {
                self.layer_selection = BTreeSet::from([lead.clone()]);
            } else if self.selection.is_none() {
                self.layer_selection.clear();
            }
            let mut drag = LayerTreeDrag {
                screen: self.screen,
                editing: !self.canvas.is_running(),
                movement: None,
                can_paste: self.clipboard.is_some(),
                context_row: None,
                command: None,
            };
            ui.key(&screen.path, |ui| {
                ui.scroll().fill().children(|ui| {
                    let mut chosen = Some(self.selection.clone().unwrap_or_default());
                    ui.tree(&mut chosen)
                        .selection(&mut self.layer_selection)
                        .expanded(&mut self.open_layers)
                        .children(|tree| {
                            let name = screen.data["name"].as_str().unwrap_or("Screen");
                            let root = tree.item(vec![], name).icon(IconName::Layers);
                            let response = root.children(|tree| {
                                if let Some(nodes) = screen.data["widgets"].as_array() {
                                    draw_tree(tree, nodes, &mut Vec::new(), false, &mut drag);
                                }
                            });
                            drag.row(tree.ui(), &response, &[], name, false, false);
                        });
                    self.layer_selection.remove(&Vec::new());
                    let selection = drag
                        .context_row
                        .take()
                        .or(chosen)
                        .filter(|p| self.layer_selection.contains(p))
                        .or_else(|| self.layer_selection.last().cloned());
                    if selection != self.selection {
                        self.selection = selection;
                        self.raw = None;
                    }
                });
            });
            if let Some(command) = drag.command {
                self.widget_action(command);
            }
            if let Some((source, target, placement)) = drag.movement {
                let screen = &mut self.project.as_mut().unwrap().screens[self.screen].data;
                let roots = if self.layer_selection.contains(&source) {
                    editing::selected_roots(&self.layer_selection)
                } else {
                    vec![source]
                };
                match move_branches(screen, roots, &target, placement, &mut self.open_layers) {
                    Ok((paths, true)) => {
                        self.select_branches(paths);
                        self.raw = None;
                        self.record();
                    }
                    Ok(_) => {}
                    Err(e) => self.fail(e),
                }
            }
        });
    }

    fn select_branches(&mut self, paths: Vec<Vec<usize>>) {
        self.selection = paths.last().cloned();
        self.layer_selection = paths.into_iter().collect();
        for path in &self.layer_selection {
            self.open_layers
                .extend((0..path.len()).map(|n| path[..n].to_vec()));
        }
    }

    fn reveal_selection(&mut self) {
        if let Some(path) = &self.selection {
            self.open_layers
                .extend((0..path.len()).map(|n| path[..n].to_vec()));
        }
    }

    fn design_canvas(&mut self, ui: &mut Ui<'_>) {
        let tr = translator(ui);
        ui.column().fill().p(8).gap(6).children(|ui| {
            ui.row().w_fill().items_center().gap(4).children(|ui| {
                if let Some(screen) = self
                    .project
                    .as_ref()
                    .and_then(|p| p.screens.get(self.screen))
                {
                    ui.heading(screen.data["name"].as_str().unwrap_or("Screen"))
                        .text_size(15)
                        .w_fill()
                        .truncate();
                }
                if ui
                    .button(tr(if self.preview {
                        "Back to design"
                    } else {
                        "Canvas only"
                    }))
                    .icon(IconName::Expand)
                    .ghost()
                    .small()
                    .clicked()
                {
                    self.preview = !self.preview;
                }
                if !self.preview && !self.canvas.is_running() {
                    ui.vertical_separator();
                    for (label, icon, hint, action, enabled) in [
                        (
                            "Copy",
                            IconName::Copy,
                            "Ctrl+C",
                            WidgetAction::Copy,
                            self.selection.is_some(),
                        ),
                        (
                            "Paste",
                            IconName::Clipboard,
                            "Ctrl+V",
                            WidgetAction::Paste,
                            self.clipboard.is_some(),
                        ),
                        (
                            "Delete",
                            IconName::Trash,
                            "Delete",
                            WidgetAction::Remove,
                            self.selection.is_some(),
                        ),
                    ] {
                        if ui
                            .button(tr(label))
                            .icon(icon)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip(format_args!("{} ({hint})", tr(label)))
                            .disabled(!enabled)
                            .clicked()
                        {
                            self.widget_action(action);
                        }
                    }
                }
                ui.vertical_separator();
                if ui
                    .button(tr("Undo"))
                    .icon(IconName::Undo)
                    .icon_only()
                    .tooltip(tr("Undo (Ctrl+Z)"))
                    .ghost()
                    .small()
                    .disabled(self.current == 0)
                    .clicked()
                {
                    self.undo(false);
                }
                if ui
                    .button(tr("Redo"))
                    .icon(IconName::Redo)
                    .icon_only()
                    .tooltip(tr("Redo (Ctrl+Y)"))
                    .ghost()
                    .small()
                    .disabled(self.current + 1 >= self.history.len())
                    .clicked()
                {
                    self.undo(true);
                }
            });
            self.canvas.style_preview = self.active_style_preview();
            let Some(p) = &mut self.project else { return };
            let previous = self.selection.clone();
            self.canvas.editing = self.preferences.canvas;
            if self.screen < p.screens.len()
                && self.canvas.show_with_layers(
                    ui,
                    p,
                    self.screen,
                    &mut self.selection,
                    &self.layer_selection,
                )
            {
                self.raw = None;
                self.record();
            }
            if self.selection != previous {
                if !self
                    .selection
                    .as_ref()
                    .is_some_and(|p| self.layer_selection.contains(p))
                {
                    self.layer_selection = self.selection.iter().cloned().collect();
                }
                self.reveal_selection();
            }
        });
    }

    fn inspector(
        &mut self,
        ui: &mut Ui<'_>,
        styles: bool,
        pinned: bool,
        area: &mut Option<Response>,
        view: &mut inspector::InspectorView,
    ) {
        let tr = translator(ui);
        let Some(project) = &mut self.project else {
            return;
        };
        let modern = project.lvgl_version().ok() == Some(super::LvglVersion::V9_6);
        let Some(screen) = project.screens.get_mut(self.screen) else {
            ui.text(tr("Add a screen to start editing."));
            return;
        };
        if self
            .selection
            .as_deref()
            .is_some_and(|p| editing::widget(&screen.data, p).is_none())
        {
            self.selection = None;
        }
        if self.style_selection != self.selection {
            self.style_selection.clone_from(&self.selection);
            self.style_selector = None;
        }
        let mut edited = false;
        let mut import_error = None;

        let show_actions = self.selection.is_some() && !self.canvas.is_running();
        let mut action = None;
        let mut footer = |ui: &mut Ui<'_>| {
            if show_actions {
                ui.flow().w_fill().gap(4).children(|ui| {
                    for (label, command) in [
                        ("Duplicate", WidgetAction::Duplicate),
                        ("Lower", WidgetAction::Reorder(-1)),
                        ("Raise", WidgetAction::Reorder(1)),
                    ] {
                        if ui.button(tr(label)).small().clicked() {
                            action = Some(command);
                        }
                    }
                });
            }
        };
        let node = match self.selection.as_deref() {
            Some(path) => editing::widget_mut(&mut screen.data, path),
            None => Some(&mut screen.data),
        };
        if let Some(node) = node {
            ui.key((&screen.path, &self.selection), |ui| {
                if self.selection.is_some() {
                    let was_showing_styles = self.show_styles;
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.segmented(&mut self.show_styles)
                            .small()
                            .aria_label(tr("Inspector view"))
                            .children(|tabs| {
                                tabs.item(false, tr("Properties")).icon(IconName::Settings);
                                tabs.item(true, tr("Styles")).icon(IconName::Brush);
                            });
                        ui.spacer();
                        let hint = if self.show_styles {
                            "Restore styles for all parts and states"
                        } else {
                            "Restore widget properties and size, keeping its name and position"
                        };
                        if ui
                            .button(tr("Restore defaults"))
                            .small()
                            .tooltip(tr(hint))
                            .disabled(!show_actions)
                            .clicked()
                        {
                            let height = project.manifest["display"]["resolution"]["height"]
                                .as_u64()
                                .unwrap_or(240) as u32;
                            edited |= editing::reset_defaults(node, height, self.show_styles);
                        }
                    });
                    if self.show_styles && (!was_showing_styles || self.style_selector.is_none()) {
                        let checked = match node["class"].as_str() {
                            Some("lv_switch") => node["state"].as_bool(),
                            Some("lv_checkbox") => node["checked"].as_bool(),
                            _ => None,
                        };
                        if let Some(checked) = checked {
                            let part = self.style_selector.map_or(0, |(part, _)| part);
                            self.style_selector = Some((part, u64::from(checked)));
                        }
                    }
                    if styles {
                        edited |= inspector::styles(
                            ui,
                            modern,
                            node,
                            &mut self.style_selector,
                            &project.manifest["fonts"],
                            &project.manifest["images"],
                            pinned,
                            area,
                            view,
                            &mut footer,
                        );
                        return;
                    }
                } else {
                    super::panel_heading(ui, IconName::Settings, "Screen properties");
                }
                inspector::heading(ui);
                inspector::scroll_body(ui, pinned, area, |ui| {
                    for key in [
                        "name",
                        "event callback",
                        "screen color",
                        "hidden",
                        "click",
                        "drag",
                        "locked",
                        "text",
                        "string id",
                    ] {
                        if let Some(value) = node.get_mut(key) {
                            if key == "string id"
                                && let Value::String(id) = value
                            {
                                let ids = project
                                    .language
                                    .as_ref()
                                    .and_then(|l| l["string id"].as_array())
                                    .into_iter()
                                    .flatten()
                                    .filter_map(Value::as_str);
                                edited |= inspector::select_string(
                                    ui,
                                    key,
                                    id,
                                    std::iter::once("None").chain(ids.filter(|id| *id != "None")),
                                );
                            } else {
                                edited |= inspector::editor(ui, key, value);
                            }
                        }
                    }
                    if self.selection.is_some() {
                        let font_type_count = project
                            .language
                            .as_ref()
                            .and_then(|l| l["max font type"].as_u64())
                            .unwrap_or(0)
                            .min(1024);
                        if modern {
                            match inspector::media_properties(
                                ui,
                                node,
                                &project.manifest["images"],
                                &project.manifest["fonts"],
                            ) {
                                Ok(changed) => edited |= changed,
                                Err(error) => import_error = Some(error),
                            }
                        }
                        edited |= inspector::properties(
                            ui,
                            node,
                            font_type_count,
                            modern,
                            &project.manifest["images"],
                        );
                    }
                    let canvas_buffer =
                        matches!(node["class"].as_str(), Some("lv_canvas" | "lv_lottie"));
                    let image_size_key = sportcam_builder::image_size::option(node);
                    let mut auto = sportcam_builder::image_size::enabled(node);
                    if let Some(key) = image_size_key
                        && ui
                            .checkbox(&mut auto, tr("Auto width and height from image"))
                            .changed()
                    {
                        node[key] = auto.into();
                        edited = true;
                    }
                    if let Some(g) = node.get_mut("geometry").and_then(Value::as_object_mut) {
                        ui.collapsible(tr("Geometry"))
                            .default_open(true)
                            .children(|ui| {
                                for key in ["x", "y", "width", "height"] {
                                    if let Some(n) = g.get_mut(key)
                                        && let Some(mut v) = n.as_i64()
                                    {
                                        inspector::row(ui, key, |ui| {
                                            if auto && matches!(key, "width" | "height") {
                                                ui.text(v.to_string());
                                                return;
                                            }
                                            let bounds = match key {
                                                "x" | "y" => -32768..=32767,
                                                _ if canvas_buffer => 1..=2047,
                                                _ => 0..=32767,
                                            };
                                            if ui
                                                .number_input(&mut v, bounds)
                                                .small()
                                                .w_fill()
                                                .aria_label(key)
                                                .changed()
                                            {
                                                *n = v.into();
                                                edited = true;
                                            }
                                        });
                                    }
                                }
                            });
                    }
                    if ui.button(tr("Edit all properties…")).small().clicked() {
                        self.raw = Some((
                            self.screen,
                            self.selection.clone(),
                            serde_json::to_string_pretty(node).unwrap(),
                        ));
                    }
                    footer(ui);
                });
            });
        }
        if let Some(error) = import_error {
            self.fail(error);
        }
        if let Some(action) = action {
            self.widget_action(action);
        }
        if edited {
            self.record();
        }
    }

    pub(super) fn widget_action(&mut self, command: WidgetAction) {
        let Some(project) = &mut self.project else {
            return;
        };
        if self.canvas.is_running() {
            return;
        }
        let version = project.lvgl_version().unwrap_or_default();
        let Some(screen) = project.screens.get_mut(self.screen) else {
            return;
        };

        let path = self.selection.as_deref().unwrap_or(&[]);
        if path.is_empty()
            && !matches!(
                command,
                WidgetAction::Paste | WidgetAction::PasteInside | WidgetAction::Add(_)
            )
        {
            return;
        }
        let parent = insertion_parent(path, self.as_child);
        let roots = if self.layer_selection.contains(path) {
            editing::selected_roots(&self.layer_selection)
        } else {
            self.selection.iter().cloned().collect()
        };
        let mut batch = None;
        let result = match command {
            WidgetAction::Add(class) => {
                let height = project.manifest["display"]["resolution"]["height"]
                    .as_u64()
                    .unwrap_or(240) as u32;
                editing::add(&mut screen.data, parent, class, height).map(Some)
            }
            WidgetAction::Copy => {
                match editing::copy_layers(&screen.data, &roots) {
                    Ok(copies) => self.clipboard = Some(copies),
                    Err(e) => self.fail(e),
                }
                return;
            }
            WidgetAction::Cut | WidgetAction::Remove => {
                let clipboard = if matches!(command, WidgetAction::Cut) {
                    match editing::copy_layers(&screen.data, &roots) {
                        Ok(copies) => Some(copies),
                        Err(e) => {
                            self.fail(e);
                            return;
                        }
                    }
                } else {
                    None
                };
                let mut draft = screen.data.clone();
                let mut open = self.open_layers.clone();
                let mut next = if matches!(command, WidgetAction::Cut) {
                    roots
                        .first()
                        .and_then(|p| p.split_last())
                        .map(|(_, parent)| parent.to_vec())
                        .filter(|p| !p.is_empty())
                } else {
                    None
                };
                for root in roots.iter().rev() {
                    if let Err(e) = editing::cut(&mut draft, root) {
                        self.fail(e);
                        return;
                    }
                    open = open
                        .into_iter()
                        .filter_map(|p| after_removal(p, root))
                        .collect();
                    next = next.and_then(|p| after_removal(p, root));
                }
                if clipboard.is_some() {
                    self.clipboard = clipboard;
                }
                self.open_layers = open;
                screen.data = draft;
                Ok(next)
            }
            WidgetAction::Paste | WidgetAction::PasteInside | WidgetAction::PasteSibling => {
                let Some(copy) = self.clipboard.as_ref() else {
                    return;
                };
                let target = match command {
                    WidgetAction::PasteInside => path,
                    WidgetAction::PasteSibling => insertion_parent(path, false),
                    _ => parent,
                };
                let mut unsupported = None;
                editing::walk(copy, &mut |w| {
                    if let Some(class) = w["class"].as_str() {
                        let supported = match version {
                            super::LvglVersion::V9_6 => {
                                sportcam_builder::widget_catalog::lvgl96_constructor(class)
                                    .is_some()
                            }
                            super::LvglVersion::V7 => {
                                !sportcam_builder::widget_catalog::LVGL96_ONLY
                                    .iter()
                                    .any(|(c, _)| *c == class)
                            }
                        };
                        if !supported {
                            unsupported = Some(class);
                        }
                    }
                });
                if let Some(class) = unsupported {
                    Err(anyhow::anyhow!(
                        "{class} is unavailable for LVGL {}",
                        version.as_str()
                    ))
                } else {
                    editing::paste_branches(&mut screen.data, target, copy).map(|paths| {
                        let lead = paths.last().cloned();
                        batch = Some(paths);
                        lead
                    })
                }
            }
            WidgetAction::Reorder(delta) if roots.len() > 1 => {
                reorder_branches(&mut screen.data, roots, delta, &mut self.open_layers).map(
                    |paths| {
                        let lead = paths.last().cloned();
                        batch = Some(paths);
                        lead
                    },
                )
            }
            WidgetAction::Duplicate => {
                editing::duplicate_branches(&mut screen.data, &roots).map(|paths| {
                    for source in roots.iter().rev() {
                        // Rebase current expansion paths to the newly inserted siblings.
                        let original_parent = &source[..source.len() - 1];
                        let slot = source.last().unwrap() + 1;
                        self.open_layers = std::mem::take(&mut self.open_layers)
                            .into_iter()
                            .map(|mut p| {
                                if p.starts_with(original_parent)
                                    && let Some(i) = p.get_mut(original_parent.len())
                                    && *i >= slot
                                {
                                    *i += 1;
                                }
                                p
                            })
                            .collect();
                    }
                    let lead = paths.last().cloned();
                    batch = Some(paths);
                    lead
                })
            }
            WidgetAction::Reorder(delta) => {
                editing::reorder(&mut screen.data, path, delta).map(Some)
            }
        };
        match result {
            Ok(path) => {
                self.select_branches(batch.unwrap_or_else(|| path.into_iter().collect()));
                self.raw = None;
                self.record();
            }
            Err(e) => self.fail(e),
        }
    }
}

pub(super) enum WidgetAction {
    Add(&'static str),
    Copy,
    Cut,
    Paste,
    PasteInside,
    PasteSibling,
    Duplicate,
    Remove,
    Reorder(isize),
}

// Tile order in the eight-column widget-icons.png sheet.
fn widget_icon(class: &str) -> &'static Bitmap {
    const CLASSES: [&str; 29] = [
        "lv_arc",
        "lv_bar",
        "lv_img",
        "lv_led",
        "lv_label",
        "lv_msgbox",
        "lv_calendar",
        "lv_chart",
        "lv_gauge",
        "lv_line",
        "lv_lmeter",
        "lv_spinner",
        "lv_btn",
        "lv_btnmatrix",
        "lv_imgbtn",
        "lv_textarea",
        "lv_checkbox",
        "lv_cpicker",
        "lv_dropdown",
        "lv_kb",
        "lv_roller",
        "lv_slider",
        "lv_spinbox",
        "lv_switch",
        "lv_page",
        "lv_table",
        "lv_tabview",
        "lv_cont",
        "lv_list",
    ];
    static ICONS: std::sync::OnceLock<std::collections::HashMap<&str, Bitmap>> =
        std::sync::OnceLock::new();
    &ICONS.get_or_init(|| {
        let sheet = image::load_from_memory(include_bytes!("../../assets/widget-icons.png"))
            .unwrap()
            .into_rgba8();
        CLASSES
            .into_iter()
            .enumerate()
            .map(|(i, class)| {
                let tile =
                    image::imageops::crop_imm(&sheet, i as u32 % 8 * 48, i as u32 / 8 * 48, 48, 48)
                        .to_image();
                (class, Bitmap::from_rgba(48, 48, tile.into_raw()).unwrap())
            })
            .collect()
    })[class]
}

fn insertion_parent(path: &[usize], as_child: bool) -> &[usize] {
    if as_child {
        path
    } else {
        path.split_last().map_or(&[], |(_, parent)| parent)
    }
}

struct LayerSource {
    screen: usize,
    path: Vec<usize>,
}

struct LayerTreeDrag {
    can_paste: bool,
    context_row: Option<Vec<usize>>,
    command: Option<WidgetAction>,
    screen: usize,
    editing: bool,
    movement: Option<(Vec<usize>, Vec<usize>, editing::Placement)>,
}

impl LayerTreeDrag {
    fn row(
        &mut self,
        ui: &mut Ui<'_>,
        response: &Response,
        path: &[usize],
        name: &str,
        locked: bool,
        parent_locked: bool,
    ) {
        let tr = translator(ui);
        use editing::Placement;
        if !self.editing {
            return;
        }
        if response.secondary_clicked() {
            self.context_row = Some(path.to_vec());
        }
        let command = ui.context_menu(response).children(|ui| {
            if !path.is_empty() {
                if ui.menu_item(tr("Copy")).clicked() {
                    return Some(WidgetAction::Copy);
                }
                if ui.menu_item(tr("Cut")).disabled(locked).clicked() {
                    return Some(WidgetAction::Cut);
                }
                ui.menu_separator();
            }
            let label = if path.is_empty() {
                "Paste to screen"
            } else {
                "Paste inside"
            };
            if ui
                .menu_item(tr(label))
                .disabled(!self.can_paste || locked)
                .clicked()
            {
                return Some(WidgetAction::PasteInside);
            }
            if !path.is_empty()
                && ui
                    .menu_item(tr("Paste as sibling"))
                    .disabled(!self.can_paste || parent_locked)
                    .clicked()
            {
                return Some(WidgetAction::PasteSibling);
            }
            None
        });
        if let Some(Some(command)) = command {
            self.context_row = Some(path.to_vec());
            self.command = Some(command);
        }
        if !path.is_empty() && !locked {
            ui.drag_source(response, || LayerSource {
                screen: self.screen,
                path: path.to_vec(),
            });
        }
        let mut target = ui.drop_target::<LayerSource>(response);
        let Some((_, y)) = target.pointer_relative() else {
            return;
        };
        let (placement, label) = if path.is_empty() {
            (Placement::Inside, "Move to screen")
        } else if y < 0.25 {
            (Placement::Before, "Move before")
        } else if y > 0.75 {
            (Placement::After, "Move after")
        } else {
            (Placement::Inside, "Move inside")
        };
        let Some(source) = target.payload() else {
            return;
        };
        if source.screen != self.screen
            || path.starts_with(&source.path)
            || (locked && placement == Placement::Inside)
        {
            return;
        }
        if let Some(source) = target.drop() {
            self.movement = Some((source.path, path.to_vec(), placement));
        } else {
            ui.drag_preview(|ui| {
                ui.text(format_args!("{} {name}", tr(label)));
            });
        }
    }
}

fn after_removal(mut path: Vec<usize>, source: &[usize]) -> Option<Vec<usize>> {
    if path.starts_with(source) {
        return None;
    }
    let (&old, parent) = source.split_last()?;
    if path.starts_with(parent)
        && let Some(i) = path.get_mut(parent.len())
        && *i > old
    {
        *i -= 1;
    }
    Some(path)
}

fn reorder_branches(
    screen: &mut Value,
    mut roots: Vec<Vec<usize>>,
    delta: isize,
    open: &mut BTreeSet<Vec<usize>>,
) -> anyhow::Result<Vec<Vec<usize>>> {
    let mut draft = screen.clone();
    let mut expanded = open.clone();
    if delta > 0 {
        roots.reverse();
    }
    for i in 0..roots.len() {
        let source = roots[i].clone();
        let mut neighbor = source.clone();
        let slot = neighbor.last_mut().unwrap();
        let Some(next) = slot.checked_add_signed(delta) else {
            continue;
        };
        *slot = next;
        if roots.contains(&neighbor) || editing::widget(&draft, &neighbor).is_none() {
            continue;
        }
        let placement = if delta > 0 {
            editing::Placement::After
        } else {
            editing::Placement::Before
        };
        let dest = editing::move_layer(&mut draft, &source, &neighbor, placement)?;
        for p in &mut roots {
            *p = moved_tree_path(std::mem::take(p), &source, &dest);
        }
        expanded = expanded
            .into_iter()
            .map(|p| moved_tree_path(p, &source, &dest))
            .collect();
    }
    anyhow::ensure!(draft != *screen, "Already at the edge of this layer");
    *screen = draft;
    *open = expanded;
    roots.sort();
    Ok(roots)
}

fn move_branches(
    screen: &mut Value,
    mut roots: Vec<Vec<usize>>,
    target: &[usize],
    placement: editing::Placement,
    open: &mut BTreeSet<Vec<usize>>,
) -> anyhow::Result<(Vec<Vec<usize>>, bool)> {
    anyhow::ensure!(
        !roots.iter().any(|p| target.starts_with(p)),
        "Cannot move layers onto their own selection"
    );
    let mut draft = screen.clone();
    let mut target = target.to_vec();
    let mut expanded = open.clone();
    // Inserting after a fixed sibling works backwards to preserve tree order.
    let reverse = placement == editing::Placement::After;
    if reverse {
        roots.reverse();
    }
    for i in 0..roots.len() {
        let source = roots[i].clone();
        let dest = editing::move_layer(&mut draft, &source, &target, placement)?;
        if dest != source {
            target = moved_tree_path(target, &source, &dest);
            for p in &mut roots {
                *p = moved_tree_path(std::mem::take(p), &source, &dest);
            }
            expanded = expanded
                .into_iter()
                .map(|p| moved_tree_path(p, &source, &dest))
                .collect();
        }
    }
    if reverse {
        roots.reverse();
    }
    let changed = draft != *screen;
    if changed {
        *screen = draft;
        *open = expanded;
    }
    Ok((roots, changed))
}

// Keep expanded branches attached to their widgets as the two sibling arrays shift.
fn moved_tree_path(mut path: Vec<usize>, source: &[usize], dest: &[usize]) -> Vec<usize> {
    if let Some(rest) = path.strip_prefix(source) {
        return [dest, rest].concat();
    }
    let (&old, parent) = source.split_last().unwrap();
    if path.starts_with(parent)
        && let Some(i) = path.get_mut(parent.len())
        && *i > old
    {
        *i -= 1;
    }
    let (&new, parent) = dest.split_last().unwrap();
    if path.starts_with(parent)
        && let Some(i) = path.get_mut(parent.len())
        && *i >= new
    {
        *i += 1;
    }
    path
}

fn draw_tree(
    tree: &mut TreeUi<'_, '_, Vec<usize>>,
    nodes: &[Value],
    path: &mut Vec<usize>,
    parent_locked: bool,
    drag: &mut LayerTreeDrag,
) {
    for (i, node) in nodes.iter().enumerate() {
        path.push(i);
        let name = node["name"].as_str().unwrap_or("widget");
        let locked = parent_locked || node["locked"] == true;
        let mut item = tree.item(path.clone(), name);
        if node["hidden"] == true {
            item = item.icon(IconName::EyeOff);
        } else if locked {
            item = item.icon(IconName::Lock);
        }
        let response =
            if let Some(children) = node["children"].as_array().filter(|kids| !kids.is_empty()) {
                item.children(|tree| draw_tree(tree, children, path, locked, drag))
            } else {
                item.show()
            };
        drag.row(tree.ui(), &response, path, name, locked, parent_locked);
        path.pop();
    }
}

//! Drives the workspace with simulated pointer input (no GPU needed).

use egui::{Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_palettes::{Behavior, Location, Maximized, Node, Side, Workspace, WorkspaceView};

struct Contents;

impl Behavior<&'static str> for Contents {
    fn title(&mut self, palette: &&'static str) -> String {
        palette.to_string()
    }

    fn ui(&mut self, ui: &mut egui::Ui, palette: &&'static str) {
        ui.label(format!("contents of {palette}"));
    }
}

struct State {
    workspace: Workspace<&'static str>,
    rect: Rect,
}

fn harness() -> Harness<'static, State> {
    let workspace = Workspace::new(Node::row(vec![
        (0.25, Node::tabs(vec!["alpha", "beta"])),
        (0.5, Node::Document),
        (0.25, Node::tabs(vec!["gamma"])),
    ]));
    let mut harness = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, state: &mut State| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                state.rect = ui.available_rect_before_wrap();
                WorkspaceView::new(&mut state.workspace).show(ui, &mut Contents);
            });
        },
        State { workspace, rect: Rect::NOTHING },
    );
    harness.run();
    harness
}

/// Presses at `from`, moves to `to` in a few steps and releases.
fn drag(harness: &mut Harness<'_, State>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for k in 1..=8 {
        harness.hover_at(from + (to - from) * (k as f32 / 8.0));
        harness.run();
    }
    harness.drop_at(to);
    harness.run();
}

fn first_tab(state: &State) -> Pos2 {
    state.rect.min + vec2(15.0, 12.0)
}

#[test]
fn drop_on_edge_button_docks_along_the_edge() {
    let mut harness = harness();
    let rect = harness.state().rect;
    let from = first_tab(harness.state());
    // Right edge button: 8 points margin, 30 points wide.
    let to = pos2(rect.right() - 8.0 - 15.0, rect.center().y);
    drag(&mut harness, from, to);

    let ws = &harness.state().workspace;
    let Node::Split(root) = &ws.root else { panic!("root is not a split: {:?}", ws.root) };
    assert_eq!(root.children.last(), Some(&Node::tabs(vec!["alpha"])));
    assert_eq!(ws.find(&"beta"), Some(Location::Docked { path: vec![0], index: 0 }));
}

#[test]
fn drop_outside_targets_floats() {
    let mut harness = harness();
    let rect = harness.state().rect;
    let from = first_tab(harness.state());
    let to = pos2(rect.center().x, rect.center().y + 150.0);
    drag(&mut harness, from, to);

    let ws = &harness.state().workspace;
    assert_eq!(ws.find(&"alpha"), Some(Location::Floating { window: 0, index: 0 }));
    assert_eq!(ws.floating.len(), 1);
}

#[test]
fn drop_on_compass_centre_adds_a_tab() {
    let mut harness = harness();
    let rect = harness.state().rect;
    let from = first_tab(harness.state());
    // Centre of the right group ("gamma"); its compass middle button.
    let gamma = Rect::from_min_max(pos2(rect.left() + 0.75 * (rect.width() - 8.0) + 8.0, rect.top()), rect.max);
    drag(&mut harness, from, gamma.center());

    let ws = &harness.state().workspace;
    assert_eq!(ws.find(&"alpha"), Some(Location::Docked { path: vec![2], index: 1 }));
}

#[test]
fn pin_hides_the_group_and_the_flyout_docks_it_back() {
    let mut harness = harness();
    let rect = harness.state().rect;
    // The pin of the left group sits at the right end of its tab bar.
    let left_width = 0.25 * (rect.width() - 8.0);
    let pin = pos2(rect.left() + left_width.round() - 12.0, rect.top() + 12.0);
    harness.hover_at(pin);
    harness.run();
    harness.drag_at(pin);
    harness.drop_at(pin);
    harness.run();
    let ws = &harness.state().workspace;
    assert_eq!(ws.auto_hide.left.len(), 1, "{ws:?}");
    assert_eq!(ws.auto_hide.left[0].tabs, vec!["alpha", "beta"]);
    assert!(matches!(ws.find(&"alpha"), Some(Location::AutoHidden { side: Side::Left, .. })));
    let size = ws.auto_hide.left[0].size;

    // Hovering the label in the side bar opens the fly-out; its pin docks the group back.
    let label = pos2(rect.left() + 11.0, rect.top() + 20.0);
    harness.hover_at(label);
    harness.run();
    let dock_left = rect.left() + 22.0;
    let flyout_pin = pos2(dock_left + size - 12.0 - 24.0, rect.top() + 12.0);
    harness.hover_at(flyout_pin);
    harness.run();
    harness.drag_at(flyout_pin);
    harness.drop_at(flyout_pin);
    harness.run();
    let ws = &harness.state().workspace;
    assert!(ws.auto_hide.left.is_empty(), "{ws:?}");
    assert_eq!(ws.find(&"alpha"), Some(Location::Docked { path: vec![0], index: 0 }));
}

struct DocContents;

impl Behavior<&'static str, u32> for DocContents {
    fn title(&mut self, palette: &&'static str) -> String {
        palette.to_string()
    }

    fn ui(&mut self, ui: &mut egui::Ui, palette: &&'static str) {
        ui.label(*palette);
    }

    fn document_title(&mut self, doc: &u32) -> String {
        format!("doc {doc}")
    }
}

struct DocState {
    workspace: Workspace<&'static str, u32>,
    rect: Rect,
}

/// Palettes left and right, documents 1 and 2 in the middle (400 points wide).
fn doc_harness() -> Harness<'static, DocState> {
    let mut workspace = Workspace::new(Node::row(vec![
        (0.25, Node::tabs(vec!["left"])),
        (0.5, Node::Document),
        (0.25, Node::tabs(vec!["right"])),
    ]));
    workspace.open_document(1);
    workspace.open_document(2);
    let mut harness = Harness::builder().with_size(vec2(808.0, 600.0)).build_ui_state(
        |ui, state: &mut DocState| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                state.rect = ui.available_rect_before_wrap();
                WorkspaceView::new(&mut state.workspace).show(ui, &mut DocContents);
            });
        },
        DocState { workspace, rect: Rect::NOTHING },
    );
    harness.run();
    harness
}

fn drag_doc(harness: &mut Harness<'_, DocState>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for k in 1..=8 {
        harness.hover_at(from + (to - from) * (k as f32 / 8.0));
        harness.run();
    }
    harness.drop_at(to);
    harness.run();
}

#[test]
fn document_tab_onto_compass_side_splits_the_document_area() {
    let mut harness = doc_harness();
    let rect = harness.state().rect;
    let area = Rect::from_min_max(pos2(rect.left() + 204.0, rect.top()), pos2(rect.left() + 604.0, rect.bottom()));
    // The second tab ("doc 2") starts at about 80 points.
    let from = pos2(area.left() + 110.0, area.top() + 12.0);
    let right_button = area.center() + vec2(34.0, 0.0);
    drag_doc(&mut harness, from, right_button);

    let ws = &harness.state().workspace;
    let Node::Split(split) = &ws.documents else { panic!("documents not split: {:?}", ws.documents) };
    assert_eq!(split.children, vec![Node::tabs(vec![1]), Node::tabs(vec![2])]);
    assert_eq!(ws.active_document, Some(2));
}

#[test]
fn document_dropped_outside_the_document_area_floats_and_comes_back() {
    let mut harness = doc_harness();
    let rect = harness.state().rect;
    let from = pos2(rect.left() + 204.0 + 20.0, rect.top() + 12.0);
    // Onto the left palette group: not a target for documents.
    drag_doc(&mut harness, from, pos2(rect.left() + 100.0, rect.center().y));
    let ws = &harness.state().workspace;
    assert_eq!(ws.documents, Node::tabs(vec![2]));
    assert_eq!(ws.find_document(&1), Some(Location::Floating { window: 0, index: 0 }));
    assert_eq!(ws.active_document, Some(1));
    assert!(ws.floating.is_empty());

    // Its tab bar drags the window; dropped on the document group's tab bar, it docks again.
    let window = ws.floating_documents[0].pos;
    let from = pos2(window[0] + 120.0, window[1] + 12.0);
    let area = Rect::from_min_max(pos2(rect.left() + 204.0, rect.top()), pos2(rect.left() + 604.0, rect.bottom()));
    drag_doc(&mut harness, from, pos2(area.left() + 200.0, area.top() + 12.0));
    let ws = &harness.state().workspace;
    assert!(ws.floating_documents.is_empty(), "{ws:?}");
    assert_eq!(ws.documents, Node::Tabs(egui_palettes::TabGroup { tabs: vec![2, 1], active: 1 }));
}

#[test]
fn double_click_maximizes_and_restores() {
    let mut harness = doc_harness();
    let rect = harness.state().rect;
    // Empty part of the left group's tab bar.
    let bar = pos2(rect.left() + 120.0, rect.top() + 12.0);
    double_click(&mut harness, bar);
    let ws = &harness.state().workspace;
    assert_eq!(ws.maximized, Some(Maximized::Group("left")));
    // The group now fills the workspace: its tab bar reaches the right edge.
    let wide = pos2(rect.right() - 100.0, rect.top() + 12.0);
    double_click(&mut harness, wide);
    assert_eq!(harness.state().workspace.maximized, None);

    // A document tab maximizes the document area.
    double_click(&mut harness, pos2(rect.left() + 204.0 + 20.0, rect.top() + 12.0));
    assert_eq!(harness.state().workspace.maximized, Some(Maximized::Documents));
}

fn double_click(harness: &mut Harness<'_, DocState>, at: Pos2) {
    harness.hover_at(at);
    harness.run();
    // The harness advances the time by more than egui's double-click delay per frame; wait
    // long enough that the clicks before don't count.
    harness.ctx.options_mut(|o| o.input_options.max_double_click_delay = 1.0);
    for _ in 0..10 {
        harness.step();
    }
    for _ in 0..2 {
        harness.drag_at(at);
        harness.drop_at(at);
    }
    harness.run();
}

#[test]
fn overflow_menu_lists_hidden_tabs() {
    let workspace = Workspace::new(Node::row(vec![
        (0.15, Node::tabs(vec!["first", "second", "third", "fourth"])),
        (0.85, Node::Document),
    ]));
    let mut harness = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, state: &mut State| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                state.rect = ui.available_rect_before_wrap();
                WorkspaceView::new(&mut state.workspace).show(ui, &mut Contents);
            });
        },
        State { workspace, rect: Rect::NOTHING },
    );
    harness.run();
    assert!(harness.query_by_label("fourth").is_none());
    let rect = harness.state().rect;
    let width = (0.15 * (rect.width() - 4.0)).round();
    // The overflow button sits left of the pin.
    let button = pos2(rect.left() + width - 24.0 - 12.0, rect.top() + 12.0);
    harness.hover_at(button);
    harness.run();
    harness.drag_at(button);
    harness.drop_at(button);
    harness.run();
    harness.get_by_label("fourth").click();
    harness.run();
    harness.run();
    let ws = &harness.state().workspace;
    assert_eq!(ws.find(&"fourth"), Some(Location::Docked { path: vec![0], index: 3 }));
    let Some(Node::Tabs(group)) = ws.node(&[0]) else { panic!("{ws:?}") };
    assert_eq!(group.active, 3);
}

#[test]
fn ctrl_tab_switches_between_documents_and_palettes() {
    let mut harness = doc_harness();
    harness.state_mut().workspace.activate_document(&1);
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Tab);
    harness.run();
    harness.run();
    assert_eq!(harness.state().workspace.active_document, Some(2));
    // Backwards from the first document wraps around to the last palette.
    harness.state_mut().workspace.activate_document(&1);
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Tab);
    harness.run();
    harness.run();
    let ws = &harness.state().workspace;
    assert_eq!(ws.active_document, Some(1));
}

#[test]
fn palette_dropped_beside_the_document_area() {
    let mut harness = doc_harness();
    let rect = harness.state().rect;
    let area = Rect::from_min_max(pos2(rect.left() + 204.0, rect.top()), pos2(rect.left() + 604.0, rect.bottom()));
    let from = pos2(rect.left() + 15.0, rect.top() + 12.0);
    drag_doc(&mut harness, from, area.center() + vec2(0.0, 34.0));
    let ws = &harness.state().workspace;
    assert_eq!(ws.find(&"left"), Some(Location::Docked { path: vec![0, 1], index: 0 }));
    assert_eq!(ws.documents(), vec![&1, &2]);
}

/// Palettes with an icon: `beta` has one, `alpha` not.
struct Iconed {
    painted: Vec<(&'static str, Rect)>,
}

impl Behavior<&'static str> for Iconed {
    fn title(&mut self, palette: &&'static str) -> String {
        palette.to_string()
    }

    fn ui(&mut self, ui: &mut egui::Ui, palette: &&'static str) {
        ui.label(format!("contents of {palette}"));
    }

    fn has_icon(&mut self, palette: &&'static str) -> bool {
        *palette == "beta"
    }

    fn paint_icon(&mut self, painter: &egui::Painter, rect: Rect, color: egui::Color32, palette: &&'static str) {
        painter.circle_filled(rect.center(), rect.width() / 2.0, color);
        self.painted.push((palette, rect));
    }
}

#[test]
fn icons_are_painted_before_the_title() {
    struct IconState {
        workspace: Workspace<&'static str>,
        behavior: Iconed,
        rect: Rect,
    }
    let workspace = Workspace::new(Node::row(vec![(0.5, Node::tabs(vec!["alpha", "beta"])), (0.5, Node::Document)]));
    let mut harness = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, state: &mut IconState| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                state.rect = ui.available_rect_before_wrap();
                state.behavior.painted.clear();
                WorkspaceView::new(&mut state.workspace).show(ui, &mut state.behavior);
            });
        },
        IconState { workspace, behavior: Iconed { painted: Vec::new() }, rect: Rect::NOTHING },
    );
    harness.run();
    let state = harness.state();
    assert_eq!(state.behavior.painted.len(), 1);
    let (palette, icon) = state.behavior.painted[0];
    assert_eq!(palette, "beta");
    // A square in the tab bar, right of the first tab.
    assert!((icon.width() - icon.height()).abs() < 0.01 && icon.width() > 8.0);
    assert!(icon.top() >= state.rect.top() && icon.bottom() <= state.rect.top() + 30.0);
    assert!(icon.left() > state.rect.left() + 40.0);

    // Pinned to a side bar, the icon is painted there as well.
    let rect = state.rect;
    harness.state_mut().workspace.auto_hide(&"beta", Side::Left, 200.0);
    harness.run();
    let state = harness.state();
    assert_eq!(state.behavior.painted.len(), 1);
    assert!(state.behavior.painted[0].1.right() < rect.left() + 40.0);
}

/// Documents with a tab menu; what was picked from it.
struct Menued {
    picked: Vec<u32>,
}

impl Behavior<&'static str, u32> for Menued {
    fn title(&mut self, palette: &&'static str) -> String {
        palette.to_string()
    }

    fn ui(&mut self, ui: &mut egui::Ui, palette: &&'static str) {
        ui.label(*palette);
    }

    fn document_title(&mut self, doc: &u32) -> String {
        format!("doc {doc}")
    }

    fn has_document_menu(&mut self, _doc: &u32) -> bool {
        true
    }

    fn document_menu(&mut self, ui: &mut egui::Ui, doc: &u32) {
        if ui.button(format!("pick {doc}")).clicked() {
            self.picked.push(*doc);
            ui.close();
        }
    }
}

#[test]
fn right_click_on_a_document_tab_opens_its_menu() {
    struct MenuState {
        workspace: Workspace<&'static str, u32>,
        behavior: Menued,
        rect: Rect,
    }
    let mut workspace = Workspace::new(Node::row(vec![(0.25, Node::tabs(vec!["left"])), (0.75, Node::Document)]));
    workspace.open_document(1);
    workspace.open_document(2);
    let mut harness = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, state: &mut MenuState| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                state.rect = ui.available_rect_before_wrap();
                WorkspaceView::new(&mut state.workspace).show(ui, &mut state.behavior);
            });
        },
        MenuState { workspace, behavior: Menued { picked: Vec::new() }, rect: Rect::NOTHING },
    );
    harness.run();
    assert!(harness.query_by_label("pick 1").is_none());
    let rect = harness.state().rect;
    // The first document tab, right of the palette group.
    let tab = pos2(rect.left() + 0.25 * (rect.width() - 4.0) + 24.0, rect.top() + 12.0);
    harness.hover_at(tab);
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: tab,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run();
    harness.get_by_label("pick 1").click();
    harness.run();
    assert_eq!(harness.state().behavior.picked, vec![1]);
    assert!(harness.query_by_label("pick 1").is_none());
    // The right click did not activate the tab.
    assert_eq!(harness.state().workspace.active_document, Some(2));
}

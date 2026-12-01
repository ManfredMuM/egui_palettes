//! Drives the workspace with simulated pointer input (no GPU needed).

use egui::{Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_palettes::{Behavior, Location, Node, Side, Workspace, WorkspaceView};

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

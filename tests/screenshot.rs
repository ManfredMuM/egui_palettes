//! Renders the README screenshot with a GPU: `cargo test --test screenshot -- --ignored`.

use egui::{pos2, vec2};
use egui_kittest::Harness;
use egui_palettes::{Behavior, DocTarget, DropTarget, Node, Side, Workspace, WorkspaceView};

struct Contents;

impl Behavior<&'static str, u32> for Contents {
    fn title(&mut self, palette: &&'static str) -> String {
        palette.to_string()
    }

    fn ui(&mut self, ui: &mut egui::Ui, palette: &&'static str) {
        match *palette {
            "Explorer" => {
                for name in ["Building", "Level 1", "Level 2", "Roof"] {
                    ui.label(name);
                }
            }
            "Properties" => {
                egui::Grid::new("props").striped(true).show(ui, |ui| {
                    for (k, v) in [("Name", "Wall 42"), ("Type", "Basic wall"), ("Height", "3.00 m")] {
                        ui.label(k);
                        ui.label(v);
                        ui.end_row();
                    }
                });
            }
            other => {
                ui.label(format!("{other} contents"));
            }
        }
    }

    fn document_title(&mut self, doc: &u32) -> String {
        format!("Model {doc}.ifc")
    }

    fn document_ui(&mut self, ui: &mut egui::Ui, doc: &u32) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, egui::Color32::from_rgb(38, 44, 52));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("3D view of model {doc}"),
            egui::FontId::proportional(18.0),
            egui::Color32::from_gray(140),
        );
    }
}

#[test]
#[ignore = "needs a GPU; writes docs/screenshot.png"]
fn screenshot() {
    let mut workspace: Workspace<&'static str, u32> = Workspace::new(Node::row(vec![
        (0.2, Node::tabs(vec!["Explorer", "Layers"])),
        (0.58, Node::column(vec![(0.72, Node::Document), (0.28, Node::tabs(vec!["Output", "Problems"]))])),
        (0.22, Node::tabs(vec!["Properties"])),
    ]));
    workspace.dock("Search", DropTarget::Edge(Side::Left));
    workspace.auto_hide(&"Search", Side::Left, 240.0);
    workspace.float("Bookmarks", [600.0, 400.0], [240.0, 150.0]);
    for doc in [1, 2, 3] {
        workspace.open_document(doc);
    }
    workspace.move_document(3, DocTarget::Beside { path: vec![], side: Side::Right });

    let mut harness = Harness::builder().with_size(vec2(1000.0, 640.0)).build_ui_state(
        |ui, ws: &mut Workspace<&'static str, u32>| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                WorkspaceView::new(ws).show(ui, &mut Contents);
            });
        },
        workspace,
    );
    harness.run();
    // Drag "Layers" over the left document group so that the compass shows.
    let from = pos2(140.0, 12.0);
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    let to = pos2(330.0, 230.0);
    for k in 1..=8 {
        harness.hover_at(from + (to - from) * (k as f32 / 8.0));
        harness.run();
    }
    let image = harness.render().expect("render");
    std::fs::create_dir_all("docs").expect("docs dir");
    image.save("docs/screenshot.png").expect("save png");
}

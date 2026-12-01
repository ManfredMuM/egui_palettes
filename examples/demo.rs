//! An IDE-like window: palettes around a document area. Drag tabs or tab bars to see the drop
//! compass, use the pin to auto-hide a group, and the Window menu to bring closed palettes back.
//!
//! `cargo run --example demo`

use egui_palettes::{Behavior, DropTarget, Node, Side, Workspace, WorkspaceView};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Palette {
    Explorer,
    Layers,
    Search,
    Properties,
    Output,
    Problems,
}

impl Palette {
    const ALL: [Palette; 6] =
        [Palette::Explorer, Palette::Layers, Palette::Search, Palette::Properties, Palette::Output, Palette::Problems];

    fn title(self) -> &'static str {
        match self {
            Palette::Explorer => "Explorer",
            Palette::Layers => "Layers",
            Palette::Search => "Search",
            Palette::Properties => "Properties",
            Palette::Output => "Output",
            Palette::Problems => "Problems",
        }
    }
}

fn default_layout() -> Workspace<Palette> {
    let mut ws = Workspace::new(Node::row(vec![
        (0.2, Node::tabs(vec![Palette::Explorer, Palette::Layers])),
        (
            0.58,
            Node::column(vec![(0.72, Node::Document), (0.28, Node::tabs(vec![Palette::Output, Palette::Problems]))]),
        ),
        (0.22, Node::tabs(vec![Palette::Properties])),
    ]));
    ws.dock(Palette::Search, DropTarget::Edge(Side::Left));
    ws.auto_hide(&Palette::Search, Side::Left, 260.0);
    ws
}

struct Contents {
    search: String,
    opacity: f32,
    visible: [bool; 8],
    log: Vec<String>,
}

impl Behavior<Palette> for Contents {
    fn title(&mut self, palette: &Palette) -> String {
        palette.title().to_owned()
    }

    fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        match palette {
            Palette::Explorer => {
                egui::CollapsingHeader::new("Project").default_open(true).show(ui, |ui| {
                    for name in ["Building", "Level 1", "Level 2", "Roof"] {
                        if ui.selectable_label(false, name).clicked() {
                            self.log.push(format!("Selected {name}"));
                        }
                    }
                });
            }
            Palette::Layers => {
                for (i, visible) in self.visible.iter_mut().enumerate() {
                    ui.checkbox(visible, format!("Layer {i}"));
                }
            }
            Palette::Search => {
                ui.text_edit_singleline(&mut self.search);
                ui.label(format!("No results for \"{}\"", self.search));
            }
            Palette::Properties => {
                egui::Grid::new("props").num_columns(2).striped(true).show(ui, |ui| {
                    ui.label("Name");
                    ui.label("Wall 42");
                    ui.end_row();
                    ui.label("Opacity");
                    ui.add(egui::Slider::new(&mut self.opacity, 0.0..=1.0));
                    ui.end_row();
                });
            }
            Palette::Output => {
                for line in &self.log {
                    ui.monospace(line);
                }
            }
            Palette::Problems => {
                ui.label("No problems.");
            }
        }
    }

    fn document_ui(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(rect, 0, egui::Color32::from_rgb(38, 44, 52));
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Document",
            egui::FontId::proportional(28.0),
            egui::Color32::from_gray(150),
        );
    }

    fn on_close(&mut self, palette: &Palette) -> bool {
        self.log.push(format!("Closed {}", palette.title()));
        true
    }
}

struct Demo {
    workspace: Workspace<Palette>,
    contents: Contents,
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Window", |ui| {
                    for palette in Palette::ALL {
                        let shown = self.workspace.contains(&palette);
                        if ui.add_enabled(!shown, egui::Button::new(palette.title())).clicked() {
                            self.workspace.dock(palette, DropTarget::Edge(Side::Right));
                        }
                    }
                    ui.separator();
                    if ui.button("Reset layout").clicked() {
                        self.workspace = default_layout();
                    }
                });
                egui::widgets::global_theme_preference_buttons(ui);
            });
        });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            WorkspaceView::new(&mut self.workspace).show(ui, &mut self.contents);
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "egui_palettes demo",
        options,
        Box::new(|_| {
            Ok(Box::new(Demo {
                workspace: default_layout(),
                contents: Contents { search: String::new(), opacity: 1.0, visible: [true; 8], log: Vec::new() },
            }))
        }),
    )
}

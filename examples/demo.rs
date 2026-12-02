//! An IDE-like window: palettes around tabbed documents.
//!
//! - File → New opens a document; drag document tabs onto the compass of a document group to
//!   split the document area.
//! - Drag palette tabs or tab bars to see the drop compass, use the pin to auto-hide a group,
//!   and the Window menu to bring closed palettes back.
//! - Tabs or documents dropped outside a target become floating windows, by default native
//!   windows that can leave the main window (Window → Floating windows as native windows).
//! - Double-click a tab bar to maximize the group or the document area; Ctrl+Tab switches
//!   between documents and palettes.
//! - The layout and the documents are saved on exit and restored on the next start
//!   (eframe's `persistence`); Window → Reset layout goes back to the default.
//!
//! `cargo run --example demo --features serde`

use std::collections::BTreeMap;

use egui_palettes::{Behavior, DocTarget, DropTarget, Location, Node, Side, Workspace, WorkspaceView};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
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

/// Documents are identified by a number; their text lives in [`Contents::texts`].
type Doc = u32;

/// Key of the saved state in eframe's storage.
const STORAGE_KEY: &str = "egui_palettes_demo";

/// Raise this when the default layout changes in a way saved layouts should not keep, e.g.
/// when a new palette is added: older layouts are then dropped instead of hiding it.
const LAYOUT_VERSION: u32 = 1;

/// What is saved between runs: the layout and, standing in for files, the documents' texts.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    version: u32,
    workspace: Workspace<Palette, Doc>,
    texts: BTreeMap<Doc, String>,
    next_doc: Doc,
}

/// [`Saved`] borrowing from the running demo, so that saving does not clone.
#[derive(serde::Serialize)]
struct SavedRef<'a> {
    version: u32,
    workspace: &'a Workspace<Palette, Doc>,
    texts: &'a BTreeMap<Doc, String>,
    next_doc: Doc,
}

fn default_layout() -> Workspace<Palette, Doc> {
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
    texts: BTreeMap<Doc, String>,
    next_doc: Doc,
    search: String,
    opacity: f32,
    visible: [bool; 8],
    log: Vec<String>,
}

impl Contents {
    fn new_document(&mut self) -> Doc {
        let doc = self.next_doc;
        self.next_doc += 1;
        self.texts.insert(doc, format!("// Document {doc}\n"));
        doc
    }
}

impl Behavior<Palette, Doc> for Contents {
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

    fn has_icon(&mut self, _palette: &Palette) -> bool {
        true
    }

    /// Simple vector icons from egui's shapes; an application would draw its own icon set or
    /// a texture here.
    fn paint_icon(&mut self, painter: &egui::Painter, rect: egui::Rect, color: egui::Color32, palette: &Palette) {
        let r = rect.shrink(rect.width() * 0.1);
        let stroke = egui::Stroke::new(1.4, color);
        let (c, w) = (r.center(), r.width());
        match palette {
            Palette::Explorer => {
                // A folder.
                let tab = egui::Rect::from_min_size(r.min, egui::vec2(w * 0.45, w * 0.2));
                painter.rect_stroke(tab, 1, stroke, egui::StrokeKind::Inside);
                painter.rect_stroke(r.with_min_y(tab.bottom()), 1, stroke, egui::StrokeKind::Inside);
            }
            Palette::Layers => {
                // Three stacked sheets.
                for k in 0..3 {
                    let y = r.top() + w * (0.2 + 0.3 * k as f32);
                    painter.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], stroke);
                }
            }
            Palette::Search => {
                // A magnifier.
                let lens = c - egui::vec2(w * 0.12, w * 0.12);
                painter.circle_stroke(lens, w * 0.3, stroke);
                painter.line_segment([lens + egui::vec2(w * 0.21, w * 0.21), r.max], stroke);
            }
            Palette::Properties => {
                // A list of key-value rows.
                for k in 0..3 {
                    let y = r.top() + w * (0.2 + 0.3 * k as f32);
                    painter.circle_filled(egui::pos2(r.left() + w * 0.08, y), w * 0.08, color);
                    painter.line_segment([egui::pos2(r.left() + w * 0.3, y), egui::pos2(r.right(), y)], stroke);
                }
            }
            Palette::Output => {
                // A terminal prompt.
                painter.rect_stroke(r, 2, stroke, egui::StrokeKind::Inside);
                let p = |x: f32, y: f32| egui::pos2(r.left() + w * x, r.top() + w * y);
                painter.line_segment([p(0.2, 0.3), p(0.4, 0.5)], stroke);
                painter.line_segment([p(0.4, 0.5), p(0.2, 0.7)], stroke);
            }
            Palette::Problems => {
                // A warning sign.
                let top = egui::pos2(c.x, r.top());
                let corners = vec![top, r.right_bottom(), r.left_bottom()];
                painter.add(egui::Shape::closed_line(corners, stroke));
                painter.line_segment([c, c + egui::vec2(0.0, w * 0.15)], stroke);
            }
        }
    }

    fn on_close(&mut self, palette: &Palette) -> bool {
        self.log.push(format!("Closed {}", palette.title()));
        true
    }

    fn document_title(&mut self, doc: &Doc) -> String {
        format!("Document {doc}")
    }

    fn document_ui(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        if let Some(text) = self.texts.get_mut(doc) {
            ui.add_sized(ui.available_size(), egui::TextEdit::multiline(text).code_editor());
        }
    }

    fn on_close_document(&mut self, doc: &Doc) -> bool {
        self.texts.remove(doc);
        self.log.push(format!("Closed document {doc}"));
        true
    }

    fn empty_area_ui(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, ui.visuals().extreme_bg_color);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No open documents – File → New",
            egui::FontId::proportional(18.0),
            ui.visuals().weak_text_color(),
        );
    }
}

struct Demo {
    workspace: Workspace<Palette, Doc>,
    contents: Contents,
    /// Floating windows as windows of the operating system.
    native_windows: bool,
}

impl Demo {
    /// The state of the last run, or the default layout with two new documents.
    fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let saved = storage
            .and_then(|s| eframe::get_value::<Saved>(s, STORAGE_KEY))
            .filter(|saved| saved.version == LAYOUT_VERSION);
        let mut contents = Contents {
            texts: BTreeMap::new(),
            next_doc: 1,
            search: String::new(),
            opacity: 1.0,
            visible: [true; 8],
            log: Vec::new(),
        };
        if let Some(saved) = saved {
            let mut workspace = saved.workspace;
            // A real application would check that the files still exist.
            workspace.retain_documents(|doc| saved.texts.contains_key(doc));
            contents.texts = saved.texts;
            contents.next_doc = saved.next_doc;
            contents.log.push("Restored the layout of the last run".to_owned());
            return Self { workspace, contents, native_windows: true };
        }
        let mut demo = Self { workspace: default_layout(), contents, native_windows: true };
        demo.new_document();
        demo.new_document();
        demo
    }

    fn new_document(&mut self) {
        let doc = self.contents.new_document();
        self.workspace.open_document(doc);
    }
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.new_document();
        }
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New document (Ctrl+N)").clicked() {
                        self.new_document();
                    }
                    let active = self.workspace.active_document;
                    if ui.add_enabled(active.is_some(), egui::Button::new("Close document")).clicked()
                        && let Some(doc) = active
                        && self.contents.on_close_document(&doc)
                    {
                        self.workspace.close_document(&doc);
                    }
                    if ui.add_enabled(active.is_some(), egui::Button::new("Split right")).clicked()
                        && let Some(doc) = active
                        && let Some(Location::Docked { path, .. }) = self.workspace.find_document(&doc)
                    {
                        let copy = self.contents.new_document();
                        self.contents.texts.insert(copy, self.contents.texts[&doc].clone());
                        self.workspace.move_document(copy, DocTarget::Beside { path, side: Side::Right });
                    }
                });
                ui.menu_button("Window", |ui| {
                    for palette in Palette::ALL {
                        let shown = self.workspace.contains(&palette);
                        if ui.add_enabled(!shown, egui::Button::new(palette.title())).clicked() {
                            self.workspace.dock(palette, DropTarget::Edge(Side::Right));
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut self.native_windows, "Floating windows as native windows");
                    if ui.button("Reset layout").clicked() {
                        let docs: Vec<Doc> = self.workspace.documents().into_iter().copied().collect();
                        self.workspace = default_layout();
                        for doc in docs {
                            self.workspace.open_document(doc);
                        }
                    }
                });
                egui::widgets::global_theme_preference_buttons(ui);
            });
        });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            WorkspaceView::new(&mut self.workspace).native_windows(self.native_windows).show(ui, &mut self.contents);
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let saved = SavedRef {
            version: LAYOUT_VERSION,
            workspace: &self.workspace,
            texts: &self.contents.texts,
            next_doc: self.contents.next_doc,
        };
        eframe::set_value(storage, STORAGE_KEY, &saved);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native("egui_palettes demo", options, Box::new(|cc| Ok(Box::new(Demo::load(cc.storage)))))
}

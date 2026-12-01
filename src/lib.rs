//! Tool windows ("palettes") for [egui](https://github.com/emilk/egui) in the style of Visual
//! Studio:
//!
//! - palettes dock left, right, above or below a central document area, or into each other as
//!   tabs;
//! - dragging a tab or a tab bar shows a drop compass with a preview of where it will land;
//!   dropping it anywhere else makes it a floating window;
//! - the pin button collapses a group into an auto-hide side bar; hovering its label opens it
//!   as a fly-out over the workspace;
//! - the layout is a plain data structure ([`Workspace`]) that can be built in code, changed
//!   by the application and (with the `serde` feature) saved and restored.
//!
//! The application identifies palettes by any small type `P` (an `enum`, a string, an id) and
//! draws them through [`Behavior`]:
//!
//! ```no_run
//! use egui_palettes::{Behavior, Node, Workspace, WorkspaceView};
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
//! enum Palette { Tree, Properties }
//!
//! struct App;
//!
//! impl Behavior<Palette> for App {
//!     fn title(&mut self, p: &Palette) -> String {
//!         match p { Palette::Tree => "Tree".into(), Palette::Properties => "Properties".into() }
//!     }
//!     fn ui(&mut self, ui: &mut egui::Ui, p: &Palette) {
//!         ui.label(self.title(p));
//!     }
//!     fn document_ui(&mut self, ui: &mut egui::Ui) {
//!         ui.label("The document, e.g. a 3D view");
//!     }
//! }
//!
//! let mut workspace = Workspace::new(Node::row(vec![
//!     (0.2, Node::tabs(vec![Palette::Tree])),
//!     (0.6, Node::Document),
//!     (0.2, Node::tabs(vec![Palette::Properties])),
//! ]));
//! # fn frame(ui: &mut egui::Ui, workspace: &mut Workspace<Palette>) {
//! // Every frame, inside a panel:
//! WorkspaceView::new(workspace).show(ui, &mut App);
//! # }
//! ```

mod geometry;
mod model;
mod style;
mod ui;

pub use model::{
    AutoHide, Axis, DropTarget, EDGE_SHARE, FloatingWindow, GroupRef, HiddenGroup, Location, Node, Path, Side, Split,
    TabGroup, Workspace,
};
pub use style::Style;
pub use ui::{Behavior, WorkspaceView};

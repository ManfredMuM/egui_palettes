//! Tool windows ("palettes") and document tabs for [egui](https://github.com/emilk/egui) in
//! the style of Visual Studio:
//!
//! - palettes dock left, right, above or below a central document area, or into each other as
//!   tabs;
//! - the document area holds the documents as tabs; dragging a document onto the compass of a
//!   document group splits the area, so documents can be seen side by side;
//! - dragging a tab or a tab bar shows a drop compass with a preview of where it will land;
//!   a palette or document dropped anywhere else becomes a floating window, optionally a
//!   native window of the operating system ([`WorkspaceView::native_windows`]);
//! - double-clicking a tab bar maximizes the group or the document area; tabs that don't fit
//!   are listed in an overflow menu; Ctrl+Tab switches between documents and palettes;
//! - the pin button collapses a group into an auto-hide side bar; hovering its label opens it
//!   as a fly-out over the workspace;
//! - the layout is a plain data structure ([`Workspace`]) that can be built in code, changed
//!   by the application and (with the `serde` feature) saved and restored.
//!
//! The application identifies palettes by a small type `P` and documents by a type `D` (an
//! `enum`, a string, an id) and draws them through [`Behavior`]:
//!
//! ```no_run
//! use egui_palettes::{Behavior, Node, Workspace, WorkspaceView};
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
//! enum Palette { Tree, Properties }
//!
//! /// Documents are identified by their path.
//! type Doc = String;
//!
//! struct App;
//!
//! impl Behavior<Palette, Doc> for App {
//!     fn title(&mut self, p: &Palette) -> String {
//!         format!("{p:?}")
//!     }
//!     fn ui(&mut self, ui: &mut egui::Ui, p: &Palette) {
//!         ui.label(format!("{p:?} contents"));
//!     }
//!     fn document_title(&mut self, doc: &Doc) -> String {
//!         doc.clone()
//!     }
//!     fn document_ui(&mut self, ui: &mut egui::Ui, doc: &Doc) {
//!         ui.label(format!("Editor or 3D view for {doc}"));
//!     }
//! }
//!
//! let mut workspace: Workspace<Palette, Doc> = Workspace::new(Node::row(vec![
//!     (0.2, Node::tabs(vec![Palette::Tree])),
//!     (0.6, Node::Document),
//!     (0.2, Node::tabs(vec![Palette::Properties])),
//! ]));
//! workspace.open_document("house.ifc".to_owned());
//! # fn frame(ui: &mut egui::Ui, workspace: &mut Workspace<Palette, Doc>) {
//! // Every frame, inside a panel:
//! WorkspaceView::new(workspace).show(ui, &mut App);
//! # }
//! ```
//!
//! Applications without documents leave `D` at its default `()` and draw their main view in
//! [`Behavior::empty_area_ui`].

mod geometry;
mod model;
mod style;
mod ui;

pub use model::{
    AutoHide, Axis, DocTarget, DropTarget, EDGE_SHARE, FloatingWindow, GroupRef, HiddenGroup, Location, Maximized,
    Node, Path, Side, Split, TabGroup, Workspace,
};
pub use style::Style;
pub use ui::{Behavior, WorkspaceView};

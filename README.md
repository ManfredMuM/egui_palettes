# egui_palettes

Visual Studio style tool windows ("palettes") and document tabs for
[egui](https://github.com/emilk/egui).

[![crates.io](https://img.shields.io/crates/v/egui_palettes.svg)](https://crates.io/crates/egui_palettes)
[![docs.rs](https://docs.rs/egui_palettes/badge.svg)](https://docs.rs/egui_palettes)
[![MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

![Splitting documents, docking a palette, floating a palette and opening an auto-hidden one](https://github.com/ManfredMuM/egui_palettes/raw/main/docs/demo.gif)

- **Docking around the documents.** Palettes dock left, right, above or below a central
  document area, or into each other as tabs. The document area stays in the middle.
- **Document tabs.** Documents (editors, 3D views, models, …) open as tabs in the document
  area. Drag a document tab onto the compass of a document group to split the area and see
  documents side by side. Palettes never enter the document area, and documents only leave
  it as floating windows.
- **Drop compass.** Dragging a tab or a tab bar shows a compass on the group under the
  pointer, plus four buttons for the edges of the whole workspace. A preview shows where it
  will land. Dropping onto a tab bar inserts the tab at that position.
- **Floating windows.** Drop a palette or a document anywhere else and it floats. Drag its
  tab bar to move it, or drop it onto a compass to dock it again. Resize it at the corner.
  With `WorkspaceView::native_windows(true)` floating windows are windows of the operating
  system that can leave the application's window, e.g. for a second screen (needs an egui
  backend with multiple viewports, such as eframe on the desktop). Floating documents are
  then windows of their own, as in Visual Studio: in the task bar, with buttons to minimize,
  maximize and close.
- **Auto-hide.** The pin collapses a group into a side bar. Hovering a label opens the
  palette as a fly-out, and its pin docks the group back.
- **Maximize.** Double-clicking a tab bar lets the group, or the document area, fill the
  workspace; double-clicking again restores the layout.
- **Overflow menu.** Tabs that don't fit into a narrow tab bar are listed in a menu at its
  end; the visible tab always shows.
- **Icons.** `Behavior::has_icon` and `Behavior::paint_icon` put an icon before a palette's
  title, in its tab, in the side bar and in the fly-out. You paint it with egui's `Painter`,
  so vector icons and textures both work.
- **Tab menus.** A right click on a tab opens a menu you fill: `Behavior::document_menu`
  for documents (close others, copy the path, …), `Behavior::menu` for palettes.
- **Keyboard.** Ctrl+Tab and Ctrl+Shift+Tab open a switcher between documents and palettes;
  releasing Ctrl activates the selected one.
- **Plain data.** The layout is a `Workspace<P, D>` value that you build in code and change
  from your application (`dock`, `float`, `auto_hide`, `maximize`, `remove`, `open_document`,
  `close_document`, `move_document`, `float_document`, …). With the `serde` feature you can save and restore
  it. `P` identifies your palettes and `D` your documents, typically an `enum`, a path or an
  id.

## Usage

```rust
use egui_palettes::{Behavior, Node, Workspace, WorkspaceView};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Palette { Tree, Properties }

type Doc = String; // e.g. the file path

struct App;

impl Behavior<Palette, Doc> for App {
    fn title(&mut self, p: &Palette) -> String {
        format!("{p:?}")
    }
    fn ui(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.label(format!("{p:?} contents"));
    }
    fn document_title(&mut self, doc: &Doc) -> String {
        doc.clone()
    }
    fn document_ui(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        // Your editor, 3D view, …
    }
}

let mut workspace: Workspace<Palette, Doc> = Workspace::new(Node::row(vec![
    (0.2, Node::tabs(vec![Palette::Tree])),
    (0.6, Node::Document),
    (0.2, Node::tabs(vec![Palette::Properties])),
]));
workspace.open_document("house.ifc".to_owned());

// Every frame, inside a panel:
WorkspaceView::new(&mut workspace).show(ui, &mut App);
```

`Behavior` also decides whether palettes and documents can be closed (`closable`,
`on_close`, `document_closable`, `on_close_document`) and whether their contents scroll.
`empty_area_ui` draws the document area while no document is open. Applications without
documents keep `D = ()` and draw their main view there. `workspace.active_document` is the
document the user last worked in. `Style::from_egui` takes sizes and colours from the
current egui theme; adjust its fields to match your application.

## Saving the layout

With the `serde` feature, `Workspace<P, D>` is serializable (`P` and `D` must be as well).
With eframe's `persistence` feature, saving and restoring it takes a few lines:

```rust
// In eframe::App:
fn save(&mut self, storage: &mut dyn eframe::Storage) {
    eframe::set_value(storage, "layout", &self.workspace);
}

// When creating the app:
let mut workspace: Workspace<Palette, Doc> = cc
    .storage
    .and_then(|s| eframe::get_value(s, "layout"))
    .unwrap_or_else(default_layout);
// Close documents whose files are gone, and drop palettes this version no longer has.
workspace.retain_documents(|path| std::path::Path::new(path).exists());
workspace.retain_palettes(|p| Palette::ALL.contains(p));
```

Only the ids of documents are saved; the application loads their contents again. Saved
layouts do not know palettes that were added later. Either store a layout version and fall
back to the default layout when it changes (as the demo does), or dock new palettes after
loading. `WorkspaceView` moves floating windows back onto the screen if a layout comes
from a larger screen (`Workspace::keep_windows_visible`); with native windows, which may lie
outside the application's window, call it yourself if needed.

Try it out. The demo restores its layout and documents on the next start:

```sh
cargo run --example demo --features serde
```

## Compared to egui_dock and egui_tiles

[egui_dock](https://github.com/Adanos020/egui_dock) and
[egui_tiles](https://github.com/rerun-io/egui_tiles) are mature and more general. egui_palettes
covers only the IDE case: tool windows around a document area with its own tabs and splits,
auto-hide side bars, a drop compass and a small, serializable model. Pick it if that is the interaction you want.

## Status and roadmap

Early, before 1.0: minor versions may change the API. Native windows have no owner window
(egui offers none), so they don't stay above the application's window when it is activated,
and they can't be docked by moving them with the window manager, only by their tab bar.

## Development

```sh
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo deny check licenses bans sources       # as in CI, needs cargo-deny
# Need a GPU: rewrite docs/screenshot.png and the README animation docs/demo.gif
cargo test --test screenshot -- --ignored
cargo test --release --test video -- --ignored
```

Releasing: raise the version in `Cargo.toml`, date its section in `CHANGELOG.md`, commit and
push a tag `vX.Y.Z`. The workflow `release.yml` then creates the GitHub release from that
changelog section; `cargo publish` stays a manual step.

## License

MIT, see [LICENSE](LICENSE).

egui_palettes bundles no third-party code. Its dependencies (egui and, with the `serde`
feature, serde) are under permissive licenses (MIT, Apache-2.0, Zlib, BSD-2-Clause,
Unicode-3.0; `self_cell` is `Apache-2.0 OR GPL-2.0-only` and is used under Apache-2.0).
CI checks this with [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) (`deny.toml`).
Applications that enable egui's `default_fonts` also ship fonts under OFL-1.1 and the Ubuntu
Font Licence; that is the application's choice, not a dependency of this crate.

# egui_palettes

Visual Studio style tool windows ("palettes") for [egui](https://github.com/emilk/egui).

![Dragging a palette over the document shows the drop compass](docs/screenshot.png)

- **Docking around a document.** Palettes dock left, right, above or below a central
  document area (an editor, a 3D view, a canvas), or into each other as tabs. The document
  never moves.
- **Drop compass.** Dragging a tab or a tab bar shows a compass on the group under the
  pointer plus four buttons for the edges of the whole workspace. A preview shows where the
  palette will land. Dropping onto a tab bar inserts it at that position.
- **Floating windows.** Drop a palette anywhere else and it floats. Drag its tab bar to move
  it, or drop it onto a compass to dock it again. Resize it at the corner.
- **Auto-hide.** The pin collapses a group into a side bar. Hovering a label opens the
  palette as a fly-out, and its pin docks the group back.
- **Plain data.** The layout is a `Workspace<P>` value that you build in code, change from
  your application (`dock`, `float`, `auto_hide`, `remove`, …) and, with the `serde`
  feature, save and restore. `P` is your own palette identifier, typically an `enum`.

## Usage

```rust
use egui_palettes::{Behavior, Node, Workspace, WorkspaceView};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Palette { Tree, Properties }

struct App;

impl Behavior<Palette> for App {
    fn title(&mut self, p: &Palette) -> String {
        format!("{p:?}")
    }
    fn ui(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.label(format!("{p:?} contents"));
    }
    fn document_ui(&mut self, ui: &mut egui::Ui) {
        // Your editor, 3D view, …
    }
}

let mut workspace = Workspace::new(Node::row(vec![
    (0.2, Node::tabs(vec![Palette::Tree])),
    (0.6, Node::Document),
    (0.2, Node::tabs(vec![Palette::Properties])),
]));

// Every frame, inside a panel:
WorkspaceView::new(&mut workspace).show(ui, &mut App);
```

`Behavior` also decides whether a palette can be closed (`closable`, `on_close`) and whether
its contents scroll (`scroll`). `Style::from_egui` takes sizes and colours from the current
egui theme; adjust its fields to match your application.

Try it out:

```sh
cargo run --example demo
```

## Compared to egui_dock and egui_tiles

[egui_dock](https://github.com/Adanos020/egui_dock) and
[egui_tiles](https://github.com/rerun-io/egui_tiles) are mature and more general. egui_palettes
covers only the IDE tool-window case: a fixed document area, auto-hide side bars, a drop
compass and a small, serializable model. Pick it if that is the interaction you want.

## Status and roadmap

Early, version 0.1. Planned:

- floating windows as native OS windows (egui multi-viewport)
- overflow menu for tab bars that are too narrow
- keyboard navigation between palettes (Ctrl+Tab)
- maximizing a group

## Development

```sh
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo test --test screenshot -- --ignored   # needs a GPU, rewrites docs/screenshot.png
```

## License

MIT, see [LICENSE](LICENSE).

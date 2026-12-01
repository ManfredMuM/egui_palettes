//! Records the README animation with a GPU: `cargo test --release --test video -- --ignored`.
//! Writes `docs/demo.gif`; set `VIDEO_FRAMES=dir` to also write every frame as PNG.
#![allow(clippy::expect_used)]

use std::fs::File;

use egui::{Color32, Event, Modifiers, PointerButton, Pos2, Shape, Stroke, pos2, vec2};
use egui_kittest::Harness;
use egui_palettes::{Behavior, DropTarget, Node, Side, Workspace, WorkspaceView};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, RgbaImage};

const FPS: u32 = 12;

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
            "Layers" => {
                for layer in ["Walls", "Slabs", "Windows", "Furniture"] {
                    let mut on = true;
                    ui.checkbox(&mut on, layer);
                }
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
        ui.painter().rect_filled(rect, 0, Color32::from_rgb(38, 44, 52));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("3D view of model {doc}"),
            egui::FontId::proportional(18.0),
            Color32::from_gray(140),
        );
    }
}

/// Paints a mouse pointer, since the rendered frames have none.
fn paint_cursor(ctx: &egui::Context) {
    let Some(p) = ctx.input(|i| i.pointer.latest_pos()) else {
        return;
    };
    let points = [(0.0, 0.0), (0.0, 17.0), (4.5, 13.0), (7.5, 19.5), (10.0, 18.5), (7.0, 12.0), (12.5, 12.0)]
        .map(|(x, y)| p + vec2(x, y))
        .to_vec();
    ctx.debug_painter().add(Shape::convex_polygon(points, Color32::WHITE, Stroke::new(1.0, Color32::BLACK)));
}

struct Recorder {
    harness: Harness<'static, Workspace<&'static str, u32>>,
    frames: Vec<RgbaImage>,
    pos: Pos2,
}

impl Recorder {
    fn frame(&mut self) {
        self.harness.step();
        self.frames.push(self.harness.render().expect("render"));
    }

    fn wait(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame();
        }
    }

    /// Moves the pointer to `to` within `frames` frames, easing in and out.
    fn move_to(&mut self, to: Pos2, frames: usize) {
        let from = self.pos;
        for k in 1..=frames {
            let t = k as f32 / frames as f32;
            let t = t * t * (3.0 - 2.0 * t);
            self.harness.hover_at(from + (to - from) * t);
            self.frame();
        }
        self.pos = to;
    }

    fn button(&mut self, pressed: bool) {
        self.harness.event(Event::PointerButton {
            pos: self.pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.frame();
    }

    fn drag_to(&mut self, to: Pos2, frames: usize, hold: usize) {
        self.button(true);
        self.move_to(to, frames);
        self.wait(hold);
        self.button(false);
    }

    fn click(&mut self) {
        self.button(true);
        self.button(false);
    }
}

#[test]
#[ignore = "needs a GPU; writes docs/demo.gif"]
fn record() {
    let mut workspace: Workspace<&'static str, u32> = Workspace::new(Node::row(vec![
        (0.2, Node::tabs(vec!["Explorer", "Layers"])),
        (0.58, Node::column(vec![(0.72, Node::Document), (0.28, Node::tabs(vec!["Output", "Problems"]))])),
        (0.22, Node::tabs(vec!["Properties"])),
    ]));
    workspace.dock("Search", DropTarget::Edge(Side::Left));
    workspace.auto_hide(&"Search", Side::Left, 240.0);
    for doc in [1, 2, 3] {
        workspace.open_document(doc);
    }

    let harness = Harness::builder().with_size(vec2(1000.0, 640.0)).with_step_dt(1.0 / FPS as f32).build_ui_state(
        |ui, ws: &mut Workspace<&'static str, u32>| {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                WorkspaceView::new(ws).show(ui, &mut Contents);
            });
            paint_cursor(ui.ctx());
        },
        workspace,
    );
    let mut rec = Recorder { harness, frames: Vec::new(), pos: pos2(600.0, 300.0) };
    rec.harness.hover_at(rec.pos);
    rec.wait(8);

    // A document tab onto the right of the document compass: two documents side by side.
    rec.move_to(pos2(475.0, 20.0), 10);
    rec.drag_to(pos2(536.0, 230.0), 14, 8);
    rec.wait(6);

    // The Layers palette below Properties.
    rec.move_to(pos2(140.0, 20.0), 10);
    rec.drag_to(pos2(887.0, 354.0), 16, 8);
    rec.wait(6);

    // Output dropped anywhere else floats; its tab bar moves it.
    rec.move_to(pos2(255.0, 470.0), 10);
    rec.drag_to(pos2(560.0, 540.0), 12, 2);
    rec.wait(4);
    rec.move_to(pos2(690.0, 540.0), 8);
    rec.drag_to(pos2(650.0, 380.0), 10, 0);
    rec.wait(6);

    // Pin the Explorer group away, then open it from the side bar.
    rec.move_to(pos2(210.0, 20.0), 10);
    rec.click();
    rec.wait(6);
    rec.move_to(pos2(19.0, 125.0), 10);
    rec.wait(14);
    rec.move_to(pos2(560.0, 250.0), 12);
    rec.click();
    rec.wait(12);

    if let Ok(dir) = std::env::var("VIDEO_FRAMES") {
        std::fs::create_dir_all(&dir).expect("frames dir");
        for (i, frame) in rec.frames.iter().enumerate() {
            frame.save(format!("{dir}/{i:03}.png")).expect("save frame");
        }
    }
    std::fs::create_dir_all("docs").expect("docs dir");
    let file = File::create("docs/demo.gif").expect("create gif");
    let mut encoder = GifEncoder::new_with_speed(file, 10);
    encoder.set_repeat(Repeat::Infinite).expect("repeat");
    let delay = Delay::from_numer_denom_ms(1000, FPS);
    encoder.encode_frames(rec.frames.into_iter().map(|f| Frame::from_parts(f, 0, 0, delay))).expect("encode gif");
}

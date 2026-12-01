//! Drawing and interaction: tab groups, separators, floating windows, side bars, fly-outs and
//! the drop compass.
//!
//! Drawing only reads the [`Workspace`]; everything the user does is collected as [`Action`]s
//! and applied at the end of the frame, so paths stay valid while the tree is drawn.

use std::hash::Hash;

use egui::epaint::TextShape;
use egui::{
    Align, Align2, Area, Color32, Context, CornerRadius, CursorIcon, Id, LayerId, Order, Painter, PointerButton, Pos2,
    Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::geometry::{self, LeafKind};
use crate::model::{DropTarget, EDGE_SHARE, GroupRef, Location, Path, Side, TabGroup, Workspace};
use crate::style::Style;

/// What the host application provides: titles and contents of its palettes.
pub trait Behavior<P> {
    /// Title of the palette's tab.
    fn title(&mut self, palette: &P) -> String;

    /// Contents of the palette.
    fn ui(&mut self, ui: &mut Ui, palette: &P);

    /// Contents of the document area ([`crate::Node::Document`]), e.g. a 3D view.
    fn document_ui(&mut self, _ui: &mut Ui) {}

    /// Whether the palette has a close button.
    fn closable(&mut self, _palette: &P) -> bool {
        true
    }

    /// Called when the user closes the palette; return `false` to keep it open.
    fn on_close(&mut self, _palette: &P) -> bool {
        true
    }

    /// Whether the contents are put into a scroll area.
    fn scroll(&mut self, _palette: &P) -> bool {
        true
    }
}

/// Shows a [`Workspace`] in the remaining space of a [`Ui`].
///
/// ```no_run
/// # use egui_palettes::{Behavior, Workspace, WorkspaceView};
/// # struct Tools;
/// # impl Behavior<&'static str> for Tools {
/// #     fn title(&mut self, p: &&'static str) -> String { p.to_string() }
/// #     fn ui(&mut self, ui: &mut egui::Ui, p: &&'static str) { ui.label(*p); }
/// # }
/// # fn show(ui: &mut egui::Ui, workspace: &mut Workspace<&'static str>) {
/// WorkspaceView::new(workspace).show(ui, &mut Tools);
/// # }
/// ```
pub struct WorkspaceView<'w, P> {
    workspace: &'w mut Workspace<P>,
    id: Id,
    style: Option<Style>,
}

impl<'w, P> WorkspaceView<'w, P>
where
    P: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static,
{
    /// A view of `workspace` with the default id and a style derived from egui's visuals.
    pub fn new(workspace: &'w mut Workspace<P>) -> Self {
        Self { workspace, id: Id::unique("egui_palettes"), style: None }
    }

    /// Distinguishes several workspaces in one application.
    pub fn id_salt(mut self, salt: impl Hash + std::fmt::Debug) -> Self {
        self.id = Id::unique(("egui_palettes", salt));
        self
    }

    /// Uses this style instead of one derived from egui's visuals.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// Draws the workspace into all remaining space of `ui` and applies what the user did.
    pub fn show(self, ui: &mut Ui, behavior: &mut impl Behavior<P>) {
        let style = self.style.unwrap_or_else(|| Style::from_egui(ui.style()));
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        let ctx = ui.ctx().clone();
        let transient = ctx.data_mut(|d| d.get_temp::<Transient<P>>(self.id)).unwrap_or_default();
        let pressed_at = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.press_origin() } else { None });

        let mut run = Run {
            ws: &*self.workspace,
            id: self.id,
            style: &style,
            tr: transient,
            actions: Vec::new(),
            zones: Vec::new(),
            hidden_items: Vec::new(),
            dock_rect: rect,
            pressed_at,
        };
        run.dock_rect = run.side_bars(ui, rect, behavior);
        run.tree(ui, behavior);
        run.windows(&ctx, behavior);
        run.flyout(&ctx, behavior);
        run.drag_overlay(&ctx);
        let Run { tr, actions, .. } = run;
        ctx.data_mut(|d| d.insert_temp(self.id, tr));
        apply(self.workspace, actions);
    }
}

#[derive(Clone, Debug)]
enum Dragged<P> {
    Tab(P),
    Group(GroupRef),
}

#[derive(Clone, Debug)]
struct DragState<P> {
    what: Dragged<P>,
    /// Size of the group it was dragged from; a new floating window gets it.
    size: Vec2,
    label: String,
    origin: Pos2,
}

/// State between frames that is not part of the layout.
#[derive(Clone, Debug)]
struct Transient<P> {
    drag: Option<DragState<P>>,
    flyout: Option<P>,
    focused: Option<P>,
}

impl<P> Default for Transient<P> {
    fn default() -> Self {
        Self { drag: None, flyout: None, focused: None }
    }
}

#[derive(Debug)]
enum Action<P> {
    Activate(GroupRef, usize),
    Remove(P),
    AutoHide { group: GroupRef, side: Side, size: f32 },
    Restore { palette: P, share: f32 },
    Resize { split: Path, index: usize, delta: f32, min: f32 },
    MoveWindow(usize, Vec2),
    ResizeWindow(usize, Vec2),
    HiddenSize { side: Side, group: usize, size: f32 },
    Drop { what: Dragged<P>, target: Option<DropTarget>, pos: Pos2, size: Vec2 },
}

/// A place something can be dropped on.
struct Zone {
    group: Option<GroupRef>,
    /// Path in the tree, for docked groups and the document.
    path: Option<Path>,
    rect: Rect,
    bar: Option<Rect>,
    tabs: Vec<Rect>,
}

/// Distance the pointer has to travel before a drag counts.
const DRAG_THRESHOLD: f32 = 6.0;

struct Run<'a, P> {
    ws: &'a Workspace<P>,
    id: Id,
    style: &'a Style,
    tr: Transient<P>,
    actions: Vec<Action<P>>,
    zones: Vec<Zone>,
    hidden_items: Vec<Rect>,
    dock_rect: Rect,
    pressed_at: Option<Pos2>,
}

impl<P> Run<'_, P>
where
    P: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static,
{
    /// Draws the auto-hide side bars and returns the space left for docking.
    fn side_bars(&mut self, ui: &mut Ui, rect: Rect, behavior: &mut impl Behavior<P>) -> Rect {
        let ws = self.ws;
        let s = self.style;
        let t = s.side_bar;
        let has = |side| !ws.auto_hide.side(side).is_empty();
        let mut inner = rect;
        if has(Side::Left) {
            inner.min.x += t;
        }
        if has(Side::Right) {
            inner.max.x -= t;
        }
        if has(Side::Top) {
            inner.min.y += t;
        }
        if has(Side::Bottom) {
            inner.max.y -= t;
        }
        let painter = ui.painter().clone();
        let pointer_down = ui.ctx().input(|i| i.pointer.any_down());
        for side in Side::ALL {
            if !has(side) {
                continue;
            }
            let bar = match side {
                Side::Left => Rect::from_min_max(pos2(rect.left(), inner.top()), pos2(inner.left(), inner.bottom())),
                Side::Right => Rect::from_min_max(pos2(inner.right(), inner.top()), pos2(rect.right(), inner.bottom())),
                Side::Top => Rect::from_min_max(pos2(inner.left(), rect.top()), pos2(inner.right(), inner.top())),
                Side::Bottom => {
                    Rect::from_min_max(pos2(inner.left(), inner.bottom()), pos2(inner.right(), rect.bottom()))
                }
            };
            painter.rect_filled(bar, 0, s.bar_fill);
            let vertical = side.axis() == crate::Axis::Horizontal;
            let mut at = if vertical { bar.top() } else { bar.left() } + 4.0;
            for group in ws.auto_hide.side(side) {
                for p in &group.tabs {
                    let open = self.tr.flyout.as_ref() == Some(p);
                    let galley = painter.layout_no_wrap(behavior.title(p), s.font.clone(), s.text_active);
                    let len = galley.size().x + 2.0 * s.tab_padding;
                    let item = if vertical {
                        Rect::from_min_size(pos2(bar.left(), at), vec2(t, len))
                    } else {
                        Rect::from_min_size(pos2(at, bar.top()), vec2(len, t))
                    };
                    let resp = ui.interact(item, self.id.with(("hidden", p)), Sense::click());
                    if resp.clicked() || (resp.hovered() && !pointer_down && self.tr.drag.is_none()) {
                        self.tr.flyout = Some(p.clone());
                    }
                    if open || resp.hovered() {
                        painter.rect_filled(item.shrink(1.0), 2, s.tab_hover_fill);
                    }
                    let strip = geometry::side_part(
                        item.shrink2(if vertical { vec2(0.0, 2.0) } else { vec2(2.0, 0.0) }),
                        side,
                        0.15,
                    );
                    painter.rect_filled(strip, 0, if open { s.accent } else { s.border });
                    let color = if open { s.text_active } else { s.text };
                    if vertical {
                        let pos = pos2(item.center().x + galley.size().y / 2.0, item.top() + s.tab_padding);
                        painter.add(TextShape::new(pos, galley, color).with_angle(std::f32::consts::FRAC_PI_2));
                    } else {
                        let pos = pos2(item.left() + s.tab_padding, item.center().y - galley.size().y / 2.0);
                        painter.galley(pos, galley, color);
                    }
                    self.hidden_items.push(item);
                    at += len + 2.0;
                }
                at += 10.0;
            }
        }
        inner
    }

    /// Draws the docking tree: the document, tab groups and separators.
    fn tree(&mut self, ui: &mut Ui, behavior: &mut impl Behavior<P>) {
        let ws = self.ws;
        let (mut leaves, mut separators) = (Vec::new(), Vec::new());
        geometry::layout(&ws.root, self.dock_rect, self.style.gap, &mut Vec::new(), &mut leaves, &mut separators);
        for leaf in leaves {
            match leaf.kind {
                LeafKind::Document => {
                    let clip = leaf.rect.intersect(ui.clip_rect());
                    let mut child =
                        ui.new_child(UiBuilder::new().max_rect(leaf.rect).id_salt("egui_palettes_document"));
                    child.set_clip_rect(clip);
                    behavior.document_ui(&mut child);
                    self.zones.push(Zone {
                        group: None,
                        path: Some(leaf.path),
                        rect: leaf.rect,
                        bar: None,
                        tabs: Vec::new(),
                    });
                }
                LeafKind::Tabs => {
                    let group_ref = GroupRef::Docked(leaf.path.clone());
                    let Some(group) = ws.group(&group_ref) else {
                        continue;
                    };
                    let (mut zone, _) = self.group_ui(ui, leaf.rect, group_ref, group, true, behavior);
                    zone.path = Some(leaf.path);
                    self.zones.push(zone);
                }
            }
        }
        for sep in separators {
            let resp =
                ui.interact(sep.rect.expand(2.0), self.id.with(("separator", &sep.split, sep.index)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(match sep.axis {
                    crate::Axis::Horizontal => CursorIcon::ResizeHorizontal,
                    crate::Axis::Vertical => CursorIcon::ResizeVertical,
                });
                ui.painter().rect_filled(sep.rect, 0, self.style.accent.gamma_multiply(0.5));
            }
            if resp.dragged() && sep.length > 0.0 {
                let delta = match sep.axis {
                    crate::Axis::Horizontal => resp.drag_delta().x,
                    crate::Axis::Vertical => resp.drag_delta().y,
                };
                if delta != 0.0 {
                    self.actions.push(Action::Resize {
                        split: sep.split,
                        index: sep.index,
                        delta: delta / sep.length,
                        min: self.style.min_size / sep.length,
                    });
                }
            }
        }
    }

    /// Draws a tab group with its tab bar and the visible palette. Returns its drop zone and
    /// the response of the tab bar background (dragging it moves the whole group).
    fn group_ui(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        group_ref: GroupRef,
        group: &TabGroup<P>,
        docked: bool,
        behavior: &mut impl Behavior<P>,
    ) -> (Zone, Response) {
        let s = self.style;
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), s.tab_height.min(rect.height())));
        let body = Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));

        if let Some(at) = self.pressed_at
            && rect.contains(at)
            && let Some(active) = group.active_tab()
        {
            self.tr.focused = Some(active.clone());
        }
        let focused = self.tr.focused.as_ref().is_some_and(|f| group.tabs.contains(f));

        painter.rect_filled(rect, 0, s.body_fill);
        painter.rect_filled(bar, 0, s.bar_fill);
        let background = ui.interact(bar, self.id.with(("bar", &group_ref)), Sense::click_and_drag());

        let pin_width = if docked { s.tab_height } else { 0.0 };
        let mut x = bar.left();
        let mut tabs = Vec::with_capacity(group.tabs.len());
        for (i, p) in group.tabs.iter().enumerate() {
            let active = i == group.active;
            let title = behavior.title(p);
            let closable = behavior.closable(p);
            let color = match (active, focused) {
                (true, true) => s.text_on_accent,
                (true, false) => s.text_active,
                _ => s.text,
            };
            let galley = painter.layout_no_wrap(title.clone(), s.font.clone(), color);
            let close_width = if closable { s.button_size + 4.0 } else { 0.0 };
            let width = galley.size().x + 2.0 * s.tab_padding + close_width;
            let tab = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
            let resp = ui.interact(tab, self.id.with(("tab", p)), Sense::click_and_drag());
            let hovered = ui.rect_contains_pointer(tab);
            if resp.clicked() {
                self.actions.push(Action::Activate(group_ref.clone(), i));
                self.tr.focused = Some(p.clone());
            }
            if resp.drag_started() {
                self.start_drag(ui.ctx(), Dragged::Tab(p.clone()), rect.size(), title);
                self.actions.push(Action::Activate(group_ref.clone(), i));
            }
            let fill = if active {
                if focused { s.accent } else { s.tab_active_fill }
            } else if hovered {
                s.tab_hover_fill
            } else {
                Color32::TRANSPARENT
            };
            painter.rect_filled(tab, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, fill);
            painter.galley(pos2(tab.left() + s.tab_padding, tab.center().y - galley.size().y / 2.0), galley, color);
            if closable {
                let close = Rect::from_center_size(
                    pos2(tab.right() - s.tab_padding / 2.0 - s.button_size / 2.0, tab.center().y),
                    Vec2::splat(s.button_size),
                );
                let close_resp = ui.interact(close, self.id.with(("close", p)), Sense::click());
                if active || hovered {
                    if close_resp.hovered() {
                        painter.rect_filled(close, 2, s.tab_hover_fill);
                    }
                    draw_x(&painter, close, color);
                }
                if (close_resp.clicked() || resp.clicked_by(PointerButton::Middle)) && behavior.on_close(p) {
                    self.actions.push(Action::Remove(p.clone()));
                }
            }
            tabs.push(tab);
            x += width + 1.0;
        }
        painter.hline(
            bar.x_range(),
            bar.bottom() - 1.0,
            Stroke::new(2.0, if focused { s.accent } else { s.tab_active_fill }),
        );

        if docked && bar.width() > pin_width {
            let pin = Rect::from_center_size(
                pos2(bar.right() - pin_width / 2.0, bar.center().y),
                Vec2::splat(s.button_size + 2.0),
            );
            let resp = ui.interact(pin, self.id.with(("pin", &group_ref)), Sense::click()).on_hover_text("Auto hide");
            if resp.hovered() {
                painter.rect_filled(pin, 2, s.tab_hover_fill);
            }
            draw_pin(&painter, pin, s.text, true);
            if resp.clicked() {
                let side = geometry::nearest_side(self.dock_rect, rect);
                let size = match side.axis() {
                    crate::Axis::Horizontal => rect.width(),
                    crate::Axis::Vertical => rect.height(),
                };
                self.actions.push(Action::AutoHide { group: group_ref.clone(), side, size });
            }
        }
        if background.drag_started() {
            let label = group.tabs.iter().map(|p| behavior.title(p)).collect::<Vec<_>>().join(", ");
            self.start_drag(ui.ctx(), Dragged::Group(group_ref.clone()), rect.size(), label);
        }

        if let Some(p) = group.active_tab() {
            self.body(ui, body, p, behavior);
        }
        (Zone { group: Some(group_ref), path: None, rect, bar: Some(bar), tabs }, background)
    }

    fn start_drag(&mut self, ctx: &Context, what: Dragged<P>, size: Vec2, label: String) {
        let origin = ctx.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos())).unwrap_or_default();
        self.tr.drag = Some(DragState { what, size, label, origin });
        self.tr.flyout = None;
    }

    /// Shows a palette's contents in `rect`.
    fn body(&mut self, ui: &mut Ui, rect: Rect, palette: &P, behavior: &mut impl Behavior<P>) {
        let inner = rect.shrink(self.style.body_margin);
        if inner.width() <= 0.0 || inner.height() <= 0.0 {
            return;
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .id_salt(("egui_palettes_body", palette))
                .layout(egui::Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        if behavior.scroll(palette) {
            ScrollArea::both().auto_shrink(false).show(&mut child, |ui| behavior.ui(ui, palette));
        } else {
            behavior.ui(&mut child, palette);
        }
    }

    /// Draws the floating windows, each in its own egui area.
    fn windows(&mut self, ctx: &Context, behavior: &mut impl Behavior<P>) {
        let ws = self.ws;
        let s = self.style;
        for (i, window) in ws.floating.iter().enumerate() {
            let dragged =
                matches!(&self.tr.drag, Some(DragState { what: Dragged::Group(GroupRef::Floating(j)), .. }) if *j == i);
            let size = vec2(window.size[0], window.size[1]);
            Area::new(self.id.with(("window", window.id)))
                .order(Order::Middle)
                .fixed_pos(pos2(window.pos[0], window.pos[1]))
                .constrain(false)
                .show(ctx, |ui| {
                    let rect = Rect::from_min_size(ui.max_rect().min, size);
                    ui.allocate_rect(rect, Sense::hover());
                    ui.painter().add(s.shadow.as_shape(rect, CornerRadius::same(3)));
                    let (zone, background) =
                        self.group_ui(ui, rect, GroupRef::Floating(i), &window.group, false, behavior);
                    if background.dragged() {
                        self.actions.push(Action::MoveWindow(i, background.drag_delta()));
                    }
                    let grip = Rect::from_min_max(rect.max - Vec2::splat(12.0), rect.max);
                    let grip_resp = ui.interact(grip, self.id.with(("grip", window.id)), Sense::drag());
                    if grip_resp.hovered() || grip_resp.dragged() {
                        ctx.set_cursor_icon(CursorIcon::ResizeSouthEast);
                    }
                    if grip_resp.dragged() {
                        self.actions.push(Action::ResizeWindow(i, grip_resp.drag_delta()));
                    }
                    for k in 1..=3 {
                        let d = k as f32 * 3.0;
                        ui.painter().line_segment(
                            [rect.max - vec2(d, 1.5), rect.max - vec2(1.5, d)],
                            Stroke::new(1.0, s.border),
                        );
                    }
                    ui.painter().rect_stroke(rect, 0, Stroke::new(1.0, s.border), StrokeKind::Inside);
                    if !dragged {
                        self.zones.push(zone);
                    }
                });
        }
    }

    /// Draws the fly-out of an auto-hidden palette.
    fn flyout(&mut self, ctx: &Context, behavior: &mut impl Behavior<P>) {
        let Some(palette) = self.tr.flyout.clone() else {
            return;
        };
        let Some(Location::AutoHidden { side, group, .. }) = self.ws.find(&palette) else {
            self.tr.flyout = None;
            return;
        };
        let Some(hidden) = self.ws.auto_hide.side(side).get(group) else {
            return;
        };
        let s = self.style;
        let d = self.dock_rect;
        let length = match side.axis() {
            crate::Axis::Horizontal => d.width(),
            crate::Axis::Vertical => d.height(),
        };
        let size = hidden.size.clamp(s.min_size.min(length), (length * 0.9).max(s.min_size.min(length)));
        let rect = geometry::side_part(d, side, size / length.max(1.0));
        if let Some(at) = self.pressed_at
            && !rect.contains(at)
            && !self.hidden_items.iter().any(|r| r.contains(at))
        {
            self.tr.flyout = None;
            return;
        }

        Area::new(self.id.with("flyout")).order(Order::Foreground).fixed_pos(rect.min).constrain(false).show(
            ctx,
            |ui| {
                ui.allocate_rect(rect, Sense::hover());
                let painter = ui.painter().clone();
                painter.add(s.shadow.as_shape(rect, CornerRadius::ZERO));
                painter.rect_filled(rect, 0, s.body_fill);
                let bar = Rect::from_min_size(rect.min, vec2(rect.width(), s.tab_height));
                painter.rect_filled(bar, 0, s.accent);
                let title = behavior.title(&palette);
                painter.text(
                    pos2(bar.left() + s.tab_padding, bar.center().y),
                    Align2::LEFT_CENTER,
                    title,
                    s.font.clone(),
                    s.text_on_accent,
                );

                let close = Rect::from_center_size(
                    pos2(bar.right() - s.tab_height / 2.0, bar.center().y),
                    Vec2::splat(s.button_size + 2.0),
                );
                let pin = close.translate(vec2(-s.tab_height, 0.0));
                let close_resp = ui.interact(close, self.id.with("flyout_close"), Sense::click());
                let pin_resp = ui.interact(pin, self.id.with("flyout_pin"), Sense::click()).on_hover_text("Dock");
                for (r, hovered) in [(close, close_resp.hovered()), (pin, pin_resp.hovered())] {
                    if hovered {
                        painter.rect_filled(r, 2, s.text_on_accent.gamma_multiply(0.25));
                    }
                }
                draw_x(&painter, close, s.text_on_accent);
                draw_pin(&painter, pin, s.text_on_accent, false);
                if close_resp.clicked() && behavior.closable(&palette) && behavior.on_close(&palette) {
                    self.actions.push(Action::Remove(palette.clone()));
                    self.tr.flyout = None;
                }
                if pin_resp.clicked() {
                    self.actions.push(Action::Restore { palette: palette.clone(), share: size / length.max(1.0) });
                    self.tr.flyout = None;
                }

                // The inner edge resizes the fly-out.
                let edge = geometry::side_part(rect, opposite(side), 0.0).expand(3.0);
                let edge_resp = ui.interact(edge, self.id.with("flyout_edge"), Sense::drag());
                if edge_resp.hovered() || edge_resp.dragged() {
                    ctx.set_cursor_icon(match side.axis() {
                        crate::Axis::Horizontal => CursorIcon::ResizeHorizontal,
                        crate::Axis::Vertical => CursorIcon::ResizeVertical,
                    });
                }
                if edge_resp.dragged() {
                    let delta = edge_resp.drag_delta();
                    let grow = match side {
                        Side::Left => delta.x,
                        Side::Right => -delta.x,
                        Side::Top => delta.y,
                        Side::Bottom => -delta.y,
                    };
                    self.actions.push(Action::HiddenSize { side, group, size: size + grow });
                }

                let body = Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max);
                self.body(ui, body, &palette, behavior);
                painter.rect_stroke(rect, 0, Stroke::new(1.0, s.border), StrokeKind::Inside);
            },
        );
    }

    /// While something is dragged: the compass, the preview and, on release, the drop.
    fn drag_overlay(&mut self, ctx: &Context) {
        let Some(drag) = self.tr.drag.clone() else {
            return;
        };
        let (pos, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let Some(pos) = pos else {
            if !down {
                self.tr.drag = None;
            }
            return;
        };
        let moved = pos.distance(drag.origin) >= DRAG_THRESHOLD;
        if !moved {
            if !down {
                self.tr.drag = None;
            }
            return;
        }
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, self.id.with("drag_overlay")));
        let target = self.drop_target(pos, &painter);

        let s = self.style;
        let galley = painter.layout_no_wrap(drag.label.clone(), s.font.clone(), s.text_active);
        let label = Rect::from_min_size(pos + vec2(14.0, 14.0), galley.size() + vec2(12.0, 6.0));
        painter.rect_filled(label, 3, s.compass_fill);
        painter.rect_stroke(label, 3, Stroke::new(1.0, s.border), StrokeKind::Inside);
        painter.galley(label.min + vec2(6.0, 3.0), galley, s.text_active);
        ctx.set_cursor_icon(CursorIcon::Grabbing);

        if !down {
            self.actions.push(Action::Drop { what: drag.what, target, pos, size: drag.size });
            self.tr.drag = None;
        }
    }

    /// Finds the drop target under `pos` and paints the compass and the preview.
    fn drop_target(&self, pos: Pos2, painter: &Painter) -> Option<DropTarget> {
        let s = self.style;
        let mut target = None;
        let mut preview = None;
        let mut marker = None;
        let mut buttons: Vec<(Rect, Option<Side>, bool)> = Vec::new();

        if let Some(zone) = self.zones.iter().rev().find(|z| z.rect.contains(pos)) {
            if let (Some(bar), Some(group)) = (zone.bar, &zone.group)
                && bar.contains(pos)
            {
                let index = geometry::insert_index(&zone.tabs, pos.x);
                let x = match zone.tabs.get(index) {
                    Some(tab) => tab.left(),
                    None => zone.tabs.last().map_or(bar.left(), |tab| tab.right()),
                };
                target = Some(DropTarget::Into { group: group.clone(), index: Some(index) });
                preview = Some(zone.rect);
                marker = Some((x, bar));
            }
            for (side, rect) in
                geometry::compass(zone.rect.center(), s.compass_button, zone.path.is_some(), zone.group.is_some())
            {
                buttons.push((rect, side, false));
                if rect.contains(pos) {
                    match (side, &zone.group, &zone.path) {
                        (None, Some(group), _) => {
                            target = Some(DropTarget::Into { group: group.clone(), index: None });
                            preview = Some(zone.rect);
                        }
                        (Some(side), _, Some(path)) => {
                            target = Some(DropTarget::Beside { path: path.clone(), side });
                            preview = Some(geometry::side_part(zone.rect, side, 0.5));
                        }
                        _ => {}
                    }
                }
            }
        }
        for (side, rect) in geometry::edge_buttons(self.dock_rect, s.compass_button) {
            buttons.push((rect, Some(side), true));
            if rect.contains(pos) {
                target = Some(DropTarget::Edge(side));
                preview = Some(geometry::side_part(self.dock_rect, side, EDGE_SHARE));
            }
        }

        if let Some(rect) = preview {
            painter.rect_filled(rect, 2, s.preview_fill);
            painter.rect_stroke(rect, 2, Stroke::new(1.0, s.accent), StrokeKind::Inside);
        }
        if let Some((x, bar)) = marker {
            painter.vline(x, bar.y_range(), Stroke::new(2.0, s.accent));
        }
        for (rect, side, edge) in buttons {
            draw_compass_button(painter, s, rect, side, edge, rect.contains(pos));
        }
        target
    }
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
    }
}

fn apply<P: Clone + PartialEq>(ws: &mut Workspace<P>, actions: Vec<Action<P>>) {
    for action in actions {
        match action {
            Action::Activate(group, index) => {
                if let Some(p) = ws.group(&group).and_then(|g| g.tabs.get(index)).cloned() {
                    ws.activate(&p);
                }
            }
            Action::Remove(p) => {
                ws.remove(&p);
            }
            Action::AutoHide { group, side, size } => {
                ws.auto_hide_group(&group, side, size);
            }
            Action::Restore { palette, share } => {
                ws.restore(&palette, share);
            }
            Action::Resize { split, index, delta, min } => ws.resize(&split, index, delta, min),
            Action::MoveWindow(i, delta) => {
                if let Some(w) = ws.floating.get_mut(i) {
                    w.pos[0] += delta.x;
                    w.pos[1] += delta.y;
                }
            }
            Action::ResizeWindow(i, delta) => {
                if let Some(w) = ws.floating.get_mut(i) {
                    w.size[0] = (w.size[0] + delta.x).max(120.0);
                    w.size[1] = (w.size[1] + delta.y).max(80.0);
                }
            }
            Action::HiddenSize { side, group, size } => {
                if let Some(g) = ws.auto_hide.side_mut(side).get_mut(group) {
                    g.size = size.max(40.0);
                }
            }
            Action::Drop { what, target, pos, size } => {
                let size = [size.x.clamp(160.0, 600.0), size.y.clamp(120.0, 500.0)];
                let pos = [pos.x - 30.0, pos.y - 12.0];
                match (what, target) {
                    (Dragged::Tab(p), Some(target)) => {
                        ws.dock(p, target);
                    }
                    (Dragged::Tab(p), None) => {
                        ws.float(p, pos, size);
                    }
                    (Dragged::Group(group), Some(target)) => {
                        ws.move_group(&group, target);
                    }
                    (Dragged::Group(group @ GroupRef::Docked(_)), None) => {
                        ws.float_group(&group, pos, size);
                    }
                    // A floating window dropped nowhere just stays where it was moved to.
                    (Dragged::Group(GroupRef::Floating(_)), None) => {}
                }
            }
        }
    }
}

fn draw_x(painter: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink(rect.width() * 0.28);
    let stroke = Stroke::new(1.3, color);
    painter.line_segment([r.left_top(), r.right_bottom()], stroke);
    painter.line_segment([r.right_top(), r.left_bottom()], stroke);
}

/// A pin pointing down (docked) or sideways (auto-hidden), as in Visual Studio.
fn draw_pin(painter: &Painter, rect: Rect, color: Color32, docked: bool) {
    let c = rect.center();
    let stroke = Stroke::new(1.2, color);
    // Drawn pointing down; the sideways pin swaps the coordinates.
    let p = |x: f32, y: f32| if docked { c + vec2(x, y) } else { c + vec2(-y, x) };
    let head = Rect::from_two_pos(p(-2.5, -5.5), p(2.5, 0.5));
    painter.rect_stroke(head, 0, stroke, StrokeKind::Middle);
    painter.line_segment([p(-4.5, 0.5), p(4.5, 0.5)], stroke);
    painter.line_segment([p(0.0, 0.5), p(0.0, 5.5)], stroke);
}

fn draw_compass_button(painter: &Painter, s: &Style, rect: Rect, side: Option<Side>, edge: bool, hovered: bool) {
    painter.rect_filled(rect, 3, s.compass_fill);
    painter.rect_stroke(rect, 3, Stroke::new(1.0, if hovered { s.accent } else { s.border }), StrokeKind::Inside);
    let inner = rect.shrink(rect.width() * 0.22);
    painter.rect_stroke(inner, 1, Stroke::new(1.0, s.text), StrokeKind::Inside);
    let part = match side {
        None => inner.shrink(2.0),
        Some(side) => geometry::side_part(inner, side, if edge { 0.3 } else { 0.5 }),
    };
    painter.rect_filled(part, 1, if hovered { s.accent } else { s.accent.gamma_multiply(0.55) });
}

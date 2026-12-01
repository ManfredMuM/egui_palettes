//! Drawing and interaction: tab groups, documents, separators, floating windows, side bars,
//! fly-outs and the drop compass.
//!
//! Drawing only reads the [`Workspace`]; everything the user does is collected as [`Action`]s
//! and applied at the end of the frame, so paths stay valid while the trees are drawn.

use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;

use egui::epaint::TextShape;
use egui::{
    Align, Align2, Area, Color32, Context, CornerRadius, CursorIcon, Id, LayerId, Order, Painter, PointerButton, Pos2,
    Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::geometry::{self, LeafKind, Separator};
use crate::model::{DocTarget, DropTarget, EDGE_SHARE, GroupRef, Location, Path, Side, TabGroup, Workspace};
use crate::style::Style;

/// What the host application provides: titles and contents of its palettes and documents.
///
/// `D` is the document type of the [`Workspace`]; applications without documents keep the
/// default `()` and draw the document area in [`Self::empty_area_ui`].
pub trait Behavior<P, D = ()> {
    /// Title of the palette's tab.
    fn title(&mut self, palette: &P) -> String;

    /// Contents of the palette.
    fn ui(&mut self, ui: &mut Ui, palette: &P);

    /// Whether the palette has a close button.
    fn closable(&mut self, _palette: &P) -> bool {
        true
    }

    /// Called when the user closes the palette; return `false` to keep it open.
    fn on_close(&mut self, _palette: &P) -> bool {
        true
    }

    /// Whether the palette's contents are put into a scroll area.
    fn scroll(&mut self, _palette: &P) -> bool {
        true
    }

    /// Title of the document's tab.
    fn document_title(&mut self, _document: &D) -> String {
        String::new()
    }

    /// Contents of the document; the whole area below its tab bar.
    fn document_ui(&mut self, _ui: &mut Ui, _document: &D) {}

    /// Whether the document has a close button.
    fn document_closable(&mut self, _document: &D) -> bool {
        true
    }

    /// Called when the user closes the document; return `false` to keep it open (e.g. to ask
    /// about unsaved changes first and close it later with
    /// [`Workspace::close_document`]).
    fn on_close_document(&mut self, _document: &D) -> bool {
        true
    }

    /// Whether the document's contents are put into a scroll area.
    fn document_scroll(&mut self, _document: &D) -> bool {
        false
    }

    /// The document area while no document is open; for applications without documents the
    /// place for their main view.
    fn empty_area_ui(&mut self, _ui: &mut Ui) {}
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
pub struct WorkspaceView<'w, P, D = ()> {
    workspace: &'w mut Workspace<P, D>,
    id: Id,
    style: Option<Style>,
}

impl<'w, P, D> WorkspaceView<'w, P, D>
where
    P: Clone + Eq + Hash + Debug + Send + Sync + 'static,
    D: Clone + Eq + Hash + Debug + Send + Sync + 'static,
{
    /// A view of `workspace` with the default id and a style derived from egui's visuals.
    pub fn new(workspace: &'w mut Workspace<P, D>) -> Self {
        Self { workspace, id: Id::unique("egui_palettes"), style: None }
    }

    /// Distinguishes several workspaces in one application.
    pub fn id_salt(mut self, salt: impl Hash + Debug) -> Self {
        self.id = Id::unique(("egui_palettes", salt));
        self
    }

    /// Uses this style instead of one derived from egui's visuals.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// Draws the workspace into all remaining space of `ui` and applies what the user did.
    pub fn show(self, ui: &mut Ui, behavior: &mut impl Behavior<P, D>) {
        let style = self.style.unwrap_or_else(|| Style::from_egui(ui.style()));
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        let ctx = ui.ctx().clone();
        // Floating windows stay reachable, also after loading a layout from a larger screen.
        let screen = ctx.content_rect();
        self.workspace.keep_windows_visible(screen.min.into(), screen.max.into(), 40.0);
        let transient = ctx.data_mut(|d| d.get_temp::<Transient<P, D>>(self.id)).unwrap_or_default();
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

/// Titles and contents of the items of a tab group: palettes or documents.
trait Items<T> {
    /// Distinguishes the ids of palettes and documents.
    fn kind(&self) -> &'static str;
    /// Whether the contents get a margin.
    fn padded(&self) -> bool;
    fn title(&mut self, item: &T) -> String;
    fn closable(&mut self, item: &T) -> bool;
    fn on_close(&mut self, item: &T) -> bool;
    fn scroll(&mut self, item: &T) -> bool;
    fn ui(&mut self, ui: &mut Ui, item: &T);
}

struct Palettes<'b, B, D>(&'b mut B, PhantomData<D>);

impl<P, D, B: Behavior<P, D>> Items<P> for Palettes<'_, B, D> {
    fn kind(&self) -> &'static str {
        "palette"
    }
    fn padded(&self) -> bool {
        true
    }
    fn title(&mut self, item: &P) -> String {
        self.0.title(item)
    }
    fn closable(&mut self, item: &P) -> bool {
        self.0.closable(item)
    }
    fn on_close(&mut self, item: &P) -> bool {
        self.0.on_close(item)
    }
    fn scroll(&mut self, item: &P) -> bool {
        self.0.scroll(item)
    }
    fn ui(&mut self, ui: &mut Ui, item: &P) {
        self.0.ui(ui, item);
    }
}

struct Documents<'b, B, P>(&'b mut B, PhantomData<P>);

impl<P, D, B: Behavior<P, D>> Items<D> for Documents<'_, B, P> {
    fn kind(&self) -> &'static str {
        "document"
    }
    fn padded(&self) -> bool {
        false
    }
    fn title(&mut self, item: &D) -> String {
        self.0.document_title(item)
    }
    fn closable(&mut self, item: &D) -> bool {
        self.0.document_closable(item)
    }
    fn on_close(&mut self, item: &D) -> bool {
        self.0.on_close_document(item)
    }
    fn scroll(&mut self, item: &D) -> bool {
        self.0.document_scroll(item)
    }
    fn ui(&mut self, ui: &mut Ui, item: &D) {
        self.0.document_ui(ui, item);
    }
}

#[derive(Clone, Debug)]
enum Dragged<P, D> {
    Tab(P),
    Group(GroupRef),
    Document(D),
}

#[derive(Clone, Debug)]
struct DragState<P, D> {
    what: Dragged<P, D>,
    /// Size of the group it was dragged from; a new floating window gets it.
    size: Vec2,
    label: String,
    origin: Pos2,
}

/// State between frames that is not part of the layout.
#[derive(Clone, Debug)]
struct Transient<P, D> {
    drag: Option<DragState<P, D>>,
    flyout: Option<P>,
    /// The palette whose group has the focus.
    focused: Option<P>,
    /// The document area has the focus.
    documents_focused: bool,
}

impl<P, D> Default for Transient<P, D> {
    fn default() -> Self {
        Self { drag: None, flyout: None, focused: None, documents_focused: false }
    }
}

#[derive(Clone, Debug)]
enum Hit {
    Palette(DropTarget),
    Document(DocTarget),
}

#[derive(Debug)]
enum Action<P, D> {
    Activate(GroupRef, usize),
    Remove(P),
    AutoHide { group: GroupRef, side: Side, size: f32 },
    Restore { palette: P, share: f32 },
    Resize { documents: bool, split: Path, index: usize, delta: f32, min: f32 },
    MoveWindow(usize, Vec2),
    ResizeWindow(usize, Vec2),
    HiddenSize { side: Side, group: usize, size: f32 },
    ActivateDocument(D),
    CloseDocument(D),
    Drop { what: Dragged<P, D>, hit: Option<Hit>, pos: Pos2, size: Vec2 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZoneKind {
    /// A palette group, docked or floating.
    Palettes,
    /// The whole document area, as a target for palettes.
    DocumentArea,
    /// A document group, as a target for documents.
    Documents,
}

/// A place something can be dropped on.
struct Zone {
    kind: ZoneKind,
    group: Option<GroupRef>,
    /// Path in the palette tree, or in the document tree for [`ZoneKind::Documents`].
    path: Option<Path>,
    rect: Rect,
    bar: Option<Rect>,
    tabs: Vec<Rect>,
}

/// What happened in a tab group during this frame.
struct GroupOut<T> {
    bar: Rect,
    tabs: Vec<Rect>,
    background: Response,
    pressed: bool,
    activate: Option<usize>,
    close: Option<T>,
    drag_tab: Option<(T, String)>,
    pin: bool,
}

/// Distance the pointer has to travel before a drag counts.
const DRAG_THRESHOLD: f32 = 6.0;

struct Run<'a, P, D> {
    ws: &'a Workspace<P, D>,
    id: Id,
    style: &'a Style,
    tr: Transient<P, D>,
    actions: Vec<Action<P, D>>,
    zones: Vec<Zone>,
    hidden_items: Vec<Rect>,
    dock_rect: Rect,
    pressed_at: Option<Pos2>,
}

impl<P, D> Run<'_, P, D>
where
    P: Clone + Eq + Hash + Debug + Send + Sync + 'static,
    D: Clone + Eq + Hash + Debug + Send + Sync + 'static,
{
    /// Draws the auto-hide side bars and returns the space left for docking.
    fn side_bars(&mut self, ui: &mut Ui, rect: Rect, behavior: &mut impl Behavior<P, D>) -> Rect {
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

    /// Draws the palette tree: the document area, palette groups and separators.
    fn tree(&mut self, ui: &mut Ui, behavior: &mut impl Behavior<P, D>) {
        let ws = self.ws;
        let (mut leaves, mut separators) = (Vec::new(), Vec::new());
        geometry::layout(&ws.root, self.dock_rect, self.style.gap, &mut Vec::new(), &mut leaves, &mut separators);
        // The groups cover everything else, so this only shows in the gaps between them.
        ui.painter().rect_filled(self.dock_rect, 0, self.style.separator_fill);
        for leaf in leaves {
            match leaf.kind {
                LeafKind::Document => {
                    self.zones.push(Zone {
                        kind: ZoneKind::DocumentArea,
                        group: None,
                        path: Some(leaf.path),
                        rect: leaf.rect,
                        bar: None,
                        tabs: Vec::new(),
                    });
                    self.document_area(ui, leaf.rect, behavior);
                }
                LeafKind::Tabs => {
                    let group_ref = GroupRef::Docked(leaf.path.clone());
                    let Some(group) = ws.group(&group_ref) else {
                        continue;
                    };
                    let (mut zone, _) = self.palette_group(ui, leaf.rect, group_ref, group, true, behavior);
                    zone.path = Some(leaf.path);
                    self.zones.push(zone);
                }
            }
        }
        self.separators(ui, separators, false);
    }

    /// Draws the document groups, or the empty area if no document is open.
    fn document_area(&mut self, ui: &mut Ui, rect: Rect, behavior: &mut impl Behavior<P, D>) {
        let ws = self.ws;
        if ws.documents().is_empty() {
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("egui_palettes_empty_area"));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            behavior.empty_area_ui(&mut child);
            return;
        }
        let (mut leaves, mut separators) = (Vec::new(), Vec::new());
        geometry::layout(&ws.documents, rect, self.style.gap, &mut Vec::new(), &mut leaves, &mut separators);
        for leaf in leaves {
            let Some(group) = ws.document_group(&leaf.path) else {
                continue;
            };
            let focused = self.tr.documents_focused
                && group.active_tab().is_some()
                && group.active_tab() == ws.active_document.as_ref();
            let mut items = Documents(&mut *behavior, PhantomData);
            let out = self.group_ui(ui, leaf.rect, ("document_group", &leaf.path), group, focused, false, &mut items);
            if out.pressed {
                self.tr.documents_focused = true;
                self.tr.focused = None;
                if let Some(d) = group.active_tab()
                    && ws.active_document.as_ref() != Some(d)
                {
                    self.actions.push(Action::ActivateDocument(d.clone()));
                }
            }
            if let Some(d) = out.activate.and_then(|i| group.tabs.get(i)) {
                self.actions.push(Action::ActivateDocument(d.clone()));
            }
            if let Some(d) = out.close {
                self.actions.push(Action::CloseDocument(d));
            }
            if let Some((d, label)) = out.drag_tab {
                self.start_drag(ui.ctx(), Dragged::Document(d.clone()), leaf.rect.size(), label);
                self.actions.push(Action::ActivateDocument(d));
            }
            self.zones.push(Zone {
                kind: ZoneKind::Documents,
                group: None,
                path: Some(leaf.path),
                rect: leaf.rect,
                bar: Some(out.bar),
                tabs: out.tabs,
            });
        }
        self.separators(ui, separators, true);
    }

    fn separators(&mut self, ui: &mut Ui, separators: Vec<Separator>, documents: bool) {
        for sep in separators {
            let id = self.id.with(("separator", documents, &sep.split, sep.index));
            let resp = ui.interact(sep.rect.expand(2.0), id, Sense::drag());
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
                        documents,
                        split: sep.split,
                        index: sep.index,
                        delta: delta / sep.length,
                        min: self.style.min_size / sep.length,
                    });
                }
            }
        }
    }

    /// Draws a palette group and turns what happened into actions. Returns its drop zone and
    /// the response of the tab bar background.
    fn palette_group(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        group_ref: GroupRef,
        group: &TabGroup<P>,
        docked: bool,
        behavior: &mut impl Behavior<P, D>,
    ) -> (Zone, Response) {
        let focused = !self.tr.documents_focused && self.tr.focused.as_ref().is_some_and(|f| group.tabs.contains(f));
        let mut items = Palettes(&mut *behavior, PhantomData);
        let out = self.group_ui(ui, rect, ("palette_group", &group_ref), group, focused, docked, &mut items);
        if out.pressed {
            self.tr.focused = group.active_tab().cloned();
            self.tr.documents_focused = false;
        }
        if let Some(i) = out.activate {
            self.actions.push(Action::Activate(group_ref.clone(), i));
            self.tr.focused = group.tabs.get(i).cloned();
        }
        if let Some(p) = out.close {
            self.actions.push(Action::Remove(p));
        }
        if let Some((p, label)) = out.drag_tab {
            if let Some(i) = group.position(&p) {
                self.actions.push(Action::Activate(group_ref.clone(), i));
            }
            self.start_drag(ui.ctx(), Dragged::Tab(p), rect.size(), label);
        }
        if out.background.drag_started() {
            let label = group.tabs.iter().map(|p| behavior.title(p)).collect::<Vec<_>>().join(", ");
            self.start_drag(ui.ctx(), Dragged::Group(group_ref.clone()), rect.size(), label);
        }
        if out.pin {
            let side = geometry::nearest_side(self.dock_rect, rect);
            let size = match side.axis() {
                crate::Axis::Horizontal => rect.width(),
                crate::Axis::Vertical => rect.height(),
            };
            self.actions.push(Action::AutoHide { group: group_ref.clone(), side, size });
        }
        let zone = Zone {
            kind: ZoneKind::Palettes,
            group: Some(group_ref),
            path: None,
            rect,
            bar: Some(out.bar),
            tabs: out.tabs,
        };
        (zone, out.background)
    }

    /// Draws a tab group with its tab bar and the visible item.
    #[allow(clippy::too_many_arguments)]
    fn group_ui<T: Clone + Eq + Hash + Debug>(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        key: impl Hash + Debug,
        group: &TabGroup<T>,
        focused: bool,
        pin: bool,
        items: &mut impl Items<T>,
    ) -> GroupOut<T> {
        let s = self.style;
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), s.tab_height.min(rect.height())));
        let body = Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let key = self.id.with(key);
        let mut out = GroupOut {
            bar,
            tabs: Vec::with_capacity(group.tabs.len()),
            background: ui.interact(bar, key.with("bar"), Sense::click_and_drag()),
            pressed: self.pressed_at.is_some() && ui.rect_contains_pointer(rect),
            activate: None,
            close: None,
            drag_tab: None,
            pin: false,
        };

        painter.rect_filled(rect, 0, s.body_fill);
        painter.rect_filled(bar, 0, s.bar_fill);
        let mut x = bar.left();
        for (i, item) in group.tabs.iter().enumerate() {
            let active = i == group.active;
            let title = items.title(item);
            let closable = items.closable(item);
            let color = match (active, focused) {
                (true, true) => s.text_on_accent,
                (true, false) => s.text_active,
                _ => s.text,
            };
            let galley = painter.layout_no_wrap(title.clone(), s.font.clone(), color);
            let close_width = if closable { s.button_size + 4.0 } else { 0.0 };
            let width = galley.size().x + 2.0 * s.tab_padding + close_width;
            let tab = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
            let resp = ui.interact(tab, self.id.with((items.kind(), "tab", item)), Sense::click_and_drag());
            let hovered = ui.rect_contains_pointer(tab);
            if resp.clicked() {
                out.activate = Some(i);
            }
            if resp.drag_started() {
                out.drag_tab = Some((item.clone(), title));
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
                let close_resp = ui.interact(close, self.id.with((items.kind(), "close", item)), Sense::click());
                if active || hovered {
                    if close_resp.hovered() {
                        painter.rect_filled(close, 2, s.tab_hover_fill);
                    }
                    draw_x(&painter, close, color);
                }
                if (close_resp.clicked() || resp.clicked_by(PointerButton::Middle)) && items.on_close(item) {
                    out.close = Some(item.clone());
                }
            }
            out.tabs.push(tab);
            x += width + 1.0;
        }
        painter.hline(
            bar.x_range(),
            bar.bottom() - 1.0,
            Stroke::new(2.0, if focused { s.accent } else { s.tab_active_fill }),
        );

        let pin_width = s.tab_height;
        if pin && bar.width() > pin_width {
            let rect = Rect::from_center_size(
                pos2(bar.right() - pin_width / 2.0, bar.center().y),
                Vec2::splat(s.button_size + 2.0),
            );
            let resp = ui.interact(rect, key.with("pin"), Sense::click()).on_hover_text("Auto hide");
            if resp.hovered() {
                painter.rect_filled(rect, 2, s.tab_hover_fill);
            }
            draw_pin(&painter, rect, s.text, true);
            out.pin = resp.clicked();
        }

        if let Some(item) = group.active_tab() {
            self.body(ui, body, item, items);
        }
        out
    }

    fn start_drag(&mut self, ctx: &Context, what: Dragged<P, D>, size: Vec2, label: String) {
        let origin = ctx.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos())).unwrap_or_default();
        self.tr.drag = Some(DragState { what, size, label, origin });
        self.tr.flyout = None;
    }

    /// Shows an item's contents in `rect`.
    fn body<T: Hash + Debug>(&mut self, ui: &mut Ui, rect: Rect, item: &T, items: &mut impl Items<T>) {
        let margin = if items.padded() { self.style.body_margin } else { 0.0 };
        let inner = rect.shrink(margin);
        if inner.width() <= 0.0 || inner.height() <= 0.0 {
            return;
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .id_salt(("egui_palettes_body", items.kind(), item))
                .layout(egui::Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        if items.scroll(item) {
            ScrollArea::both().auto_shrink(false).show(&mut child, |ui| items.ui(ui, item));
        } else {
            items.ui(&mut child, item);
        }
    }

    /// Draws the floating windows, each in its own egui area.
    fn windows(&mut self, ctx: &Context, behavior: &mut impl Behavior<P, D>) {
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
                        self.palette_group(ui, rect, GroupRef::Floating(i), &window.group, false, behavior);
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
    fn flyout(&mut self, ctx: &Context, behavior: &mut impl Behavior<P, D>) {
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
                self.body(ui, body, &palette, &mut Palettes(&mut *behavior, PhantomData));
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
        if pos.distance(drag.origin) < DRAG_THRESHOLD {
            if !down {
                self.tr.drag = None;
            }
            return;
        }
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, self.id.with("drag_overlay")));
        let documents = matches!(drag.what, Dragged::Document(_));
        let hit = self.drop_target(pos, &painter, documents);

        let s = self.style;
        let galley = painter.layout_no_wrap(drag.label.clone(), s.font.clone(), s.text_active);
        let label = Rect::from_min_size(pos + vec2(14.0, 14.0), galley.size() + vec2(12.0, 6.0));
        painter.rect_filled(label, 3, s.compass_fill);
        painter.rect_stroke(label, 3, Stroke::new(1.0, s.border), StrokeKind::Inside);
        painter.galley(label.min + vec2(6.0, 3.0), galley, s.text_active);
        ctx.set_cursor_icon(CursorIcon::Grabbing);

        if !down {
            self.actions.push(Action::Drop { what: drag.what, hit, pos, size: drag.size });
            self.tr.drag = None;
        }
    }

    /// Finds the drop target under `pos` and paints the compass and the preview. Documents
    /// only land in document groups, palettes everywhere else.
    fn drop_target(&self, pos: Pos2, painter: &Painter, documents: bool) -> Option<Hit> {
        let s = self.style;
        let mut hit = None;
        let mut preview = None;
        let mut marker = None;
        let mut buttons: Vec<(Rect, Option<Side>, bool)> = Vec::new();

        let wanted = |kind: ZoneKind| (kind == ZoneKind::Documents) == documents;
        if let Some(zone) = self.zones.iter().rev().find(|z| wanted(z.kind) && z.rect.contains(pos)) {
            let into = |index| match (zone.kind, &zone.group, &zone.path) {
                (ZoneKind::Documents, _, Some(path)) => {
                    Some(Hit::Document(DocTarget::Into { path: path.clone(), index }))
                }
                (_, Some(group), _) => Some(Hit::Palette(DropTarget::Into { group: group.clone(), index })),
                _ => None,
            };
            if let Some(bar) = zone.bar
                && bar.contains(pos)
            {
                let index = geometry::insert_index(&zone.tabs, pos.x);
                let x = match zone.tabs.get(index) {
                    Some(tab) => tab.left(),
                    None => zone.tabs.last().map_or(bar.left(), |tab| tab.right()),
                };
                hit = into(Some(index));
                preview = Some(zone.rect);
                marker = Some((x, bar));
            }
            let middle = zone.group.is_some() || zone.kind == ZoneKind::Documents;
            for (side, rect) in geometry::compass(zone.rect.center(), s.compass_button, zone.path.is_some(), middle) {
                buttons.push((rect, side, false));
                if !rect.contains(pos) {
                    continue;
                }
                match (side, &zone.path) {
                    (None, _) => {
                        hit = into(None);
                        preview = Some(zone.rect);
                    }
                    (Some(side), Some(path)) => {
                        hit = Some(if zone.kind == ZoneKind::Documents {
                            Hit::Document(DocTarget::Beside { path: path.clone(), side })
                        } else {
                            Hit::Palette(DropTarget::Beside { path: path.clone(), side })
                        });
                        preview = Some(geometry::side_part(zone.rect, side, 0.5));
                    }
                    _ => {}
                }
            }
        }
        if !documents {
            for (side, rect) in geometry::edge_buttons(self.dock_rect, s.compass_button) {
                buttons.push((rect, Some(side), true));
                if rect.contains(pos) {
                    hit = Some(Hit::Palette(DropTarget::Edge(side)));
                    preview = Some(geometry::side_part(self.dock_rect, side, EDGE_SHARE));
                }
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
        hit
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

fn apply<P: Clone + PartialEq, D: Clone + PartialEq>(ws: &mut Workspace<P, D>, actions: Vec<Action<P, D>>) {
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
            Action::Resize { documents: false, split, index, delta, min } => ws.resize(&split, index, delta, min),
            Action::Resize { documents: true, split, index, delta, min } => {
                ws.resize_documents(&split, index, delta, min);
            }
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
            Action::ActivateDocument(d) => {
                ws.activate_document(&d);
            }
            Action::CloseDocument(d) => {
                ws.close_document(&d);
            }
            Action::Drop { what, hit, pos, size } => {
                // A new floating window starts at a handy size, not at the size of a wide group.
                let size = [size.x.clamp(160.0, 420.0), size.y.clamp(120.0, 320.0)];
                let pos = [pos.x - 30.0, pos.y - 12.0];
                match (what, hit) {
                    (Dragged::Tab(p), Some(Hit::Palette(target))) => {
                        ws.dock(p, target);
                    }
                    (Dragged::Tab(p), None) => {
                        ws.float(p, pos, size);
                    }
                    (Dragged::Group(group), Some(Hit::Palette(target))) => {
                        ws.move_group(&group, target);
                    }
                    (Dragged::Group(group @ GroupRef::Docked(_)), None) => {
                        ws.float_group(&group, pos, size);
                    }
                    (Dragged::Document(d), Some(Hit::Document(target))) => {
                        ws.move_document(d, target);
                    }
                    // A floating window dropped nowhere stays where it was moved to; a document
                    // dropped outside the document area stays where it was.
                    _ => {}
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

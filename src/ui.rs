//! Drawing and interaction: tab groups, documents, separators, floating windows, side bars,
//! fly-outs, the drop compass and the Ctrl+Tab switcher.
//!
//! Drawing only reads the [`Workspace`]; everything the user does is collected as [`Action`]s
//! and applied at the end of the frame, so paths stay valid while the trees are drawn.

use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;

use egui::epaint::TextShape;
use egui::{
    Align, Align2, Area, Color32, Context, CornerRadius, CursorIcon, Frame, Id, Key, LayerId, Modifiers, Order,
    Painter, PointerButton, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};

use crate::geometry::{self, LeafKind, Separator};
use crate::model::{
    DocTarget, DropTarget, EDGE_SHARE, GroupRef, Location, Maximized, Node, Path, Side, TabGroup, Workspace,
};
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

    /// Whether the palette's tab shows an icon before its title, painted by
    /// [`Self::paint_icon`].
    fn has_icon(&mut self, _palette: &P) -> bool {
        false
    }

    /// Paints the palette's icon into `rect`, a square as high as the tab font, in `color` (the
    /// colour of the title next to it). Called only for palettes with [`Self::has_icon`]; use
    /// the painter for vector icons or `painter.image` for textures.
    fn paint_icon(&mut self, _painter: &Painter, _rect: Rect, _color: Color32, _palette: &P) {}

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

    /// Whether a right click on the palette's tab opens a menu filled by [`Self::menu`].
    fn has_menu(&mut self, _palette: &P) -> bool {
        false
    }

    /// Contents of the palette's tab menu (right click); called every frame while it is
    /// open. Close it with `ui.close()` after an action.
    fn menu(&mut self, _ui: &mut Ui, _palette: &P) {}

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

    /// Whether a right click on the document's tab opens a menu filled by
    /// [`Self::document_menu`].
    fn has_document_menu(&mut self, _document: &D) -> bool {
        false
    }

    /// Contents of the document's tab menu (right click), e.g. close, copy its path; called
    /// every frame while it is open. Close it with `ui.close()` after an action; to close
    /// documents from it, remember what was picked and call [`Workspace::close_document`]
    /// after [`WorkspaceView::show`].
    fn document_menu(&mut self, _ui: &mut Ui, _document: &D) {}

    /// The document area while no document is open in it; for applications without documents
    /// the place for their main view.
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
    native_windows: bool,
    keyboard: bool,
}

impl<'w, P, D> WorkspaceView<'w, P, D>
where
    P: Clone + Eq + Hash + Debug + Send + Sync + 'static,
    D: Clone + Eq + Hash + Debug + Send + Sync + 'static,
{
    /// A view of `workspace` with the default id and a style derived from egui's visuals.
    pub fn new(workspace: &'w mut Workspace<P, D>) -> Self {
        Self { workspace, id: Id::unique("egui_palettes"), style: None, native_windows: false, keyboard: true }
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

    /// Shows floating windows (palettes and documents) as native windows of the operating
    /// system, so they can be moved out of the application's window, e.g. onto a second
    /// screen. This needs an egui backend with multiple viewports (eframe on the desktop);
    /// elsewhere the windows stay inside the workspace as before.
    ///
    /// Document windows behave as in Visual Studio: they show in the task bar and have
    /// buttons to minimize, maximize and close at the end of their tab bar (double-clicking
    /// the bar maximizes too). Palette windows are tool windows without them. egui cannot
    /// give a viewport an owner window; an application that wants palettes to stay above its
    /// main window can tell them apart on Windows by the missing `WS_MINIMIZEBOX` style.
    ///
    /// The positions in [`crate::FloatingWindow`] stay relative to the workspace and may lie
    /// outside of it, so [`Workspace::keep_windows_visible`] is then not applied
    /// automatically; call it after loading a layout if needed.
    pub fn native_windows(mut self, native: bool) -> Self {
        self.native_windows = native;
        self
    }

    /// Switches the keyboard shortcuts on or off (on by default): Ctrl+Tab and
    /// Ctrl+Shift+Tab open a switcher between documents and palettes; releasing Ctrl
    /// activates the selected one, Escape cancels.
    pub fn keyboard(mut self, enabled: bool) -> Self {
        self.keyboard = enabled;
        self
    }

    /// Draws the workspace into all remaining space of `ui` and applies what the user did.
    pub fn show(self, ui: &mut Ui, behavior: &mut impl Behavior<P, D>) {
        let style = self.style.unwrap_or_else(|| Style::from_egui(ui.style()));
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        let ctx = ui.ctx().clone();
        let origin = ctx.input(|i| i.viewport().inner_rect.map(|r| r.min));
        let native = (self.native_windows && !ctx.embed_viewports()).then_some(origin).flatten();
        if native.is_none() {
            // Floating windows stay reachable, also after loading a layout from a larger screen.
            let screen = ctx.content_rect();
            self.workspace.keep_windows_visible(screen.min.into(), screen.max.into(), 40.0);
        }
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
            native,
            viewport: None,
            remote: Vec::new(),
            caption: 0.0,
        };
        if self.keyboard {
            run.keyboard(&ctx);
        } else {
            run.tr.switcher = None;
        }
        run.dock_rect = run.side_bars(ui, rect, behavior);
        run.tree(ui, behavior);
        run.windows(&ctx, behavior);
        run.flyout(&ctx, behavior);
        run.drag_overlay(&ctx);
        run.switcher(&ctx, behavior);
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
    fn has_icon(&mut self, item: &T) -> bool;
    fn paint_icon(&mut self, painter: &Painter, rect: Rect, color: Color32, item: &T);
    fn closable(&mut self, item: &T) -> bool;
    fn on_close(&mut self, item: &T) -> bool;
    fn scroll(&mut self, item: &T) -> bool;
    fn has_menu(&mut self, item: &T) -> bool;
    fn menu(&mut self, ui: &mut Ui, item: &T);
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
    fn has_icon(&mut self, item: &P) -> bool {
        self.0.has_icon(item)
    }
    fn paint_icon(&mut self, painter: &Painter, rect: Rect, color: Color32, item: &P) {
        self.0.paint_icon(painter, rect, color, item);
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
    fn has_menu(&mut self, item: &P) -> bool {
        self.0.has_menu(item)
    }
    fn menu(&mut self, ui: &mut Ui, item: &P) {
        self.0.menu(ui, item);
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
    fn has_icon(&mut self, _item: &D) -> bool {
        false
    }
    fn paint_icon(&mut self, _painter: &Painter, _rect: Rect, _color: Color32, _item: &D) {}
    fn closable(&mut self, item: &D) -> bool {
        self.0.document_closable(item)
    }
    fn on_close(&mut self, item: &D) -> bool {
        self.0.on_close_document(item)
    }
    fn scroll(&mut self, item: &D) -> bool {
        self.0.document_scroll(item)
    }
    fn has_menu(&mut self, item: &D) -> bool {
        self.0.has_document_menu(item)
    }
    fn menu(&mut self, ui: &mut Ui, item: &D) {
        self.0.document_menu(ui, item);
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
    /// A floating document window by its tab bar.
    DocWindow(usize),
}

#[derive(Clone, Debug)]
struct DragState<P, D> {
    what: Dragged<P, D>,
    /// Size of the group it was dragged from; a new floating window gets it.
    size: Vec2,
    label: String,
    /// Where the drag started, in workspace coordinates.
    origin: Pos2,
    /// The native window it started in; that window has the pointer until the release.
    source: Option<u64>,
}

/// A palette or a document, as listed by the switcher.
#[derive(Clone, Debug, PartialEq)]
enum Item<P, D> {
    Palette(P),
    Document(D),
}

#[derive(Clone, Debug)]
struct Switcher<P, D> {
    items: Vec<Item<P, D>>,
    selected: usize,
}

/// Something to paint for the drop compass, in workspace coordinates.
#[derive(Clone, Debug)]
enum Paint {
    Preview(Rect),
    Marker(f32, Rect),
    Button { rect: Rect, side: Option<Side>, edge: bool, hovered: bool },
}

/// The compass to paint in a native window during the next frame.
#[derive(Clone, Debug)]
struct NativeOverlay {
    window: u64,
    paints: Vec<Paint>,
    label: String,
    pos: Pos2,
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
    /// The open overflow menu of a tab bar.
    overflow: Option<Id>,
    switcher: Option<Switcher<P, D>>,
    native_overlay: Option<NativeOverlay>,
}

impl<P, D> Default for Transient<P, D> {
    fn default() -> Self {
        Self {
            drag: None,
            flyout: None,
            focused: None,
            documents_focused: false,
            overflow: None,
            switcher: None,
            native_overlay: None,
        }
    }
}

#[derive(Clone, Debug)]
enum Hit {
    Palette(DropTarget),
    Document(DocTarget),
}

/// A floating window: with palettes or with documents, by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Win {
    Palettes(usize),
    Documents(usize),
}

#[derive(Debug)]
enum Action<P, D> {
    Activate(GroupRef, usize),
    Remove(P),
    AutoHide { group: GroupRef, side: Side, size: f32 },
    Restore { palette: P, share: f32 },
    Resize { documents: bool, split: Path, index: usize, delta: f32, min: f32 },
    MoveWindow(Win, Vec2),
    PlaceWindow(Win, Pos2),
    ResizeWindow(Win, Vec2),
    HiddenSize { side: Side, group: usize, size: f32 },
    ActivateDocument(D),
    CloseDocument(D),
    ToggleMaximize(Maximized<P>),
    Focus(Item<P, D>),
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

/// A place something can be dropped on, in workspace coordinates.
struct Zone {
    kind: ZoneKind,
    group: Option<GroupRef>,
    /// Path in the palette tree, or in the document tree for [`ZoneKind::Documents`].
    path: Option<Path>,
    rect: Rect,
    bar: Option<Rect>,
    tabs: Vec<Rect>,
    /// The native window it is in.
    native: Option<u64>,
}

impl Zone {
    fn translate(mut self, offset: Vec2) -> Self {
        self.rect = self.rect.translate(offset);
        self.bar = self.bar.map(|b| b.translate(offset));
        for t in &mut self.tabs {
            *t = t.translate(offset);
        }
        self
    }
}

/// What happened in a tab group during this frame.
struct GroupOut<T> {
    bar: Rect,
    tabs: Vec<Rect>,
    background: Response,
    pressed: bool,
    double_clicked: bool,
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
    /// Screen position of the workspace's window if floating windows are native windows.
    native: Option<Pos2>,
    /// While a native window is drawn: its id and the offset from its coordinates to the
    /// workspace's.
    viewport: Option<(u64, Vec2)>,
    /// The pointer in each native window: position in workspace coordinates, primary button
    /// down.
    remote: Vec<(u64, Option<Pos2>, bool)>,
    /// Width the next tab bar leaves free at its end for the caption buttons of its window.
    caption: f32,
}

/// The buttons a native document window draws in place of the system's title bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

/// Number of [`Caption`] buttons.
const CAPTION_BUTTONS: usize = 3;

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
                    let icon = behavior.has_icon(p);
                    let len = galley.size().x + 2.0 * s.tab_padding + if icon { icon_room(s) } else { 0.0 };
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
                    // The icon stays upright; on vertical bars it sits above the turned title.
                    let shift = if icon { icon_room(s) } else { 0.0 };
                    if vertical {
                        if icon {
                            let r = Rect::from_center_size(
                                pos2(item.center().x, item.top() + s.tab_padding + s.font.size / 2.0),
                                Vec2::splat(s.font.size),
                            );
                            behavior.paint_icon(&painter, r, color, p);
                        }
                        let pos = pos2(item.center().x + galley.size().y / 2.0, item.top() + s.tab_padding + shift);
                        painter.add(TextShape::new(pos, galley, color).with_angle(std::f32::consts::FRAC_PI_2));
                    } else {
                        if icon {
                            let r = Rect::from_min_size(
                                pos2(item.left() + s.tab_padding, item.center().y - s.font.size / 2.0),
                                Vec2::splat(s.font.size),
                            );
                            behavior.paint_icon(&painter, r, color, p);
                        }
                        let pos = pos2(item.left() + s.tab_padding + shift, item.center().y - galley.size().y / 2.0);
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

    /// Draws the palette tree (or its maximized part): the document area, palette groups and
    /// separators.
    fn tree(&mut self, ui: &mut Ui, behavior: &mut impl Behavior<P, D>) {
        let ws = self.ws;
        let (mut leaves, mut separators) = (Vec::new(), Vec::new());
        let (root, mut start) = match ws.maximized_path().and_then(|p| Some((ws.node(&p)?, p))) {
            Some(maximized) => maximized,
            None => (&ws.root, Vec::new()),
        };
        geometry::layout(root, self.dock_rect, self.style.gap, &mut start, &mut leaves, &mut separators);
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
                        native: None,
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

    /// Draws the document groups, or the empty area if no document is docked.
    fn document_area(&mut self, ui: &mut Ui, rect: Rect, behavior: &mut impl Behavior<P, D>) {
        let ws = self.ws;
        if matches!(&ws.documents, Node::Tabs(g) if g.tabs.is_empty()) {
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("egui_palettes_empty_area"));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            behavior.empty_area_ui(&mut child);
            // Floating documents can come back into the empty area.
            self.zones.push(Zone {
                kind: ZoneKind::Documents,
                group: Some(GroupRef::Docked(Vec::new())),
                path: Some(Vec::new()),
                rect,
                bar: None,
                tabs: Vec::new(),
                native: None,
            });
            return;
        }
        let (mut leaves, mut separators) = (Vec::new(), Vec::new());
        geometry::layout(&ws.documents, rect, self.style.gap, &mut Vec::new(), &mut leaves, &mut separators);
        for leaf in leaves {
            let group_ref = GroupRef::Docked(leaf.path);
            let Some(group) = ws.document_group(&group_ref) else {
                continue;
            };
            let (zone, _) = self.document_group(ui, leaf.rect, group_ref, group, behavior);
            self.zones.push(zone);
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
        if docked
            && out.double_clicked
            && let Some(p) = group.active_tab()
        {
            self.actions.push(Action::ToggleMaximize(Maximized::Group(p.clone())));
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
            native: None,
        };
        (zone, out.background)
    }

    /// Draws a document group, docked or floating, and turns what happened into actions.
    fn document_group(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        group_ref: GroupRef,
        group: &TabGroup<D>,
        behavior: &mut impl Behavior<P, D>,
    ) -> (Zone, Response) {
        let ws = self.ws;
        let focused = self.tr.documents_focused
            && group.active_tab().is_some()
            && group.active_tab() == ws.active_document.as_ref();
        let mut items = Documents(&mut *behavior, PhantomData);
        let out = self.group_ui(ui, rect, ("document_group", &group_ref), group, focused, false, &mut items);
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
            self.start_drag(ui.ctx(), Dragged::Document(d.clone()), rect.size(), label);
            self.actions.push(Action::ActivateDocument(d));
        }
        let path = match &group_ref {
            GroupRef::Docked(path) => {
                if out.double_clicked {
                    self.actions.push(Action::ToggleMaximize(Maximized::Documents));
                }
                Some(path.clone())
            }
            GroupRef::Floating(i) => {
                if out.background.drag_started() {
                    let label = group.tabs.iter().map(|d| behavior.document_title(d)).collect::<Vec<_>>().join(", ");
                    self.start_drag(ui.ctx(), Dragged::DocWindow(*i), rect.size(), label);
                }
                None
            }
        };
        let zone = Zone {
            kind: ZoneKind::Documents,
            group: Some(group_ref),
            path,
            rect,
            bar: Some(out.bar),
            tabs: out.tabs,
            native: None,
        };
        (zone, out.background)
    }

    /// Draws a tab group with its tab bar and the visible item. Tabs that do not fit are
    /// listed in an overflow menu; the visible tab always shows.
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
        let background = ui.interact(bar, key.with("bar"), Sense::click_and_drag());
        let mut out = GroupOut {
            bar,
            tabs: Vec::with_capacity(group.tabs.len()),
            double_clicked: background.double_clicked(),
            background,
            pressed: ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(rect),
            activate: None,
            close: None,
            drag_tab: None,
            pin: false,
        };

        painter.rect_filled(rect, 0, s.body_fill);
        painter.rect_filled(bar, 0, s.bar_fill);

        // Measure all tabs, then decide which fit.
        let active = group.active.min(group.tabs.len().saturating_sub(1));
        let mut titles = Vec::with_capacity(group.tabs.len());
        let mut tabs = Vec::with_capacity(group.tabs.len());
        for (i, item) in group.tabs.iter().enumerate() {
            let title = items.title(item);
            let closable = items.closable(item);
            let color = match (i == active, focused && !s.tab_outline) {
                (true, true) => s.text_on_accent,
                (true, false) => s.text_active,
                _ => s.text,
            };
            let galley = painter.layout_no_wrap(title.clone(), s.font.clone(), color);
            let close_width = if closable { s.button_size + 4.0 } else { 0.0 };
            let icon = items.has_icon(item);
            let icon_width = if icon { icon_room(s) } else { 0.0 };
            let width = galley.size().x + 2.0 * s.tab_padding + close_width + icon_width;
            titles.push(title);
            tabs.push(TabLayout { closable, icon, color, galley, width });
        }
        let button = s.tab_height;
        // room the window's caption buttons take at the end of the bar
        let caption = std::mem::take(&mut self.caption).min(bar.width());
        let pin_shown = pin && bar.width() - caption > button;
        let mut room = bar.width() - caption - if pin_shown { button } else { 0.0 };
        let length = |tabs: &[TabLayout]| tabs.iter().map(|t| t.width + 1.0).sum::<f32>() - 1.0;
        let overflow = tabs.len() > 1 && length(&tabs) > room;
        if overflow {
            room = (room - button).max(0.0);
        }
        let mut first = 0;
        while overflow && first < active && length(&tabs[first..=active]) > room {
            first += 1;
        }
        let end = bar.left() + room;
        let tab_painter = painter.with_clip_rect(painter.clip_rect().intersect(bar.with_max_x(end)));

        let mut x = bar.left();
        let mut cut = false;
        let mut active_rect = None;
        for (i, (item, TabLayout { closable, icon, color, galley, width })) in group.tabs.iter().zip(tabs).enumerate() {
            // Tabs out of view get empty rectangles at the ends, so that drop positions count
            // them.
            if i < first {
                out.tabs.push(Rect::from_min_size(bar.min, vec2(0.0, bar.height())));
                continue;
            }
            cut |= i > first && x + width > end;
            if cut {
                out.tabs.push(Rect::from_min_size(pos2(x, bar.top()), vec2(0.0, bar.height())));
                continue;
            }
            let is_active = i == active;
            let tab = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
            let resp = ui.interact(
                tab.intersect(bar.with_max_x(end)),
                self.id.with((items.kind(), "tab", item)),
                Sense::click_and_drag(),
            );
            let hovered = ui.rect_contains_pointer(tab.intersect(bar.with_max_x(end)));
            if resp.clicked() {
                out.activate = Some(i);
            }
            if resp.double_clicked() {
                out.double_clicked = true;
            }
            if resp.drag_started() {
                out.drag_tab = Some((item.clone(), titles[i].clone()));
            }
            if items.has_menu(item) {
                resp.context_menu(|ui| items.menu(ui, item));
            }
            let fill = if is_active {
                if focused && !s.tab_outline { s.accent } else { s.tab_active_fill }
            } else if hovered {
                s.tab_hover_fill
            } else {
                Color32::TRANSPARENT
            };
            tab_painter.rect_filled(tab, top_corners(s), fill);
            let mut text_x = tab.left() + s.tab_padding;
            if icon {
                let r = Rect::from_min_size(pos2(text_x, tab.center().y - s.font.size / 2.0), Vec2::splat(s.font.size));
                items.paint_icon(&tab_painter, r, color, item);
                text_x += icon_room(s);
            }
            tab_painter.galley(pos2(text_x, tab.center().y - galley.size().y / 2.0), galley, color);
            if closable {
                let close = Rect::from_center_size(
                    pos2(tab.right() - s.tab_padding / 2.0 - s.button_size / 2.0, tab.center().y),
                    Vec2::splat(s.button_size),
                );
                let close_resp = ui.interact(close, self.id.with((items.kind(), "close", item)), Sense::click());
                if is_active || hovered {
                    if close_resp.hovered() {
                        tab_painter.rect_filled(close, 2, s.tab_hover_fill);
                    }
                    draw_x(&tab_painter, close, color);
                }
                if (close_resp.clicked() || resp.clicked_by(PointerButton::Middle)) && items.on_close(item) {
                    out.close = Some(item.clone());
                }
            }
            if is_active {
                active_rect = Some(tab.intersect(bar.with_max_x(end)));
            }
            out.tabs.push(tab);
            x += width + 1.0;
        }
        let line = Stroke::new(2.0, if focused { s.accent } else { s.tab_active_fill });
        painter.hline(bar.x_range(), bar.bottom() - 1.0, line);
        if let Some(t) = active_rect.filter(|_| s.tab_outline) {
            // the line runs up around the visible tab; it stays closed below, as the contents
            // need not match the tab (a 3D view)
            painter.rect_stroke(t.with_max_y(bar.bottom()), top_corners(s), line, StrokeKind::Inside);
        }

        if overflow {
            let rect =
                Rect::from_center_size(pos2(end + button / 2.0, bar.center().y), Vec2::splat(s.button_size + 2.0));
            if let Some(i) = self.overflow_menu(ui, &painter, rect, key.with("overflow"), &titles, active) {
                out.activate = Some(i);
            }
        }

        if pin_shown {
            let rect = Rect::from_center_size(
                pos2(bar.right() - caption - button / 2.0, bar.center().y),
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

    /// The button at the end of a full tab bar and its menu of all tabs. Returns the tab
    /// picked from the menu.
    fn overflow_menu(
        &mut self,
        ui: &mut Ui,
        painter: &Painter,
        button: Rect,
        id: Id,
        titles: &[String],
        active: usize,
    ) -> Option<usize> {
        let s = self.style;
        let resp = ui.interact(button, id, Sense::click()).on_hover_text("All tabs");
        let open = self.tr.overflow == Some(id);
        if resp.hovered() || open {
            painter.rect_filled(button, 2, s.tab_hover_fill);
        }
        draw_chevron(painter, button, s.text);
        if resp.clicked() {
            self.tr.overflow = if open { None } else { Some(id) };
        }
        if self.tr.overflow != Some(id) {
            return None;
        }
        let mut picked = None;
        let menu = Area::new(id.with("menu"))
            .order(Order::Foreground)
            .fixed_pos(button.right_bottom())
            .pivot(Align2::RIGHT_TOP)
            .show(ui.ctx(), |ui| {
                Frame::menu(ui.style()).show(ui, |ui| {
                    for (i, title) in titles.iter().enumerate() {
                        if ui.selectable_label(i == active, title).clicked() {
                            picked = Some(i);
                        }
                    }
                });
            });
        let pressed_outside = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.press_origin().is_some_and(|p| !menu.response.rect.contains(p) && !button.contains(p))
        });
        if picked.is_some() || pressed_outside || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.tr.overflow = None;
        }
        picked
    }

    fn start_drag(&mut self, ctx: &Context, what: Dragged<P, D>, size: Vec2, label: String) {
        let offset = self.viewport.map_or(Vec2::ZERO, |v| v.1);
        let origin = ctx.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos())).unwrap_or_default() + offset;
        self.tr.drag = Some(DragState { what, size, label, origin, source: self.viewport.map(|v| v.0) });
        self.tr.flyout = None;
        self.tr.overflow = None;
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

    /// Draws the floating windows: palettes, then documents.
    fn windows(&mut self, ctx: &Context, behavior: &mut impl Behavior<P, D>) {
        for i in 0..self.ws.floating.len() {
            self.window(ctx, Win::Palettes(i), behavior);
        }
        for i in 0..self.ws.floating_documents.len() {
            self.window(ctx, Win::Documents(i), behavior);
        }
    }

    /// Draws one floating window, in its own egui area or as a native window.
    fn window(&mut self, ctx: &Context, win: Win, behavior: &mut impl Behavior<P, D>) {
        let ws = self.ws;
        let (id, pos, size, title) = match win {
            Win::Palettes(i) => {
                let w = &ws.floating[i];
                (w.id, w.pos, w.size, w.group.active_tab().map(|p| behavior.title(p)))
            }
            Win::Documents(i) => {
                let w = &ws.floating_documents[i];
                (w.id, w.pos, w.size, w.group.active_tab().map(|d| behavior.document_title(d)))
            }
        };
        let (pos, size) = (pos2(pos[0], pos[1]), vec2(size[0], size[1]));
        let dragged = match (&self.tr.drag, win) {
            (Some(DragState { what: Dragged::Group(GroupRef::Floating(j)), .. }), Win::Palettes(i))
            | (Some(DragState { what: Dragged::DocWindow(j), .. }), Win::Documents(i)) => *j == i,
            _ => false,
        };
        if let Some(origin) = self.native {
            // Documents become windows of their own, as in Visual Studio: in the task bar,
            // minimized and maximized by themselves. Palettes stay tool windows.
            let document = matches!(win, Win::Documents(_));
            let builder = ViewportBuilder::default()
                .with_title(title.unwrap_or_default())
                .with_position(origin + pos.to_vec2())
                .with_inner_size(size)
                .with_decorations(false)
                .with_taskbar(document)
                .with_minimize_button(document)
                .with_maximize_button(document);
            let viewport = ViewportId::from_hash_of(self.id.with(("window", id)));
            ctx.show_viewport_immediate(viewport, builder, |ui, _| {
                self.native_window(ui, win, id, pos, dragged, behavior);
            });
            return;
        }
        Area::new(self.id.with(("window", id))).order(Order::Middle).fixed_pos(pos).constrain(false).show(ctx, |ui| {
            let rect = Rect::from_min_size(ui.max_rect().min, size);
            ui.allocate_rect(rect, Sense::hover());
            ui.painter().add(self.style.shadow.as_shape(rect, CornerRadius::same(3)));
            let (zone, background, resize) = self.window_contents(ui, rect, win, id, true, behavior);
            if background.dragged() {
                self.actions.push(Action::MoveWindow(win, background.drag_delta()));
            }
            if let Some(delta) = resize {
                self.actions.push(Action::ResizeWindow(win, delta));
            }
            if !dragged {
                self.zones.push(zone);
            }
        });
    }

    /// The contents of a native window. Its pointer is converted to workspace coordinates,
    /// so that drags out of it work like drags in the workspace.
    fn native_window(
        &mut self,
        ui: &mut Ui,
        win: Win,
        id: u64,
        pos: Pos2,
        dragged: bool,
        behavior: &mut impl Behavior<P, D>,
    ) {
        let ctx = ui.ctx().clone();
        let (inner, mut close, pointer, down, press, maximized) = ctx.input(|i| {
            (
                i.viewport().inner_rect,
                i.viewport().close_requested(),
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.pointer.press_origin(),
                i.viewport().maximized.unwrap_or(false),
            )
        });
        let origin = self.native.unwrap_or_default();
        let offset = inner.map_or(pos.to_vec2(), |r| r.min - origin);
        self.remote.push((id, pointer.map(|p| p + offset), down));
        self.viewport = Some((id, offset));

        let rect = ui.max_rect();
        let document = matches!(win, Win::Documents(_));
        let buttons = if document { CAPTION_BUTTONS as f32 * self.style.tab_height } else { 0.0 };
        self.caption = buttons;
        let (zone, background, resize) = self.window_contents(ui, rect, win, id, !maximized, behavior);
        self.caption = 0.0;
        if document {
            let toggle = background.double_clicked();
            match self.caption_buttons(ui, rect, id, maximized) {
                Some(Caption::Minimize) => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                Some(Caption::Maximize) => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                Some(Caption::Close) => close = true,
                None if toggle => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                None => {}
            }
        }
        if maximized && background.drag_started() {
            // Moving a maximized window restores it first, as the system's title bar does.
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        if background.dragged()
            && !maximized
            && let (Some(pointer), Some(press)) = (pointer, press)
        {
            // The window follows the pointer; the point grabbed stays under it. A grab beyond
            // the window (made while it was maximized) moves to its end.
            let width = self.window_size(win).x - buttons;
            let grab = press - rect.min;
            let grab = vec2(grab.x.min(width.max(0.0)), grab.y);
            self.actions.push(Action::PlaceWindow(win, pointer + offset - grab));
        }
        if let Some(delta) = resize {
            self.actions.push(Action::ResizeWindow(win, delta));
        }
        if !dragged {
            let mut zone = zone.translate(offset);
            zone.native = Some(id);
            self.zones.push(zone);
        }
        if let Some(overlay) = self.tr.native_overlay.as_ref().filter(|o| o.window == id) {
            let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, self.id.with("drag_overlay")));
            paint_compass(&painter, self.style, &overlay.paints, -offset);
            draw_drag_label(&painter, self.style, &overlay.label, overlay.pos - offset);
        }
        if close {
            // Closing the window closes its tabs, as far as the application agrees.
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            match win {
                Win::Palettes(i) => {
                    for p in &self.ws.floating[i].group.tabs {
                        if behavior.closable(p) && behavior.on_close(p) {
                            self.actions.push(Action::Remove(p.clone()));
                        }
                    }
                }
                Win::Documents(i) => {
                    for d in &self.ws.floating_documents[i].group.tabs {
                        if behavior.document_closable(d) && behavior.on_close_document(d) {
                            self.actions.push(Action::CloseDocument(d.clone()));
                        }
                    }
                }
            }
        }
        self.viewport = None;
    }

    /// The size of a floating window as the workspace keeps it (not maximized).
    fn window_size(&self, win: Win) -> Vec2 {
        let size = match win {
            Win::Palettes(i) => self.ws.floating.get(i).map(|w| w.size),
            Win::Documents(i) => self.ws.floating_documents.get(i).map(|w| w.size),
        };
        size.map_or(Vec2::ZERO, |s| vec2(s[0], s[1]))
    }

    /// Minimize, maximize (or restore) and close at the right end of the tab bar of a native
    /// document window, which has no title bar of the system. Returns the one clicked.
    fn caption_buttons(&mut self, ui: &mut Ui, rect: Rect, id: u64, maximized: bool) -> Option<Caption> {
        let s = self.style;
        let size = vec2(s.tab_height, s.tab_height.min(rect.height()));
        let mut clicked = None;
        let buttons = [Caption::Minimize, Caption::Maximize, Caption::Close];
        for (k, button) in buttons.into_iter().enumerate() {
            let x = rect.right() - (CAPTION_BUTTONS - k) as f32 * size.x;
            let r = Rect::from_min_size(pos2(x, rect.top()), size);
            let tip = match button {
                Caption::Minimize => "Minimize",
                Caption::Maximize if maximized => "Restore",
                Caption::Maximize => "Maximize",
                Caption::Close => "Close",
            };
            let resp = ui.interact(r, self.id.with(("caption", id, k)), Sense::click()).on_hover_text(tip);
            let painter = ui.painter();
            let mut color = s.text;
            if resp.hovered() {
                if button == Caption::Close {
                    // the red of the system's close button
                    painter.rect_filled(r, 0, Color32::from_rgb(196, 43, 28));
                    color = Color32::WHITE;
                } else {
                    painter.rect_filled(r, 0, s.tab_hover_fill);
                }
            }
            let c = r.center();
            let stroke = Stroke::new(1.0, color);
            match button {
                Caption::Minimize => {
                    painter.hline(c.x - 5.0..=c.x + 5.0, c.y, stroke);
                }
                Caption::Maximize if maximized => {
                    // two windows on top of each other
                    let front = Rect::from_center_size(c + vec2(-1.0, 1.0), Vec2::splat(8.0));
                    painter.rect_stroke(front, 0, stroke, StrokeKind::Middle);
                    painter.hline(front.left() + 2.0..=front.right() + 2.0, front.top() - 2.0, stroke);
                    painter.vline(front.right() + 2.0, front.top() - 2.0..=front.bottom() - 2.0, stroke);
                }
                Caption::Maximize => {
                    painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0, stroke, StrokeKind::Middle);
                }
                Caption::Close => draw_x(painter, Rect::from_center_size(c, Vec2::splat(16.0)), color),
            }
            if resp.clicked() {
                clicked = Some(button);
            }
        }
        clicked
    }

    /// The tab group, resize grip and border of a floating window. Returns the drop zone, the
    /// response of the tab bar background and how far the grip was dragged.
    fn window_contents(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        win: Win,
        id: u64,
        grip: bool,
        behavior: &mut impl Behavior<P, D>,
    ) -> (Zone, Response, Option<Vec2>) {
        let ws = self.ws;
        let s = self.style;
        let (zone, background) = match win {
            Win::Palettes(i) => {
                self.palette_group(ui, rect, GroupRef::Floating(i), &ws.floating[i].group, false, behavior)
            }
            Win::Documents(i) => {
                self.document_group(ui, rect, GroupRef::Floating(i), &ws.floating_documents[i].group, behavior)
            }
        };
        ui.painter().rect_stroke(rect, 0, Stroke::new(1.0, s.border), StrokeKind::Inside);
        if !grip {
            return (zone, background, None);
        }
        let grip = Rect::from_min_max(rect.max - Vec2::splat(12.0), rect.max);
        let grip_resp = ui.interact(grip, self.id.with(("grip", id)), Sense::drag());
        if grip_resp.hovered() || grip_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeSouthEast);
        }
        for k in 1..=3 {
            let d = k as f32 * 3.0;
            ui.painter().line_segment([rect.max - vec2(d, 1.5), rect.max - vec2(1.5, d)], Stroke::new(1.0, s.border));
        }
        (zone, background, grip_resp.dragged().then(|| grip_resp.drag_delta()))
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
                let mut text_x = bar.left() + s.tab_padding;
                if behavior.has_icon(&palette) {
                    let r =
                        Rect::from_min_size(pos2(text_x, bar.center().y - s.font.size / 2.0), Vec2::splat(s.font.size));
                    behavior.paint_icon(&painter, r, s.text_on_accent, &palette);
                    text_x += icon_room(s);
                }
                painter.text(
                    pos2(text_x, bar.center().y),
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
            self.tr.native_overlay = None;
            return;
        };
        let (pos, down) = match drag.source {
            None => ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down())),
            Some(window) => self.remote.iter().find(|r| r.0 == window).map_or((None, false), |r| (r.1, r.2)),
        };
        self.tr.native_overlay = None;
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
        let documents = matches!(drag.what, Dragged::Document(_) | Dragged::DocWindow(_));
        let (hit, paints, native) = self.drop_target(pos, documents);
        match native {
            Some(window) => {
                self.tr.native_overlay = Some(NativeOverlay { window, paints, label: drag.label.clone(), pos });
            }
            None => {
                let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, self.id.with("drag_overlay")));
                paint_compass(&painter, self.style, &paints, Vec2::ZERO);
                draw_drag_label(&painter, self.style, &drag.label, pos);
            }
        }
        ctx.set_cursor_icon(CursorIcon::Grabbing);

        if !down {
            self.actions.push(Action::Drop { what: drag.what, hit, pos, size: drag.size });
            self.tr.drag = None;
            self.tr.native_overlay = None;
        }
    }

    /// Finds the drop target under `pos` and what to paint for it: the compass and the
    /// preview, and the native window to paint them in. Documents only land in document
    /// groups, palettes everywhere else.
    fn drop_target(&self, pos: Pos2, documents: bool) -> (Option<Hit>, Vec<Paint>, Option<u64>) {
        let s = self.style;
        let mut hit = None;
        let mut preview = None;
        let mut marker = None;
        let mut native = None;
        let mut buttons: Vec<(Rect, Option<Side>, bool)> = Vec::new();

        let wanted = |kind: ZoneKind| (kind == ZoneKind::Documents) == documents;
        if let Some(zone) = self.zones.iter().rev().find(|z| wanted(z.kind) && z.rect.contains(pos)) {
            native = zone.native;
            let into = |index| match (zone.kind, &zone.group) {
                (ZoneKind::Documents, Some(group)) => {
                    Some(Hit::Document(DocTarget::Into { group: group.clone(), index }))
                }
                (_, Some(group)) => Some(Hit::Palette(DropTarget::Into { group: group.clone(), index })),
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
            let middle = zone.group.is_some();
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
        // The edge buttons belong to the workspace; a native window above it would hide them.
        if !documents && native.is_none() {
            for (side, rect) in geometry::edge_buttons(self.dock_rect, s.compass_button) {
                buttons.push((rect, Some(side), true));
                if rect.contains(pos) {
                    hit = Some(Hit::Palette(DropTarget::Edge(side)));
                    preview = Some(geometry::side_part(self.dock_rect, side, EDGE_SHARE));
                }
            }
        }

        let mut paints = Vec::new();
        paints.extend(preview.map(Paint::Preview));
        paints.extend(marker.map(|(x, bar)| Paint::Marker(x, bar)));
        paints.extend(buttons.into_iter().map(|(rect, side, edge)| Paint::Button {
            rect,
            side,
            edge,
            hovered: rect.contains(pos),
        }));
        (hit, paints, native)
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab: opens the switcher or moves its selection; releasing Ctrl
    /// activates the selected item.
    fn keyboard(&mut self, ctx: &Context) {
        let (back, forward) = ctx.input_mut(|i| {
            (i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab), i.consume_key(Modifiers::CTRL, Key::Tab))
        });
        if back || forward {
            let step = if back { -1 } else { 1 };
            match &mut self.tr.switcher {
                Some(sw) => sw.selected = cycle(sw.selected, step, sw.items.len()),
                None => {
                    let items = self.switcher_items();
                    if !items.is_empty() {
                        let current = self.current_item().and_then(|c| items.iter().position(|i| *i == c));
                        let selected = match current {
                            Some(c) => cycle(c, step, items.len()),
                            None if forward => 0,
                            None => items.len() - 1,
                        };
                        self.tr.switcher = Some(Switcher { items, selected });
                    }
                }
            }
        }
        let Some(sw) = &self.tr.switcher else {
            return;
        };
        let (ctrl, escape) = ctx.input(|i| (i.modifiers.ctrl, i.key_pressed(Key::Escape)));
        if escape {
            self.tr.switcher = None;
        } else if !ctrl {
            let item = sw.items.get(sw.selected).cloned();
            self.tr.switcher = None;
            if let Some(item) = item {
                self.focus(item);
            }
        }
    }

    /// Documents, then palettes, in layout order.
    fn switcher_items(&self) -> Vec<Item<P, D>> {
        let ws = self.ws;
        let documents = ws.documents().into_iter().map(|d| Item::Document(d.clone()));
        documents.chain(ws.palettes().into_iter().map(|p| Item::Palette(p.clone()))).collect()
    }

    fn current_item(&self) -> Option<Item<P, D>> {
        let document = self.ws.active_document.clone().map(Item::Document);
        if self.tr.documents_focused {
            return document;
        }
        self.tr.focused.clone().map(Item::Palette).or(document)
    }

    /// Gives `item` the focus: makes it the visible tab, or opens its fly-out.
    fn focus(&mut self, item: Item<P, D>) {
        match &item {
            Item::Document(_) => {
                self.tr.documents_focused = true;
                self.tr.focused = None;
            }
            Item::Palette(p) => {
                self.tr.documents_focused = false;
                self.tr.focused = Some(p.clone());
                if let Some(Location::AutoHidden { .. }) = self.ws.find(p) {
                    self.tr.flyout = Some(p.clone());
                    return;
                }
            }
        }
        self.actions.push(Action::Focus(item));
    }

    /// The list of the Ctrl+Tab switcher while it is open.
    fn switcher(&mut self, ctx: &Context, behavior: &mut impl Behavior<P, D>) {
        let Some(sw) = self.tr.switcher.clone() else {
            return;
        };
        let mut picked = None;
        Area::new(self.id.with("switcher"))
            .order(Order::Tooltip)
            .fixed_pos(self.dock_rect.center())
            .pivot(Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(220.0);
                    let mut heading = None;
                    for (i, item) in sw.items.iter().enumerate() {
                        let (kind, title) = match item {
                            Item::Document(d) => ("Documents", behavior.document_title(d)),
                            Item::Palette(p) => ("Palettes", behavior.title(p)),
                        };
                        if heading != Some(kind) {
                            if heading.is_some() {
                                ui.separator();
                            }
                            ui.weak(kind);
                            heading = Some(kind);
                        }
                        if ui.selectable_label(i == sw.selected, title).clicked() {
                            picked = Some(item.clone());
                        }
                    }
                });
            });
        if let Some(item) = picked {
            self.tr.switcher = None;
            self.focus(item);
        }
    }
}

/// `index` moved by `step`, wrapping around at `len`.
fn cycle(index: usize, step: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (index as isize + step).rem_euclid(len as isize) as usize
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
    }
}

fn window_mut<P, D>(ws: &mut Workspace<P, D>, win: Win) -> Option<(&mut [f32; 2], &mut [f32; 2])> {
    match win {
        Win::Palettes(i) => ws.floating.get_mut(i).map(|w| (&mut w.pos, &mut w.size)),
        Win::Documents(i) => ws.floating_documents.get_mut(i).map(|w| (&mut w.pos, &mut w.size)),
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
            Action::MoveWindow(win, delta) => {
                if let Some((pos, _)) = window_mut(ws, win) {
                    pos[0] += delta.x;
                    pos[1] += delta.y;
                }
            }
            Action::PlaceWindow(win, at) => {
                if let Some((pos, _)) = window_mut(ws, win) {
                    *pos = [at.x, at.y];
                }
            }
            Action::ResizeWindow(win, delta) => {
                if let Some((_, size)) = window_mut(ws, win) {
                    size[0] = (size[0] + delta.x).max(120.0);
                    size[1] = (size[1] + delta.y).max(80.0);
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
            Action::ToggleMaximize(what) => {
                if ws.maximized.take().is_none() {
                    ws.maximize(what);
                }
            }
            Action::Focus(Item::Palette(p)) => {
                ws.activate(&p);
                // A palette outside the maximized part has to become visible.
                let docked = match ws.find(&p) {
                    Some(Location::Docked { path, .. }) => Some(path),
                    _ => None,
                };
                if docked.is_some() && ws.maximized.is_some() && ws.maximized_path() != docked {
                    ws.maximized = None;
                }
            }
            Action::Focus(Item::Document(d)) => {
                ws.activate_document(&d);
                if matches!(ws.maximized, Some(Maximized::Group(_)))
                    && matches!(ws.find_document(&d), Some(Location::Docked { .. }))
                {
                    ws.maximized = None;
                }
            }
            Action::Drop { what, hit, pos, size } => {
                // A drop onto a target shows the whole layout again, with the result.
                if hit.is_some() {
                    ws.maximized = None;
                }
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
                    (Dragged::Document(d), None) => {
                        ws.float_document(d, pos, size);
                    }
                    (Dragged::DocWindow(i), Some(Hit::Document(target))) => {
                        ws.move_document_window(i, target);
                    }
                    // A floating window dropped nowhere stays where it was moved to.
                    _ => {}
                }
            }
        }
    }
}

fn draw_drag_label(painter: &Painter, s: &Style, text: &str, pos: Pos2) {
    let galley = painter.layout_no_wrap(text.to_owned(), s.font.clone(), s.text_active);
    let label = Rect::from_min_size(pos + vec2(14.0, 14.0), galley.size() + vec2(12.0, 6.0));
    painter.rect_filled(label, 3, s.compass_fill);
    painter.rect_stroke(label, 3, Stroke::new(1.0, s.border), StrokeKind::Inside);
    painter.galley(label.min + vec2(6.0, 3.0), galley, s.text_active);
}

fn paint_compass(painter: &Painter, s: &Style, paints: &[Paint], offset: Vec2) {
    for paint in paints {
        match *paint {
            Paint::Preview(rect) => {
                let rect = rect.translate(offset);
                painter.rect_filled(rect, 2, s.preview_fill);
                painter.rect_stroke(rect, 2, Stroke::new(1.0, s.accent), StrokeKind::Inside);
            }
            Paint::Marker(x, bar) => {
                painter.vline(x + offset.x, bar.translate(offset).y_range(), Stroke::new(2.0, s.accent));
            }
            Paint::Button { rect, side, edge, hovered } => {
                draw_compass_button(painter, s, rect.translate(offset), side, edge, hovered);
            }
        }
    }
}

/// A measured tab of a tab bar.
struct TabLayout {
    closable: bool,
    icon: bool,
    color: Color32,
    galley: std::sync::Arc<egui::Galley>,
    width: f32,
}

/// Room an icon takes before a title: a square as high as the font and a gap.
fn icon_room(s: &Style) -> f32 {
    s.font.size + 0.4 * s.tab_padding
}

fn draw_x(painter: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink(rect.width() * 0.28);
    let stroke = Stroke::new(1.3, color);
    painter.line_segment([r.left_top(), r.right_bottom()], stroke);
    painter.line_segment([r.right_top(), r.left_bottom()], stroke);
}

/// A small arrow pointing down: the overflow menu of a tab bar.
fn draw_chevron(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.3, color);
    painter.line_segment([c + vec2(-3.5, -1.5), c + vec2(0.0, 2.0)], stroke);
    painter.line_segment([c + vec2(0.0, 2.0), c + vec2(3.5, -1.5)], stroke);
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

/// Rounded top corners of a tab.
fn top_corners(s: &Style) -> CornerRadius {
    let r = s.tab_corner_radius;
    CornerRadius { nw: r, ne: r, sw: 0, se: 0 }
}

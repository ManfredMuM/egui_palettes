//! The layout model: a tree of splits and tab groups around an optional document area, plus
//! floating windows and auto-hide side bars.
//!
//! Nothing in here draws or reads input, so every operation can be tested without a window.
//! All mutating operations keep the model normalized: no empty tab groups, no splits with a
//! single child, no nested splits along the same axis, and split shares that sum to one.

/// Direction in which a [`Split`] lays out its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Axis {
    /// Children side by side, left to right.
    Horizontal,
    /// Children stacked, top to bottom.
    Vertical,
}

/// One of the four sides of a rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Side {
    /// Left side.
    Left,
    /// Right side.
    Right,
    /// Top side.
    Top,
    /// Bottom side.
    Bottom,
}

impl Side {
    /// All four sides.
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    /// The axis along which a split has to run to put something on this side.
    pub fn axis(self) -> Axis {
        match self {
            Side::Left | Side::Right => Axis::Horizontal,
            Side::Top | Side::Bottom => Axis::Vertical,
        }
    }

    /// `true` for left and top, the sides at the start of their axis.
    pub fn is_start(self) -> bool {
        matches!(self, Side::Left | Side::Top)
    }
}

/// Position of a node in the tree: child indices from the root.
pub type Path = Vec<usize>;

/// Palettes shown as tabs in one place; one of them is visible.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TabGroup<P> {
    /// The palettes, in tab order.
    pub tabs: Vec<P>,
    /// Index of the visible tab.
    pub active: usize,
}

impl<P> Default for TabGroup<P> {
    fn default() -> Self {
        Self { tabs: Vec::new(), active: 0 }
    }
}

impl<P: PartialEq> TabGroup<P> {
    /// A group showing its first tab.
    pub fn new(tabs: Vec<P>) -> Self {
        Self { tabs, active: 0 }
    }

    /// The visible palette.
    pub fn active_tab(&self) -> Option<&P> {
        self.tabs.get(self.active).or(self.tabs.last())
    }

    /// Index of `palette` in this group.
    pub fn position(&self, palette: &P) -> Option<usize> {
        self.tabs.iter().position(|t| t == palette)
    }

    fn remove(&mut self, palette: &P) -> bool {
        let Some(i) = self.position(palette) else {
            return false;
        };
        self.tabs.remove(i);
        if self.active > i {
            self.active -= 1;
        }
        self.clamp();
        true
    }

    fn clamp(&mut self) {
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
    }
}

/// A split of an area between several children.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Split<P> {
    /// Direction of the split.
    pub axis: Axis,
    /// The parts, left to right or top to bottom.
    pub children: Vec<Node<P>>,
    /// Share of each child in the available length; they sum to one.
    pub shares: Vec<f32>,
}

/// A node of the docking tree.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Node<P> {
    /// The central area that the host draws itself (in an IDE: the editors; in a viewer: the 3D
    /// view). Palettes dock around it, it never moves.
    Document,
    /// Palettes as tabs.
    Tabs(TabGroup<P>),
    /// Several nodes side by side or stacked.
    Split(Split<P>),
}

impl<P: PartialEq> Node<P> {
    /// A tab group with the given palettes.
    pub fn tabs(tabs: Vec<P>) -> Self {
        Node::Tabs(TabGroup::new(tabs))
    }

    /// Children side by side; the shares are scaled to sum to one.
    pub fn row(children: Vec<(f32, Node<P>)>) -> Self {
        Self::split(Axis::Horizontal, children)
    }

    /// Children stacked; the shares are scaled to sum to one.
    pub fn column(children: Vec<(f32, Node<P>)>) -> Self {
        Self::split(Axis::Vertical, children)
    }

    fn split(axis: Axis, children: Vec<(f32, Node<P>)>) -> Self {
        let (shares, children) = children.into_iter().unzip();
        let mut node = Node::Split(Split { axis, children, shares });
        prune(&mut node);
        node
    }
}

/// A tab group in its own window above the workspace.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FloatingWindow<P> {
    /// Stable identity, used for the window's egui id.
    pub id: u64,
    /// The palettes in the window.
    pub group: TabGroup<P>,
    /// Top left corner in points.
    pub pos: [f32; 2],
    /// Size in points.
    pub size: [f32; 2],
}

/// Palettes collapsed into a side bar; they fly out on demand.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HiddenGroup<P> {
    /// The palettes, as they were grouped when they were pinned away.
    pub tabs: Vec<P>,
    /// Width (left/right) or height (top/bottom) of the fly-out in points.
    pub size: f32,
}

/// The four auto-hide side bars.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AutoHide<P> {
    /// Left side bar.
    pub left: Vec<HiddenGroup<P>>,
    /// Right side bar.
    pub right: Vec<HiddenGroup<P>>,
    /// Top side bar.
    pub top: Vec<HiddenGroup<P>>,
    /// Bottom side bar.
    pub bottom: Vec<HiddenGroup<P>>,
}

impl<P> Default for AutoHide<P> {
    fn default() -> Self {
        Self { left: Vec::new(), right: Vec::new(), top: Vec::new(), bottom: Vec::new() }
    }
}

impl<P> AutoHide<P> {
    /// The groups on one side.
    pub fn side(&self, side: Side) -> &Vec<HiddenGroup<P>> {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
            Side::Top => &self.top,
            Side::Bottom => &self.bottom,
        }
    }

    /// The groups on one side, mutable.
    pub fn side_mut(&mut self, side: Side) -> &mut Vec<HiddenGroup<P>> {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
            Side::Top => &mut self.top,
            Side::Bottom => &mut self.bottom,
        }
    }
}

/// A tab group, docked in the tree or floating.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GroupRef {
    /// The [`Node::Tabs`] at this path.
    Docked(Path),
    /// The floating window with this index.
    Floating(usize),
}

/// Where to put palettes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DropTarget {
    /// As tabs into an existing group, before tab `index` (`None`: at the end).
    Into {
        /// The group.
        group: GroupRef,
        /// Tab position.
        index: Option<usize>,
    },
    /// Next to the docked node at `path` (a tab group or the document).
    Beside {
        /// The node.
        path: Path,
        /// Which side of it.
        side: Side,
    },
    /// Along a whole edge of the workspace.
    Edge(Side),
}

/// Where a palette currently is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// In the tab group at `path`, tab `index`.
    Docked {
        /// Path of the tab group.
        path: Path,
        /// Tab index.
        index: usize,
    },
    /// In floating window `window`, tab `index`.
    Floating {
        /// Window index.
        window: usize,
        /// Tab index.
        index: usize,
    },
    /// In an auto-hide side bar.
    AutoHidden {
        /// The side bar.
        side: Side,
        /// Group index in that side bar.
        group: usize,
        /// Index within the group.
        index: usize,
    },
}

/// Share of the workspace a group gets when it is docked along a whole edge.
pub const EDGE_SHARE: f32 = 0.25;

/// Where to put a document within the document area.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DocTarget {
    /// As a tab into a document group, before tab `index` (`None`: at the end).
    Into {
        /// The group: [`GroupRef::Docked`] is a path in [`Workspace::documents`],
        /// [`GroupRef::Floating`] an index into [`Workspace::floating_documents`].
        group: GroupRef,
        /// Tab position.
        index: Option<usize>,
    },
    /// In a new group next to the node at `path` of [`Workspace::documents`].
    Beside {
        /// The node.
        path: Path,
        /// Which side of it.
        side: Side,
    },
}

/// A docked part that temporarily fills the whole workspace.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Maximized<P> {
    /// The docked tab group containing this palette.
    Group(P),
    /// The document area.
    Documents,
}

/// The whole arrangement of palettes and documents.
///
/// `P` identifies a palette and `D` a document, typically a small `enum`, a string or an id;
/// each appears at most once. Applications without documents leave `D` at `()` and draw the
/// document area themselves ([`crate::Behavior::empty_area_ui`]).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Workspace<P, D = ()> {
    /// The docking tree of the palettes. Its [`Node::Document`] leaf is the document area.
    pub root: Node<P>,
    /// The layout inside the document area: splits and tab groups of documents, never a
    /// [`Node::Document`]. Without documents it is an empty tab group.
    pub documents: Node<D>,
    /// The document the user works on: the visible tab of the group used last.
    pub active_document: Option<D>,
    /// Floating windows with palettes, bottom to top.
    pub floating: Vec<FloatingWindow<P>>,
    /// Floating windows with documents, bottom to top.
    // A path instead of plain `default`, which would require `D: Default`.
    #[cfg_attr(feature = "serde", serde(default = "Vec::new"))]
    pub floating_documents: Vec<FloatingWindow<D>>,
    /// The auto-hide side bars.
    pub auto_hide: AutoHide<P>,
    /// The docked part that fills the workspace, if any.
    #[cfg_attr(feature = "serde", serde(default = "Option::default"))]
    pub maximized: Option<Maximized<P>>,
    next_window_id: u64,
}

impl<P: Clone + PartialEq, D: Clone + PartialEq> Default for Workspace<P, D> {
    fn default() -> Self {
        Self::new(Node::Document)
    }
}

impl<P: Clone + PartialEq, D: Clone + PartialEq> Workspace<P, D> {
    /// A workspace with this docking tree, no documents, no floating windows and empty side
    /// bars.
    pub fn new(root: Node<P>) -> Self {
        let mut ws = Self {
            root,
            documents: Node::Tabs(TabGroup::default()),
            active_document: None,
            floating: Vec::new(),
            floating_documents: Vec::new(),
            auto_hide: AutoHide::default(),
            maximized: None,
            next_window_id: 1,
        };
        ws.normalize();
        ws
    }

    /// Where `palette` is, if it is shown anywhere.
    pub fn find(&self, palette: &P) -> Option<Location> {
        let mut path = Vec::new();
        if let Some((path, index)) = find_in(&self.root, palette, &mut path) {
            return Some(Location::Docked { path, index });
        }
        for (window, w) in self.floating.iter().enumerate() {
            if let Some(index) = w.group.position(palette) {
                return Some(Location::Floating { window, index });
            }
        }
        for side in Side::ALL {
            for (group, g) in self.auto_hide.side(side).iter().enumerate() {
                if let Some(index) = g.tabs.iter().position(|t| t == palette) {
                    return Some(Location::AutoHidden { side, group, index });
                }
            }
        }
        None
    }

    /// `true` if `palette` is shown anywhere.
    pub fn contains(&self, palette: &P) -> bool {
        self.find(palette).is_some()
    }

    /// All palettes: docked, floating and auto-hidden.
    pub fn palettes(&self) -> Vec<&P> {
        let mut out = Vec::new();
        collect(&self.root, &mut out);
        out.extend(self.floating.iter().flat_map(|w| w.group.tabs.iter()));
        for side in Side::ALL {
            out.extend(self.auto_hide.side(side).iter().flat_map(|g| g.tabs.iter()));
        }
        out
    }

    /// The node at `path`.
    pub fn node(&self, path: &[usize]) -> Option<&Node<P>> {
        let mut node = &self.root;
        for &i in path {
            node = match node {
                Node::Split(s) => s.children.get(i)?,
                _ => return None,
            };
        }
        Some(node)
    }

    /// The tab group `group` refers to.
    pub fn group(&self, group: &GroupRef) -> Option<&TabGroup<P>> {
        match group {
            GroupRef::Docked(path) => match self.node(path)? {
                Node::Tabs(g) => Some(g),
                _ => None,
            },
            GroupRef::Floating(i) => self.floating.get(*i).map(|w| &w.group),
        }
    }

    fn group_mut(&mut self, group: &GroupRef) -> Option<&mut TabGroup<P>> {
        match group {
            GroupRef::Docked(path) => match node_mut(&mut self.root, path)? {
                Node::Tabs(g) => Some(g),
                _ => None,
            },
            GroupRef::Floating(i) => self.floating.get_mut(*i).map(|w| &mut w.group),
        }
    }

    /// Makes `palette` the visible tab of its group. Returns `false` if it is not docked or
    /// floating.
    pub fn activate(&mut self, palette: &P) -> bool {
        let group = match self.find(palette) {
            Some(Location::Docked { path, index }) => (GroupRef::Docked(path), index),
            Some(Location::Floating { window, index }) => (GroupRef::Floating(window), index),
            _ => return false,
        };
        match self.group_mut(&group.0) {
            Some(g) => {
                g.active = group.1;
                true
            }
            None => false,
        }
    }

    /// Removes `palette` from wherever it is. Returns `false` if it was not shown.
    pub fn remove(&mut self, palette: &P) -> bool {
        let removed = self.detach(palette);
        self.normalize();
        removed
    }

    /// Moves `palette` (or adds it, if it is not shown yet) to `target`. Returns `false` if the
    /// target does not exist; the palette then goes to the right edge.
    pub fn dock(&mut self, palette: P, target: DropTarget) -> bool {
        let target = match (self.find(&palette), target) {
            // Moving to the right within the same group: the indices shift once it is removed.
            (
                Some(Location::Docked { path: from, index: from_index }),
                DropTarget::Into { group: GroupRef::Docked(to), index: Some(i) },
            ) if from == to && from_index < i => DropTarget::Into { group: GroupRef::Docked(to), index: Some(i - 1) },
            (
                Some(Location::Floating { window: from, index: from_index }),
                DropTarget::Into { group: GroupRef::Floating(to), index: Some(i) },
            ) if from == to && from_index < i => DropTarget::Into { group: GroupRef::Floating(to), index: Some(i - 1) },
            (_, target) => target,
        };
        self.detach(&palette);
        self.place(TabGroup::new(vec![palette]), target)
    }

    /// Moves a whole tab group to `target`. Returns `false` if either does not exist.
    pub fn move_group(&mut self, group: &GroupRef, target: DropTarget) -> bool {
        let Some(tabs) = self.take_group(group) else {
            return false;
        };
        self.place(tabs, target)
    }

    /// Puts `palette` into a new floating window. Returns the window's id.
    pub fn float(&mut self, palette: P, pos: [f32; 2], size: [f32; 2]) -> u64 {
        self.detach(&palette);
        self.push_window(TabGroup::new(vec![palette]), pos, size)
    }

    /// Puts a whole tab group into a new floating window. Returns the window's id, or `None`
    /// if the group does not exist.
    pub fn float_group(&mut self, group: &GroupRef, pos: [f32; 2], size: [f32; 2]) -> Option<u64> {
        let tabs = self.take_group(group)?;
        Some(self.push_window(tabs, pos, size))
    }

    /// Collapses the group containing `palette` into the side bar `side`. `size` is the width
    /// or height of its fly-out. Returns `false` if the palette is not docked or floating.
    pub fn auto_hide(&mut self, palette: &P, side: Side, size: f32) -> bool {
        let group = match self.find(palette) {
            Some(Location::Docked { path, .. }) => GroupRef::Docked(path),
            Some(Location::Floating { window, .. }) => GroupRef::Floating(window),
            _ => return false,
        };
        self.auto_hide_group(&group, side, size)
    }

    /// Collapses a whole tab group into the side bar `side`.
    pub fn auto_hide_group(&mut self, group: &GroupRef, side: Side, size: f32) -> bool {
        let Some(tabs) = self.take_group(group) else {
            return false;
        };
        self.auto_hide.side_mut(side).push(HiddenGroup { tabs: tabs.tabs, size });
        self.normalize();
        true
    }

    /// Docks the auto-hidden group containing `palette` back along its edge, with `palette` as
    /// the visible tab. `share` is the part of the workspace it gets (see [`EDGE_SHARE`]).
    pub fn restore(&mut self, palette: &P, share: f32) -> bool {
        let Some(Location::AutoHidden { side, group, index }) = self.find(palette) else {
            return false;
        };
        let hidden = self.auto_hide.side_mut(side).remove(group);
        insert_edge(&mut self.root, side, Node::Tabs(TabGroup { tabs: hidden.tabs, active: index }), share);
        self.normalize();
        true
    }

    /// Moves the boundary after child `index` of the split at `path` by `delta` (a share of
    /// the split's length), keeping both neighbours at least `min_share`.
    pub fn resize(&mut self, path: &[usize], index: usize, delta: f32, min_share: f32) {
        resize_split(&mut self.root, path, index, delta, min_share);
    }

    /// [`Self::resize`] for a split in the document area.
    pub fn resize_documents(&mut self, path: &[usize], index: usize, delta: f32, min_share: f32) {
        resize_split(&mut self.documents, path, index, delta, min_share);
    }

    /// Restores the invariants after direct edits of the public fields.
    pub fn normalize(&mut self) {
        if prune(&mut self.root) {
            self.root = Node::Tabs(TabGroup::default());
        }
        if prune(&mut self.documents) || matches!(self.documents, Node::Document) {
            self.documents = Node::Tabs(TabGroup::default());
        }
        for w in &mut self.floating {
            w.group.clamp();
        }
        self.floating.retain(|w| !w.group.tabs.is_empty());
        for w in &mut self.floating_documents {
            w.group.clamp();
        }
        self.floating_documents.retain(|w| !w.group.tabs.is_empty());
        let active_is_open = self.active_document.as_ref().is_some_and(|d| self.find_document(d).is_some());
        if !active_is_open {
            self.active_document = first_group(&self.documents)
                .or(self.floating_documents.first().map(|w| &w.group))
                .and_then(|g| g.active_tab())
                .cloned();
        }
        for side in Side::ALL {
            self.auto_hide.side_mut(side).retain(|g| !g.tabs.is_empty());
        }
        let ids = self.floating.iter().map(|w| w.id).chain(self.floating_documents.iter().map(|w| w.id));
        for id in ids {
            self.next_window_id = self.next_window_id.max(id + 1);
        }
        if self.maximized.is_some() && self.maximized_path().is_none() {
            self.maximized = None;
        }
    }

    /// Lets the docked tab group containing a palette, or the document area, fill the
    /// workspace until [`Self::maximized`] is reset. Returns `false` if the palette is not
    /// docked.
    pub fn maximize(&mut self, what: Maximized<P>) -> bool {
        self.maximized = Some(what);
        let ok = self.maximized_path().is_some();
        if !ok {
            self.maximized = None;
        }
        ok
    }

    /// Path in [`Self::root`] of the maximized node: a tab group or the document area.
    pub fn maximized_path(&self) -> Option<Path> {
        match self.maximized.as_ref()? {
            Maximized::Group(p) => match self.find(p)? {
                Location::Docked { path, .. } => Some(path),
                _ => None,
            },
            Maximized::Documents => document_path(&self.root),
        }
    }

    /// Removes `palette` without normalizing, so that paths and window indices stay valid.
    fn detach(&mut self, palette: &P) -> bool {
        match self.find(palette) {
            Some(Location::Docked { path, .. }) => {
                self.group_mut(&GroupRef::Docked(path)).is_some_and(|g| g.remove(palette))
            }
            Some(Location::Floating { window, .. }) => self.floating[window].group.remove(palette),
            Some(Location::AutoHidden { side, group, index }) => {
                self.auto_hide.side_mut(side)[group].tabs.remove(index);
                true
            }
            None => false,
        }
    }

    /// Empties a group without normalizing and returns its tabs.
    fn take_group(&mut self, group: &GroupRef) -> Option<TabGroup<P>> {
        let g = self.group_mut(group)?;
        if g.tabs.is_empty() {
            return None;
        }
        Some(std::mem::take(g))
    }

    /// Inserts tabs at `target` (falling back to the right edge) and normalizes.
    fn place(&mut self, tabs: TabGroup<P>, target: DropTarget) -> bool {
        let ok = match self.insert(tabs, target) {
            Ok(()) => true,
            Err(tabs) => {
                insert_edge(&mut self.root, Side::Right, Node::Tabs(tabs), EDGE_SHARE);
                false
            }
        };
        self.normalize();
        ok
    }

    fn insert(&mut self, tabs: TabGroup<P>, target: DropTarget) -> Result<(), TabGroup<P>> {
        match target {
            DropTarget::Into { group, index } => {
                let Some(g) = self.group_mut(&group) else {
                    return Err(tabs);
                };
                let at = index.unwrap_or(g.tabs.len()).min(g.tabs.len());
                g.active = at + tabs.active.min(tabs.tabs.len().saturating_sub(1));
                g.tabs.splice(at..at, tabs.tabs);
                Ok(())
            }
            DropTarget::Beside { path, side } => {
                if self.node(&path).is_none() {
                    return Err(tabs);
                }
                insert_beside(&mut self.root, &path, side, Node::Tabs(tabs));
                Ok(())
            }
            DropTarget::Edge(side) => {
                insert_edge(&mut self.root, side, Node::Tabs(tabs), EDGE_SHARE);
                Ok(())
            }
        }
    }

    fn push_window(&mut self, group: TabGroup<P>, pos: [f32; 2], size: [f32; 2]) -> u64 {
        let id = self.next_window_id;
        self.next_window_id += 1;
        self.floating.push(FloatingWindow { id, group, pos, size });
        self.normalize();
        id
    }

    /// Where `document` is: in a group of [`Self::documents`] ([`Location::Docked`]) or in one
    /// of [`Self::floating_documents`] ([`Location::Floating`]).
    pub fn find_document(&self, document: &D) -> Option<Location> {
        if let Some((path, index)) = find_in(&self.documents, document, &mut Vec::new()) {
            return Some(Location::Docked { path, index });
        }
        self.floating_documents
            .iter()
            .enumerate()
            .find_map(|(window, w)| w.group.position(document).map(|index| Location::Floating { window, index }))
    }

    /// All open documents: docked in layout order, then floating.
    pub fn documents(&self) -> Vec<&D> {
        let mut out = Vec::new();
        collect(&self.documents, &mut out);
        out.extend(self.floating_documents.iter().flat_map(|w| w.group.tabs.iter()));
        out
    }

    /// The document group `group` refers to.
    pub fn document_group(&self, group: &GroupRef) -> Option<&TabGroup<D>> {
        match group {
            GroupRef::Docked(path) => {
                let mut node = &self.documents;
                for &i in path {
                    node = match node {
                        Node::Split(s) => s.children.get(i)?,
                        _ => return None,
                    };
                }
                match node {
                    Node::Tabs(g) => Some(g),
                    _ => None,
                }
            }
            GroupRef::Floating(i) => self.floating_documents.get(*i).map(|w| &w.group),
        }
    }

    fn document_group_mut(&mut self, group: &GroupRef) -> Option<&mut TabGroup<D>> {
        match group {
            GroupRef::Docked(path) => match node_mut(&mut self.documents, path)? {
                Node::Tabs(g) => Some(g),
                _ => None,
            },
            GroupRef::Floating(i) => self.floating_documents.get_mut(*i).map(|w| &mut w.group),
        }
    }

    /// Opens `document` as a tab next to the active document (in the document area) and makes
    /// it active. A document that is already open only becomes active.
    pub fn open_document(&mut self, document: D) {
        if self.activate_document(&document) {
            return;
        }
        let target = match self.active_document.as_ref().and_then(|d| self.find_document(d)) {
            Some(Location::Docked { path, index }) => {
                DocTarget::Into { group: GroupRef::Docked(path), index: Some(index + 1) }
            }
            _ => DocTarget::Into {
                group: GroupRef::Docked(first_group_path(&self.documents).unwrap_or_default()),
                index: None,
            },
        };
        self.move_document(document, target);
    }

    /// Makes `document` the visible tab of its group and the active document. Returns `false`
    /// if it is not open.
    pub fn activate_document(&mut self, document: &D) -> bool {
        let Some((group, index)) = self.find_document(document).and_then(group_of) else {
            return false;
        };
        if let Some(g) = self.document_group_mut(&group) {
            g.active = index;
        }
        self.active_document = Some(document.clone());
        true
    }

    /// Closes `document`. The next tab of its group becomes active. Returns `false` if it was
    /// not open.
    pub fn close_document(&mut self, document: &D) -> bool {
        let Some((group, _)) = self.find_document(document).and_then(group_of) else {
            return false;
        };
        let was_active = self.active_document.as_ref() == Some(document);
        if let Some(g) = self.document_group_mut(&group) {
            g.remove(document);
            let next = g.active_tab().cloned();
            if was_active {
                self.active_document = next;
            }
        }
        self.normalize();
        true
    }

    /// Moves `document` (or opens it, if it is not open) to `target` and makes it active.
    /// Returns `false` if the target does not exist; it then goes into the first group of the
    /// document area.
    pub fn move_document(&mut self, document: D, target: DocTarget) -> bool {
        let target = match (self.find_document(&document).and_then(group_of), target) {
            (Some((from, from_index)), DocTarget::Into { group, index: Some(i) })
                if from == group && from_index < i =>
            {
                DocTarget::Into { group, index: Some(i - 1) }
            }
            (_, target) => target,
        };
        self.detach_document(&document);
        let ok = self.place_documents(TabGroup::new(vec![document.clone()]), target);
        self.active_document = Some(document);
        self.normalize();
        ok
    }

    /// Moves all documents of floating document window `window` to `target`; its visible
    /// document becomes active. Returns `false` if the window or the target does not exist.
    pub fn move_document_window(&mut self, window: usize, target: DocTarget) -> bool {
        if matches!(&target, DocTarget::Into { group: GroupRef::Floating(i), .. } if *i == window) {
            return false;
        }
        let Some(tabs) = self.floating_documents.get_mut(window).map(|w| std::mem::take(&mut w.group)) else {
            return false;
        };
        if tabs.tabs.is_empty() {
            return false;
        }
        let active = tabs.active_tab().cloned();
        let ok = self.place_documents(tabs, target);
        if active.is_some() {
            self.active_document = active;
        }
        self.normalize();
        ok
    }

    /// Puts `document` into a new floating window and makes it active. Returns the window's
    /// id.
    pub fn float_document(&mut self, document: D, pos: [f32; 2], size: [f32; 2]) -> u64 {
        self.detach_document(&document);
        let id = self.next_window_id;
        self.next_window_id += 1;
        self.floating_documents.push(FloatingWindow { id, group: TabGroup::new(vec![document.clone()]), pos, size });
        self.active_document = Some(document);
        self.normalize();
        id
    }

    /// Removes `document` without normalizing, so that paths and window indices stay valid.
    fn detach_document(&mut self, document: &D) -> bool {
        match self.find_document(document).and_then(group_of) {
            Some((group, _)) => self.document_group_mut(&group).is_some_and(|g| g.remove(document)),
            None => false,
        }
    }

    /// Inserts documents at `target`, falling back to the first group of the document area.
    /// Does not normalize.
    fn place_documents(&mut self, tabs: TabGroup<D>, target: DocTarget) -> bool {
        let tabs = match target {
            DocTarget::Into { group, index } => match self.document_group_mut(&group) {
                Some(g) => {
                    let at = index.unwrap_or(g.tabs.len()).min(g.tabs.len());
                    g.active = at + tabs.active.min(tabs.tabs.len().saturating_sub(1));
                    g.tabs.splice(at..at, tabs.tabs);
                    return true;
                }
                None => tabs,
            },
            DocTarget::Beside { path, side } => {
                if node_mut(&mut self.documents, &path).is_some() {
                    insert_beside(&mut self.documents, &path, side, Node::Tabs(tabs));
                    return true;
                }
                tabs
            }
        };
        let fallback = first_group_path(&self.documents).unwrap_or_default();
        match node_mut(&mut self.documents, &fallback) {
            Some(Node::Tabs(g)) => {
                g.active = g.tabs.len() + tabs.active;
                g.tabs.extend(tabs.tabs);
            }
            _ => self.documents = Node::Tabs(tabs),
        }
        false
    }

    /// Removes every palette for which `keep` returns `false`, e.g. palettes that a newer
    /// version of the application no longer has, after loading a saved layout.
    pub fn retain_palettes(&mut self, mut keep: impl FnMut(&P) -> bool) {
        let drop: Vec<P> = self.palettes().into_iter().filter(|p| !keep(p)).cloned().collect();
        for p in &drop {
            self.detach(p);
        }
        self.normalize();
    }

    /// Closes every document for which `keep` returns `false`, e.g. files that no longer
    /// exist, after loading a saved layout.
    pub fn retain_documents(&mut self, mut keep: impl FnMut(&D) -> bool) {
        let drop: Vec<D> = self.documents().into_iter().filter(|d| !keep(d)).cloned().collect();
        for d in &drop {
            self.detach_document(d);
        }
        self.normalize();
    }

    /// Moves and shrinks floating windows (palettes and documents) so that they fit into the
    /// area from `min` to `max` (e.g. a smaller screen than when the layout was saved): the
    /// top edge stays inside and at least `visible` points of the width. Returns `true` if a
    /// window changed.
    pub fn keep_windows_visible(&mut self, min: [f32; 2], max: [f32; 2], visible: f32) -> bool {
        let mut changed = false;
        for w in &mut self.floating {
            changed |= keep_visible(&mut w.pos, &mut w.size, min, max, visible);
        }
        for w in &mut self.floating_documents {
            changed |= keep_visible(&mut w.pos, &mut w.size, min, max, visible);
        }
        changed
    }
}

fn keep_visible(pos: &mut [f32; 2], size: &mut [f32; 2], min: [f32; 2], max: [f32; 2], visible: f32) -> bool {
    let before = (*pos, *size);
    for axis in 0..2 {
        let extent = (max[axis] - min[axis]).max(0.0);
        size[axis] = size[axis].min(extent).max(1.0);
        let keep = visible.min(size[axis]);
        let low = if axis == 0 { min[0] - (size[0] - keep) } else { min[1] };
        let high = (max[axis] - keep).max(low);
        pos[axis] = pos[axis].clamp(low, high);
    }
    before != (*pos, *size)
}

/// The group and tab index of a docked or floating location.
fn group_of(location: Location) -> Option<(GroupRef, usize)> {
    match location {
        Location::Docked { path, index } => Some((GroupRef::Docked(path), index)),
        Location::Floating { window, index } => Some((GroupRef::Floating(window), index)),
        Location::AutoHidden { .. } => None,
    }
}

fn resize_split<T>(root: &mut Node<T>, path: &[usize], index: usize, delta: f32, min_share: f32) {
    let Some(Node::Split(split)) = node_mut(root, path) else {
        return;
    };
    if index + 1 >= split.shares.len() {
        return;
    }
    let (a, b) = (split.shares[index], split.shares[index + 1]);
    let min = min_share.min((a + b) / 2.0);
    let delta = delta.clamp(min - a, b - min);
    split.shares[index] = a + delta;
    split.shares[index + 1] = b - delta;
}

fn first_group_path<T>(node: &Node<T>) -> Option<Path> {
    match node {
        Node::Document => None,
        Node::Tabs(_) => Some(Vec::new()),
        Node::Split(s) => s.children.iter().enumerate().find_map(|(i, c)| {
            let mut path = first_group_path(c)?;
            path.insert(0, i);
            Some(path)
        }),
    }
}

fn document_path<T>(node: &Node<T>) -> Option<Path> {
    match node {
        Node::Document => Some(Vec::new()),
        Node::Tabs(_) => None,
        Node::Split(s) => s.children.iter().enumerate().find_map(|(i, c)| {
            let mut path = document_path(c)?;
            path.insert(0, i);
            Some(path)
        }),
    }
}

fn first_group<T>(node: &Node<T>) -> Option<&TabGroup<T>> {
    match node {
        Node::Document => None,
        Node::Tabs(g) => Some(g),
        Node::Split(s) => s.children.iter().find_map(first_group),
    }
}

fn node_mut<'a, P>(mut node: &'a mut Node<P>, path: &[usize]) -> Option<&'a mut Node<P>> {
    for &i in path {
        node = match node {
            Node::Split(s) => s.children.get_mut(i)?,
            _ => return None,
        };
    }
    Some(node)
}

fn find_in<P: PartialEq>(node: &Node<P>, palette: &P, path: &mut Path) -> Option<(Path, usize)> {
    match node {
        Node::Document => None,
        Node::Tabs(g) => g.position(palette).map(|i| (path.clone(), i)),
        Node::Split(s) => {
            for (i, child) in s.children.iter().enumerate() {
                path.push(i);
                let found = find_in(child, palette, path);
                path.pop();
                if found.is_some() {
                    return found;
                }
            }
            None
        }
    }
}

fn collect<'a, P>(node: &'a Node<P>, out: &mut Vec<&'a P>) {
    match node {
        Node::Document => {}
        Node::Tabs(g) => out.extend(g.tabs.iter()),
        Node::Split(s) => s.children.iter().for_each(|c| collect(c, out)),
    }
}

/// Puts `new` next to the node at `path`; as a sibling if the parent already splits along
/// the right axis.
fn insert_beside<P>(root: &mut Node<P>, path: &[usize], side: Side, new: Node<P>) {
    if let Some((&last, parent)) = path.split_last()
        && let Some(Node::Split(split)) = node_mut(root, parent)
        && split.axis == side.axis()
        && last < split.children.len()
    {
        let half = split.shares[last] / 2.0;
        split.shares[last] = half;
        let at = if side.is_start() { last } else { last + 1 };
        split.children.insert(at, new);
        split.shares.insert(at, half);
        return;
    }
    if let Some(target) = node_mut(root, path) {
        wrap(target, side, new, 0.5);
    }
}

/// Puts `new` along a whole edge, taking `share` of the length.
fn insert_edge<P>(root: &mut Node<P>, side: Side, new: Node<P>, share: f32) {
    let share = share.clamp(0.05, 0.95);
    if let Node::Split(split) = root
        && split.axis == side.axis()
    {
        let total: f32 = split.shares.iter().sum();
        for s in &mut split.shares {
            *s *= (1.0 - share) / total.max(f32::EPSILON);
        }
        if side.is_start() {
            split.children.insert(0, new);
            split.shares.insert(0, share);
        } else {
            split.children.push(new);
            split.shares.push(share);
        }
        return;
    }
    wrap(root, side, new, share);
}

/// Replaces `target` by a split of `new` (with `share`) and the old node.
fn wrap<P>(target: &mut Node<P>, side: Side, new: Node<P>, share: f32) {
    let old = std::mem::replace(target, Node::Document);
    let (children, shares) = if side.is_start() {
        (vec![new, old], vec![share, 1.0 - share])
    } else {
        (vec![old, new], vec![1.0 - share, share])
    };
    *target = Node::Split(Split { axis: side.axis(), children, shares });
}

/// Normalizes a subtree; returns `true` if it is empty and should be removed.
fn prune<P>(node: &mut Node<P>) -> bool {
    let Node::Split(split) = node else {
        return match node {
            Node::Tabs(g) => {
                g.active = g.active.min(g.tabs.len().saturating_sub(1));
                g.tabs.is_empty()
            }
            _ => false,
        };
    };
    if split.shares.len() != split.children.len() {
        split.shares = vec![1.0; split.children.len()];
    }
    let mut i = 0;
    while i < split.children.len() {
        if prune(&mut split.children[i]) {
            split.children.remove(i);
            split.shares.remove(i);
        } else {
            i += 1;
        }
    }
    for s in &mut split.shares {
        if !s.is_finite() || *s <= 0.0 {
            *s = 0.01;
        }
    }
    // Lift children that split along the same axis into this split.
    let mut i = 0;
    while i < split.children.len() {
        let same_axis = matches!(&split.children[i], Node::Split(c) if c.axis == split.axis);
        if !same_axis {
            i += 1;
            continue;
        }
        let share = split.shares.remove(i);
        if let Node::Split(child) = split.children.remove(i) {
            let total: f32 = child.shares.iter().sum::<f32>().max(f32::EPSILON);
            let n = child.children.len();
            for (k, (c, s)) in child.children.into_iter().zip(child.shares).enumerate() {
                split.children.insert(i + k, c);
                split.shares.insert(i + k, share * s / total);
            }
            i += n;
        }
    }
    let total: f32 = split.shares.iter().sum();
    if total > 0.0 {
        for s in &mut split.shares {
            *s /= total;
        }
    }
    match split.children.len() {
        0 => true,
        1 => {
            if let Some(only) = split.children.pop() {
                *node = only;
            }
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Ws = Workspace<&'static str>;

    /// Tree left | document | right.
    fn ide() -> Ws {
        Workspace::new(Node::row(vec![
            (0.2, Node::tabs(vec!["tree", "layers"])),
            (0.6, Node::Document),
            (0.2, Node::tabs(vec!["props"])),
        ]))
    }

    fn shares_sum(node: &Node<&str>) -> bool {
        match node {
            Node::Split(s) => (s.shares.iter().sum::<f32>() - 1.0).abs() < 1e-4 && s.children.iter().all(shares_sum),
            _ => true,
        }
    }

    #[test]
    fn builders_normalize() {
        let ws = ide();
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.children.len(), 3);
        assert!(shares_sum(&ws.root));
        assert_eq!(ws.find(&"props"), Some(Location::Docked { path: vec![2], index: 0 }));
    }

    #[test]
    fn nested_same_axis_is_flattened() {
        let ws: Ws = Workspace::new(Node::row(vec![
            (0.5, Node::row(vec![(1.0, Node::tabs(vec!["a"])), (1.0, Node::tabs(vec!["b"]))])),
            (0.5, Node::Document),
        ]));
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.children.len(), 3);
        assert!((s.shares[0] - 0.25).abs() < 1e-5);
    }

    #[test]
    fn removing_last_tab_collapses_the_split() {
        let mut ws = ide();
        assert!(ws.remove(&"props"));
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.children.len(), 2);
        assert!(shares_sum(&ws.root));
        assert!(!ws.remove(&"props"));
    }

    #[test]
    fn removing_everything_keeps_the_document() {
        let mut ws = ide();
        for p in ["tree", "layers", "props"] {
            ws.remove(&p);
        }
        assert_eq!(ws.root, Node::Document);
    }

    #[test]
    fn dock_into_group_moves_the_tab() {
        let mut ws = ide();
        assert!(ws.dock("props", DropTarget::Into { group: GroupRef::Docked(vec![0]), index: Some(1) }));
        assert_eq!(ws.node(&[0]), Some(&Node::Tabs(TabGroup { tabs: vec!["tree", "props", "layers"], active: 1 })));
    }

    #[test]
    fn reorder_within_group_to_the_right() {
        let mut ws = ide();
        // "tree" before index 2 means: after "layers".
        assert!(ws.dock("tree", DropTarget::Into { group: GroupRef::Docked(vec![0]), index: Some(2) }));
        assert_eq!(ws.node(&[0]), Some(&Node::Tabs(TabGroup { tabs: vec!["layers", "tree"], active: 1 })));
    }

    #[test]
    fn dock_beside_document_becomes_a_sibling_or_wraps() {
        let mut ws = ide();
        assert!(ws.dock("new", DropTarget::Beside { path: vec![1], side: Side::Left }));
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.children.len(), 4);
        assert_eq!(s.children[1], Node::tabs(vec!["new"]));
        assert!((s.shares[1] - 0.3).abs() < 1e-5);

        assert!(ws.dock("out", DropTarget::Beside { path: vec![2], side: Side::Bottom }));
        let Some(Node::Split(col)) = ws.node(&[2]) else { unreachable!() };
        assert_eq!(col.axis, Axis::Vertical);
        assert_eq!(col.children, vec![Node::Document, Node::tabs(vec!["out"])]);
    }

    #[test]
    fn dock_beside_own_single_tab_group_keeps_it_in_place() {
        let mut ws = ide();
        let before = ws.clone();
        assert!(ws.dock("props", DropTarget::Beside { path: vec![2], side: Side::Top }));
        assert_eq!(ws.root, before.root);
    }

    #[test]
    fn dock_at_edge() {
        let mut ws = ide();
        assert!(ws.dock("out", DropTarget::Edge(Side::Bottom)));
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.axis, Axis::Vertical);
        assert_eq!(s.children[1], Node::tabs(vec!["out"]));
        assert!((s.shares[1] - EDGE_SHARE).abs() < 1e-5);

        assert!(ws.dock("search", DropTarget::Edge(Side::Top)));
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.children.len(), 3);
        assert!(shares_sum(&ws.root));
    }

    #[test]
    fn invalid_target_falls_back_to_right_edge() {
        let mut ws = ide();
        assert!(!ws.dock("x", DropTarget::Into { group: GroupRef::Docked(vec![1]), index: None }));
        assert!(ws.contains(&"x"));
        assert!(!ws.dock("y", DropTarget::Beside { path: vec![7, 1], side: Side::Left }));
        assert!(ws.contains(&"y"));
    }

    #[test]
    fn float_and_dock_back() {
        let mut ws = ide();
        let id = ws.float("layers", [10.0, 20.0], [200.0, 100.0]);
        assert_eq!(ws.floating.len(), 1);
        assert_eq!(ws.floating[0].id, id);
        assert_eq!(ws.find(&"layers"), Some(Location::Floating { window: 0, index: 0 }));

        ws.dock("tree", DropTarget::Into { group: GroupRef::Floating(0), index: None });
        assert_eq!(ws.floating[0].group.tabs, vec!["layers", "tree"]);
        // Tree's old group is gone, the document moved to index 0.
        assert_eq!(ws.node(&[0]), Some(&Node::Document));

        assert!(ws.move_group(&GroupRef::Floating(0), DropTarget::Edge(Side::Left)));
        assert!(ws.floating.is_empty());
        assert_eq!(ws.node(&[0]), Some(&Node::Tabs(TabGroup { tabs: vec!["layers", "tree"], active: 1 })));
        let next = ws.float("props", [0.0, 0.0], [1.0, 1.0]);
        assert!(next > id);
    }

    #[test]
    fn auto_hide_and_restore() {
        let mut ws = ide();
        assert!(ws.auto_hide(&"layers", Side::Left, 240.0));
        assert_eq!(ws.auto_hide.left.len(), 1);
        assert_eq!(ws.auto_hide.left[0].tabs, vec!["tree", "layers"]);
        assert_eq!(ws.find(&"layers"), Some(Location::AutoHidden { side: Side::Left, group: 0, index: 1 }));
        assert!(!ws.activate(&"layers"));

        assert!(ws.restore(&"layers", 0.3));
        assert!(ws.auto_hide.left.is_empty());
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert_eq!(s.children[0], Node::Tabs(TabGroup { tabs: vec!["tree", "layers"], active: 1 }));
        assert!((s.shares[0] - 0.3).abs() < 1e-5);
    }

    #[test]
    fn remove_from_hidden_group() {
        let mut ws = ide();
        ws.auto_hide(&"props", Side::Right, 200.0);
        assert!(ws.remove(&"props"));
        assert!(ws.auto_hide.right.is_empty());
    }

    #[test]
    fn resize_keeps_minimum() {
        let mut ws = ide();
        ws.resize(&[], 0, -1.0, 0.05);
        let Node::Split(s) = &ws.root else { unreachable!() };
        assert!((s.shares[0] - 0.05).abs() < 1e-5);
        assert!((s.shares[1] - 0.75).abs() < 1e-5);
    }

    type Docs = Workspace<&'static str, u32>;

    #[test]
    fn documents_open_next_to_the_active_one() {
        let mut ws: Docs = Workspace::default();
        assert_eq!(ws.documents, Node::Tabs(TabGroup::default()));
        assert_eq!(ws.active_document, None);
        ws.open_document(1);
        ws.open_document(2);
        ws.activate_document(&1);
        ws.open_document(3);
        assert_eq!(ws.documents, Node::Tabs(TabGroup { tabs: vec![1, 3, 2], active: 1 }));
        assert_eq!(ws.active_document, Some(3));
        // Opening an open document only activates it.
        ws.open_document(2);
        assert_eq!(ws.documents(), vec![&1, &3, &2]);
        assert_eq!(ws.active_document, Some(2));
    }

    #[test]
    fn documents_split_and_close() {
        let mut ws: Docs = Workspace::default();
        for d in [1, 2, 3] {
            ws.open_document(d);
        }
        assert!(ws.move_document(3, DocTarget::Beside { path: vec![], side: Side::Right }));
        let Node::Split(s) = &ws.documents else { unreachable!() };
        assert_eq!(s.axis, Axis::Horizontal);
        assert_eq!(s.children, vec![Node::Tabs(TabGroup { tabs: vec![1, 2], active: 1 }), Node::tabs(vec![3])]);
        assert_eq!(ws.find_document(&3), Some(Location::Docked { path: vec![1], index: 0 }));

        // Closing the last document of a group removes the group; the other group's tab
        // becomes active.
        assert!(ws.close_document(&3));
        assert_eq!(ws.documents, Node::Tabs(TabGroup { tabs: vec![1, 2], active: 1 }));
        assert_eq!(ws.active_document, Some(2));
        assert!(ws.close_document(&2));
        assert_eq!(ws.active_document, Some(1));
        assert!(ws.close_document(&1));
        assert_eq!(ws.documents, Node::Tabs(TabGroup::default()));
        assert_eq!(ws.active_document, None);
        assert!(!ws.close_document(&1));
    }

    #[test]
    fn documents_reorder_and_bad_target() {
        let mut ws: Docs = Workspace::default();
        for d in [1, 2, 3] {
            ws.open_document(d);
        }
        assert!(ws.move_document(1, DocTarget::Into { group: GroupRef::Docked(vec![]), index: Some(3) }));
        assert_eq!(ws.documents(), vec![&2, &3, &1]);
        assert!(!ws.move_document(4, DocTarget::Into { group: GroupRef::Docked(vec![5]), index: None }));
        assert_eq!(ws.documents(), vec![&2, &3, &1, &4]);
        assert_eq!(ws.active_document, Some(4));
        assert!(!ws.move_document(5, DocTarget::Into { group: GroupRef::Floating(0), index: None }));
        assert_eq!(ws.documents(), vec![&2, &3, &1, &4, &5]);
    }

    #[test]
    fn documents_float_and_dock_back() {
        let mut ws: Docs = Workspace::default();
        for d in [1, 2, 3] {
            ws.open_document(d);
        }
        let id = ws.float_document(2, [10.0, 10.0], [300.0, 200.0]);
        assert_eq!(ws.floating_documents.len(), 1);
        assert_eq!(ws.floating_documents[0].id, id);
        assert_eq!(ws.find_document(&2), Some(Location::Floating { window: 0, index: 0 }));
        assert_eq!(ws.active_document, Some(2));
        assert_eq!(ws.documents(), vec![&1, &3, &2]);

        // Opening a document while a floating one is active puts it into the document area.
        ws.open_document(4);
        assert_eq!(ws.documents, Node::Tabs(TabGroup { tabs: vec![1, 3, 4], active: 2 }));

        assert!(ws.move_document(1, DocTarget::Into { group: GroupRef::Floating(0), index: Some(0) }));
        assert_eq!(ws.floating_documents[0].group, TabGroup { tabs: vec![1, 2], active: 0 });

        // Floating windows don't clash with palette window ids.
        let palette_window = ws.float("p", [0.0, 0.0], [10.0, 10.0]);
        assert!(palette_window > id);

        // Closing the active document of a floating window activates its next tab.
        assert!(ws.close_document(&1));
        assert_eq!(ws.active_document, Some(2));

        ws.float_document(3, [0.0, 0.0], [100.0, 100.0]);
        assert!(ws.move_document_window(1, DocTarget::Into { group: GroupRef::Floating(0), index: None }));
        assert_eq!(ws.floating_documents.len(), 1);
        assert_eq!(ws.floating_documents[0].group.tabs, vec![2, 3]);
        assert!(!ws.move_document_window(0, DocTarget::Into { group: GroupRef::Floating(0), index: None }));

        assert!(ws.move_document_window(0, DocTarget::Beside { path: vec![], side: Side::Right }));
        assert!(ws.floating_documents.is_empty());
        assert_eq!(ws.find_document(&3), Some(Location::Docked { path: vec![1], index: 1 }));
        assert_eq!(ws.active_document, Some(3));
    }

    #[test]
    fn all_documents_floating_leaves_an_empty_area() {
        let mut ws: Docs = Workspace::default();
        ws.open_document(1);
        ws.float_document(1, [0.0, 0.0], [100.0, 100.0]);
        assert_eq!(ws.documents, Node::Tabs(TabGroup::default()));
        assert_eq!(ws.active_document, Some(1));
        assert!(ws.move_document(1, DocTarget::Into { group: GroupRef::Docked(vec![]), index: None }));
        assert_eq!(ws.documents, Node::tabs(vec![1]));
        assert!(ws.floating_documents.is_empty());
    }

    #[test]
    fn maximize_follows_the_group() {
        let mut ws = ide();
        assert!(ws.maximize(Maximized::Group("layers")));
        assert_eq!(ws.maximized_path(), Some(vec![0]));
        // Docking elsewhere keeps it, the path follows.
        ws.dock("new", DropTarget::Edge(Side::Left));
        assert_eq!(ws.maximized_path(), Some(vec![1]));
        // Floating the palette ends it.
        ws.float("layers", [0.0, 0.0], [10.0, 10.0]);
        assert_eq!(ws.maximized, None);
        assert!(!ws.maximize(Maximized::Group("layers")));
        assert_eq!(ws.maximized, None);

        assert!(ws.maximize(Maximized::Documents));
        assert_eq!(ws.maximized_path(), Some(vec![2]));
    }

    #[test]
    fn retain_after_loading() {
        let mut ws: Docs = Workspace::new(ide().root);
        ws.float("float", [0.0, 0.0], [10.0, 10.0]);
        ws.auto_hide(&"props", Side::Right, 200.0);
        for d in [1, 2, 3, 4] {
            ws.open_document(d);
        }
        ws.move_document(3, DocTarget::Beside { path: vec![], side: Side::Bottom });
        ws.float_document(4, [0.0, 0.0], [10.0, 10.0]);

        ws.retain_palettes(|p| *p != "layers" && *p != "float" && *p != "props");
        assert_eq!(ws.palettes(), vec![&"tree"]);
        assert!(ws.floating.is_empty());
        assert!(ws.auto_hide.right.is_empty());

        ws.retain_documents(|d| *d != 3 && *d != 1 && *d != 4);
        assert_eq!(ws.documents, Node::tabs(vec![2]));
        assert!(ws.floating_documents.is_empty());
        assert_eq!(ws.active_document, Some(2));
    }

    #[test]
    fn windows_are_pulled_back_onto_the_screen() {
        let mut ws = ide();
        ws.float("a", [1500.0, -50.0], [300.0, 200.0]);
        ws.float("b", [100.0, 100.0], [2000.0, 200.0]);
        ws.float("c", [-280.0, 900.0], [300.0, 200.0]);
        ws.float("d", [10.0, 10.0], [100.0, 100.0]);
        assert!(ws.keep_windows_visible([0.0, 0.0], [1000.0, 800.0], 40.0));
        assert_eq!(ws.floating[0].pos, [960.0, 0.0]);
        assert_eq!(ws.floating[1].size, [1000.0, 200.0]);
        assert_eq!(ws.floating[1].pos, [100.0, 100.0]);
        // Partly outside on the left is fine as long as 40 points show.
        assert_eq!(ws.floating[2].pos, [-260.0, 760.0]);
        assert_eq!(ws.floating[3].pos, [10.0, 10.0]);
        assert!(!ws.keep_windows_visible([0.0, 0.0], [1000.0, 800.0], 40.0));
    }

    #[test]
    fn activate_and_remove_keep_active_index_valid() {
        let mut ws = ide();
        assert!(ws.activate(&"layers"));
        ws.remove(&"layers");
        assert_eq!(ws.node(&[0]), Some(&Node::tabs(vec!["tree"])));
        assert_eq!(ws.palettes(), vec![&"tree", &"props"]);
    }
}

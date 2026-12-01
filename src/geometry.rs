//! Rectangles for the docking tree and the drop compass. Pure functions, no painting.

use egui::{Pos2, Rect, pos2, vec2};

use crate::model::{Axis, Node, Path, Side};

/// What a leaf of the tree shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafKind {
    Document,
    Tabs,
}

/// A leaf of the tree with its rectangle.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaf {
    pub path: Path,
    pub rect: Rect,
    pub kind: LeafKind,
}

/// The gap between child `index` and `index + 1` of the split at `split`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Separator {
    pub split: Path,
    pub index: usize,
    pub rect: Rect,
    pub axis: Axis,
    /// Length of the split without the gaps; a share of 1 is this many points.
    pub length: f32,
}

/// Divides `rect` along `axis` by `shares`, with `gap` points between the parts.
pub(crate) fn split_rects(rect: Rect, axis: Axis, shares: &[f32], gap: f32) -> Vec<Rect> {
    let n = shares.len();
    let (start, end) = match axis {
        Axis::Horizontal => (rect.left(), rect.right()),
        Axis::Vertical => (rect.top(), rect.bottom()),
    };
    let avail = available(rect, axis, n, gap);
    let mut at = start;
    let mut out = Vec::with_capacity(n);
    for (i, share) in shares.iter().enumerate() {
        let len = if i + 1 == n { (end - at).max(0.0) } else { (avail * share).round().max(0.0) };
        out.push(match axis {
            Axis::Horizontal => Rect::from_min_max(pos2(at, rect.top()), pos2(at + len, rect.bottom())),
            Axis::Vertical => Rect::from_min_max(pos2(rect.left(), at), pos2(rect.right(), at + len)),
        });
        at += len + gap;
    }
    out
}

fn available(rect: Rect, axis: Axis, n: usize, gap: f32) -> f32 {
    let len = match axis {
        Axis::Horizontal => rect.width(),
        Axis::Vertical => rect.height(),
    };
    (len - gap * n.saturating_sub(1) as f32).max(0.0)
}

/// Lays out the tree in `rect`.
pub(crate) fn layout<P>(
    node: &Node<P>,
    rect: Rect,
    gap: f32,
    path: &mut Path,
    leaves: &mut Vec<Leaf>,
    separators: &mut Vec<Separator>,
) {
    match node {
        Node::Document => leaves.push(Leaf { path: path.clone(), rect, kind: LeafKind::Document }),
        Node::Tabs(_) => leaves.push(Leaf { path: path.clone(), rect, kind: LeafKind::Tabs }),
        Node::Split(split) => {
            let rects = split_rects(rect, split.axis, &split.shares, gap);
            let length = available(rect, split.axis, rects.len(), gap);
            for (i, (child, r)) in split.children.iter().zip(&rects).enumerate() {
                path.push(i);
                layout(child, *r, gap, path, leaves, separators);
                path.pop();
                if let Some(next) = rects.get(i + 1) {
                    let sep = match split.axis {
                        Axis::Horizontal => Rect::from_min_max(pos2(r.right(), r.top()), pos2(next.left(), r.bottom())),
                        Axis::Vertical => Rect::from_min_max(pos2(r.left(), r.bottom()), pos2(r.right(), next.top())),
                    };
                    separators.push(Separator { split: path.clone(), index: i, rect: sep, axis: split.axis, length });
                }
            }
        }
    }
}

/// The part of `rect` on `side` that is `fraction` of its width or height.
pub(crate) fn side_part(rect: Rect, side: Side, fraction: f32) -> Rect {
    let w = rect.width() * fraction;
    let h = rect.height() * fraction;
    match side {
        Side::Left => Rect::from_min_max(rect.min, pos2(rect.left() + w, rect.bottom())),
        Side::Right => Rect::from_min_max(pos2(rect.right() - w, rect.top()), rect.max),
        Side::Top => Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + h)),
        Side::Bottom => Rect::from_min_max(pos2(rect.left(), rect.bottom() - h), rect.max),
    }
}

/// The buttons of a drop compass around `center`: `None` is the middle (as tabs), the sides
/// split the target. `sides` and `middle` switch the two kinds on.
pub(crate) fn compass(center: Pos2, button: f32, sides: bool, middle: bool) -> Vec<(Option<Side>, Rect)> {
    let step = button + 4.0;
    let size = vec2(button, button);
    let mut out = Vec::new();
    if middle {
        out.push((None, Rect::from_center_size(center, size)));
    }
    if sides {
        for side in Side::ALL {
            let offset = match side {
                Side::Left => vec2(-step, 0.0),
                Side::Right => vec2(step, 0.0),
                Side::Top => vec2(0.0, -step),
                Side::Bottom => vec2(0.0, step),
            };
            out.push((Some(side), Rect::from_center_size(center + offset, size)));
        }
    }
    out
}

/// The four buttons for docking along a whole edge of `area`.
pub(crate) fn edge_buttons(area: Rect, button: f32) -> [(Side, Rect); 4] {
    let margin = 8.0 + button / 2.0;
    let size = vec2(button, button);
    let c = area.center();
    Side::ALL.map(|side| {
        let center = match side {
            Side::Left => pos2(area.left() + margin, c.y),
            Side::Right => pos2(area.right() - margin, c.y),
            Side::Top => pos2(c.x, area.top() + margin),
            Side::Bottom => pos2(c.x, area.bottom() - margin),
        };
        (side, Rect::from_center_size(center, size))
    })
}

/// The edge of `area` nearest to `rect`, judged by the centre.
pub(crate) fn nearest_side(area: Rect, rect: Rect) -> Side {
    let c = rect.center();
    let candidates = [
        (Side::Left, c.x - area.left()),
        (Side::Right, area.right() - c.x),
        (Side::Top, c.y - area.top()),
        (Side::Bottom, area.bottom() - c.y),
    ];
    let mut best = candidates[0];
    for cand in candidates {
        if cand.1 < best.1 {
            best = cand;
        }
    }
    best.0
}

/// Tab index before which something dropped at `x` goes.
pub(crate) fn insert_index(tabs: &[Rect], x: f32) -> usize {
    tabs.iter().filter(|r| r.center().x < x).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }

    #[test]
    fn split_fills_the_rect() {
        let rects = split_rects(r(0.0, 0.0, 104.0, 50.0), Axis::Horizontal, &[0.25, 0.75], 4.0);
        assert_eq!(rects, vec![r(0.0, 0.0, 25.0, 50.0), r(29.0, 0.0, 104.0, 50.0)]);
    }

    #[test]
    fn layout_collects_leaves_and_separators() {
        let root: Node<u8> = Node::row(vec![
            (0.5, Node::tabs(vec![1])),
            (0.5, Node::column(vec![(0.5, Node::Document), (0.5, Node::tabs(vec![2]))])),
        ]);
        let (mut leaves, mut seps) = (Vec::new(), Vec::new());
        layout(&root, r(0.0, 0.0, 204.0, 104.0), 4.0, &mut Vec::new(), &mut leaves, &mut seps);
        assert_eq!(leaves.len(), 3);
        assert_eq!(leaves[1], Leaf { path: vec![1, 0], rect: r(104.0, 0.0, 204.0, 50.0), kind: LeafKind::Document });
        assert_eq!(seps.len(), 2);
        assert_eq!(seps[0].rect, r(100.0, 0.0, 104.0, 104.0));
        assert_eq!(seps[1].split, vec![1]);
        assert_eq!(seps[1].length, 100.0);
    }

    #[test]
    fn helpers() {
        let area = r(0.0, 0.0, 100.0, 100.0);
        assert_eq!(side_part(area, Side::Bottom, 0.25), r(0.0, 75.0, 100.0, 100.0));
        assert_eq!(nearest_side(area, r(80.0, 10.0, 95.0, 90.0)), Side::Right);
        assert_eq!(compass(pos2(50.0, 50.0), 20.0, true, false).len(), 4);
        assert_eq!(insert_index(&[r(0.0, 0.0, 10.0, 5.0), r(10.0, 0.0, 20.0, 5.0)], 12.0), 1);
    }
}

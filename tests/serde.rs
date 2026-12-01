//! Layouts survive a round trip through serde (`cargo test --features serde`).
#![cfg(feature = "serde")]

use egui_palettes::{DocTarget, DropTarget, Node, Side, Workspace};

#[test]
fn round_trip() {
    let mut ws: Workspace<String, u32> =
        Workspace::new(Node::row(vec![(0.3, Node::tabs(vec!["a".to_owned()])), (0.7, Node::Document)]));
    ws.dock("b".to_owned(), DropTarget::Edge(Side::Bottom));
    ws.float("c".to_owned(), [1.0, 2.0], [300.0, 200.0]);
    ws.auto_hide(&"b".to_owned(), Side::Bottom, 180.0);
    ws.open_document(1);
    ws.open_document(2);
    ws.move_document(2, DocTarget::Beside { path: vec![], side: Side::Bottom });

    let json = serde_json::to_string(&ws).expect("serialize");
    let back: Workspace<String, u32> = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, ws);
}

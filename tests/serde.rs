//! Layouts survive a round trip through serde (`cargo test --features serde`).
#![cfg(feature = "serde")]

use egui_palettes::{DocTarget, DropTarget, Maximized, Node, Side, Workspace};

#[test]
fn round_trip() {
    let mut ws: Workspace<String, u32> =
        Workspace::new(Node::row(vec![(0.3, Node::tabs(vec!["a".to_owned()])), (0.7, Node::Document)]));
    ws.dock("b".to_owned(), DropTarget::Edge(Side::Bottom));
    ws.float("c".to_owned(), [1.0, 2.0], [300.0, 200.0]);
    ws.auto_hide(&"b".to_owned(), Side::Bottom, 180.0);
    ws.open_document(1);
    ws.open_document(2);
    ws.open_document(3);
    ws.move_document(2, DocTarget::Beside { path: vec![], side: Side::Bottom });
    ws.float_document(3, [5.0, 6.0], [400.0, 300.0]);
    ws.maximize(Maximized::Group("a".to_owned()));

    let json = serde_json::to_string(&ws).expect("serialize");
    let back: Workspace<String, u32> = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, ws);
}

/// Layouts saved by version 0.1 have no floating documents and nothing maximized.
#[test]
fn layout_of_version_0_1_loads() {
    let json = r#"{"root":"Document","documents":{"Tabs":{"tabs":[1],"active":0}},"active_document":1,
        "floating":[],"auto_hide":{"left":[],"right":[],"top":[],"bottom":[]},"next_window_id":1}"#;
    let ws: Workspace<String, u32> = serde_json::from_str(json).expect("deserialize");
    assert!(ws.floating_documents.is_empty());
    assert_eq!(ws.maximized, None);
    assert_eq!(ws.documents(), vec![&1]);
}

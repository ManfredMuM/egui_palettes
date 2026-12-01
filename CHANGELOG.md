# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses
[Semantic Versioning](https://semver.org/); before 1.0 every minor version may break the API.

## [Unreleased]

## [0.1.0] - 2026-12-01

First release.

- Palettes dock around a document area or into each other as tabs; separators resize them.
- Drop compass with preview for tabs and whole tab bars, edge buttons for the whole
  workspace, insertion into tab bars.
- Floating windows: move by the tab bar, resize at the corner, dock again by dragging.
- Auto-hide side bars with fly-outs; the pin docks a group back.
- Document tabs in the document area, which can be split by dragging; `open_document`,
  `close_document`, `move_document`, `activate_document`, `active_document`.
- `Workspace<P, D>` as plain data, serializable with the `serde` feature; helpers for loaded
  layouts: `retain_palettes`, `retain_documents`, `keep_windows_visible`.
- `Style` derived from the egui theme.

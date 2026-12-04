# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses
[Semantic Versioning](https://semver.org/); before 1.0 every minor version may break the API.

## [Unreleased]

## [0.3.1] - 2026-12-04

### Added

- Native document windows (`WorkspaceView::native_windows`) behave as in Visual Studio: they
  show in the task bar and have buttons to minimize, maximize (or restore) and close at the end
  of their tab bar; double-clicking the bar maximizes too. Moving a maximized window restores
  it. Palette windows stay tool windows: not in the task bar, without these buttons and without
  the `WS_MINIMIZEBOX` style on Windows, by which an application can give them an owner.

## [0.3.0] - 2026-12-04

### Added

- `Style::tab_outline`: the line under the tab bar runs around the visible tab of the focused
  group instead of filling it with `accent`. Quieter in dark themes, whose accent is often light.
  Off by default.
- `Style::tab_corner_radius`: radius of the top corners of tabs (3 as before).

### Changed

- `Style` has two new public fields: code that builds a `Style` literal without
  `..Style::from_egui(..)` has to add them.

## [0.2.2] - 2026-12-02

### Added

- Tab menus: a right click on a tab opens a menu filled by `Behavior::document_menu`
  (documents, shown when `Behavior::has_document_menu`) or `Behavior::menu` (palettes, with
  `Behavior::has_menu`). Off by default, so existing implementations keep working.

## [0.2.1] - 2026-12-02

### Added

- Palette icons: `Behavior::has_icon` and `Behavior::paint_icon` paint an icon before the
  title in the tab, the side bar and the fly-out. Both have defaults, so existing
  implementations keep working.

## [0.2.0] - 2026-12-01

### Added

- Floating document windows: a document dropped outside a document group floats; its tab bar
  moves it and drops it onto a document group again. `Workspace::floating_documents`,
  `float_document`, `move_document_window`.
- `WorkspaceView::native_windows`: floating windows as native windows of the operating
  system (egui viewports), where the backend supports it.
- Maximizing: double-clicking a tab bar lets the group or the document area fill the
  workspace. `Workspace::maximized`, `maximize`, `maximized_path`, `Maximized`.
- Overflow menu for tab bars that are too narrow; the visible tab always shows.
- Ctrl+Tab / Ctrl+Shift+Tab switcher between documents and palettes;
  `WorkspaceView::keyboard` turns it off.

### Changed

- `DocTarget::Into` takes a `group: GroupRef` instead of a `path`.
- `Workspace::find_document` returns a `Location` (docked or floating).
- `Workspace::document_group` takes a `GroupRef`.
- A document dropped outside the document groups floats instead of staying where it was.
- Layouts saved by 0.1 still load (the new fields default to empty).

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

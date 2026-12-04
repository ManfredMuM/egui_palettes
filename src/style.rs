//! Sizes and colours of the workspace.

use egui::{Color32, FontId, Shadow};

/// Look of a workspace. [`Style::from_egui`] derives one from the current egui visuals; change
/// fields afterwards to match your application.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// Height of a tab bar.
    pub tab_height: f32,
    /// Horizontal padding inside a tab.
    pub tab_padding: f32,
    /// Size of the close and pin buttons.
    pub button_size: f32,
    /// Width of the separators between docked parts.
    pub gap: f32,
    /// Thickness of an auto-hide side bar.
    pub side_bar: f32,
    /// Size of a drop compass button.
    pub compass_button: f32,
    /// Smallest width or height a docked part can be resized to.
    pub min_size: f32,
    /// Margin around palette contents.
    pub body_margin: f32,
    /// Radius of the top corners of tabs.
    pub tab_corner_radius: u8,
    /// Font of tab titles.
    pub font: FontId,

    /// Colour of the separators between docked parts.
    pub separator_fill: Color32,
    /// Background of tab bars and side bars.
    pub bar_fill: Color32,
    /// Background behind palette contents.
    pub body_fill: Color32,
    /// Background of the visible tab of a group that does not have the focus.
    pub tab_active_fill: Color32,
    /// Background of a hovered tab.
    pub tab_hover_fill: Color32,
    /// Highlight: the focused group, hovered compass buttons, open fly-outs.
    pub accent: Color32,
    /// Tab titles.
    pub text: Color32,
    /// Title of the visible tab.
    pub text_active: Color32,
    /// Text on [`Self::accent`].
    pub text_on_accent: Color32,
    /// Lines around floating windows, fly-outs and compass buttons.
    pub border: Color32,
    /// Background of compass buttons.
    pub compass_fill: Color32,
    /// Area that a drop would fill.
    pub preview_fill: Color32,
    /// Shadow of floating windows and fly-outs.
    pub shadow: Shadow,
    /// The line under the tab bar runs around the visible tab instead of filling it.
    pub tab_outline: bool,
}

impl Style {
    /// A style matching egui's visuals.
    pub fn from_egui(style: &egui::Style) -> Self {
        let v = &style.visuals;
        let accent = v.selection.bg_fill;
        Self {
            tab_height: 24.0,
            tab_padding: 8.0,
            button_size: 14.0,
            gap: 4.0,
            side_bar: 22.0,
            compass_button: 30.0,
            min_size: 40.0,
            body_margin: 4.0,
            tab_corner_radius: 3,
            font: egui::TextStyle::Body.resolve(style),
            separator_fill: v.widgets.noninteractive.bg_stroke.color,
            bar_fill: v.extreme_bg_color,
            body_fill: v.panel_fill,
            tab_active_fill: v.widgets.inactive.weak_bg_fill,
            tab_hover_fill: v.widgets.hovered.weak_bg_fill,
            accent,
            text: v.weak_text_color(),
            text_active: v.strong_text_color(),
            text_on_accent: v.selection.stroke.color,
            border: v.window_stroke.color,
            compass_fill: v.window_fill,
            preview_fill: accent.gamma_multiply(0.25),
            shadow: v.window_shadow,
            tab_outline: false,
        }
    }
}

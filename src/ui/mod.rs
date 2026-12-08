pub(crate) mod main_view;
mod picker;
mod settings;

use crate::{
    app::Manager,
    config::{Accent, Theme},
};
use std::time::Duration;
use windows_reactor::*;

pub(crate) const TITLE_HEIGHT: f64 = 48.0;
// Align XAML content with the native Tall caption glyphs.
const CAPTION_OPTICAL_OFFSET: f64 = 1.0;
const TITLEBAR_DRAG_TAIL: f64 = 48.0;
pub(crate) const SIDEBAR_WIDTH: f64 = 240.0;
pub(crate) const COMPACT_SIDEBAR_WIDTH: f64 = 64.0;
pub(crate) const NOTICE_TOP: f64 = 64.0;
const NOTICE_WIDTH: f64 = 480.0;
const NOTICE_MIN_HEIGHT: f64 = 48.0;
const NOTICE_ACTION_WIDTH: f64 = 80.0;
pub(crate) const NOTICE_TRAVEL: f64 = 8.0;
// Segoe's Chinese text ink sits one DIP below its line-box center.
const TEXT_OPTICAL_OFFSET: f64 = 1.0;
// The 16 DIP semibold brand needs a larger ink correction beside the bitmap logo.
const BRAND_TEXT_OPTICAL_OFFSET: f64 = 2.0;
pub(crate) const SIDEBAR_DURATION: Duration = Duration::from_millis(240);
pub(crate) const NOTICE_ENTER: Duration = Duration::from_millis(200);
pub(crate) const NOTICE_EXIT: Duration = Duration::from_millis(160);
const NAV_DURATION: Duration = Duration::from_millis(120);
pub(crate) const POPUP_ENTER: Duration = Duration::from_millis(140);
pub(crate) const NAV_SELECTION_DURATION: Duration = Duration::from_millis(220);
const SIDEBAR_HEADER_HEIGHT: f64 = 64.0;

const SPACE_4: f64 = 4.0;
const SPACE_8: f64 = 8.0;
const SPACE_12: f64 = 12.0;
const SPACE_16: f64 = 16.0;
const SPACE_24: f64 = 24.0;
const SPACE_32: f64 = 32.0;
const NAV_GLYPH_SLOT: f64 = 24.0;
const ICON_SIZE: f64 = 16.0;
const CONTROL_HEIGHT: f64 = 40.0;
const TOOL_BUTTON_SIZE: f64 = 32.0;
const TOOL_ICON_SIZE: f64 = 12.0;
pub(crate) const NAV_ROW_HEIGHT: f64 = 48.0;
const COMPACT_CONTENT_WIDTH: f64 = 48.0;
const FONT_CAPTION: f64 = 12.0;
const FONT_NAV: f64 = 14.0;
const FONT_BADGE: f64 = 12.0;
const FONT_BODY: f64 = 14.0;
const FONT_TOOLBAR: f64 = 15.0;
const FONT_SECTION: f64 = 16.0;
const FONT_TITLE: f64 = 24.0;
const LINE_LABEL: f64 = 20.0;
const RADIUS_CONTROL: f64 = 8.0;
const RADIUS_CARD: f64 = 12.0;
const RADIUS_PANEL: f64 = RADIUS_CONTROL + SPACE_8;
const STROKE_WIDTH: f64 = 1.0;
const DESKTOP_COLUMNS_WIDTH: f64 = 560.0;
const CANDIDATE_ROW_HEIGHT: f64 = 72.0;
const FIELD_WIDTH: f64 = 240.0;
const SETTINGS_ROW_HEIGHT: f64 = 56.0;
const SETTINGS_MAX_WIDTH: f64 = 800.0;
const SIDEBAR_FOOTER_PADDING: f64 = SPACE_16;
const LAUNCH_COUNT_WIDTH: f64 = 64.0;
const DIALOG_MIN_WIDTH: f64 = 280.0;
const DIALOG_MAX_WIDTH: f64 = 480.0;
const DIALOG_ACTION_WIDTH: f64 = 112.0;

fn settings_content_width(viewport_width: f64) -> f64 {
    (viewport_width - SPACE_24 * 2.0).clamp(0.0, SETTINGS_MAX_WIDTH)
}

// Dark roles follow design.md; light roles preserve the same hierarchy and readable contrast.
const DARK_COLORS: [u32; 22] = [
    0x101114, 0x17181b, 0x1d1e22, 0xe6e8ec, 0xb3bac6, 0x343740, 0x5e6ad2, 0xffffff, 0x47bb68,
    0x1d2922, 0x282a30, 0x23252b, 0x282a30, 0x343740, 0x5e6ad2, 0x5e69d1, 0xb3bac6, 0x565b66,
    0x9ca7ff, 0x3b3e48, 0xe5b955, 0xff8c82,
];
const LIGHT_COLORS: [u32; 22] = [
    0xf3f4f6, 0xe9ebef, 0xf9fafb, 0x202126, 0x4d5460, 0xd1d5dd, 0x5e6ad2, 0xffffff, 0x18752d,
    0xe8f1e9, 0xd4d8e0, 0xf9fafb, 0xdde1e8, 0xccd3de, 0x5e6ad2, 0x5e69d1, 0x4d5460, 0xb1b8c4,
    0x5e69d1, 0xc3cbd7, 0x896000, 0xb42318,
];

struct Palette {
    background: Brush,
    sidebar: Brush,
    surface: Brush,
    text: Brush,
    secondary: Brush,
    separator: Brush,
    accent: Brush,
    on_accent: Brush,
    success: Brush,
    success_surface: Brush,
    muted_surface: Brush,
    control: Brush,
    hover: Brush,
    pressed: Brush,
    accent_hover: Brush,
    accent_pressed: Brush,
    subtle: Brush,
    strong_separator: Brush,
    focus: Brush,
    selected_hover: Brush,
    warning: Brush,
    error: Brush,
}

fn theme_colors(dark: bool, accent: Accent) -> [u32; 22] {
    let mut colors = if dark { DARK_COLORS } else { LIGHT_COLORS };
    let (base, pressed, light_focus) = match accent {
        Accent::Violet => (0x5e6ad2, 0x515cbe, 0x9ca7ff),
        Accent::Blue => (0x2563eb, 0x1d4ed8, 0x93baff),
        Accent::Green => (0x167049, 0x105b3a, 0x79d9a7),
        Accent::Rose => (0xbe3455, 0x9f2745, 0xff9db3),
    };
    colors[6] = base;
    colors[14] = base;
    colors[15] = pressed;
    colors[18] = if dark { light_focus } else { base };
    colors
}

fn notice_surface(foreground: Brush, surface: Brush) -> Brush {
    match (foreground, surface) {
        (Brush::Solid(ink), Brush::Solid(base)) => {
            let tint = |a: u8, b: u8| ((u16::from(a) + 9 * u16::from(b)) / 10) as u8;
            Color::rgb(
                tint(ink.r, base.r),
                tint(ink.g, base.g),
                tint(ink.b, base.b),
            )
            .into()
        }
        _ => surface,
    }
}

fn notice_link_color(dark: bool) -> Color {
    if dark {
        Color::rgb(0x71, 0xdc, 0xe5)
    } else {
        Color::rgb(0x00, 0x67, 0x75)
    }
}

fn palette(app: &Manager) -> Palette {
    if app.appearance.high_contrast {
        return Palette {
            background: ThemeBrush::SolidBackground.into(),
            sidebar: ThemeBrush::SolidBackground.into(),
            surface: ThemeBrush::CardBackground.into(),
            text: ThemeBrush::PrimaryText.into(),
            secondary: ThemeBrush::PrimaryText.into(),
            separator: ThemeBrush::CardStroke.into(),
            accent: ThemeBrush::Accent.into(),
            on_accent: ThemeBrush::SolidBackground.into(),
            success: ThemeBrush::PrimaryText.into(),
            success_surface: ThemeBrush::CardBackground.into(),
            muted_surface: ThemeBrush::CardBackground.into(),
            control: ThemeBrush::CardBackground.into(),
            hover: ThemeBrush::CardBackground.into(),
            pressed: ThemeBrush::CardBackground.into(),
            accent_hover: ThemeBrush::Accent.into(),
            accent_pressed: ThemeBrush::Accent.into(),
            subtle: ThemeBrush::PrimaryText.into(),
            strong_separator: ThemeBrush::CardStroke.into(),
            focus: ThemeBrush::Accent.into(),
            selected_hover: ThemeBrush::CardBackground.into(),
            warning: ThemeBrush::PrimaryText.into(),
            error: ThemeBrush::SystemCritical.into(),
        };
    }
    let dark = match app.theme() {
        Theme::System => app.appearance.dark,
        Theme::Dark => true,
        Theme::Light => false,
    };
    let colors = theme_colors(dark, app.accent());
    let [
        background,
        sidebar,
        surface,
        text,
        secondary,
        separator,
        accent,
        on_accent,
        success,
        success_surface,
        muted_surface,
        control,
        hover,
        pressed,
        accent_hover,
        accent_pressed,
        subtle,
        strong_separator,
        focus,
        selected_hover,
        warning,
        error,
    ] = colors.map(|rgb| Brush::from(Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)));
    Palette {
        background,
        sidebar,
        surface,
        text,
        secondary,
        separator,
        accent,
        on_accent,
        success,
        success_surface,
        muted_surface,
        control,
        hover,
        pressed,
        accent_hover,
        accent_pressed,
        subtle,
        strong_separator,
        focus,
        selected_hover,
        warning,
        error,
    }
}

fn accent_button(app: &Manager, text: &str) -> Button {
    button(app, text).style(ButtonStyle::Accent)
}

fn navigation_button(app: &Manager, selected: bool) -> Button {
    let colors = palette(app);
    let mut resources = button_resources(app);
    if !app.appearance.high_contrast {
        for key in [
            "SubtleButtonBackgroundPointerOver",
            "SubtleButtonBorderBrushPointerOver",
        ] {
            if let Brush::Solid(color) = if selected {
                colors.selected_hover
            } else {
                colors.hover
            } {
                resources = resources.set(key, color);
            }
        }
    }
    button(app, "")
        .style(ButtonStyle::Subtle)
        .resource_overrides(resources)
        .background(if selected {
            colors.pressed
        } else {
            colors.sidebar
        })
}

fn navigation_bounds(position: f64, index: usize) -> (f64, f64) {
    let top = position + SPACE_4;
    let row_top = index as f64 * NAV_ROW_HEIGHT;
    (
        top.max(row_top),
        (top + CONTROL_HEIGHT).min(row_top + NAV_ROW_HEIGHT),
    )
}

fn navigation_surface(app: &Manager, index: usize) -> View {
    let top = app.navigation_position() + SPACE_4;
    let row_top = index as f64 * NAV_ROW_HEIGHT;
    let (start, end) = navigation_bounds(app.navigation_position(), index);
    Border::new()
        .automation_id(format!("navigation.surface.{index}"))
        .automation_name("导航激活背景")
        .height((end - start).max(0.0))
        .margin(Thickness::new(
            0.0,
            (start - row_top).clamp(0.0, NAV_ROW_HEIGHT),
            0.0,
            0.0,
        ))
        .vertical_alignment(VerticalAlignment::Top)
        .corner_radius(CornerRadius::new(
            if start == top { RADIUS_CONTROL } else { 0.0 },
            if start == top { RADIUS_CONTROL } else { 0.0 },
            if end == top + CONTROL_HEIGHT {
                RADIUS_CONTROL
            } else {
                0.0
            },
            if end == top + CONTROL_HEIGHT {
                RADIUS_CONTROL
            } else {
                0.0
            },
        ))
        .background(palette(app).pressed)
        .is_hit_test_visible(false)
        .into()
}

fn moving_navigation_button(app: &Manager, selected: bool) -> Button {
    if app.appearance.high_contrast {
        return navigation_button(app, selected);
    }
    let mut resources = button_resources(app);
    for key in [
        "SubtleButtonBackground",
        "SubtleButtonBackgroundPointerOver",
        "SubtleButtonBackgroundPressed",
        "SubtleButtonBorderBrush",
        "SubtleButtonBorderBrushPointerOver",
        "SubtleButtonBorderBrushPressed",
    ] {
        resources = resources.set(key, Color::argb(0, 0, 0, 0));
    }
    button(app, "")
        .style(ButtonStyle::Subtle)
        .background(Color::argb(0, 0, 0, 0))
        .resource_overrides(resources)
}

fn navigation_hover_surface(app: &Manager, index: usize, selected: bool) -> Border {
    Border::new()
        .height(CONTROL_HEIGHT)
        .margin(Thickness::xy(0.0, SPACE_4))
        .corner_radius(RADIUS_CONTROL)
        .background(if selected {
            palette(app).selected_hover
        } else {
            palette(app).hover
        })
        .opacity(if app.navigation_hover == Some(index) {
            1.0
        } else {
            0.0
        })
        .opacity_transition(if app.appearance.animations {
            NAV_DURATION
        } else {
            Duration::ZERO
        })
        .is_hit_test_visible(false)
}

fn badge(text: &str, foreground: Brush, background: Brush) -> Border {
    Border::new()
        .padding(Thickness::xy(SPACE_8, 2.0))
        .corner_radius(SPACE_4)
        .background(background)
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            TextBlock::new()
                .text(text)
                .font_size(FONT_BADGE)
                .foreground(foreground),
        )
}

fn button_resources(app: &Manager) -> ResourceOverrides {
    let mut resources = ResourceOverrides::new();
    // Keep Windows' contrast and disabled/focus states; override only the design's active colors.
    if !app.appearance.high_contrast {
        let colors = palette(app);
        for (key, brush) in [
            ("ButtonBackground", colors.control),
            ("ButtonBackgroundPointerOver", colors.hover),
            ("ButtonBackgroundPressed", colors.pressed),
            ("ButtonForeground", colors.text),
            ("ButtonForegroundPointerOver", colors.text),
            ("ButtonForegroundPressed", colors.text),
            ("ButtonBorderBrush", colors.separator),
            ("ButtonBorderBrushPointerOver", colors.strong_separator),
            ("ButtonBorderBrushPressed", colors.strong_separator),
            // Opaque resting brushes avoid WinUI's transparent-to-solid hover brightness spike.
            ("SubtleButtonBackground", colors.surface),
            ("SubtleButtonBackgroundPointerOver", colors.hover),
            ("SubtleButtonBackgroundPressed", colors.pressed),
            ("SubtleButtonBorderBrushPointerOver", colors.hover),
            ("SubtleButtonBorderBrushPressed", colors.pressed),
            ("SubtleButtonForeground", colors.secondary),
            ("SubtleButtonForegroundPointerOver", colors.secondary),
            ("SubtleButtonForegroundPressed", colors.secondary),
            ("AccentButtonBackground", colors.accent),
            ("AccentButtonBackgroundPointerOver", colors.accent_hover),
            ("AccentButtonBackgroundPressed", colors.accent_pressed),
            ("AccentButtonForeground", colors.on_accent),
            ("AccentButtonForegroundPointerOver", colors.on_accent),
            ("AccentButtonForegroundPressed", colors.on_accent),
            ("AccentButtonBorderBrush", colors.accent),
            ("AccentButtonBorderBrushPointerOver", colors.focus),
            ("AccentButtonBorderBrushPressed", colors.accent_pressed),
            ("FocusStrokeColorOuter", colors.focus),
        ] {
            if let Brush::Solid(color) = brush {
                resources = resources.set(key, color);
            }
        }
    }
    resources
}

pub(super) fn button(app: &Manager, text: impl AsRef<str>) -> Button {
    Button::new()
        .corner_radius(RADIUS_CONTROL)
        .min_height(CONTROL_HEIGHT)
        .padding(Thickness::xy(SPACE_16, SPACE_4))
        .vertical_alignment(VerticalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .resource_overrides(button_resources(app))
        .content(button_text(text))
}

fn button_text(text: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_family("Segoe UI")
        .font_size(FONT_NAV)
        .font_weight(FontWeight::MEDIUM)
        .character_spacing(0)
        .vertical_alignment(VerticalAlignment::Center)
}

pub(super) fn body_text(app: &Manager, text: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_family("Segoe UI")
        .font_size(FONT_BODY)
        .foreground(palette(app).text)
        .text_wrapping(TextWrapping::Wrap)
}

pub(super) fn icon(symbol: Symbol, size: f64) -> Viewbox {
    // SymbolIcon keeps its natural glyph size; scale it rather than clipping its layout box.
    let glyph: View = if matches!(symbol, Symbol::Refresh) {
        // Reserve the glyph's full metrics before scaling so Refresh's lower arc is not clipped.
        FontIcon::new()
            .glyph("\u{e72c}")
            .font_size(size)
            .width(size + SPACE_4)
            .height(size + SPACE_4)
            .into()
    } else {
        SymbolIcon::new().symbol(symbol).into()
    };
    Viewbox::new()
        .width(size)
        .height(size)
        .stretch(Stretch::Uniform)
        .content(glyph)
}

pub(super) fn icon_label(symbol: Symbol, text: impl AsRef<str>) -> View {
    label_with_icon(icon(symbol, ICON_SIZE), text, ICON_SIZE + SPACE_4)
}

fn toolbar_label(symbol: Symbol, text: &str) -> View {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(SPACE_8)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            icon(symbol, TOOL_ICON_SIZE)
                .vertical_alignment(VerticalAlignment::Center)
                .margin(Thickness::new(0.0, 0.0, 0.0, 1.0)),
            button_text(text),
        ))
        .into()
}

fn label_with_icon(glyph: impl Into<View>, text: impl AsRef<str>, slot_width: f64) -> View {
    Grid::new()
        .min_height(LINE_LABEL)
        .columns([GridLength::Pixel(slot_width), GridLength::STAR])
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            Border::new()
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                // The icon bottom follows the text baseline rather than the control's center.
                .margin(Thickness::new(0.0, 0.0, 0.0, 2.0))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Bottom)
                .content(glyph),
            button_text(text)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .grid_column(1),
        ))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_sweep_preserves_one_continuous_surface() {
        for step in 0..=768 {
            let position = f64::from(step) / 4.0;
            let visible: Vec<_> = (0..5)
                .map(|index| navigation_bounds(position, index))
                .filter(|(start, end)| end > start)
                .collect();
            assert_eq!(visible.first().unwrap().0, position + SPACE_4);
            assert_eq!(
                visible.last().unwrap().1,
                position + SPACE_4 + CONTROL_HEIGHT
            );
            assert_eq!(
                visible.iter().map(|(start, end)| end - start).sum::<f64>(),
                CONTROL_HEIGHT
            );
            for pair in visible.windows(2) {
                assert_eq!(
                    pair[0].1, pair[1].0,
                    "gap or overlap during navigation sweep"
                );
            }
        }
    }

    fn luminance(rgb: u32) -> f64 {
        [16, 8, 0]
            .map(|shift| {
                let channel = f64::from((rgb >> shift) & 0xff) / 255.0;
                if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
            })
            .into_iter()
            .zip([0.2126, 0.7152, 0.0722])
            .map(|(channel, weight)| channel * weight)
            .sum()
    }

    #[test]
    fn both_palettes_keep_small_text_readable_in_all_active_button_states() {
        for (dark, colors) in [false, true]
            .into_iter()
            .flat_map(|dark| Accent::ALL.map(|accent| (dark, theme_colors(dark, accent))))
        {
            for (foreground, background) in
                [(3, 0), (4, 1), (16, 0), (7, 6), (7, 14), (7, 15), (8, 9)]
                    .into_iter()
                    .chain(
                        [1, 2, 12, 13, 19]
                            .into_iter()
                            .flat_map(|background| [(3, background), (4, background)]),
                    )
            {
                let a = luminance(colors[foreground]);
                let b = luminance(colors[background]);
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(
                    ratio >= 4.5,
                    "text contrast {ratio:.2}:1 for roles {foreground}/{background}"
                );
            }
            for foreground in [8, if dark { 18 } else { 15 }, 20, 21] {
                let a = luminance(colors[foreground]);
                let brush =
                    |rgb: u32| Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).into();
                let Brush::Solid(surface) =
                    notice_surface(brush(colors[foreground]), brush(colors[2]))
                else {
                    panic!("solid notification surface expected");
                };
                let b = luminance(
                    (u32::from(surface.r) << 16)
                        | (u32::from(surface.g) << 8)
                        | u32::from(surface.b),
                );
                assert!(
                    (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                    "notice text contrast for semantic role {foreground}"
                );
                if foreground == if dark { 18 } else { 15 } {
                    let link = notice_link_color(dark);
                    let rgb =
                        (u32::from(link.r) << 16) | (u32::from(link.g) << 8) | u32::from(link.b);
                    assert_ne!(rgb, colors[foreground]);
                    let a = luminance(rgb);
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "notice link contrast against each accent's capsule"
                    );
                }
            }
        }
    }
}

//! Ultra-clean borderless, monochrome-first visual design system for `gemini-dock`.
//!
//! Supports both **Dark** (matte obsidian) and **Light** (crisp paper-white) modes as
//! exact structural twins: 100% opaque tonal surfaces, `Stroke::NONE` controls by default,
//! uniform radii (`6px` / `8px` / `10px` / `12px`), soft modal shadows, one disciplined cobalt
//! accent, and whisper-thin neutral slate scrollbars.

#![allow(dead_code)]

use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Margin, Rect, Response, Rounding, Sense, Shadow,
    Stroke, Style, TextStyle, Theme, Ui, Visuals, WidgetInfo, WidgetType,
};

// ---------------------------------------------------------------------------
// Dark Palette Constants (Monochrome-First Matte Obsidian — Default)
// ---------------------------------------------------------------------------

pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0F, 0x11, 0x15); // #0F1115
pub const BG_RAIL: Color32 = Color32::from_rgb(0x13, 0x16, 0x1B); // #13161B
pub const BG_SURFACE: Color32 = Color32::from_rgb(0x17, 0x1B, 0x22); // #171B22
pub const BG_SURFACE_ELEVATED: Color32 = Color32::from_rgb(0x1E, 0x23, 0x2C); // #1E232C
pub const BG_SURFACE_ACTIVE: Color32 = Color32::from_rgb(0x25, 0x2B, 0x36); // #252B36
pub const BG_CODE_HEADER: Color32 = Color32::from_rgb(0x18, 0x1C, 0x24); // #181C24
pub const BG_CODE_BODY: Color32 = Color32::from_rgb(0x12, 0x15, 0x1B); // #12151B

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x1E, 0x22, 0x2B); // #1E222B
pub const BORDER_DEFAULT: Color32 = Color32::from_rgb(0x26, 0x2B, 0x36); // #262B36
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x34, 0x3C, 0x4B); // #343C4B
pub const BORDER_FOCUS: Color32 = Color32::from_rgb(0x4C, 0x82, 0xF7); // #4C82F7

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xEC, 0xEF, 0xF4); // #ECEFF4
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9C, 0xA3, 0xAF); // #9CA3AF
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x85, 0x8E, 0x9E); // #858E9E

// Single disciplined cobalt accent fill for primary buttons: both ACCENT and ACCENT_HOVER
// pair with white text at WCAG AA >= 4.5:1 (#3568D9 = 5.08:1, #3C70E0 = 4.58:1).
// Accent-coloured *text* on dark surfaces uses ACCENT_SOFT (#7EA8FC, >= 7:1 on dark surfaces).
pub const ACCENT: Color32 = Color32::from_rgb(0x35, 0x68, 0xD9); // #3568D9
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x3C, 0x70, 0xE0); // #3C70E0
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x7E, 0xA8, 0xFC); // #7EA8FC
pub const ACCENT_TINT: Color32 = Color32::from_rgb(0x16, 0x22, 0x38); // #162238
pub const ACCENT_VIOLET: Color32 = Color32::from_rgb(0x7C, 0x85, 0xF2); // #7C85F2

// Understated semantic tones for tiny status dots & inline alerts only
pub const GREEN: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99); // #34D399
pub const GREEN_TINT: Color32 = Color32::from_rgb(0x13, 0x23, 0x1E); // #13231E
pub const AMBER: Color32 = Color32::from_rgb(0xE5, 0xA9, 0x3B); // #E5A93B
pub const AMBER_TINT: Color32 = Color32::from_rgb(0x24, 0x1F, 0x14); // #241F14
pub const RED: Color32 = Color32::from_rgb(0xE8, 0x6B, 0x6B); // #E86B6B
pub const RED_TINT: Color32 = Color32::from_rgb(0x26, 0x16, 0x18); // #261618
pub const CLOSE_DANGER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C); // #C42B1C

pub const SYNTAX_KEYWORD: Color32 = Color32::from_rgb(0xC0, 0x84, 0xFC); // #C084FC
pub const SYNTAX_STRING: Color32 = Color32::from_rgb(0x6E, 0xE7, 0xB7); // #6EE7B7
pub const SYNTAX_NUMBER: Color32 = Color32::from_rgb(0xFD, 0xBA, 0x74); // #FDBA74
pub const SYNTAX_TYPE: Color32 = Color32::from_rgb(0x7D, 0xD3, 0xFC); // #7DD3FC
pub const SYNTAX_COMMENT: Color32 = Color32::from_rgb(0x85, 0x8E, 0x9E); // #858E9E
pub const SYNTAX_PLAIN: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xF0); // #E2E8F0

// ---------------------------------------------------------------------------
// Unified Radii, Spacing Rhythm & Typography Scale Tokens
// ---------------------------------------------------------------------------

pub const RADIUS_MODAL: f32 = 12.0;
pub const RADIUS_COMPOSER: f32 = 10.0;
pub const RADIUS_CARD: f32 = 8.0;
pub const RADIUS_BTN: f32 = 6.0;
pub const RADIUS_PILL: f32 = 6.0;

pub const SPACE_CARD_PAD: f32 = 16.0;
pub const SPACE_CARD_GAP: f32 = 12.0;
pub const SPACE_CONTROL_GAP: f32 = 8.0;
pub const CONTROL_HEIGHT: f32 = 32.0;

pub const FONT_WELCOME: f32 = 26.0;
pub const FONT_SECTION: f32 = 16.0;
pub const FONT_CHAT: f32 = 14.5;
pub const FONT_CODE: f32 = 13.0;
pub const FONT_CONTROL: f32 = 13.0;
pub const FONT_META: f32 = 11.5;

// Compatibility aliases for incremental migration
pub const BG_MAIN: Color32 = BG_CANVAS;
pub const BG_CARD: Color32 = BG_SURFACE;
pub const BG_INPUT: Color32 = BG_SURFACE;
pub const BG_HOVER: Color32 = BG_SURFACE_ELEVATED;
pub const BG_ACTIVE: Color32 = ACCENT_TINT;
pub const BORDER: Color32 = BORDER_SUBTLE;
pub const BORDER_HOVER: Color32 = BORDER_DEFAULT;

// ---------------------------------------------------------------------------
// Dual Theme Mode & Semantic Palette
// ---------------------------------------------------------------------------

/// User-selectable color theme (`Dark` default or crisp opaque `Light`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    #[inline]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    #[inline]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    /// Parses `"light"` (case-insensitive) as `ThemeMode::Light`, defaulting to `Dark`.
    pub fn from_code(code: &str) -> Self {
        if code.trim().eq_ignore_ascii_case("light") {
            Self::Light
        } else {
            Self::Dark
        }
    }
}

/// Complete opaque semantic color palette for either Dark or Light mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    // Surfaces
    pub bg_canvas: Color32,
    pub bg_rail: Color32,
    pub bg_surface: Color32,
    pub bg_surface_elevated: Color32,
    pub bg_surface_active: Color32,
    pub bg_code_header: Color32,
    pub bg_code_body: Color32,

    // Borders (used sparingly: window edge, focused input, selected option)
    pub border_subtle: Color32,
    pub border_default: Color32,
    pub border_strong: Color32,
    pub border_focus: Color32,

    // Text
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub on_accent: Color32,

    // Single primary accent
    pub accent: Color32,
    pub accent_hover: Color32,
    /// Accent colour for text/icons drawn on dark or light canvas/surface (AA >= 4.5:1).
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub accent_tint: Color32,
    pub accent_violet: Color32,

    // Understated semantic tones
    pub green: Color32,
    pub green_tint: Color32,
    pub amber: Color32,
    pub amber_tint: Color32,
    pub red: Color32,
    pub red_tint: Color32,
    pub close_danger: Color32,
    pub backdrop_scrim: Color32,
    pub selection_bg: Color32,

    // Syntax highlighting
    pub syntax_keyword: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_type: Color32,
    pub syntax_comment: Color32,
    pub syntax_plain: Color32,
}

impl Palette {
    /// Monochrome-first matte obsidian dark palette.
    pub fn dark() -> Self {
        Self {
            bg_canvas: BG_CANVAS,
            bg_rail: BG_RAIL,
            bg_surface: BG_SURFACE,
            bg_surface_elevated: BG_SURFACE_ELEVATED,
            bg_surface_active: BG_SURFACE_ACTIVE,
            bg_code_header: BG_CODE_HEADER,
            bg_code_body: BG_CODE_BODY,

            border_subtle: BORDER_SUBTLE,
            border_default: BORDER_DEFAULT,
            border_strong: BORDER_STRONG,
            border_focus: BORDER_FOCUS,

            text_primary: TEXT_PRIMARY,
            text_secondary: TEXT_SECONDARY,
            text_muted: TEXT_MUTED,
            on_accent: Color32::WHITE,

            accent: ACCENT,
            accent_hover: ACCENT_HOVER,
            accent_text: ACCENT_SOFT,
            accent_soft: ACCENT_SOFT,
            accent_tint: ACCENT_TINT,
            accent_violet: ACCENT_VIOLET,

            green: GREEN,
            green_tint: GREEN_TINT,
            amber: AMBER,
            amber_tint: AMBER_TINT,
            red: RED,
            red_tint: RED_TINT,
            close_danger: CLOSE_DANGER,
            backdrop_scrim: Color32::from_rgba_unmultiplied(6, 8, 12, 168),
            selection_bg: Color32::from_rgba_unmultiplied(76, 130, 247, 64),

            syntax_keyword: SYNTAX_KEYWORD,
            syntax_string: SYNTAX_STRING,
            syntax_number: SYNTAX_NUMBER,
            syntax_type: SYNTAX_TYPE,
            syntax_comment: SYNTAX_COMMENT,
            syntax_plain: SYNTAX_PLAIN,
        }
    }

    /// Crisp, high-contrast opaque paper-white light palette (structural twin of Dark).
    pub fn light() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(0xFF, 0xFF, 0xFF), // #FFFFFF
            bg_rail: Color32::from_rgb(0xF6, 0xF7, 0xF9),   // #F6F7F9
            bg_surface: Color32::from_rgb(0xF4, 0xF5, 0xF8), // #F4F5F8
            bg_surface_elevated: Color32::from_rgb(0xEB, 0xEE, 0xF3), // #EBEEF3
            bg_surface_active: Color32::from_rgb(0xE2, 0xE6, 0xEE), // #E2E6EE
            bg_code_header: Color32::from_rgb(0xF0, 0xF2, 0xF6), // #F0F2F6
            bg_code_body: Color32::from_rgb(0xF7, 0xF8, 0xFA), // #F7F8FA

            border_subtle: Color32::from_rgb(0xE6, 0xE8, 0xEE), // #E6E8EE
            border_default: Color32::from_rgb(0xD8, 0xDC, 0xE5), // #D8DCE5
            border_strong: Color32::from_rgb(0xBF, 0xC6, 0xD4), // #BFC6D4
            border_focus: Color32::from_rgb(0x25, 0x63, 0xEB),  // #2563EB

            text_primary: Color32::from_rgb(0x11, 0x18, 0x27), // #111827
            text_secondary: Color32::from_rgb(0x4B, 0x55, 0x63), // #4B5563
            text_muted: Color32::from_rgb(0x5C, 0x66, 0x76),   // #5C6676
            on_accent: Color32::WHITE,

            accent: Color32::from_rgb(0x25, 0x63, 0xEB), // #2563EB
            accent_hover: Color32::from_rgb(0x1D, 0x4E, 0xD8), // #1D4ED8
            accent_text: Color32::from_rgb(0x25, 0x63, 0xEB), // #2563EB
            accent_soft: Color32::from_rgb(0x25, 0x63, 0xEB), // #2563EB
            accent_tint: Color32::from_rgb(0xEE, 0xF4, 0xFF), // #EEF4FF
            accent_violet: Color32::from_rgb(0x4F, 0x46, 0xE5), // #4F46E5

            green: Color32::from_rgb(0x15, 0x80, 0x3D), // #15803D
            green_tint: Color32::from_rgb(0xEF, 0xF7, 0xF2), // #EFF7F2
            amber: Color32::from_rgb(0xB4, 0x53, 0x09), // #B45309
            amber_tint: Color32::from_rgb(0xFA, 0xF5, 0xEB), // #FAF5EB
            red: Color32::from_rgb(0xC8, 0x1E, 0x1E),   // #C81E1E
            red_tint: Color32::from_rgb(0xFD, 0xF2, 0xF2), // #FDF2F2
            close_danger: CLOSE_DANGER,
            backdrop_scrim: Color32::from_rgba_unmultiplied(15, 23, 42, 72),
            selection_bg: Color32::from_rgba_unmultiplied(37, 99, 235, 42),

            syntax_keyword: Color32::from_rgb(0x7C, 0x3A, 0xED), // #7C3AED
            syntax_string: Color32::from_rgb(0x05, 0x96, 0x69),  // #059669
            syntax_number: Color32::from_rgb(0xC2, 0x6B, 0x08),  // #C26B08
            syntax_type: Color32::from_rgb(0x02, 0x84, 0xC7),    // #0284C7
            syntax_comment: Color32::from_rgb(0x6B, 0x72, 0x80), // #6B7280
            syntax_plain: Color32::from_rgb(0x1F, 0x29, 0x37),   // #1F2937
        }
    }

    #[inline]
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    /// Returns `true` when this palette represents the Dark theme.
    #[inline]
    pub const fn is_dark(&self) -> bool {
        self.bg_canvas.r() < 128
    }
}

/// Convenience accessor returning the active `Palette` for `mode`.
#[inline]
pub fn palette(mode: ThemeMode) -> Palette {
    Palette::from_mode(mode)
}

/// Returns the active `Palette` derived from the current `egui::Context` theme.
#[inline]
pub fn active_palette(ctx: &egui::Context) -> Palette {
    if ctx.style().visuals.dark_mode {
        Palette::dark()
    } else {
        Palette::light()
    }
}

// ---------------------------------------------------------------------------
// Unified Borderless Component Helpers (Shadows / Buttons / Cards / Controls)
// ---------------------------------------------------------------------------

/// Soft, realistic elevation drop shadow for floating modal dialogs.
#[inline]
pub fn modal_shadow(p: &Palette) -> Shadow {
    if p.is_dark() {
        Shadow {
            offset: egui::vec2(0.0, 14.0),
            blur: 36.0,
            spread: 0.0,
            color: Color32::from_black_alpha(120),
        }
    } else {
        Shadow {
            offset: egui::vec2(0.0, 12.0),
            blur: 32.0,
            spread: 0.0,
            color: Color32::from_black_alpha(36),
        }
    }
}

struct ButtonColors {
    bg_idle: Color32,
    bg_hover: Color32,
    bg_active: Color32,
    fg_idle: Color32,
    fg_hover: Color32,
}

fn render_tonal_button(ui: &mut Ui, label: &str, colors: ButtonColors) -> Response {
    let pad_x = ui.spacing().button_padding.x.max(12.0);
    let font_id = FontId::proportional(FONT_CONTROL);
    let galley = {
        let painter = ui.painter();
        painter.layout_no_wrap(label.to_owned(), font_id.clone(), colors.fg_idle)
    };
    let desired = egui::vec2(
        galley.size().x + pad_x * 2.0,
        (galley.size().y + 8.0).max(CONTROL_HEIGHT),
    );
    let (rect, resp) = ui.allocate_at_least(desired, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));

    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let (fill, fg) = if !enabled {
            let muted = Color32::from_rgba_unmultiplied(
                colors.fg_idle.r(),
                colors.fg_idle.g(),
                colors.fg_idle.b(),
                colors.fg_idle.a() / 2,
            );
            (colors.bg_idle, muted)
        } else if resp.is_pointer_button_down_on() {
            (colors.bg_active, colors.fg_hover)
        } else if resp.hovered() || resp.has_focus() {
            (colors.bg_hover, colors.fg_hover)
        } else {
            (colors.bg_idle, colors.fg_idle)
        };

        let painter = ui.painter();
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, Rounding::same(RADIUS_BTN), fill);
        }
        let text_rect = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect);
        let galley = if fg == colors.fg_idle {
            galley
        } else {
            painter.layout_no_wrap(label.to_owned(), font_id, fg)
        };
        painter.galley(text_rect.min, galley, fg);
    }

    if ui.is_enabled() && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Primary CTA button: solid `p.accent` fill + `p.on_accent` text, `6px` radius, zero stroke.
pub fn primary_button(ui: &mut Ui, label: &str, p: &Palette) -> Response {
    render_tonal_button(
        ui,
        label,
        ButtonColors {
            bg_idle: p.accent,
            bg_hover: p.accent_hover,
            bg_active: p.accent_hover,
            fg_idle: p.on_accent,
            fg_hover: p.on_accent,
        },
    )
}

/// Secondary tonal button: crisp visible fill on both Dark (`#272E3B` / `#313949`) and
/// Light (`#E4E8F0` / `#D7DDE8`), zero outer stroke, exact `CONTROL_HEIGHT`, centered text.
pub fn secondary_button(ui: &mut Ui, label: &str, p: &Palette) -> Response {
    let (bg_idle, bg_hover, bg_active) = if p.is_dark() {
        (
            Color32::from_rgb(0x27, 0x2E, 0x3B), // #272E3B
            Color32::from_rgb(0x31, 0x39, 0x49), // #313949
            Color32::from_rgb(0x38, 0x41, 0x52), // #384152
        )
    } else {
        (
            Color32::from_rgb(0xE4, 0xE8, 0xF0), // #E4E8F0
            Color32::from_rgb(0xD7, 0xDD, 0xE8), // #D7DDE8
            Color32::from_rgb(0xCC, 0xD4, 0xE2), // #CCD4E2
        )
    };
    render_tonal_button(
        ui,
        label,
        ButtonColors {
            bg_idle,
            bg_hover,
            bg_active,
            fg_idle: p.text_primary,
            fg_hover: p.text_primary,
        },
    )
}

/// Ghost button: transparent at rest -> `bg_surface_elevated` hover, zero stroke.
pub fn ghost_button(ui: &mut Ui, label: &str, p: &Palette) -> Response {
    render_tonal_button(
        ui,
        label,
        ButtonColors {
            bg_idle: Color32::TRANSPARENT,
            bg_hover: p.bg_surface_elevated,
            bg_active: p.bg_surface_active,
            fg_idle: p.text_secondary,
            fg_hover: p.text_primary,
        },
    )
}

/// Borderless tonal card frame (`bg_surface`, `8px` radius, `16px` padding).
/// Draws a crisp `1px` `p.accent` border ONLY when `selected` is `true`.
#[inline]
pub fn card_frame(p: &Palette, selected: bool) -> Frame {
    Frame::none()
        .fill(p.bg_surface)
        .rounding(Rounding::same(RADIUS_CARD))
        .inner_margin(Margin::same(SPACE_CARD_PAD))
        .stroke(if selected {
            Stroke::new(1.0_f32, p.accent)
        } else {
            Stroke::NONE
        })
}

/// Antigravity-style grouped settings card (`bg_canvas` in Light / `bg_surface` in Dark).
/// Draws a whisper-thin `1px` `p.border_subtle` hairline ONLY on the outer group container.
#[inline]
pub fn settings_group_frame(p: &Palette) -> Frame {
    let fill = if p.is_dark() {
        p.bg_surface
    } else {
        p.bg_canvas
    };
    Frame::none()
        .fill(fill)
        .rounding(Rounding::same(RADIUS_CARD))
        .inner_margin(Margin::symmetric(16.0, 4.0))
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
}

/// Antigravity-style segmented toggle control (`[Dark | Light]`, language pills, etc.).
///
/// Renders a recessed tonal track with a raised active pill highlight, zero harsh outlines,
/// exact `CONTROL_HEIGHT`, and vertically centered labels. Returns `Some(index)` when the
/// user clicks an option other than `selected`.
pub fn segmented_control(
    ui: &mut Ui,
    p: &Palette,
    options: &[&str],
    selected: usize,
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }

    let pad_outer = 3.0_f32;
    let seg_gap = 2.0_f32;
    let seg_pad_x = 12.0_f32;
    let uniform = options.len() <= 2;
    let min_w = if uniform { 64.0 } else { 40.0 };
    let font_id = FontId::proportional(FONT_CONTROL);

    let mut natural_widths = Vec::with_capacity(options.len());
    let mut max_w = 0.0_f32;
    for &opt in options {
        let g = {
            let painter = ui.painter();
            painter.layout_no_wrap(opt.to_owned(), font_id.clone(), p.text_primary)
        };
        let w = (g.size().x + seg_pad_x * 2.0).max(min_w);
        max_w = max_w.max(w);
        natural_widths.push(w);
    }

    let mut total_w = pad_outer * 2.0;
    for (idx, &w) in natural_widths.iter().enumerate() {
        if idx > 0 {
            total_w += seg_gap;
        }
        total_w += if uniform { max_w } else { w };
    }

    let (base_id, outer_rect) = ui.allocate_space(egui::vec2(total_w, CONTROL_HEIGHT));
    let visible = ui.is_rect_visible(outer_rect);
    let (track_bg, pill_bg, hover_bg) = if p.is_dark() {
        (
            Color32::from_rgb(0x10, 0x13, 0x19),
            Color32::from_rgb(0x25, 0x2C, 0x38),
            Color32::from_rgb(0x1B, 0x20, 0x2A),
        )
    } else {
        (
            Color32::from_rgb(0xEA, 0xEE, 0xF4),
            p.bg_canvas,
            Color32::from_rgb(0xDF, 0xE4, 0xED),
        )
    };

    if visible {
        let painter = ui.painter();
        painter.rect_filled(outer_rect, Rounding::same(RADIUS_BTN), track_bg);
    }

    let pill_h = CONTROL_HEIGHT - pad_outer * 2.0;
    let pill_rounding = Rounding::same(RADIUS_BTN - 1.5);
    let mut cursor_x = outer_rect.min.x + pad_outer;
    let mut clicked = None;

    for (idx, (&label, &nat_w)) in options.iter().zip(natural_widths.iter()).enumerate() {
        let seg_w = if uniform { max_w } else { nat_w };
        let seg_rect = Rect::from_min_size(
            egui::pos2(cursor_x, outer_rect.min.y + pad_outer),
            egui::vec2(seg_w, pill_h),
        );
        cursor_x += seg_w + seg_gap;

        let is_active = idx == selected;
        let resp = ui.interact(seg_rect, base_id.with(idx), Sense::click());
        resp.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::SelectableLabel,
                ui.is_enabled(),
                is_active,
                label,
            )
        });

        if visible {
            let painter = ui.painter();
            let hovered = ui.is_enabled() && (resp.hovered() || resp.has_focus());
            if is_active {
                if !p.is_dark() {
                    let pill_shadow = Shadow {
                        offset: egui::vec2(0.0, 1.0),
                        blur: 3.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(20),
                    };
                    painter.add(pill_shadow.as_shape(seg_rect, pill_rounding));
                }
                painter.rect_filled(seg_rect, pill_rounding, pill_bg);
            } else if hovered {
                painter.rect_filled(seg_rect, pill_rounding, hover_bg);
            }

            let fg = if is_active || hovered {
                p.text_primary
            } else {
                p.text_secondary
            };
            let galley = painter.layout_no_wrap(label.to_owned(), font_id.clone(), fg);
            let text_rect = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), seg_rect);
            painter.galley(text_rect.min, galley, fg);
        }

        if ui.is_enabled() && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() && !is_active {
            clicked = Some(idx);
        }
    }

    clicked
}

/// Crisp themed checkbox (`18px` rounded box, `p.accent` + vector checkmark when checked,
/// `1px` `p.border_strong` hairline when unchecked, vertically centered optional label).
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str, p: &Palette) -> Response {
    let box_size = 18.0_f32;
    let gap = 8.0_f32;
    let font_id = FontId::proportional(FONT_CONTROL);
    let galley = if label.is_empty() {
        None
    } else {
        let painter = ui.painter();
        Some(painter.layout_no_wrap(label.to_owned(), font_id, p.text_primary))
    };

    let (total_w, total_h) = if let Some(g) = &galley {
        (box_size + gap + g.size().x, (g.size().y + 4.0).max(24.0))
    } else {
        (box_size, box_size)
    };
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(total_w, total_h), Sense::click());
    if ui.is_enabled() && resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *checked, label)
    });

    if ui.is_rect_visible(rect) {
        let hovered = ui.is_enabled() && (resp.hovered() || resp.has_focus());
        let box_rect = Rect::from_min_size(
            egui::pos2(rect.min.x, rect.center().y - box_size * 0.5),
            egui::vec2(box_size, box_size),
        );
        let painter = ui.painter();
        let rounding = Rounding::same(4.0);

        if *checked {
            let fill = if hovered { p.accent_hover } else { p.accent };
            painter.rect_filled(box_rect, rounding, fill);
            let stroke = Stroke::new(1.8_f32, p.on_accent);
            let p1 = egui::pos2(box_rect.min.x + 4.2, box_rect.center().y + 0.2);
            let p2 = egui::pos2(box_rect.min.x + 7.4, box_rect.max.y - 4.8);
            let p3 = egui::pos2(box_rect.max.x - 4.0, box_rect.min.y + 5.0);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
        } else {
            let stroke_color = if hovered { p.accent } else { p.border_strong };
            painter.rect_filled(box_rect, rounding, p.bg_canvas);
            painter.rect_stroke(box_rect, rounding, Stroke::new(1.0_f32, stroke_color));
        }

        if let Some(g) = galley {
            let text_y = rect.center().y - g.size().y * 0.5;
            painter.galley(egui::pos2(box_rect.max.x + gap, text_y), g, p.text_primary);
        }
    }

    if ui.is_enabled() && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Crisp Antigravity-style pill toggle switch (`36x20` track, `14px` sliding knob).
pub fn toggle_switch(ui: &mut Ui, on: &mut bool, p: &Palette) -> Response {
    let size = egui::vec2(36.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_enabled() && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, ""));

    if ui.is_rect_visible(rect) {
        let hovered = ui.is_enabled() && (resp.hovered() || resp.has_focus());
        let track_fill = match (*on, p.is_dark(), hovered) {
            (true, _, true) => p.accent_hover,
            (true, _, false) => p.accent,
            (false, true, true) => Color32::from_rgb(0x35, 0x3D, 0x4E),
            (false, true, false) => Color32::from_rgb(0x2A, 0x31, 0x40),
            (false, false, true) => Color32::from_rgb(0xBC, 0xC4, 0xD3),
            (false, false, false) => Color32::from_rgb(0xCB, 0xD2, 0xDF),
        };

        let painter = ui.painter();
        let radius = rect.height() * 0.5;
        painter.rect_filled(rect, Rounding::same(radius), track_fill);

        let knob_r = 7.0_f32;
        let knob_x = if *on {
            rect.max.x - radius
        } else {
            rect.min.x + radius
        };
        let knob_center = egui::pos2(knob_x, rect.center().y);
        painter.circle_filled(knob_center, knob_r, Color32::WHITE);
    }

    if ui.is_enabled() && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Applies the ultra-clean borderless `egui` theme for `mode` (`Dark` or `Light`).
///
/// Surfaces are 100% opaque, all default widget strokes are `Stroke::NONE`, typography is
/// spacious for Windows 11 HiDPI readability, and scrollbars use whisper-thin neutral slate.
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(if mode.is_dark() {
        Theme::Dark
    } else {
        Theme::Light
    });

    let p = Palette::from_mode(mode);
    let mut style = Style::default();
    let mut v = if mode.is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    v.dark_mode = mode.is_dark();
    v.panel_fill = p.bg_canvas;
    v.window_fill = p.bg_surface;
    v.faint_bg_color = p.bg_surface;
    v.extreme_bg_color = p.bg_surface;
    v.code_bg_color = p.bg_surface_elevated;
    v.override_text_color = Some(p.text_primary);
    v.hyperlink_color = p.accent_soft;
    v.warn_fg_color = p.amber;
    v.error_fg_color = p.red;

    v.window_rounding = Rounding::same(RADIUS_MODAL);
    v.menu_rounding = Rounding::same(RADIUS_CARD);
    v.window_stroke = Stroke::new(1.0_f32, p.border_subtle);
    v.window_shadow = modal_shadow(&p);
    v.popup_shadow = Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 18.0,
        spread: 0.0,
        color: if mode.is_dark() {
            Color32::from_black_alpha(96)
        } else {
            Color32::from_black_alpha(28)
        },
    };
    v.button_frame = true;

    // Soft neutral slate scrollbar handles (never harsh black in Light mode).
    let (handle_idle, handle_hover, handle_active) = if mode.is_dark() {
        (
            Color32::from_rgb(0x34, 0x3B, 0x48), // #343B48
            Color32::from_rgb(0x4B, 0x55, 0x68), // #4B5568
            Color32::from_rgb(0x6B, 0x72, 0x80), // #6B7280
        )
    } else {
        (
            Color32::from_rgb(0xCB, 0xD2, 0xDC), // #CBD2DC
            Color32::from_rgb(0x9C, 0xA3, 0xAF), // #9CA3AF
            Color32::from_rgb(0x8B, 0x95, 0xA5), // #8B95A5
        )
    };

    // Non-interactive containers: zero outline
    v.widgets.noninteractive.bg_fill = p.bg_surface;
    v.widgets.noninteractive.weak_bg_fill = p.bg_surface;
    v.widgets.noninteractive.bg_stroke = Stroke::NONE;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.noninteractive.rounding = Rounding::same(RADIUS_BTN);
    v.widgets.noninteractive.expansion = 0.0;

    // Inactive controls: borderless tonal surface
    v.widgets.inactive.bg_fill = handle_idle;
    v.widgets.inactive.weak_bg_fill = p.bg_surface_elevated;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.inactive.rounding = Rounding::same(RADIUS_BTN);
    v.widgets.inactive.expansion = 0.0;

    // Hovered controls: gentle tonal elevation, zero outline
    v.widgets.hovered.bg_fill = handle_hover;
    v.widgets.hovered.weak_bg_fill = p.bg_surface_active;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.hovered.rounding = Rounding::same(RADIUS_BTN);
    v.widgets.hovered.expansion = 0.0;

    // Active / pressed controls: clean tonal press, zero outline
    v.widgets.active.bg_fill = handle_active;
    v.widgets.active.weak_bg_fill = p.bg_surface_active;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.active.rounding = Rounding::same(RADIUS_BTN);
    v.widgets.active.expansion = 0.0;

    // Open menus / comboboxes: borderless elevated surface
    v.widgets.open.bg_fill = p.bg_surface_elevated;
    v.widgets.open.weak_bg_fill = p.bg_surface_elevated;
    v.widgets.open.bg_stroke = Stroke::NONE;
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.open.rounding = Rounding::same(RADIUS_BTN);
    v.widgets.open.expansion = 0.0;

    // Text selection & focus accent
    v.selection.bg_fill = p.selection_bg;
    v.selection.stroke = Stroke::new(1.0_f32, p.border_focus);

    style.visuals = v;
    let ts = &mut style.text_styles;
    ts.insert(TextStyle::Heading, FontId::proportional(FONT_SECTION));
    ts.insert(TextStyle::Body, FontId::proportional(FONT_CHAT));
    ts.insert(TextStyle::Button, FontId::proportional(FONT_CONTROL));
    ts.insert(TextStyle::Monospace, FontId::monospace(FONT_CODE));
    ts.insert(TextStyle::Small, FontId::proportional(FONT_META));

    style.spacing.item_spacing = egui::vec2(SPACE_CONTROL_GAP, SPACE_CONTROL_GAP);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size = egui::vec2(40.0, CONTROL_HEIGHT);
    style.spacing.window_margin = Margin::same(SPACE_CARD_PAD);

    // Whisper-thin floating scrollbar matched to neutral slate palette
    style.spacing.scroll.bar_width = 4.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_inner_margin = 6.0;
    style.spacing.scroll.bar_outer_margin = 4.0;
    style.spacing.scroll.handle_min_length = 28.0;
    style.spacing.scroll.floating_width = 3.0;
    style.spacing.scroll.floating_allocated_width = 0.0;
    style.spacing.scroll.foreground_color = false;
    style.spacing.scroll.dormant_background_opacity = 0.0;
    style.spacing.scroll.active_background_opacity = 0.0;
    style.spacing.scroll.interact_background_opacity = 0.0;
    style.spacing.scroll.dormant_handle_opacity = 0.36;
    style.spacing.scroll.active_handle_opacity = 0.55;
    style.spacing.scroll.interact_handle_opacity = 0.75;

    ctx.set_style(style);
}

/// Compatibility helper applying the default Dark theme.
pub fn apply_dark_theme(ctx: &egui::Context) {
    apply_theme(ctx, ThemeMode::Dark);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_roundtrip() {
        assert_eq!(ThemeMode::from_code("light"), ThemeMode::Light);
        assert_eq!(ThemeMode::from_code("LIGHT"), ThemeMode::Light);
        assert_eq!(ThemeMode::from_code("dark"), ThemeMode::Dark);
        assert_eq!(ThemeMode::from_code("unknown"), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.toggle(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.toggle(), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.as_str(), "dark");
        assert_eq!(ThemeMode::Light.as_str(), "light");
    }

    #[test]
    fn palettes_are_100_percent_opaque_on_all_surfaces() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let p = palette(mode);
            for c in [
                p.bg_canvas,
                p.bg_rail,
                p.bg_surface,
                p.bg_surface_elevated,
                p.bg_surface_active,
                p.bg_code_header,
                p.bg_code_body,
            ] {
                assert_eq!(c.a(), 255, "surface color must be 100% opaque in {mode:?}");
            }
        }
    }

    #[test]
    fn apply_theme_enforces_borderless_controls_and_soft_scrollbars() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let ctx = egui::Context::default();
            apply_theme(&ctx, mode);
            let style = ctx.style();
            let w = &style.visuals.widgets;

            assert_eq!(w.noninteractive.bg_stroke, Stroke::NONE);
            assert_eq!(w.inactive.bg_stroke, Stroke::NONE);
            assert_eq!(w.hovered.bg_stroke, Stroke::NONE);
            assert_eq!(w.active.bg_stroke, Stroke::NONE);

            assert!(!style.spacing.scroll.foreground_color);
            assert!((style.spacing.scroll.bar_width - 4.0).abs() < f32::EPSILON);
            assert!(style.spacing.scroll.floating);
            assert!((style.spacing.scroll.bar_outer_margin - 4.0).abs() < f32::EPSILON);
            assert!((style.spacing.scroll.bar_inner_margin - 6.0).abs() < f32::EPSILON);
            assert_eq!(style.visuals.window_shadow, modal_shadow(&palette(mode)));
            if mode.is_dark() {
                assert_eq!(w.inactive.bg_fill, Color32::from_rgb(0x34, 0x3B, 0x48));
            } else {
                assert_eq!(w.inactive.bg_fill, Color32::from_rgb(0xCB, 0xD2, 0xDC));
            }
        }
    }

    #[test]
    fn modal_shadow_and_settings_group_frame_match_spec() {
        assert!((RADIUS_MODAL - 12.0).abs() < f32::EPSILON);

        let light = Palette::light();
        let light_shadow = modal_shadow(&light);
        assert_eq!(light_shadow.offset, egui::vec2(0.0, 12.0));
        assert!((light_shadow.blur - 32.0).abs() < f32::EPSILON);
        assert!(light_shadow.spread.abs() < f32::EPSILON);
        assert_eq!(light_shadow.color, Color32::from_black_alpha(36));

        let dark = Palette::dark();
        let dark_shadow = modal_shadow(&dark);
        assert_eq!(dark_shadow.offset, egui::vec2(0.0, 14.0));
        assert!((dark_shadow.blur - 36.0).abs() < f32::EPSILON);
        assert!(dark_shadow.spread.abs() < f32::EPSILON);
        assert_eq!(dark_shadow.color, Color32::from_black_alpha(120));

        let lf = settings_group_frame(&light);
        assert_eq!(lf.fill, light.bg_canvas);
        assert_eq!(lf.rounding, Rounding::same(RADIUS_CARD));
        assert_eq!(lf.inner_margin, Margin::symmetric(16.0, 4.0));
        assert_eq!(lf.stroke, Stroke::new(1.0_f32, light.border_subtle));

        let df = settings_group_frame(&dark);
        assert_eq!(df.fill, dark.bg_surface);
        assert_eq!(df.rounding, Rounding::same(RADIUS_CARD));
        assert_eq!(df.inner_margin, Margin::symmetric(16.0, 4.0));
        assert_eq!(df.stroke, Stroke::new(1.0_f32, dark.border_subtle));
    }

    #[test]
    fn buttons_and_segmented_control_align_to_control_height() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let ctx = egui::Context::default();
            apply_theme(&ctx, mode);
            let p = palette(mode);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 240.0));
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        let r1 = primary_button(ui, "Primary", &p);
                        let r2 = secondary_button(ui, "Save", &p);
                        let r3 = ghost_button(ui, "Cancel", &p);
                        assert!((r1.rect.height() - CONTROL_HEIGHT).abs() < 0.5);
                        assert!((r2.rect.height() - CONTROL_HEIGHT).abs() < 0.5);
                        assert!((r3.rect.height() - CONTROL_HEIGHT).abs() < 0.5);
                    });
                    assert_eq!(segmented_control(ui, &p, &["Dark", "Light"], 0), None);
                    assert_eq!(segmented_control(ui, &p, &[], 0), None);
                    let mut checked = true;
                    let cb = checkbox(ui, &mut checked, "Enable", &p);
                    assert!(cb.rect.height() >= 24.0);
                    let mut on = false;
                    let sw = toggle_switch(ui, &mut on, &p);
                    assert!((sw.rect.width() - 36.0).abs() < 0.5);
                    assert!((sw.rect.height() - 20.0).abs() < 0.5);
                });
            });
        }
    }

    fn rel_luminance(c: Color32) -> f32 {
        fn channel(v: u8) -> f32 {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let la = rel_luminance(a);
        let lb = rel_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn wcag_aa_contrast_for_text_surfaces_and_primary_buttons() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let p = palette(mode);
            let surfaces = [
                ("bg_canvas", p.bg_canvas),
                ("bg_rail", p.bg_rail),
                ("bg_surface", p.bg_surface),
                ("bg_surface_elevated", p.bg_surface_elevated),
                ("bg_surface_active", p.bg_surface_active),
            ];
            for (name, bg) in surfaces {
                assert!(
                    contrast(p.text_primary, bg) >= 7.0,
                    "{mode:?} text_primary on {name} must be AAA (>=7:1), got {:.2}",
                    contrast(p.text_primary, bg)
                );
            }
            for (name, bg) in [("bg_canvas", p.bg_canvas), ("bg_surface", p.bg_surface)] {
                assert!(
                    contrast(p.text_secondary, bg) >= 4.5,
                    "{mode:?} text_secondary on {name} below AA: {:.2}",
                    contrast(p.text_secondary, bg)
                );
                assert!(
                    contrast(p.text_muted, bg) >= 4.5,
                    "{mode:?} text_muted on {name} below AA: {:.2}",
                    contrast(p.text_muted, bg)
                );
                assert!(
                    contrast(p.accent_text, bg) >= 4.5,
                    "{mode:?} accent_text on {name} below AA: {:.2}",
                    contrast(p.accent_text, bg)
                );
            }
            // Primary CTA button: white-on-accent at rest and on hover.
            for (name, fill) in [("accent", p.accent), ("accent_hover", p.accent_hover)] {
                assert!(
                    contrast(p.on_accent, fill) >= 4.5,
                    "{mode:?} on_accent on {name} below AA: {:.2}",
                    contrast(p.on_accent, fill)
                );
            }
            // Semantic text tones on their tinted banners (e.g. login notice in amber_tint).
            assert!(
                contrast(p.amber, p.amber_tint) >= 4.5,
                "{mode:?} amber on amber_tint below AA: {:.2}",
                contrast(p.amber, p.amber_tint)
            );
            assert!(
                contrast(p.text_secondary, p.amber_tint) >= 4.5,
                "{mode:?} text_secondary on amber_tint below AA: {:.2}",
                contrast(p.text_secondary, p.amber_tint)
            );
            assert!(
                contrast(p.red, p.red_tint) >= 4.5,
                "{mode:?} red on red_tint below AA: {:.2}",
                contrast(p.red, p.red_tint)
            );
        }
    }
}

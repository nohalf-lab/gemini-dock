//! Pure-Rust DPI-crisp geometric vector iconography rendered via `egui::Painter`.
//!
//! Zero external image assets, zero ASCII placeholder characters, and automatic
//! Dark/Light theme adaptation via `crate::theme::active_palette`.

#![allow(dead_code)]

use crate::theme::{active_palette, RADIUS_BTN};
use egui::{
    Color32, CursorIcon, Painter, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, Ui, Vec2,
};
use std::f32::consts::TAU;

/// Geometric 1.5px-stroke vector icon catalog for `gemini-dock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    NewChat,
    Swarm,
    Skills,
    History,
    Search,
    Settings,
    Pin,
    PinFilled,
    DockRight,
    Undock,
    Inspector,
    Minimize,
    Maximize,
    Restore,
    Close,
    Send,
    Stop,
    Attach,
    Bolt,
    Copy,
    Check,
    Handoff,
    Retry,
    Undo,
    Shield,
    Folder,
    Terminal,
    ChevronDown,
    Refresh,
    Spark,
    Sun,
    Moon,
    Key,
    User,
    PanelLeft,
    FileText,
}

/// Paints the original `gemini-dock` geometric sidebar-dock brand mark into `rect`.
///
/// Renders a matte obsidian squircle with a crisp cobalt right-docked panel and
/// subtle workspace prompt lines on the left — distinct from any third-party star logo.
pub fn draw_brand_mark(painter: &Painter, rect: Rect) {
    let side = rect.width().min(rect.height());
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let rounding = Rounding::same((side * 0.24).max(3.0));

    // Matte obsidian squircle base & subtle graphite hairline edge
    let base_bg = Color32::from_rgb(0x0F, 0x11, 0x15);
    let base_border = Color32::from_rgb(0x26, 0x2B, 0x36);
    painter.rect(
        sq,
        rounding,
        base_bg,
        Stroke::new((side * 0.045_f32).clamp(0.9_f32, 1.8_f32), base_border),
    );

    // Inner subtle workspace prompt lines on the left half
    let pad = side * 0.16;
    let inner = sq.shrink(pad);
    let bar_h = (side * 0.075).max(1.2);
    let bar_r = Rounding::same(bar_h * 0.5);
    let line_col = Color32::from_rgb(0x6B, 0x72, 0x80);
    let line_dim = Color32::from_rgb(0x34, 0x3C, 0x4B);

    let left_x = inner.left() + inner.width() * 0.02;
    let line1 = Rect::from_min_size(
        Pos2::new(left_x, inner.top() + inner.height() * 0.20),
        Vec2::new(inner.width() * 0.40, bar_h),
    );
    let line2 = Rect::from_min_size(
        Pos2::new(left_x, inner.top() + inner.height() * 0.46),
        Vec2::new(inner.width() * 0.30, bar_h),
    );
    let line3 = Rect::from_min_size(
        Pos2::new(left_x, inner.top() + inner.height() * 0.72),
        Vec2::new(inner.width() * 0.36, bar_h),
    );
    painter.rect_filled(line1, bar_r, line_col);
    painter.rect_filled(line2, bar_r, line_dim);
    painter.rect_filled(line3, bar_r, line_dim);

    // Right-docked cobalt sidebar column with subtle top highlight
    let dock_w = inner.width() * 0.34;
    let dock_rect = Rect::from_min_max(
        Pos2::new(inner.right() - dock_w, inner.top()),
        Pos2::new(inner.right(), inner.bottom()),
    );
    let dock_r = Rounding::same((side * 0.11).max(2.0));
    let cobalt = Color32::from_rgb(0x4C, 0x82, 0xF7);
    let cobalt_hi = Color32::from_rgb(0x7E, 0xA8, 0xFC);
    painter.rect_filled(dock_rect, dock_r, cobalt);

    // Subtle upper highlight bar inside the cobalt dock column
    let hi_rect = Rect::from_min_size(
        Pos2::new(
            dock_rect.left() + dock_w * 0.22,
            dock_rect.top() + dock_rect.height() * 0.14,
        ),
        Vec2::new(dock_w * 0.56, (side * 0.08).max(1.2)),
    );
    painter.rect_filled(hi_rect, Rounding::same(99.0), cobalt_hi);
}

/// Allocates and paints the brand mark at `size × size` logical pixels.
pub fn brand_mark_widget(ui: &mut Ui, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        draw_brand_mark(ui.painter(), rect);
    }
    response
}

/// Renders a borderless ghost icon button with clean tonal hover/active styling.
///
/// - Rest: transparent background, zero border (`Stroke::NONE`), secondary icon.
/// - Active: soft accent tint + accent icon, zero border.
/// - Hover: subtle elevated tonal surface (`#C42B1C` when `danger_hover` is true).
pub fn ghost_icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    active: bool,
    danger_hover: bool,
    tooltip: &str,
) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let p = active_palette(ui.ctx());
        let painter = ui.painter();
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();

        let (bg, fg) = if danger_hover && (hovered || pressed) {
            (p.close_danger, Color32::WHITE)
        } else if active {
            let fill = if pressed {
                p.bg_surface_active
            } else {
                p.accent_tint
            };
            (fill, p.accent)
        } else if pressed {
            (p.bg_surface_active, p.text_primary)
        } else if hovered {
            (p.bg_surface_elevated, p.text_primary)
        } else {
            (Color32::TRANSPARENT, p.text_secondary)
        };

        if bg != Color32::TRANSPARENT {
            painter.rect(rect, Rounding::same(RADIUS_BTN), bg, Stroke::NONE);
        }

        let icon_side = (size * 0.54).clamp(11.0, 20.0);
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_side));
        paint_icon(painter, icon_rect, icon, fg);
    }

    if !tooltip.is_empty() {
        response = response.on_hover_text(tooltip);
    }
    response
}

/// Paints a DPI-crisp 1.5px-stroke geometric vector icon centered inside `rect`.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let sw = (side * (1.5 / 16.0)).clamp(1.15, 2.2);
    let stroke = Stroke::new(sw, color);
    let thin = Stroke::new((sw * 0.85).max(1.0), color);

    let pt = |x: f32, y: f32| Pos2::new(sq.left() + x * side, sq.top() + y * side);
    let sub_rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pt(x0, y0), pt(x1, y1));

    match icon {
        Icon::NewChat => {
            // Open rounded square + compose pen nib
            let box_pts = vec![
                pt(0.56, 0.18),
                pt(0.24, 0.18),
                pt(0.18, 0.24),
                pt(0.18, 0.78),
                pt(0.24, 0.84),
                pt(0.76, 0.84),
                pt(0.82, 0.78),
                pt(0.82, 0.46),
            ];
            painter.add(Shape::line(box_pts, stroke));
            // Diagonal pen
            painter.line_segment([pt(0.46, 0.56), pt(0.82, 0.20)], stroke);
            painter.line_segment([pt(0.46, 0.56), pt(0.42, 0.64)], thin);
            painter.line_segment([pt(0.42, 0.64), pt(0.50, 0.60)], thin);
            painter.line_segment([pt(0.50, 0.60), pt(0.86, 0.24)], thin);
        }

        Icon::Swarm => {
            // 2x2 rounded grid representing 4-agent swarm
            let r = Rounding::same((side * 0.11).max(1.5));
            painter.rect_stroke(sub_rect(0.14, 0.14, 0.45, 0.45), r, stroke);
            painter.rect_stroke(sub_rect(0.55, 0.14, 0.86, 0.45), r, stroke);
            painter.rect_stroke(sub_rect(0.14, 0.55, 0.45, 0.86), r, stroke);
            painter.rect_stroke(sub_rect(0.55, 0.55, 0.86, 0.86), r, stroke);
        }

        Icon::Skills => {
            // Clean plug/module icon for Skills & MCP
            painter.line_segment([pt(0.36, 0.14), pt(0.36, 0.34)], stroke);
            painter.line_segment([pt(0.64, 0.14), pt(0.64, 0.34)], stroke);
            let body = vec![
                pt(0.24, 0.34),
                pt(0.76, 0.34),
                pt(0.76, 0.52),
                pt(0.64, 0.68),
                pt(0.36, 0.68),
                pt(0.24, 0.52),
            ];
            painter.add(Shape::closed_line(body, stroke));
            painter.line_segment([pt(0.50, 0.68), pt(0.50, 0.88)], stroke);
        }

        Icon::History => {
            // Clock circle with crisp hands
            painter.circle_stroke(pt(0.50, 0.50), side * 0.36, stroke);
            painter.line_segment([pt(0.50, 0.28), pt(0.50, 0.52)], stroke);
            painter.line_segment([pt(0.50, 0.52), pt(0.68, 0.60)], stroke);
        }

        Icon::Search => {
            painter.circle_stroke(pt(0.44, 0.44), side * 0.27, stroke);
            painter.line_segment([pt(0.64, 0.64), pt(0.86, 0.86)], stroke);
        }

        Icon::Settings => {
            // 2 spacious horizontal sliders (stays razor-crisp at 14-18px)
            let knob_r = (side * 0.105).max(1.8);
            let rows = [(0.32, 0.36), (0.68, 0.64)];
            for (y, kx) in rows {
                painter.line_segment([pt(0.14, y), pt(kx - 0.12, y)], stroke);
                painter.line_segment([pt(kx + 0.12, y), pt(0.86, y)], stroke);
                painter.circle_stroke(pt(kx, y), knob_r, stroke);
            }
        }

        Icon::Pin => {
            // Angled pushpin outline
            let head = vec![
                pt(0.56, 0.16),
                pt(0.84, 0.44),
                pt(0.72, 0.54),
                pt(0.58, 0.58),
                pt(0.42, 0.42),
                pt(0.46, 0.28),
            ];
            painter.add(Shape::closed_line(head, stroke));
            painter.line_segment([pt(0.36, 0.46), pt(0.54, 0.64)], stroke);
            painter.line_segment([pt(0.44, 0.56), pt(0.18, 0.82)], stroke);
        }

        Icon::PinFilled => {
            // Solid filled active pushpin
            let head = vec![
                pt(0.56, 0.16),
                pt(0.84, 0.44),
                pt(0.60, 0.60),
                pt(0.40, 0.40),
            ];
            painter.add(Shape::convex_polygon(head, color, Stroke::NONE));
            painter.line_segment([pt(0.36, 0.46), pt(0.54, 0.64)], stroke);
            painter.line_segment([pt(0.44, 0.56), pt(0.18, 0.82)], stroke);
        }

        Icon::DockRight => {
            // Window frame with highlighted right sidebar column
            let r = Rounding::same((side * 0.12).max(1.5));
            let frame = sub_rect(0.12, 0.16, 0.88, 0.84);
            let right_col = sub_rect(0.60, 0.18, 0.86, 0.82);
            painter.rect_filled(right_col, Rounding::same(1.5), color.gamma_multiply(0.28));
            painter.rect_stroke(frame, r, stroke);
            painter.line_segment([pt(0.60, 0.16), pt(0.60, 0.84)], stroke);
        }

        Icon::Undock => {
            // Window frame with expand-left arrow out of right sidebar
            let r = Rounding::same((side * 0.12).max(1.5));
            painter.rect_stroke(sub_rect(0.12, 0.16, 0.88, 0.84), r, stroke);
            painter.line_segment([pt(0.66, 0.16), pt(0.66, 0.84)], stroke);
            painter.line_segment([pt(0.54, 0.50), pt(0.28, 0.50)], thin);
            painter.add(Shape::line(
                vec![pt(0.38, 0.38), pt(0.26, 0.50), pt(0.38, 0.62)],
                thin,
            ));
        }

        Icon::Inspector => {
            // Split-pane inspector icon
            let r = Rounding::same((side * 0.12).max(1.5));
            painter.rect_stroke(sub_rect(0.12, 0.16, 0.88, 0.84), r, stroke);
            painter.line_segment([pt(0.56, 0.16), pt(0.56, 0.84)], stroke);
            painter.line_segment([pt(0.65, 0.36), pt(0.79, 0.36)], thin);
            painter.line_segment([pt(0.65, 0.54), pt(0.79, 0.54)], thin);
        }

        Icon::Minimize => {
            painter.line_segment([pt(0.20, 0.54), pt(0.80, 0.54)], stroke);
        }

        Icon::Maximize => {
            let r = Rounding::same((side * 0.10).max(1.2));
            painter.rect_stroke(sub_rect(0.20, 0.20, 0.80, 0.80), r, stroke);
        }

        Icon::Restore => {
            let r = Rounding::same((side * 0.08).max(1.0));
            painter.rect_stroke(sub_rect(0.18, 0.32, 0.68, 0.82), r, stroke);
            painter.add(Shape::line(
                vec![
                    pt(0.32, 0.32),
                    pt(0.32, 0.18),
                    pt(0.82, 0.18),
                    pt(0.82, 0.68),
                    pt(0.68, 0.68),
                ],
                stroke,
            ));
        }

        Icon::Close => {
            painter.line_segment([pt(0.22, 0.22), pt(0.78, 0.78)], stroke);
            painter.line_segment([pt(0.78, 0.22), pt(0.22, 0.78)], stroke);
        }

        Icon::Send => {
            // Crisp upward send arrow
            painter.line_segment([pt(0.50, 0.80), pt(0.50, 0.20)], stroke);
            painter.add(Shape::line(
                vec![pt(0.24, 0.46), pt(0.50, 0.20), pt(0.76, 0.46)],
                stroke,
            ));
        }

        Icon::Stop => {
            let r = Rounding::same((side * 0.14).max(2.0));
            painter.rect_filled(sub_rect(0.24, 0.24, 0.76, 0.76), r, color);
        }

        Icon::Attach => {
            painter.line_segment([pt(0.50, 0.18), pt(0.50, 0.82)], stroke);
            painter.line_segment([pt(0.18, 0.50), pt(0.82, 0.50)], stroke);
        }

        Icon::Bolt => {
            let bolt = vec![
                pt(0.56, 0.12),
                pt(0.22, 0.54),
                pt(0.49, 0.54),
                pt(0.44, 0.88),
                pt(0.78, 0.46),
                pt(0.51, 0.46),
            ];
            painter.add(Shape::closed_line(bolt, stroke));
        }

        Icon::Copy => {
            let r = Rounding::same((side * 0.10).max(1.2));
            painter.rect_stroke(sub_rect(0.34, 0.34, 0.84, 0.84), r, stroke);
            painter.add(Shape::line(
                vec![
                    pt(0.34, 0.66),
                    pt(0.18, 0.66),
                    pt(0.16, 0.62),
                    pt(0.16, 0.18),
                    pt(0.18, 0.16),
                    pt(0.62, 0.16),
                    pt(0.66, 0.18),
                    pt(0.66, 0.34),
                ],
                stroke,
            ));
        }

        Icon::Check => {
            painter.add(Shape::line(
                vec![pt(0.18, 0.54), pt(0.40, 0.76), pt(0.82, 0.26)],
                stroke,
            ));
        }

        Icon::Handoff => {
            // Arrow exiting rounded box toward top-right (structured handoff)
            let box_pts = vec![
                pt(0.50, 0.20),
                pt(0.22, 0.20),
                pt(0.18, 0.24),
                pt(0.18, 0.78),
                pt(0.22, 0.82),
                pt(0.76, 0.82),
                pt(0.80, 0.78),
                pt(0.80, 0.50),
            ];
            painter.add(Shape::line(box_pts, stroke));
            painter.line_segment([pt(0.46, 0.54), pt(0.84, 0.16)], stroke);
            painter.add(Shape::line(
                vec![pt(0.60, 0.16), pt(0.84, 0.16), pt(0.84, 0.40)],
                stroke,
            ));
        }

        Icon::Retry => {
            // 290-degree clockwise arc + arrowhead attached at upper-right tip
            let arc = sample_arc(pt(0.50, 0.50), side * 0.34, 0.55, 5.55, 16);
            painter.add(Shape::line(arc, stroke));
            painter.add(Shape::line(
                vec![pt(0.60, 0.26), pt(0.76, 0.28), pt(0.75, 0.13)],
                stroke,
            ));
        }

        Icon::Undo => {
            // Curved left-pointing undo arrow
            painter.add(Shape::line(
                vec![pt(0.36, 0.22), pt(0.18, 0.38), pt(0.36, 0.54)],
                stroke,
            ));
            let curve = vec![
                pt(0.20, 0.38),
                pt(0.62, 0.38),
                pt(0.74, 0.43),
                pt(0.80, 0.55),
                pt(0.76, 0.68),
                pt(0.64, 0.76),
                pt(0.38, 0.76),
            ];
            painter.add(Shape::line(curve, stroke));
        }

        Icon::Shield => {
            let shield = vec![
                pt(0.50, 0.12),
                pt(0.82, 0.24),
                pt(0.80, 0.54),
                pt(0.68, 0.74),
                pt(0.50, 0.88),
                pt(0.32, 0.74),
                pt(0.20, 0.54),
                pt(0.18, 0.24),
            ];
            painter.add(Shape::closed_line(shield, stroke));
            painter.add(Shape::line(
                vec![pt(0.36, 0.50), pt(0.46, 0.60), pt(0.66, 0.40)],
                thin,
            ));
        }

        Icon::Folder => {
            let folder = vec![
                pt(0.14, 0.26),
                pt(0.18, 0.20),
                pt(0.42, 0.20),
                pt(0.50, 0.30),
                pt(0.84, 0.30),
                pt(0.86, 0.34),
                pt(0.86, 0.78),
                pt(0.82, 0.82),
                pt(0.18, 0.82),
                pt(0.14, 0.78),
            ];
            painter.add(Shape::closed_line(folder, stroke));
        }

        Icon::Terminal => {
            painter.add(Shape::line(
                vec![pt(0.18, 0.28), pt(0.42, 0.50), pt(0.18, 0.72)],
                stroke,
            ));
            painter.line_segment([pt(0.48, 0.72), pt(0.84, 0.72)], stroke);
        }

        Icon::ChevronDown => {
            painter.add(Shape::line(
                vec![pt(0.22, 0.36), pt(0.50, 0.64), pt(0.78, 0.36)],
                stroke,
            ));
        }

        Icon::Refresh => {
            // Upper & lower opposing arcs
            let top_arc = sample_arc(pt(0.50, 0.50), side * 0.34, -2.55, -0.35, 10);
            let bot_arc = sample_arc(pt(0.50, 0.50), side * 0.34, 0.58, 2.78, 10);
            painter.add(Shape::line(top_arc, stroke));
            painter.add(Shape::line(bot_arc, stroke));
            painter.add(Shape::line(
                vec![pt(0.70, 0.24), pt(0.82, 0.38), pt(0.66, 0.42)],
                thin,
            ));
            painter.add(Shape::line(
                vec![pt(0.30, 0.76), pt(0.18, 0.62), pt(0.34, 0.58)],
                thin,
            ));
        }

        Icon::Spark => {
            // Minimal geometric diamond outline for quick-start / prompt accent
            let diamond = vec![
                pt(0.50, 0.14),
                pt(0.62, 0.38),
                pt(0.86, 0.50),
                pt(0.62, 0.62),
                pt(0.50, 0.86),
                pt(0.38, 0.62),
                pt(0.14, 0.50),
                pt(0.38, 0.38),
            ];
            painter.add(Shape::closed_line(diamond, stroke));
        }

        Icon::Sun => {
            let center = pt(0.50, 0.50);
            painter.circle_stroke(center, side * 0.19, stroke);
            let r_in = side * 0.31;
            let r_out = side * 0.42;
            for i in 0..8 {
                let angle = (i as f32) * (TAU / 8.0);
                let (sin_a, cos_a) = angle.sin_cos();
                let a = Pos2::new(center.x + cos_a * r_in, center.y + sin_a * r_in);
                let b = Pos2::new(center.x + cos_a * r_out, center.y + sin_a * r_out);
                painter.line_segment([a, b], thin);
            }
        }

        Icon::Moon => {
            // Two separate open arcs avoid acute miter spikes at the crescent tips
            let outer = sample_arc(pt(0.50, 0.50), side * 0.34, 0.245, 4.60, 16);
            let inner = sample_arc(pt(0.66, 0.36), side * 0.28, 3.93, 0.91, 12);
            painter.add(Shape::line(outer, stroke));
            painter.add(Shape::line(inner, stroke));
        }

        Icon::Key => {
            // Crisp key bow + shaft + two teeth
            painter.circle_stroke(pt(0.32, 0.50), side * 0.17, stroke);
            painter.line_segment([pt(0.49, 0.50), pt(0.86, 0.50)], stroke);
            painter.line_segment([pt(0.68, 0.50), pt(0.68, 0.66)], stroke);
            painter.line_segment([pt(0.82, 0.50), pt(0.82, 0.64)], stroke);
        }

        Icon::User => {
            // Minimalist head circle + smooth shoulders arc
            painter.circle_stroke(pt(0.50, 0.33), side * 0.16, stroke);
            let shoulders = vec![
                pt(0.18, 0.84),
                pt(0.22, 0.70),
                pt(0.34, 0.61),
                pt(0.50, 0.58),
                pt(0.66, 0.61),
                pt(0.78, 0.70),
                pt(0.82, 0.84),
            ];
            painter.add(Shape::line(shoulders, stroke));
        }

        Icon::PanelLeft => {
            // Clean collapsible left sidebar toggle (outer frame + vertical rail split)
            let r = Rounding::same((side * 0.12).max(1.5));
            painter.rect_stroke(sub_rect(0.14, 0.18, 0.86, 0.82), r, stroke);
            painter.line_segment([pt(0.38, 0.18), pt(0.38, 0.82)], stroke);
        }

        Icon::FileText => {
            // Crisp document with folded dog-ear corner + 2 text lines (AGENTS.md / Rules)
            let doc = vec![
                pt(0.22, 0.14),
                pt(0.58, 0.14),
                pt(0.78, 0.34),
                pt(0.78, 0.86),
                pt(0.22, 0.86),
            ];
            painter.add(Shape::closed_line(doc, stroke));
            painter.add(Shape::line(
                vec![pt(0.58, 0.14), pt(0.58, 0.34), pt(0.78, 0.34)],
                thin,
            ));
            painter.line_segment([pt(0.34, 0.52), pt(0.66, 0.52)], thin);
            painter.line_segment([pt(0.34, 0.68), pt(0.58, 0.68)], thin);
        }
    }
}

/// Samples a circular arc of `steps + 1` points from `start_rad` to `end_rad`.
fn sample_arc(center: Pos2, radius: f32, start_rad: f32, end_rad: f32, steps: usize) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start_rad + (end_rad - start_rad) * t;
        let (sin_a, cos_a) = angle.sin_cos();
        pts.push(Pos2::new(
            center.x + cos_a * radius,
            center.y + sin_a * radius,
        ));
    }
    pts
}

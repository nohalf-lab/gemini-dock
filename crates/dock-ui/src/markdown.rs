use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, FontFamily, FontId, Frame, Id, Label, Layout, Margin, Pos2, Rect,
    Rounding, ScrollArea, Sense, Shape, Stroke, TextWrapMode, Ui, Vec2,
};
use std::hash::Hash;
use std::time::Duration;

const COPY_FEEDBACK_SECS: f64 = 1.5;
const CODE_HEADER_HEIGHT: f32 = 30.0;
const BODY_FONT_SIZE: f32 = 14.5;
const CODE_FONT_SIZE: f32 = 13.0;
const CODE_CARD_RADIUS: f32 = 8.0;
const INLINE_CODE_RADIUS: f32 = 4.0;

/// Localized button labels used inside rendered Markdown code cards.
#[derive(Debug, Clone, Copy)]
pub struct MarkdownLabels<'a> {
    pub copy: &'a str,
    pub copied: &'a str,
}

impl Default for MarkdownLabels<'static> {
    fn default() -> Self {
        Self {
            copy: "Copy",
            copied: "Copied",
        }
    }
}

/// Self-contained color palette for Markdown & syntax-highlighted code cards.
/// Matches the Antigravity Dark & Light palettes so `markdown.rs` has zero coupling to `theme.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkdownPalette {
    pub bg_code_header: Color32,
    pub bg_code_body: Color32,
    pub bg_inline_code: Color32,
    pub bg_hover: Color32,
    pub border_subtle: Color32,
    pub border_hover: Color32,
    pub text_primary: Color32,
    pub text_bold: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub green: Color32,
    pub green_tint: Color32,
    pub syntax_keyword: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_type: Color32,
    pub syntax_comment: Color32,
    pub syntax_plain: Color32,
}

impl MarkdownPalette {
    /// Monochrome-first matte obsidian dark palette (matches `theme.rs`).
    pub const fn dark() -> Self {
        Self {
            bg_code_header: Color32::from_rgb(24, 28, 36), // #181C24
            bg_code_body: Color32::from_rgb(18, 21, 27),   // #12151B
            bg_inline_code: Color32::from_rgb(30, 35, 44), // #1E232C
            bg_hover: Color32::from_rgb(37, 43, 54),       // #252B36
            border_subtle: Color32::from_rgb(30, 34, 43),  // #1E222B
            border_hover: Color32::from_rgb(38, 43, 54),   // #262B36
            text_primary: Color32::from_rgb(236, 239, 244), // #ECEFF4
            text_bold: Color32::from_rgb(248, 250, 252),   // #F8FAFC
            text_secondary: Color32::from_rgb(156, 163, 175), // #9CA3AF
            text_muted: Color32::from_rgb(133, 142, 158),  // #858E9E
            accent: Color32::from_rgb(59, 113, 232),       // #3B71E8
            accent_soft: Color32::from_rgb(126, 168, 252), // #7EA8FC
            green: Color32::from_rgb(52, 211, 153),        // #34D399
            green_tint: Color32::from_rgb(19, 35, 30),     // #13231E
            syntax_keyword: Color32::from_rgb(192, 132, 252), // #C084FC
            syntax_string: Color32::from_rgb(110, 231, 183), // #6EE7B7
            syntax_number: Color32::from_rgb(253, 186, 116), // #FDBA74
            syntax_type: Color32::from_rgb(125, 211, 252), // #7DD3FC
            syntax_comment: Color32::from_rgb(133, 142, 158), // #858E9E
            syntax_plain: Color32::from_rgb(226, 232, 240), // #E2E8F0
        }
    }

    /// Crisp opaque paper-white light palette (matches `theme.rs`).
    pub const fn light() -> Self {
        Self {
            bg_code_header: Color32::from_rgb(240, 242, 246), // #F0F2F6
            bg_code_body: Color32::from_rgb(247, 248, 250),   // #F7F8FA
            bg_inline_code: Color32::from_rgb(235, 238, 243), // #EBEEF3
            bg_hover: Color32::from_rgb(226, 230, 238),       // #E2E6EE
            border_subtle: Color32::from_rgb(230, 232, 238),  // #E6E8EE
            border_hover: Color32::from_rgb(216, 220, 229),   // #D8DCE5
            text_primary: Color32::from_rgb(17, 24, 39),      // #111827
            text_bold: Color32::from_rgb(11, 15, 25),         // #0B0F19
            text_secondary: Color32::from_rgb(75, 85, 99),    // #4B5563
            text_muted: Color32::from_rgb(92, 102, 118),      // #5C6676
            accent: Color32::from_rgb(37, 99, 235),           // #2563EB
            accent_soft: Color32::from_rgb(37, 99, 235),      // #2563EB
            green: Color32::from_rgb(21, 128, 61),            // #15803D
            green_tint: Color32::from_rgb(239, 247, 242),     // #EFF7F2
            syntax_keyword: Color32::from_rgb(124, 58, 237),  // #7C3AED
            syntax_string: Color32::from_rgb(5, 150, 105),    // #059669
            syntax_number: Color32::from_rgb(194, 107, 8),    // #C26B08
            syntax_type: Color32::from_rgb(2, 132, 199),      // #0284C7
            syntax_comment: Color32::from_rgb(133, 142, 158), // #858E9E
            syntax_plain: Color32::from_rgb(31, 41, 55),      // #1F2937
        }
    }

    pub const fn for_dark_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

impl Default for MarkdownPalette {
    fn default() -> Self {
        Self::dark()
    }
}

/// Interaction summary returned by [`render_markdown`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct MarkdownOutcome {
    pub copied_code: bool,
}

/// Renders Markdown content (headings, lists, blockquotes, horizontal rules, inline formatting,
/// and syntax-tinted code cards with 1-click Copy) using the Dark or Light palette.
pub fn render_markdown(
    ui: &mut Ui,
    id_salt: impl Hash,
    text: &str,
    labels: MarkdownLabels<'_>,
    dark_mode: bool,
) -> MarkdownOutcome {
    render_markdown_with_palette(
        ui,
        id_salt,
        text,
        labels,
        MarkdownPalette::for_dark_mode(dark_mode),
    )
}

/// Renders Markdown content with an explicit [`MarkdownPalette`].
pub fn render_markdown_with_palette(
    ui: &mut Ui,
    id_salt: impl Hash,
    text: &str,
    labels: MarkdownLabels<'_>,
    palette: MarkdownPalette,
) -> MarkdownOutcome {
    let blocks = parse_blocks(text);
    let mut outcome = MarkdownOutcome::default();

    ui.push_id(id_salt, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let max_width = ui.available_width().max(60.0);

        for (idx, block) in blocks.iter().enumerate() {
            match block {
                Block::Heading { level, text } => {
                    if idx > 0 {
                        ui.add_space(4.0);
                    }
                    render_heading(ui, *level, text, max_width, palette);
                }
                Block::Paragraph(content) => {
                    render_inline_label(
                        ui,
                        content,
                        BODY_FONT_SIZE,
                        palette.text_primary,
                        max_width,
                        palette,
                    );
                }
                Block::List(items) => {
                    render_list(ui, items, max_width, palette);
                }
                Block::Blockquote(lines) => {
                    render_blockquote(ui, lines, max_width, palette);
                }
                Block::HorizontalRule => {
                    render_horizontal_rule(ui, max_width, palette);
                }
                Block::CodeBlock { lang, code, closed } => {
                    if render_code_card(ui, idx, lang, code, *closed, max_width, labels, palette) {
                        outcome.copied_code = true;
                    }
                }
            }
        }
    });

    outcome
}

fn render_heading(ui: &mut Ui, level: u8, text: &str, max_width: f32, palette: MarkdownPalette) {
    let (font_size, base_color) = match level {
        1 => (19.0, palette.text_bold),
        2 => (16.5, palette.text_bold),
        _ => (15.0, palette.text_primary),
    };
    render_inline_label(ui, text, font_size, base_color, max_width, palette);
}

fn render_list(ui: &mut Ui, items: &[ListItem], max_width: f32, palette: MarkdownPalette) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        for item in items {
            let indent_px = ((item.indent / 2).min(3) as f32) * 14.0;
            let gutter_w = match &item.marker {
                ListMarker::Bullet => 14.0,
                ListMarker::Ordered(num) => (num.len() as f32 * 8.0 + 10.0).max(22.0),
            };
            let text_w = (max_width - indent_px - gutter_w - 6.0).max(40.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if indent_px > 0.0 {
                    ui.add_space(indent_px);
                }

                match &item.marker {
                    ListMarker::Bullet => {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(gutter_w, 22.0), Sense::hover());
                        let center = Pos2::new(rect.center().x, rect.top() + 10.5);
                        ui.painter().circle_filled(center, 2.2, palette.text_muted);
                    }
                    ListMarker::Ordered(num) => {
                        let marker = format!("{num}.");
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(gutter_w, 22.0), Sense::hover());
                        ui.painter().text(
                            Pos2::new(rect.right() - 2.0, rect.top() + 2.5),
                            egui::Align2::RIGHT_TOP,
                            marker,
                            FontId::new(BODY_FONT_SIZE - 1.5, FontFamily::Monospace),
                            palette.text_muted,
                        );
                    }
                }

                render_inline_label(
                    ui,
                    &item.text,
                    BODY_FONT_SIZE,
                    palette.text_primary,
                    text_w,
                    palette,
                );
            });
        }
    });
}

fn render_blockquote(ui: &mut Ui, lines: &[String], max_width: f32, palette: MarkdownPalette) {
    let joined = lines.join("\n");
    let bar_space = 12.0;
    let text_w = (max_width - bar_space).max(40.0);

    let bar_color = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        165,
    );

    let inner = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(bar_space);
        render_inline_label(
            ui,
            &joined,
            BODY_FONT_SIZE,
            palette.text_secondary,
            text_w,
            palette,
        )
    });

    let rect = inner.response.rect;
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Pos2::new(
            rect.left() + 4.5,
            (rect.bottom() - 2.0).max(rect.top() + 6.0),
        ),
    );
    ui.painter()
        .rect_filled(bar_rect, Rounding::same(1.5), bar_color);
}

fn render_horizontal_rule(ui: &mut Ui, max_width: f32, palette: MarkdownPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(max_width, 10.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, palette.border_subtle),
    );
}

#[allow(clippy::too_many_arguments)]
fn render_code_card(
    ui: &mut Ui,
    block_idx: usize,
    lang: &str,
    code: &str,
    closed: bool,
    max_width: f32,
    labels: MarkdownLabels<'_>,
    palette: MarkdownPalette,
) -> bool {
    let mut copied_now = false;
    let card_width = max_width.max(120.0);
    let inner_width = (card_width - 2.0).max(118.0);
    let badge_text = if lang.trim().is_empty() {
        "code".to_string()
    } else {
        lang.trim().to_ascii_lowercase()
    };

    let copy_mem_id: Id = ui.make_persistent_id(("md_code_copied_at", block_idx));
    let now = ui.input(|i| i.time);
    let copied_at = ui.ctx().memory(|m| m.data.get_temp::<f64>(copy_mem_id));
    let is_copied = match copied_at {
        Some(ts) if now >= ts && (now - ts) < COPY_FEEDBACK_SECS => {
            let remaining = (COPY_FEEDBACK_SECS - (now - ts)).max(0.05);
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(remaining));
            true
        }
        _ => false,
    };

    Frame::none()
        .fill(palette.bg_code_body)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(CODE_CARD_RADIUS))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_min_width(inner_width);
            ui.set_max_width(inner_width);
            ui.spacing_mut().item_spacing.y = 0.0;

            // Tonal header bar (separated purely by surface contrast, zero borders)
            Frame::none()
                .fill(palette.bg_code_header)
                .rounding(Rounding {
                    nw: CODE_CARD_RADIUS,
                    ne: CODE_CARD_RADIUS,
                    sw: 0.0,
                    se: 0.0,
                })
                .inner_margin(Margin::symmetric(12.0, 0.0))
                .show(ui, |ui| {
                    let row_w = (inner_width - 24.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(row_w, CODE_HEADER_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(&badge_text)
                                    .font(FontId::new(11.5, FontFamily::Monospace))
                                    .color(palette.text_muted),
                            );

                            if !closed {
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(dot_rect.center(), 2.5, palette.accent);
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let btn_label = if is_copied {
                                    labels.copied
                                } else {
                                    labels.copy
                                };
                                if render_copy_button(ui, btn_label, is_copied, palette) {
                                    ui.ctx().copy_text(code.to_string());
                                    ui.ctx().memory_mut(|m| {
                                        m.data.insert_temp(copy_mem_id, now);
                                    });
                                    ui.ctx().request_repaint_after(Duration::from_millis(1500));
                                    copied_now = true;
                                }
                            });
                        },
                    );
                });

            // Recessed horizontally-scrollable code body
            let body_pad_x = 14.0;
            let scroll_max_w = (inner_width - body_pad_x * 2.0).max(60.0);
            Frame::none()
                .inner_margin(Margin::symmetric(body_pad_x, 12.0))
                .show(ui, |ui| {
                    ui.set_min_width(scroll_max_w);
                    ui.set_max_width(scroll_max_w);

                    let code_job = build_code_layout_job(code, lang, palette);
                    ScrollArea::horizontal()
                        .id_salt(("md_code_scroll", block_idx))
                        .max_width(scroll_max_w)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(
                                Label::new(code_job)
                                    .wrap_mode(TextWrapMode::Extend)
                                    .selectable(true),
                            );
                        });
                });
        });

    copied_now
}

fn render_copy_button(ui: &mut Ui, label: &str, copied: bool, palette: MarkdownPalette) -> bool {
    let font_id = FontId::new(11.5, FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font_id.clone(),
        if copied {
            palette.green
        } else {
            palette.text_secondary
        },
    );

    let icon_size = 11.5;
    let gap = 5.0;
    let pad_x = 8.0;
    let total_w = pad_x + icon_size + gap + galley.size().x + pad_x;
    let total_h = 22.0;

    let (rect, response) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());
    let hovered = response.hovered();

    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if copied {
        palette.green_tint
    } else if hovered {
        palette.bg_hover
    } else {
        Color32::TRANSPARENT
    };

    let fg = if copied {
        palette.green
    } else if hovered {
        palette.text_primary
    } else {
        palette.text_muted
    };

    // Borderless ghost Copy button (`Stroke::NONE` across all states)
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect(rect, Rounding::same(6.0), bg, Stroke::NONE);
    }

    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad_x, rect.center().y - icon_size * 0.5),
        Vec2::splat(icon_size),
    );
    if copied {
        paint_check_glyph(ui.painter(), icon_rect, fg);
    } else {
        paint_copy_glyph(ui.painter(), icon_rect, fg);
    }

    let text_pos = Pos2::new(
        icon_rect.right() + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    let text_galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    ui.painter().galley(text_pos, text_galley, fg);

    response.clicked()
}

fn paint_copy_glyph(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.2_f32, color);
    let w = rect.width();
    let h = rect.height();
    let front = Rect::from_min_max(
        Pos2::new(rect.left() + w * 0.28, rect.top() + h * 0.28),
        Pos2::new(rect.right() - w * 0.06, rect.bottom() - h * 0.06),
    );
    painter.rect_stroke(front, Rounding::same(1.5), stroke);

    // Back overlapping corner
    let x0 = rect.left() + w * 0.08;
    let y0 = rect.top() + h * 0.08;
    let x1 = rect.left() + w * 0.68;
    let y1 = rect.top() + h * 0.68;
    painter.line_segment([Pos2::new(x0, y0), Pos2::new(x1, y0)], stroke);
    painter.line_segment([Pos2::new(x0, y0), Pos2::new(x0, y1)], stroke);
}

fn paint_check_glyph(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let p1 = Pos2::new(
        rect.left() + rect.width() * 0.14,
        rect.top() + rect.height() * 0.54,
    );
    let p2 = Pos2::new(
        rect.left() + rect.width() * 0.42,
        rect.top() + rect.height() * 0.80,
    );
    let p3 = Pos2::new(
        rect.left() + rect.width() * 0.88,
        rect.top() + rect.height() * 0.24,
    );
    painter.line_segment([p1, p2], stroke);
    painter.line_segment([p2, p3], stroke);
}

// ---------------------------------------------------------------------------
// Block Parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
pub(crate) enum Block {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    List(Vec<ListItem>),
    Blockquote(Vec<String>),
    HorizontalRule,
    CodeBlock {
        lang: String,
        code: String,
        closed: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListItem {
    pub indent: usize,
    pub marker: ListMarker,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ListMarker {
    Bullet,
    Ordered(String),
}

pub(crate) fn parse_blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];

        if line.trim().is_empty() {
            i += 1;
            continue;
        }

        // 1. Fenced code block (``` or ~~~)
        if let Some((fence_char, fence_len, lang)) = parse_fence_open(line) {
            i += 1;
            let mut code_lines = Vec::new();
            let mut closed = false;
            while i < lines.len() {
                if is_fence_close(lines[i], fence_char, fence_len) {
                    closed = true;
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(Block::CodeBlock {
                lang,
                code: code_lines.join("\n"),
                closed,
            });
            continue;
        }

        // 2. Horizontal rule (must precede unordered list check for `---` / `***`)
        if is_horizontal_rule(line) {
            blocks.push(Block::HorizontalRule);
            i += 1;
            continue;
        }

        // 3. ATX Heading (#, ##, ###, ...)
        if let Some((level, heading_text)) = parse_heading(line) {
            blocks.push(Block::Heading {
                level,
                text: heading_text,
            });
            i += 1;
            continue;
        }

        // 4. Blockquote (> ...)
        if parse_blockquote_line(line).is_some() {
            let mut quote_lines = Vec::new();
            while i < lines.len() {
                if let Some(q) = parse_blockquote_line(lines[i]) {
                    quote_lines.push(q.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::Blockquote(quote_lines));
            continue;
        }

        // 5. Ordered / Unordered List
        if parse_list_item(line).is_some() {
            let mut items: Vec<ListItem> = Vec::new();
            while i < lines.len() {
                let cur = lines[i];
                if cur.trim().is_empty() {
                    break;
                }
                if let Some(item) = parse_list_item(cur) {
                    items.push(item);
                    i += 1;
                } else if !items.is_empty()
                    && (cur.starts_with("  ") || cur.starts_with('\t'))
                    && parse_fence_open(cur).is_none()
                    && !is_horizontal_rule(cur)
                    && parse_heading(cur).is_none()
                    && parse_blockquote_line(cur).is_none()
                {
                    if let Some(last) = items.last_mut() {
                        if !last.text.is_empty() {
                            last.text.push(' ');
                        }
                        last.text.push_str(cur.trim());
                    }
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::List(items));
            continue;
        }

        // 6. Normal paragraph
        let mut para_lines = vec![line];
        i += 1;
        while i < lines.len() {
            let cur = lines[i];
            if cur.trim().is_empty()
                || parse_fence_open(cur).is_some()
                || is_horizontal_rule(cur)
                || parse_heading(cur).is_some()
                || parse_blockquote_line(cur).is_some()
                || parse_list_item(cur).is_some()
            {
                break;
            }
            para_lines.push(cur);
            i += 1;
        }
        blocks.push(Block::Paragraph(para_lines.join("\n")));
    }

    blocks
}

fn strip_up_to_three_spaces(line: &str) -> &str {
    let mut spaces = 0;
    for b in line.bytes() {
        if b == b' ' && spaces < 3 {
            spaces += 1;
        } else {
            break;
        }
    }
    &line[spaces..]
}

fn parse_fence_open(line: &str) -> Option<(char, usize, String)> {
    let rest = strip_up_to_three_spaces(line);
    let first = rest.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let fence_len = rest.bytes().take_while(|&b| b == first as u8).count();
    if fence_len < 3 {
        return None;
    }
    let info = rest[fence_len..].trim();
    // CommonMark: backtick fence info strings cannot contain backticks.
    if first == '`' && info.contains('`') {
        return None;
    }
    let lang = info.split_whitespace().next().unwrap_or("").to_string();
    Some((first, fence_len, lang))
}

fn is_fence_close(line: &str, fence_char: char, min_len: usize) -> bool {
    let rest = strip_up_to_three_spaces(line);
    let count = rest.bytes().take_while(|&b| b == fence_char as u8).count();
    count >= min_len && rest[count..].trim().is_empty()
}

fn is_horizontal_rule(line: &str) -> bool {
    let rest = strip_up_to_three_spaces(line).trim();
    if rest.len() < 3 {
        return false;
    }
    let mut marker: Option<char> = None;
    let mut count = 0usize;
    for ch in rest.chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if ch != '-' && ch != '*' && ch != '_' {
            return false;
        }
        match marker {
            None => {
                marker = Some(ch);
                count = 1;
            }
            Some(m) if m == ch => count += 1,
            Some(_) => return false,
        }
    }
    count >= 3
}

fn parse_heading(line: &str) -> Option<(u8, String)> {
    let rest = strip_up_to_three_spaces(line);
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let after = &rest[hashes..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    let mut content = after.trim();
    // Strip optional closing hashes preceded by whitespace.
    let trimmed_end = content.trim_end_matches('#');
    if trimmed_end.len() < content.len()
        && (trimmed_end.is_empty() || trimmed_end.ends_with(' ') || trimmed_end.ends_with('\t'))
    {
        content = trimmed_end.trim_end();
    }
    Some((hashes as u8, content.to_string()))
}

fn parse_blockquote_line(line: &str) -> Option<&str> {
    let rest = strip_up_to_three_spaces(line);
    let after = rest.strip_prefix('>')?;
    Some(after.strip_prefix(' ').unwrap_or(after))
}

fn parse_list_item(line: &str) -> Option<ListItem> {
    let indent = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .map(|b| if b == b'\t' { 2 } else { 1 })
        .sum::<usize>();
    let rest = line.trim_start_matches([' ', '\t']);

    // Unordered: `- `, `* `, `+ `
    if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
        .or_else(|| rest.strip_prefix("-\t"))
        .or_else(|| rest.strip_prefix("*\t"))
    {
        return Some(ListItem {
            indent,
            marker: ListMarker::Bullet,
            text: after.trim_end().to_string(),
        });
    }

    // Ordered: `1. ` or `1) `
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let after_digits = &rest[digits..];
        if let Some(after) = after_digits
            .strip_prefix(". ")
            .or_else(|| after_digits.strip_prefix(") "))
            .or_else(|| after_digits.strip_prefix(".\t"))
        {
            return Some(ListItem {
                indent,
                marker: ListMarker::Ordered(rest[..digits].to_string()),
                text: after.trim_end().to_string(),
            });
        }
    }

    None
}

// ---------------------------------------------------------------------------
// Inline Parser & LayoutJob Builder
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strikethrough: bool,
    pub link: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlineSpan {
    pub text: String,
    pub style: InlineStyle,
}

pub(crate) fn parse_inline_spans(text: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    parse_inline_into(text, InlineStyle::default(), &mut spans);
    spans
}

fn push_inline_span(spans: &mut Vec<InlineSpan>, text: &str, style: InlineStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut() {
        if last.style == style {
            last.text.push_str(text);
            return;
        }
    }
    spans.push(InlineSpan {
        text: text.to_string(),
        style,
    });
}

fn parse_inline_into(text: &str, base: InlineStyle, out: &mut Vec<InlineSpan>) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let rest = &text[i..];

        // 1. Backslash escape for Markdown punctuation
        if bytes[i] == b'\\' && i + 1 < len {
            let next = bytes[i + 1];
            if matches!(
                next,
                b'\\' | b'`' | b'*' | b'_' | b'[' | b']' | b'(' | b')' | b'~' | b'#'
            ) {
                push_inline_span(out, &text[i + 1..i + 2], base);
                i += 2;
                continue;
            }
        }

        // 2. Inline code (`...` or ``...``)
        if bytes[i] == b'`' {
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(close_rel) = find_closing_backticks(&text[i + ticks..], ticks) {
                let mut content = &text[i + ticks..i + ticks + close_rel];
                if content.len() >= 2
                    && content.starts_with(' ')
                    && content.ends_with(' ')
                    && !content.trim().is_empty()
                {
                    content = &content[1..content.len() - 1];
                }
                let mut style = base;
                style.code = true;
                push_inline_span(out, content, style);
                i += ticks + close_rel + ticks;
                continue;
            }
            push_inline_span(out, &text[i..i + ticks], base);
            i += ticks;
            continue;
        }

        // 3. Markdown link [label](url)
        if bytes[i] == b'[' {
            if let Some((label, consumed)) = parse_markdown_link(rest) {
                let mut style = base;
                style.link = true;
                parse_inline_into(label, style, out);
                i += consumed;
                continue;
            }
        }

        // 4. Bold + Italic (***...***)
        if rest.starts_with("***") && !base.bold && !base.italic {
            if let Some(close_rel) = find_closing_delim(&text[i + 3..], "***", false) {
                let inner = &text[i + 3..i + 3 + close_rel];
                let mut style = base;
                style.bold = true;
                style.italic = true;
                parse_inline_into(inner, style, out);
                i += 3 + close_rel + 3;
                continue;
            }
        }

        // 5. Bold (**...** or __...__)
        if rest.starts_with("**") && !base.bold {
            if let Some(close_rel) = find_closing_delim(&text[i + 2..], "**", false) {
                let inner = &text[i + 2..i + 2 + close_rel];
                let mut style = base;
                style.bold = true;
                parse_inline_into(inner, style, out);
                i += 2 + close_rel + 2;
                continue;
            }
        }
        if rest.starts_with("__") && !base.bold && !prev_char_is_alnum(text, i) {
            if let Some(close_rel) = find_closing_delim(&text[i + 2..], "__", true) {
                let inner = &text[i + 2..i + 2 + close_rel];
                let mut style = base;
                style.bold = true;
                parse_inline_into(inner, style, out);
                i += 2 + close_rel + 2;
                continue;
            }
        }

        // 6. Strikethrough (~~...~~)
        if rest.starts_with("~~") && !base.strikethrough {
            if let Some(close_rel) = find_closing_delim(&text[i + 2..], "~~", false) {
                let inner = &text[i + 2..i + 2 + close_rel];
                let mut style = base;
                style.strikethrough = true;
                parse_inline_into(inner, style, out);
                i += 2 + close_rel + 2;
                continue;
            }
        }

        // 7. Italic (*...* or _..._)
        if bytes[i] == b'*' && !rest.starts_with("**") && !base.italic {
            if let Some(close_rel) = find_closing_single_emphasis(&text[i + 1..], b'*', false) {
                let inner = &text[i + 1..i + 1 + close_rel];
                let mut style = base;
                style.italic = true;
                parse_inline_into(inner, style, out);
                i += 1 + close_rel + 1;
                continue;
            }
        }
        if bytes[i] == b'_'
            && !rest.starts_with("__")
            && !base.italic
            && !prev_char_is_alnum(text, i)
        {
            if let Some(close_rel) = find_closing_single_emphasis(&text[i + 1..], b'_', true) {
                let inner = &text[i + 1..i + 1 + close_rel];
                let mut style = base;
                style.italic = true;
                parse_inline_into(inner, style, out);
                i += 1 + close_rel + 1;
                continue;
            }
        }

        // 8. Regular UTF-8 character
        let ch = rest.chars().next().unwrap();
        let ch_len = ch.len_utf8();
        push_inline_span(out, &text[i..i + ch_len], base);
        i += ch_len;
    }
}

fn prev_char_is_alnum(text: &str, byte_idx: usize) -> bool {
    text[..byte_idx]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric())
}

fn find_closing_backticks(rest: &str, ticks: usize) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if run == ticks {
                return Some(i);
            }
            i += run;
        } else {
            i += 1;
        }
    }
    None
}

fn next_char_len(s: &str, byte_idx: usize) -> usize {
    s[byte_idx..].chars().next().map_or(0, char::len_utf8)
}

fn parse_markdown_link(rest: &str) -> Option<(&str, usize)> {
    let bytes = rest.as_bytes();
    if bytes.first() != Some(&b'[') {
        return None;
    }
    let mut i = 1;
    let mut bracket_depth = 0usize;
    let mut close_bracket = None;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => i += 1 + next_char_len(rest, i + 1),
            b'\n' => return None,
            b'[' => {
                bracket_depth += 1;
                i += 1;
            }
            b']' => {
                if bracket_depth == 0 {
                    close_bracket = Some(i);
                    break;
                }
                bracket_depth -= 1;
                i += 1;
            }
            _ => i += next_char_len(rest, i).max(1),
        }
    }
    let close_b = close_bracket?;
    if close_b <= 1 || bytes.get(close_b + 1) != Some(&b'(') {
        return None;
    }

    let mut j = close_b + 2;
    let mut paren_depth = 0usize;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' if j + 1 < bytes.len() => j += 1 + next_char_len(rest, j + 1),
            b'\n' => return None,
            b'(' => {
                paren_depth += 1;
                j += 1;
            }
            b')' => {
                if paren_depth == 0 {
                    let label = &rest[1..close_b];
                    let url = rest[close_b + 2..j].trim();
                    if url.is_empty() {
                        return None;
                    }
                    return Some((label, j + 1));
                }
                paren_depth -= 1;
                j += 1;
            }
            _ => j += next_char_len(rest, j).max(1),
        }
    }
    None
}

fn find_closing_delim(rest: &str, delim: &str, require_word_boundary: bool) -> Option<usize> {
    let first = rest.chars().next()?;
    if first.is_whitespace() {
        return None;
    }
    let mut search_from = 0;
    while let Some(pos) = rest[search_from..].find(delim) {
        let abs = search_from + pos;
        if abs > 0 {
            let prev = rest[..abs].chars().next_back();
            let after_end = abs + delim.len();
            let boundary_ok = !require_word_boundary
                || rest[after_end..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric());
            if prev.is_some_and(|c| !c.is_whitespace()) && boundary_ok {
                return Some(abs);
            }
        }
        search_from = abs + delim.len();
    }
    None
}

fn find_closing_single_emphasis(
    rest: &str,
    delim: u8,
    require_word_boundary: bool,
) -> Option<usize> {
    let first = rest.chars().next()?;
    if first.is_whitespace() || first == delim as char {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1 + next_char_len(rest, i + 1);
            continue;
        }
        if bytes[i] == b'`' {
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(close) = find_closing_backticks(&rest[i + ticks..], ticks) {
                i += ticks + close + ticks;
                continue;
            }
            i += ticks;
            continue;
        }
        if bytes[i] == delim {
            let prev_is_same = i > 0 && bytes[i - 1] == delim;
            let next_is_same = i + 1 < bytes.len() && bytes[i + 1] == delim;
            if !prev_is_same && !next_is_same && i > 0 {
                let prev_ch = rest[..i].chars().next_back();
                let boundary_ok = !require_word_boundary
                    || rest[i + 1..]
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_alphanumeric());
                if prev_ch.is_some_and(|c| !c.is_whitespace()) && boundary_ok {
                    return Some(i);
                }
            }
        }
        let ch = rest[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    None
}

fn render_inline_label(
    ui: &mut Ui,
    text: &str,
    font_size: f32,
    base_color: Color32,
    max_width: f32,
    palette: MarkdownPalette,
) -> egui::Response {
    let (job, code_sections) =
        build_inline_layout_job(text, font_size, base_color, max_width, palette);
    let has_code = code_sections.iter().any(|&is_code| is_code);
    let bg_idx = if has_code {
        Some(ui.painter().add(Shape::Noop))
    } else {
        None
    };

    let galley = ui.fonts(|f| f.layout_job(job));
    let response = ui.add(Label::new(galley.clone()).selectable(true));

    if let Some(idx) = bg_idx {
        let origin = response.rect.min.to_vec2();
        let mut pills = Vec::new();

        for row in &galley.rows {
            let mut run_rect: Option<Rect> = None;
            for glyph in &row.glyphs {
                let is_code = code_sections
                    .get(glyph.section_index as usize)
                    .copied()
                    .unwrap_or(false);
                if is_code {
                    let x0 = glyph.pos.x;
                    let x1 = x0 + glyph.advance_width;
                    let g_min = Pos2::new(x0, row.rect.min.y) + origin;
                    let g_max = Pos2::new(x1, row.rect.max.y) + origin;
                    let g_rect = Rect::from_min_max(g_min, g_max);
                    run_rect = Some(match run_rect {
                        Some(acc) => acc.union(g_rect),
                        None => g_rect,
                    });
                } else if let Some(acc) = run_rect.take() {
                    let shrink_y = (acc.height() * 0.08).min(1.5);
                    let pill = acc.expand2(Vec2::new(2.0, -shrink_y));
                    pills.push(Shape::rect_filled(
                        pill,
                        Rounding::same(INLINE_CODE_RADIUS),
                        palette.bg_inline_code,
                    ));
                }
            }
            if let Some(acc) = run_rect {
                let shrink_y = (acc.height() * 0.08).min(1.5);
                let pill = acc.expand2(Vec2::new(2.0, -shrink_y));
                pills.push(Shape::rect_filled(
                    pill,
                    Rounding::same(INLINE_CODE_RADIUS),
                    palette.bg_inline_code,
                ));
            }
        }

        if !pills.is_empty() {
            ui.painter().set(idx, Shape::Vec(pills));
        }
    }

    response
}

fn build_inline_layout_job(
    text: &str,
    font_size: f32,
    base_color: Color32,
    max_width: f32,
    palette: MarkdownPalette,
) -> (LayoutJob, Vec<bool>) {
    let spans = parse_inline_spans(text);
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_width;

    let line_height = Some(font_size * 1.48);
    let mut code_sections = Vec::with_capacity(spans.len());

    for span in spans {
        let mut fmt = TextFormat {
            font_id: FontId::new(font_size, FontFamily::Proportional),
            color: base_color,
            line_height,
            ..Default::default()
        };

        if span.style.code {
            fmt.font_id = FontId::new((font_size - 1.5).max(11.0), FontFamily::Monospace);
            fmt.color = palette.text_primary;
            fmt.background = Color32::TRANSPARENT;
        } else {
            if span.style.bold {
                fmt.color = palette.text_bold;
                fmt.extra_letter_spacing = 0.2;
            }
            if span.style.italic {
                fmt.italics = true;
            }
            if span.style.link {
                fmt.color = palette.accent_soft;
                let ul = Color32::from_rgba_unmultiplied(
                    palette.accent_soft.r(),
                    palette.accent_soft.g(),
                    palette.accent_soft.b(),
                    130,
                );
                fmt.underline = Stroke::new(1.0_f32, ul);
            }
            if span.style.strikethrough {
                fmt.color = palette.text_muted;
                fmt.strikethrough = Stroke::new(1.0_f32, palette.text_muted);
            }
        }

        code_sections.push(span.style.code);
        job.append(&span.text, 0.0, fmt);
    }

    (job, code_sections)
}

// ---------------------------------------------------------------------------
// Pure-Rust Syntax Highlighter
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxKind {
    Plain,
    Keyword,
    String,
    Number,
    Type,
    Comment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HighlightSpan {
    pub text: String,
    pub kind: SyntaxKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LangKind {
    Rust,
    Python,
    JsTs,
    Shell,
    Json,
    Toml,
    Sql,
    CLike,
    Plain,
}

impl LangKind {
    fn from_tag(tag: &str) -> Self {
        match tag.trim().to_ascii_lowercase().as_str() {
            "rs" | "rust" => Self::Rust,
            "py" | "python" | "py3" => Self::Python,
            "js" | "javascript" | "jsx" | "ts" | "typescript" | "tsx" | "mjs" | "cjs" => Self::JsTs,
            "sh" | "bash" | "zsh" | "shell" | "fish" | "ps1" | "pwsh" | "powershell" | "cmd"
            | "bat" => Self::Shell,
            "json" | "jsonc" | "json5" => Self::Json,
            "toml" | "ini" | "yaml" | "yml" => Self::Toml,
            "sql" | "sqlite" | "postgres" | "postgresql" | "mysql" => Self::Sql,
            "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "c++" | "go" | "golang" | "java" | "cs"
            | "csharp" | "swift" | "kotlin" | "kt" | "zig" => Self::CLike,
            _ => Self::Plain,
        }
    }
}

fn push_hl(out: &mut Vec<HighlightSpan>, slice: &str, kind: SyntaxKind) {
    if slice.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.kind == kind {
            last.text.push_str(slice);
            return;
        }
    }
    out.push(HighlightSpan {
        text: slice.to_string(),
        kind,
    });
}

pub(crate) fn highlight_code(code: &str, lang_tag: &str) -> Vec<HighlightSpan> {
    let lang = LangKind::from_tag(lang_tag);
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        let rest = &code[i..];

        // 1. Line comments
        if matches!(
            lang,
            LangKind::Rust | LangKind::JsTs | LangKind::Json | LangKind::CLike | LangKind::Plain
        ) && rest.starts_with("//")
        {
            let end = rest.find('\n').map_or(len, |p| i + p);
            push_hl(&mut out, &code[i..end], SyntaxKind::Comment);
            i = end;
            continue;
        }
        if matches!(lang, LangKind::Python | LangKind::Shell | LangKind::Toml) && b == b'#' {
            let end = rest.find('\n').map_or(len, |p| i + p);
            push_hl(&mut out, &code[i..end], SyntaxKind::Comment);
            i = end;
            continue;
        }
        if lang == LangKind::Sql && rest.starts_with("--") {
            let end = rest.find('\n').map_or(len, |p| i + p);
            push_hl(&mut out, &code[i..end], SyntaxKind::Comment);
            i = end;
            continue;
        }

        // 2. Block comments (/* ... */)
        if matches!(
            lang,
            LangKind::Rust | LangKind::JsTs | LangKind::Json | LangKind::Sql | LangKind::CLike
        ) && rest.starts_with("/*")
        {
            let end = scan_block_comment(code, i, lang == LangKind::Rust);
            push_hl(&mut out, &code[i..end], SyntaxKind::Comment);
            i = end;
            continue;
        }

        // 3. C/C++ preprocessor directives (#include, #define, ...)
        if lang == LangKind::CLike && b == b'#' && is_line_start(code, i) {
            let mut j = i + 1;
            while j < len && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            push_hl(&mut out, &code[i..j], SyntaxKind::Keyword);
            i = j;
            continue;
        }

        // 4. TOML section header `[section]` / `[[array]]`
        if lang == LangKind::Toml && b == b'[' && is_line_start(code, i) {
            if let Some(close) = rest.find(']') {
                let mut end = i + close + 1;
                if end < len && bytes[end] == b']' {
                    end += 1;
                }
                push_hl(&mut out, &code[i..end], SyntaxKind::Type);
                i = end;
                continue;
            }
        }

        // 5. Python triple-quoted strings ("""...""" or '''...''')
        if lang == LangKind::Python && (rest.starts_with("\"\"\"") || rest.starts_with("'''")) {
            let delim = &rest[..3];
            let end = scan_triple_string(code, i, delim);
            push_hl(&mut out, &code[i..end], SyntaxKind::String);
            i = end;
            continue;
        }

        // 6. Rust raw strings (r"...", r#"..."#, br#"..."#)
        if lang == LangKind::Rust {
            if let Some(end) = try_scan_rust_raw_string(code, i) {
                push_hl(&mut out, &code[i..end], SyntaxKind::String);
                i = end;
                continue;
            }
        }

        // 7. Double-quoted string
        if b == b'"' {
            let end = scan_quoted_string(code, i, b'"', true);
            let kind = if lang == LangKind::Json && next_non_ws_is(code, end, b':') {
                SyntaxKind::Type
            } else {
                SyntaxKind::String
            };
            push_hl(&mut out, &code[i..end], kind);
            i = end;
            continue;
        }

        // 8. Single-quoted string / Rust char literal vs lifetime
        if b == b'\'' {
            if lang == LangKind::Rust {
                if let Some(end) = try_scan_rust_char_literal(code, i) {
                    push_hl(&mut out, &code[i..end], SyntaxKind::String);
                    i = end;
                    continue;
                }
                if i + 1 < len && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_') {
                    let mut j = i + 2;
                    while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                        j += 1;
                    }
                    push_hl(&mut out, &code[i..j], SyntaxKind::Type);
                    i = j;
                    continue;
                }
            } else if matches!(
                lang,
                LangKind::Python
                    | LangKind::JsTs
                    | LangKind::Shell
                    | LangKind::Toml
                    | LangKind::Sql
                    | LangKind::CLike
            ) {
                let end = scan_quoted_string(code, i, b'\'', lang != LangKind::Toml);
                push_hl(&mut out, &code[i..end], SyntaxKind::String);
                i = end;
                continue;
            }
        }

        // 9. Backtick string (JS/TS template literal, Go raw string, Shell command sub)
        if b == b'`' && matches!(lang, LangKind::JsTs | LangKind::CLike | LangKind::Shell) {
            let end = scan_quoted_string(code, i, b'`', lang != LangKind::CLike);
            push_hl(&mut out, &code[i..end], SyntaxKind::String);
            i = end;
            continue;
        }

        // 10. Shell variable ($VAR, ${VAR})
        if lang == LangKind::Shell && b == b'$' && i + 1 < len {
            if bytes[i + 1] == b'{' {
                let end = rest.find('}').map_or(i + 2, |p| i + p + 1);
                push_hl(&mut out, &code[i..end], SyntaxKind::Type);
                i = end;
                continue;
            }
            if bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_' {
                let mut j = i + 2;
                while j < len
                    && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b':')
                {
                    j += 1;
                }
                push_hl(&mut out, &code[i..j], SyntaxKind::Type);
                i = j;
                continue;
            }
        }

        // 11. Python decorator (@decorator)
        if lang == LangKind::Python && b == b'@' && is_line_start(code, i) {
            let mut j = i + 1;
            while j < len
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'.')
            {
                j += 1;
            }
            push_hl(&mut out, &code[i..j], SyntaxKind::Type);
            i = j;
            continue;
        }

        // 12. Numbers (decimal, hex, binary, octal, float, underscores)
        if b.is_ascii_digit()
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
        {
            let end = scan_number(code, i);
            push_hl(&mut out, &code[i..end], SyntaxKind::Number);
            i = end;
            continue;
        }

        // 13. Identifiers / Keywords / Types / Macros / Function calls
        if b.is_ascii_alphabetic() || b == b'_' {
            let mut j = i + 1;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let ident = &code[i..j];

            // Rust macro invocation (`ident!`)
            if lang == LangKind::Rust && j < len && bytes[j] == b'!' {
                let next_is_eq = j + 1 < len && bytes[j + 1] == b'=';
                if !next_is_eq {
                    push_hl(&mut out, &code[i..j + 1], SyntaxKind::Type);
                    i = j + 1;
                    continue;
                }
            }

            let kind = classify_identifier(ident, lang, code, i, j);
            push_hl(&mut out, ident, kind);
            i = j;
            continue;
        }

        // 14. Plain character / punctuation / UTF-8 text
        let ch = rest.chars().next().unwrap();
        let ch_len = ch.len_utf8();
        push_hl(&mut out, &code[i..i + ch_len], SyntaxKind::Plain);
        i += ch_len;
    }

    out
}

fn is_line_start(code: &str, idx: usize) -> bool {
    let bytes = code.as_bytes();
    let mut k = idx;
    while k > 0 {
        k -= 1;
        match bytes[k] {
            b'\n' => return true,
            b' ' | b'\t' | b'\r' => continue,
            _ => return false,
        }
    }
    true
}

fn next_non_ws_is(code: &str, start: usize, target: u8) -> bool {
    let bytes = code.as_bytes();
    let mut k = start;
    while k < bytes.len() && (bytes[k] == b' ' || bytes[k] == b'\t') {
        k += 1;
    }
    k < bytes.len() && bytes[k] == target
}

fn scan_block_comment(code: &str, start: usize, nested: bool) -> usize {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = start + 2;
    let mut depth = 1usize;
    while i + 1 < len {
        if nested && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    len
}

fn scan_triple_string(code: &str, start: usize, delim: &str) -> usize {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = start + 3;
    while i < len {
        if bytes[i] == b'\\' && i + 1 < len {
            i += 1 + next_char_len(code, i + 1);
            continue;
        }
        if code[i..].starts_with(delim) {
            return i + 3;
        }
        let ch = code[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    len
}

fn try_scan_rust_raw_string(code: &str, start: usize) -> Option<usize> {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut j = start;
    if bytes[j] == b'b' {
        j += 1;
    }
    if j >= len || bytes[j] != b'r' {
        return None;
    }
    j += 1;
    let hashes = bytes[j..].iter().take_while(|&&b| b == b'#').count();
    j += hashes;
    if j >= len || bytes[j] != b'"' {
        return None;
    }
    j += 1;
    while j < len {
        if bytes[j] == b'"' {
            let close_hashes = bytes[j + 1..].iter().take_while(|&&b| b == b'#').count();
            if close_hashes >= hashes {
                return Some(j + 1 + hashes);
            }
        }
        j += 1;
    }
    Some(len)
}

fn try_scan_rust_char_literal(code: &str, start: usize) -> Option<usize> {
    let bytes = code.as_bytes();
    let len = bytes.len();
    if start + 2 >= len || bytes[start] != b'\'' {
        return None;
    }
    if bytes[start + 1] == b'\\' {
        // Escaped char literal: '\n', '\'', '\x7f', '\u{1234}'
        let mut j = start + 2;
        let limit = (start + 12).min(len);
        while j < limit {
            if bytes[j] == b'\'' {
                return Some(j + 1);
            }
            if bytes[j] == b'\n' {
                return None;
            }
            j += 1;
        }
        return None;
    }
    let ch = code[start + 1..].chars().next()?;
    if ch == '\n' || ch == '\'' {
        return None;
    }
    let after = start + 1 + ch.len_utf8();
    if after < len && bytes[after] == b'\'' {
        return Some(after + 1);
    }
    None
}

fn scan_quoted_string(code: &str, start: usize, quote: u8, allow_escape: bool) -> usize {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        if allow_escape && bytes[i] == b'\\' && i + 1 < len {
            i += 1 + next_char_len(code, i + 1);
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        if bytes[i] == b'\n' && quote != b'`' {
            return i;
        }
        let ch = code[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    len
}

fn scan_number(code: &str, start: usize) -> usize {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = start;

    // 0x / 0b / 0o prefixes
    if bytes[i] == b'0'
        && i + 1 < len
        && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
    {
        i += 2;
        while i < len && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
            i += 1;
        }
    } else {
        while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
            i += 1;
        }
        // Decimal point (only if followed by digit, avoiding `1..10` range)
        if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
            i += 1;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
        }
        // Exponent (1e-5, 2.5E+3)
        if i < len && matches!(bytes[i], b'e' | b'E') {
            let mut k = i + 1;
            if k < len && matches!(bytes[k], b'+' | b'-') {
                k += 1;
            }
            if k < len && bytes[k].is_ascii_digit() {
                i = k;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
            }
        }
    }

    // Optional Rust/C numeric type suffix (u32, f64, usize, ul, f)
    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }

    i
}

fn is_pascal_case(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    chars.any(|c| c.is_ascii_lowercase())
}

fn classify_identifier(
    ident: &str,
    lang: LangKind,
    code: &str,
    start: usize,
    end: usize,
) -> SyntaxKind {
    let is_call = next_non_ws_is(code, end, b'(');
    match lang {
        LangKind::Rust => {
            if is_rust_keyword(ident) {
                return SyntaxKind::Keyword;
            }
            if is_rust_primitive(ident) || is_pascal_case(ident) || is_call {
                return SyntaxKind::Type;
            }
        }
        LangKind::Python => {
            if is_python_keyword(ident) {
                return SyntaxKind::Keyword;
            }
            if is_python_builtin(ident) || is_pascal_case(ident) || is_call {
                return SyntaxKind::Type;
            }
        }
        LangKind::JsTs => {
            if is_js_ts_keyword(ident) {
                return SyntaxKind::Keyword;
            }
            if is_js_ts_type(ident) || is_pascal_case(ident) || is_call {
                return SyntaxKind::Type;
            }
        }
        LangKind::Shell => {
            if is_shell_keyword(ident) {
                return SyntaxKind::Keyword;
            }
        }
        LangKind::Json => {
            if matches!(ident, "true" | "false" | "null") {
                return SyntaxKind::Keyword;
            }
        }
        LangKind::Toml => {
            if matches!(ident, "true" | "false" | "null" | "yes" | "no") {
                return SyntaxKind::Keyword;
            }
            if is_line_start(code, start)
                && (next_non_ws_is(code, end, b'=') || next_non_ws_is(code, end, b':'))
            {
                return SyntaxKind::Type;
            }
        }
        LangKind::Sql => {
            let upper = ident.to_ascii_uppercase();
            if is_sql_keyword(&upper) {
                return SyntaxKind::Keyword;
            }
            if is_sql_type(&upper) || is_call {
                return SyntaxKind::Type;
            }
        }
        LangKind::CLike => {
            if is_clike_keyword(ident) {
                return SyntaxKind::Keyword;
            }
            if is_clike_type(ident) || is_pascal_case(ident) || is_call {
                return SyntaxKind::Type;
            }
        }
        LangKind::Plain => {}
    }

    SyntaxKind::Plain
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
    )
}

fn is_rust_primitive(s: &str) -> bool {
    matches!(
        s,
        "bool"
            | "char"
            | "str"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f32"
            | "f64"
    )
}

fn is_python_keyword(s: &str) -> bool {
    matches!(
        s,
        "False"
            | "None"
            | "True"
            | "and"
            | "as"
            | "assert"
            | "async"
            | "await"
            | "break"
            | "case"
            | "class"
            | "continue"
            | "def"
            | "del"
            | "elif"
            | "else"
            | "except"
            | "finally"
            | "for"
            | "from"
            | "global"
            | "if"
            | "import"
            | "in"
            | "is"
            | "lambda"
            | "match"
            | "nonlocal"
            | "not"
            | "or"
            | "pass"
            | "raise"
            | "return"
            | "try"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_python_builtin(s: &str) -> bool {
    matches!(
        s,
        "int"
            | "float"
            | "str"
            | "bool"
            | "list"
            | "dict"
            | "set"
            | "tuple"
            | "bytes"
            | "object"
            | "type"
    )
}

fn is_js_ts_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "declare"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "false"
            | "finally"
            | "for"
            | "from"
            | "function"
            | "get"
            | "if"
            | "implements"
            | "import"
            | "in"
            | "infer"
            | "instanceof"
            | "interface"
            | "is"
            | "keyof"
            | "let"
            | "module"
            | "namespace"
            | "never"
            | "new"
            | "null"
            | "of"
            | "override"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "readonly"
            | "return"
            | "satisfies"
            | "set"
            | "static"
            | "super"
            | "switch"
            | "this"
            | "throw"
            | "true"
            | "try"
            | "type"
            | "typeof"
            | "undefined"
            | "unknown"
            | "var"
            | "void"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_js_ts_type(s: &str) -> bool {
    matches!(
        s,
        "string" | "number" | "boolean" | "bigint" | "symbol" | "object" | "any"
    )
}

fn is_shell_keyword(s: &str) -> bool {
    matches!(
        s,
        "if" | "then"
            | "else"
            | "elif"
            | "fi"
            | "for"
            | "in"
            | "do"
            | "done"
            | "while"
            | "until"
            | "case"
            | "esac"
            | "function"
            | "return"
            | "local"
            | "export"
            | "unset"
            | "readonly"
            | "shift"
            | "exit"
            | "break"
            | "continue"
            | "true"
            | "false"
            | "param"
            | "foreach"
            | "switch"
            | "try"
            | "catch"
            | "finally"
            | "throw"
            | "begin"
            | "process"
            | "end"
            | "npm"
            | "cargo"
            | "git"
            | "sudo"
            | "echo"
            | "curl"
            | "gemini"
            | "agy"
    )
}

fn is_sql_keyword(s: &str) -> bool {
    matches!(
        s,
        "SELECT"
            | "FROM"
            | "WHERE"
            | "INSERT"
            | "INTO"
            | "VALUES"
            | "UPDATE"
            | "SET"
            | "DELETE"
            | "CREATE"
            | "TABLE"
            | "INDEX"
            | "VIRTUAL"
            | "USING"
            | "DROP"
            | "ALTER"
            | "ADD"
            | "JOIN"
            | "INNER"
            | "LEFT"
            | "RIGHT"
            | "OUTER"
            | "ON"
            | "AS"
            | "AND"
            | "OR"
            | "NOT"
            | "IN"
            | "IS"
            | "NULL"
            | "LIKE"
            | "MATCH"
            | "ORDER"
            | "BY"
            | "GROUP"
            | "HAVING"
            | "LIMIT"
            | "OFFSET"
            | "DISTINCT"
            | "UNION"
            | "ALL"
            | "CASE"
            | "WHEN"
            | "THEN"
            | "ELSE"
            | "END"
            | "PRIMARY"
            | "KEY"
            | "FOREIGN"
            | "REFERENCES"
            | "UNIQUE"
            | "DEFAULT"
            | "CHECK"
            | "BEGIN"
            | "COMMIT"
            | "ROLLBACK"
            | "IF"
            | "EXISTS"
            | "PRAGMA"
            | "WITH"
            | "RETURNING"
            | "ASC"
            | "DESC"
            | "TRUE"
            | "FALSE"
    )
}

fn is_sql_type(s: &str) -> bool {
    matches!(
        s,
        "INTEGER"
            | "INT"
            | "BIGINT"
            | "TEXT"
            | "VARCHAR"
            | "CHAR"
            | "REAL"
            | "FLOAT"
            | "DOUBLE"
            | "BLOB"
            | "BOOLEAN"
            | "BOOL"
            | "DATE"
            | "TIMESTAMP"
            | "JSON"
            | "JSONB"
            | "UUID"
            | "NUMERIC"
            | "FTS5"
    )
}

fn is_clike_keyword(s: &str) -> bool {
    matches!(
        s,
        "auto"
            | "break"
            | "case"
            | "catch"
            | "chan"
            | "class"
            | "const"
            | "constexpr"
            | "continue"
            | "default"
            | "defer"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "explicit"
            | "extern"
            | "fallthrough"
            | "false"
            | "final"
            | "for"
            | "friend"
            | "func"
            | "go"
            | "goto"
            | "if"
            | "import"
            | "inline"
            | "interface"
            | "map"
            | "mutable"
            | "namespace"
            | "new"
            | "nil"
            | "noexcept"
            | "nullptr"
            | "operator"
            | "override"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "range"
            | "register"
            | "return"
            | "select"
            | "sizeof"
            | "static"
            | "struct"
            | "switch"
            | "template"
            | "this"
            | "throw"
            | "true"
            | "try"
            | "type"
            | "typedef"
            | "typename"
            | "union"
            | "using"
            | "var"
            | "virtual"
            | "volatile"
            | "while"
    )
}

fn is_clike_type(s: &str) -> bool {
    matches!(
        s,
        "void"
            | "bool"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "size_t"
            | "ssize_t"
            | "int8_t"
            | "int16_t"
            | "int32_t"
            | "int64_t"
            | "uint8_t"
            | "uint16_t"
            | "uint32_t"
            | "uint64_t"
            | "string"
            | "byte"
            | "rune"
            | "error"
            | "any"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "uint"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "uintptr"
            | "float32"
            | "float64"
    )
}

fn build_code_layout_job(code: &str, lang: &str, palette: MarkdownPalette) -> LayoutJob {
    let spans = highlight_code(code, lang);
    let mut job = LayoutJob::default();
    // Never soft-wrap inside a code block; horizontal ScrollArea handles wide lines cleanly.
    job.wrap.max_width = f32::INFINITY;

    let font_id = FontId::new(CODE_FONT_SIZE, FontFamily::Monospace);
    let line_height = Some(CODE_FONT_SIZE * 1.5);

    for span in spans {
        let color = match span.kind {
            SyntaxKind::Keyword => palette.syntax_keyword,
            SyntaxKind::String => palette.syntax_string,
            SyntaxKind::Number => palette.syntax_number,
            SyntaxKind::Type => palette.syntax_type,
            SyntaxKind::Comment => palette.syntax_comment,
            SyntaxKind::Plain => palette.syntax_plain,
        };
        job.append(
            &span.text,
            0.0,
            TextFormat {
                font_id: font_id.clone(),
                color,
                line_height,
                ..Default::default()
            },
        );
    }

    job
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_quotes_hr_and_paragraphs() {
        let md = "\
# Main Title
## Subtitle
### Section

Intro paragraph with **bold** and `code`.

- First item
- Second item
  continued line
* Third item

1. Step one
2. Step two

> Quoted line 1
> Quoted line 2

---

Final paragraph.";

        let blocks = parse_blocks(md);
        assert_eq!(blocks.len(), 9);
        assert_eq!(
            blocks[0],
            Block::Heading {
                level: 1,
                text: "Main Title".to_string()
            }
        );
        assert_eq!(
            blocks[1],
            Block::Heading {
                level: 2,
                text: "Subtitle".to_string()
            }
        );
        assert_eq!(
            blocks[2],
            Block::Heading {
                level: 3,
                text: "Section".to_string()
            }
        );
        assert_eq!(
            blocks[3],
            Block::Paragraph("Intro paragraph with **bold** and `code`.".to_string())
        );
        assert_eq!(
            blocks[4],
            Block::List(vec![
                ListItem {
                    indent: 0,
                    marker: ListMarker::Bullet,
                    text: "First item".to_string(),
                },
                ListItem {
                    indent: 0,
                    marker: ListMarker::Bullet,
                    text: "Second item continued line".to_string(),
                },
                ListItem {
                    indent: 0,
                    marker: ListMarker::Bullet,
                    text: "Third item".to_string(),
                },
            ])
        );
        assert_eq!(
            blocks[5],
            Block::List(vec![
                ListItem {
                    indent: 0,
                    marker: ListMarker::Ordered("1".to_string()),
                    text: "Step one".to_string(),
                },
                ListItem {
                    indent: 0,
                    marker: ListMarker::Ordered("2".to_string()),
                    text: "Step two".to_string(),
                },
            ])
        );
        assert_eq!(
            blocks[6],
            Block::Blockquote(vec![
                "Quoted line 1".to_string(),
                "Quoted line 2".to_string(),
            ])
        );
        assert_eq!(blocks[7], Block::HorizontalRule);
        assert_eq!(blocks[8], Block::Paragraph("Final paragraph.".to_string()));
    }

    #[test]
    fn parses_closed_and_unclosed_streaming_fences() {
        let closed_md = "Before\n```rust\nfn main() {}\n```\nAfter";
        let blocks = parse_blocks(closed_md);
        assert_eq!(blocks.len(), 3);
        assert_eq!(
            blocks[1],
            Block::CodeBlock {
                lang: "rust".to_string(),
                code: "fn main() {}".to_string(),
                closed: true,
            }
        );

        let streaming_md = concat!(
            "Generating patch:\n",
            "```typescript\n",
            "const count = 42;\n",
            "export function greet(name: string) {",
        );
        let blocks = parse_blocks(streaming_md);
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[1],
            Block::CodeBlock {
                lang: "typescript".to_string(),
                code: "const count = 42;\nexport function greet(name: string) {".to_string(),
                closed: false,
            }
        );
    }

    fn has_hl(spans: &[HighlightSpan], needle: &str, kind: SyntaxKind) -> bool {
        spans.iter().any(|s| s.text == needle && s.kind == kind)
    }

    #[test]
    fn parses_inline_spans_safely_with_cjk_and_snake_case() {
        let input = concat!(
            "Use **bold**, *italic*, `bg_code_body`, ",
            "[Docs](https://example.com/a_(b)), and ",
            "render_markdown_with_palette in 한국어 **강조**.",
        );
        let spans = parse_inline_spans(input);

        assert!(spans.iter().any(|s| s.text == "bold" && s.style.bold));
        assert!(spans.iter().any(|s| s.text == "italic" && s.style.italic));
        assert!(spans
            .iter()
            .any(|s| s.text == "bg_code_body" && s.style.code));
        assert!(spans.iter().any(|s| s.text == "Docs" && s.style.link));
        let has_plain_snake = spans
            .iter()
            .any(|s| s.text.contains("render_markdown_with_palette") && !s.style.italic);
        assert!(has_plain_snake);
        assert!(spans.iter().any(|s| s.text == "강조" && s.style.bold));
    }

    #[test]
    fn handles_unclosed_inline_markers_and_utf8_escapes_gracefully() {
        let spans = parse_inline_spans("Streaming **incomplete and `unclosed");
        let combined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(combined, "Streaming **incomplete and `unclosed");

        let utf8_spans = parse_inline_spans("[한\\글](https://example.com) *한\\글*");
        assert!(utf8_spans.iter().any(|s| s.style.link));
        assert!(utf8_spans.iter().any(|s| s.style.italic));

        let hl = highlight_code("let s = \"한\\글\";", "rust");
        assert!(has_hl(&hl, "\"한\\글\"", SyntaxKind::String));
    }

    #[test]
    fn highlights_rust_keywords_strings_numbers_types_macros_lifetimes_and_comments() {
        let code = "\
// Compute right dock rect
pub fn dock<'a>(width: f32) -> Option<Vec<u8>> {
    let msg = \"ready\";
    let ch = 'x';
    println!(\"{msg}: {}\", 42_u32);
    None
}";
        let spans = highlight_code(code, "rust");

        assert!(has_hl(
            &spans,
            "// Compute right dock rect",
            SyntaxKind::Comment
        ));
        assert!(has_hl(&spans, "pub", SyntaxKind::Keyword));
        assert!(has_hl(&spans, "fn", SyntaxKind::Keyword));
        assert!(has_hl(&spans, "'a", SyntaxKind::Type));
        assert!(has_hl(&spans, "f32", SyntaxKind::Type));
        assert!(has_hl(&spans, "Option", SyntaxKind::Type));
        assert!(has_hl(&spans, "\"ready\"", SyntaxKind::String));
        assert!(has_hl(&spans, "'x'", SyntaxKind::String));
        assert!(has_hl(&spans, "println!", SyntaxKind::Type));
        assert!(has_hl(&spans, "42_u32", SyntaxKind::Number));
    }

    #[test]
    fn highlights_python_json_toml_sql_go_and_shell() {
        let py_src = "# note\ndef run(x: int):\n    return \"ok\" if x > 10 else None";
        let py = highlight_code(py_src, "py");
        assert!(has_hl(&py, "# note", SyntaxKind::Comment));
        assert!(has_hl(&py, "def", SyntaxKind::Keyword));
        assert!(has_hl(&py, "\"ok\"", SyntaxKind::String));
        assert!(has_hl(&py, "10", SyntaxKind::Number));

        let json_src = "{\"model\": \"gemini-2.5-pro\", \"ok\": true, \"n\": 3}";
        let json = highlight_code(json_src, "json");
        assert!(has_hl(&json, "\"model\"", SyntaxKind::Type));
        assert!(has_hl(&json, "\"gemini-2.5-pro\"", SyntaxKind::String));
        assert!(has_hl(&json, "true", SyntaxKind::Keyword));
        assert!(has_hl(&json, "3", SyntaxKind::Number));

        let toml_src = "[package]\nname = \"gemini-dock\"\n# comment\nenabled = true";
        let toml = highlight_code(toml_src, "toml");
        assert!(has_hl(&toml, "[package]", SyntaxKind::Type));
        assert!(has_hl(&toml, "name", SyntaxKind::Type));
        assert!(has_hl(&toml, "true", SyntaxKind::Keyword));

        let sql_src = "-- search\nSELECT id FROM sessions WHERE body MATCH 'rust' LIMIT 5;";
        let sql = highlight_code(sql_src, "sql");
        assert!(has_hl(&sql, "-- search", SyntaxKind::Comment));
        assert!(has_hl(&sql, "SELECT", SyntaxKind::Keyword));
        assert!(has_hl(&sql, "'rust'", SyntaxKind::String));
        assert!(has_hl(&sql, "5", SyntaxKind::Number));

        let go_src = "func main() { const n int = 7; return }";
        let go = highlight_code(go_src, "go");
        assert!(has_hl(&go, "func", SyntaxKind::Keyword));
        assert!(has_hl(&go, "int", SyntaxKind::Type));
        assert!(has_hl(&go, "7", SyntaxKind::Number));

        let sh_src = "npm install -g \"@google/gemini-cli\" # install\necho $HOME";
        let sh = highlight_code(sh_src, "bash");
        assert!(has_hl(&sh, "npm", SyntaxKind::Keyword));
        assert!(has_hl(&sh, "$HOME", SyntaxKind::Type));
        assert!(has_hl(&sh, "# install", SyntaxKind::Comment));
    }

    #[test]
    fn palette_switches_between_dark_and_light() {
        let dark = MarkdownPalette::for_dark_mode(true);
        let light = MarkdownPalette::for_dark_mode(false);
        assert_ne!(dark.bg_code_body, light.bg_code_body);
        assert_ne!(dark.text_primary, light.text_primary);
        assert_ne!(dark.syntax_keyword, light.syntax_keyword);
    }

    #[test]
    fn renders_in_headless_egui_context_for_dark_light_and_narrow_sidebar() {
        let ctx = egui::Context::default();
        let long_line = "let very_long_identifier = \"0123456789\".repeat(20);";
        let sample = format!(
            "# Heading\n\nSome **bold** and `inline` text.\n\n```rust\n{long_line}\n```\n\n> Quote"
        );

        for dark in [true, false] {
            let mut outcome = MarkdownOutcome::default();
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    outcome = render_markdown(
                        ui,
                        ("test_msg", dark),
                        &sample,
                        MarkdownLabels::default(),
                        dark,
                    );
                });
            });
            assert!(!outcome.copied_code);
        }
    }
}

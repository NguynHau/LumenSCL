// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Apple Music / PureTune-scale horizontal Discover shelves (`<` / `>` inline header controls,
//! `204px` squircle artwork cards, full-bleed background extension beneath the floating Liquid
//! Glass Sidebar, 2D horizontal+vertical viewport culling, and Liquid Glass Daily Mix Hero Card).

use egui::scroll_area::ScrollBarVisibility;
use egui::{
    pos2, vec2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, ScrollArea, Sense, Stroke, Ui,
    Vec2,
};

use crate::artwork::ArtworkCache;
use crate::i18n::{tracks_count, Language};
use crate::models::Track;
use crate::ui::theme::{
    anim_bool, bold, ease_out_cubic, glass, is_light_theme, lerp_color, regular, semibold, shade,
    spring_scale, ui_text_muted, ui_text_primary, ui_text_secondary, with_alpha,
};
use crate::ui::widgets::{
    paint_artwork_alpha, paint_content_group, paint_item_state, paint_play_disc, soft_shadow,
    text_elided,
};

pub const SHELF_CARD_W: f32 = 156.0;
pub const SHELF_CARD_GAP: f32 = 14.0;
const ARROW_SIZE: f32 = 40.0;
const SHELF_VIEWPORT_BUFFER_Y: f32 = 420.0;

/// Zero-RAM scroll-reveal entrance progress (`alpha`, `y_offset_px`).
/// Animates for ~240ms as a card enters the viewport, then settles at `(1.0, 0.0)` with 0% idle CPU.
fn card_reveal(ctx: &egui::Context, id: Id, visible: bool) -> (f32, f32) {
    if !crate::ui::theme::backdrop_effects_enabled() {
        return (1.0, 0.0);
    }
    let t = ease_out_cubic(anim_bool(ctx, id.with("rev"), visible, 0.24));
    (0.18 + 0.82 * t, (1.0 - t) * 9.0)
}

fn paint_chevron(painter: &egui::Painter, center: Pos2, size: f32, right: bool, color: Color32) {
    let dx = if right { size * 0.45 } else { -size * 0.45 };
    let stroke = Stroke::new(1.9_f32, color);
    painter.line_segment(
        [
            pos2(center.x - dx * 0.5, center.y - size * 0.72),
            pos2(center.x + dx, center.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            pos2(center.x + dx, center.y),
            pos2(center.x - dx * 0.5, center.y + size * 0.72),
        ],
        stroke,
    );
}

/// Round arrow lying on the covers at one end of a [`slide_row`].
fn edge_arrow(ui: &mut Ui, id: Id, center: Pos2, right: bool, enabled: bool) -> bool {
    let shown = ease_out_cubic(anim_bool(ui.ctx(), id.with("shown"), enabled, 0.16));
    if shown <= 0.01 {
        return false;
    }
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let rect = Rect::from_center_size(center, Vec2::splat(ARROW_SIZE));
    let resp = ui.interact(rect, id, sense);
    let h = ease_out_cubic(anim_bool(ui.ctx(), id.with("h"), resp.hovered(), 0.12));
    let radius = ARROW_SIZE * 0.5;
    soft_shadow(ui.painter(), rect, radius, 14.0, 0.40 * shown);
    ui.painter()
        .circle_filled(center, radius, shade((0.70 + 0.16 * h) * shown));
    let color = with_alpha(Color32::WHITE, (0.86 + 0.14 * h) * shown);
    paint_chevron(ui.painter(), center, 11.0, right, color);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

/// Geometry of a [`slide_row`].
pub struct SlideRow {
    /// Empty space before the first card.
    pub lead: f32,
    /// Distance from the left edge to the "back" arrow's area.
    pub arrow_inset: f32,
    /// Distance covered by one arrow press.
    pub step: f32,
    pub gap: f32,
    /// Height of the covers, which the arrows are centered on.
    pub cover_h: f32,
}

/// One row of cards that slides sideways, with arrows on the covers at both ends.
/// Also returns whether the end of the row is close.
pub fn slide_row<R>(
    ui: &mut Ui,
    row_id: impl std::hash::Hash + Copy,
    row: SlideRow,
    add_cards: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let pending_key = Id::new(("motly_shelf_target_x", row_id));
    let metrics_key = Id::new(("motly_shelf_metrics", row_id));
    let (prev_scroll_x, prev_max_scroll) = ui
        .ctx()
        .data(|d| d.get_temp::<(f32, f32)>(metrics_key).unwrap_or((0.0, 0.0)));

    // Smooth, immediately cancellable horizontal scroll easing (`motion.md › Providing feedback`):
    // manual wheel/trackpad/drag input cancels arrow easing right away; settles to 0% idle CPU.
    let mut sa = ScrollArea::horizontal()
        .id_salt(("motly_shelf_scroll", row_id))
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, true]);
    let active_target = ui.ctx().data(|d| d.get_temp::<f32>(pending_key));
    if let Some(target_x) = active_target {
        let user_scroll_x = ui.ctx().input(|i| i.raw_scroll_delta.x.abs() > 0.25);
        if user_scroll_x {
            ui.ctx().data_mut(|d| {
                d.remove_temp::<f32>(pending_key);
            });
        } else if !crate::ui::theme::backdrop_effects_enabled() {
            sa = sa.horizontal_scroll_offset(target_x);
            ui.ctx().data_mut(|d| {
                d.remove_temp::<f32>(pending_key);
            });
        } else {
            let diff = target_x - prev_scroll_x;
            if diff.abs() <= 0.6 {
                sa = sa.horizontal_scroll_offset(target_x);
                ui.ctx().data_mut(|d| {
                    d.remove_temp::<f32>(pending_key);
                });
            } else {
                let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.004, 0.033);
                let k = 1.0 - (-dt * 13.5).exp();
                sa = sa.horizontal_scroll_offset((prev_scroll_x + diff * k).clamp(0.0, prev_max_scroll));
                ui.ctx().request_repaint();
            }
        }
    }

    let out = sa.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = row.gap;
            if row.lead > 0.5 {
                ui.add_space(row.lead);
            }
            add_cards(ui)
        })
        .inner
    });

    let scroll_x = out.state.offset.x;
    let max_scroll = (out.content_size.x - out.inner_rect.width()).max(0.0);
    ui.ctx()
        .data_mut(|d| d.insert_temp(metrics_key, (scroll_x, max_scroll)));

    let y = out.inner_rect.top() + row.cover_h * 0.5;
    let inset = ARROW_SIZE * 0.5 + 8.0;
    let left = pos2(out.inner_rect.left() + row.arrow_inset + inset, y);
    let right = pos2(out.inner_rect.right() - inset, y);
    let back = edge_arrow(
        ui,
        Id::new(("motly_shelf_prev", row_id)),
        left,
        false,
        scroll_x > 4.0,
    );
    let forward = edge_arrow(
        ui,
        Id::new(("motly_shelf_next", row_id)),
        right,
        true,
        scroll_x + 4.0 < max_scroll,
    );
    if back || forward {
        let base_x = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(pending_key))
            .unwrap_or(scroll_x);
        let delta = if forward { row.step } else { -row.step };
        let target = (base_x + delta).clamp(0.0, max_scroll);
        ui.ctx().data_mut(|d| d.insert_temp(pending_key, target));
        ui.ctx().request_repaint();
    }
    (
        out.inner,
        scroll_x > 1.0 && max_scroll - scroll_x < row.step * 1.5,
    )
}

/// Title above a shelf or a collapsed list.
pub fn shelf_heading(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.label(
        egui::RichText::new(title)
            .font(bold(17.5))
            .color(ui_text_primary()),
    );
    if let Some(sub) = subtitle {
        ui.add_space(1.0);
        ui.label(
            egui::RichText::new(sub)
                .font(regular(11.5))
                .color(ui_text_secondary()),
        );
    }
}

/// Renders a PureTune / Apple Music horizontal shelf:
/// - Section header aligns at `header_left_inset` (cleanly beside the Sidebar).
/// - The horizontal card track extends FULL-BLEED from `0` to the right edge so album artwork
///   slides directly behind the floating Liquid Glass Sidebar (`sidebars.md › Background extension`).
#[allow(clippy::too_many_arguments)]
pub fn render_horizontal_shelf<R>(
    ui: &mut Ui,
    shelf_id: impl std::hash::Hash + Copy,
    title: &str,
    subtitle: Option<&str>,
    header_left_inset: f32,
    peek_under_sidebar_px: f32,
    _accent: Color32,
    add_cards: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        if header_left_inset > 0.5 {
            ui.add_space(header_left_inset);
        }
        ui.vertical(|ui| shelf_heading(ui, title, subtitle));
    });
    ui.add_space(9.0);

    // Start the first card peeking right beneath the trailing edge of the Liquid Glass Sidebar
    // (mirroring PureTune Image 2 where vibrant covers bleed softly through the frosted sidebar!).
    let row = SlideRow {
        lead: (header_left_inset - peek_under_sidebar_px).max(16.0),
        arrow_inset: header_left_inset,
        step: (SHELF_CARD_W + SHELF_CARD_GAP) * 4.0,
        gap: SHELF_CARD_GAP,
        cover_h: SHELF_CARD_W,
    };
    let (inner, _) = slide_row(ui, shelf_id, row, |ui| {
        let inner = add_cards(ui);
        ui.add_space(20.0);
        inner
    });
    ui.add_space(18.0);
    inner
}

/// Renders a refined, compact Apple Music square artwork card (`156×156`, `14px` squircle corners)
/// with 2D viewport culling, smooth 240ms scroll-reveal slide-up, and artwork crossfade.
/// Returns `(open_clicked, play_clicked, card_response)`.
#[allow(clippy::too_many_arguments)]
pub fn web_shelf_card(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    title: &str,
    subtitle: &str,
    artwork_url: Option<&str>,
    is_active: bool,
    artwork: &mut ArtworkCache,
) -> (bool, bool, egui::Response) {
    let art_sz = width;
    let card_h = art_sz + 44.0;
    let (card_r, resp) = ui.allocate_exact_size(vec2(width, card_h), Sense::click());

    // Strict 2D culling (1.5 buffered cards horizontally + ~1.5 rows vertically) so offscreen
    // shelf cards allocate 0 bytes in ArtworkCache while pre-fetching smoothly during fast scroll.
    if !ui.is_rect_visible(card_r.expand2(vec2(width * 1.4 + SHELF_CARD_GAP, SHELF_VIEWPORT_BUFFER_Y)))
    {
        return (false, false, resp);
    }

    let id = ui.id().with(id_salt);
    let visible_now = ui.is_rect_visible(card_r);
    let (rev_a, rev_dy) = card_reveal(ui.ctx(), id, visible_now);
    let art_r = Rect::from_min_size(card_r.min + vec2(0.0, rev_dy), Vec2::splat(art_sz));
    if visible_now && is_active {
        let state = Rect::from_min_max(art_r.min, card_r.max).expand(7.0);
        paint_item_state(ui.painter(), state, true, 0.0);
    }
    paint_artwork_alpha(ui, artwork, artwork_url, art_r, 12.0, rev_a);

    if !visible_now {
        return (false, false, resp);
    }

    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let play_c = pos2(art_r.right() - 22.0, art_r.bottom() - 22.0);
    let play_hit = Rect::from_center_size(play_c, Vec2::splat(34.0));
    let play_resp = ui
        .interact(play_hit, id.with("play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered() || play_resp.hovered();
    let h = ease_out_cubic(anim_bool(ui.ctx(), id.with("h"), hovered, 0.14));

    if h > 0.02 {
        ui.painter()
            .rect_filled(art_r, CornerRadius::same(12), shade(0.16 * h * rev_a));
    }
    if is_active || h > 0.04 {
        let a = (if is_active { 1.0 } else { h }) * rev_a;
        paint_play_disc(ui.painter(), play_c, 15.5 * (0.92 + 0.08 * a), false, a);
    }

    let title_y = art_r.bottom() + 7.0;
    let title_col = with_alpha(ui_text_primary(), rev_a);
    text_elided(ui, pos2(card_r.left(), title_y), title, semibold(13.0), title_col, width);
    text_elided(
        ui,
        pos2(card_r.left(), title_y + 18.0),
        subtitle,
        regular(11.5),
        with_alpha(ui_text_secondary(), rev_a),
        width,
    );

    let play = play_resp.clicked();
    let open = resp.clicked() && !play;
    (open, play, resp)
}

/// Renders the compact PureTune / Apple Music "Daily Mix / Made For You" Liquid Glass hero banner
/// (`146px` height, `20px` corners, round Play button, 3 clickable
/// preview tracks `01`–`03`, and `98×98` + `78×78` stacked dual rounded covers).
#[allow(clippy::too_many_arguments)]
pub fn render_daily_mix_hero(
    ui: &mut Ui,
    title: &str,
    play_label: &str,
    tracks: &[Track],
    artwork: &mut ArtworkCache,
    lang: Language,
) -> Option<usize> {
    if tracks.is_empty() {
        return None;
    }
    let mut clicked_index = None;
    let card_h = 146.0;
    let avail_w = ui.available_width().max(260.0);
    let (card_r, _) = ui.allocate_exact_size(vec2(avail_w, card_h), Sense::hover());

    // Apple HIG Standard Material 2D Hero card (keeps Real Liquid Glass GLSL for floating chrome)
    let light = is_light_theme();
    paint_content_group(ui.painter(), card_r, 22);

    // Far-right stacked dual rounded square covers (compact hero proportion)
    let show_covers = avail_w >= 460.0;
    let covers_left = if show_covers {
        let front_sz = 98.0;
        let front_r = Rect::from_min_size(
            pos2(
                card_r.right() - 22.0 - front_sz,
                card_r.center().y - front_sz * 0.5,
            ),
            Vec2::splat(front_sz),
        );
        if let Some(second) = tracks.get(1) {
            let back_sz = 78.0;
            let back_r = Rect::from_min_size(
                pos2(front_r.left() - 26.0, card_r.center().y - back_sz * 0.5),
                Vec2::splat(back_sz),
            );
            soft_shadow(ui.painter(), back_r, 12.0, 10.0, 0.22);
            paint_artwork_alpha(
                ui,
                artwork,
                second
                    .artwork_url
                    .as_deref()
                    .or(second.artist_avatar_url.as_deref()),
                back_r,
                12.0,
                1.0,
            );
            ui.painter()
                .rect_filled(back_r, CornerRadius::same(12), shade(0.18));
        }
        soft_shadow(
            ui.painter(),
            front_r,
            14.0,
            14.0,
            if light { 0.22 } else { 0.40 },
        );
        let first = &tracks[0];
        paint_artwork_alpha(
            ui,
            artwork,
            first
                .artwork_url
                .as_deref()
                .or(first.artist_avatar_url.as_deref()),
            front_r,
            14.0,
            1.0,
        );
        front_r.left() - 36.0
    } else {
        card_r.right() - 20.0
    };

    // Left column: 21pt bold title + artist summary + 32px Play pill
    let left_x = card_r.left() + 22.0;
    let show_preview_list = avail_w >= 680.0;
    let left_max_w = if show_preview_list {
        ((covers_left - left_x) * 0.42).clamp(190.0, 300.0)
    } else {
        (covers_left - left_x - 12.0).max(160.0)
    };

    let title_y = card_r.top() + 20.0;
    text_elided(
        ui,
        pos2(left_x, title_y),
        title,
        bold(21.0),
        ui_text_primary(),
        left_max_w,
    );

    let mut artists: Vec<&str> = Vec::with_capacity(3);
    for t in tracks {
        if !t.artist.is_empty() && !artists.contains(&t.artist.as_str()) {
            artists.push(&t.artist);
            if artists.len() == 3 {
                break;
            }
        }
    }
    let summary = if artists.is_empty() {
        tracks_count(lang, tracks.len())
    } else {
        format!("{} · {}", artists.join(" / "), tracks_count(lang, tracks.len()))
    };
    text_elided(
        ui,
        pos2(left_x, title_y + 33.0),
        &summary,
        regular(12.0),
        ui_text_secondary(),
        left_max_w,
    );

    let play_base = Rect::from_min_size(pos2(left_x, card_r.bottom() - 54.0), Vec2::splat(42.0));
    let play_resp = ui
        .interact(play_base, Id::new("motly_daily_hero_play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(play_label);
    let scale = spring_scale(
        ui.ctx(),
        play_resp.id,
        play_resp.hovered(),
        play_resp.is_pointer_button_down_on(),
    );
    paint_play_disc(ui.painter(), play_base.center(), 20.0 * scale, false, 1.0);
    if play_resp.clicked() {
        clicked_index = Some(0);
    }

    // Center-right clickable numbered preview rows ("01", "02", "03")
    if show_preview_list {
        let list_left = left_x + left_max_w + 22.0;
        let list_w = (covers_left - list_left - 12.0).max(130.0);
        let row_h = 28.0;
        let list_top = card_r.center().y - (row_h * 3.0) * 0.5;
        for (idx, trk) in tracks.iter().take(3).enumerate() {
            let row_r = Rect::from_min_size(
                pos2(list_left, list_top + idx as f32 * row_h),
                vec2(list_w, row_h - 2.0),
            );
            let rresp = ui
                .interact(
                    row_r,
                    Id::new(("motly_daily_hero_row", idx, trk.id)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            let rh = ease_out_cubic(anim_bool(
                ui.ctx(),
                rresp.id.with("h"),
                rresp.hovered(),
                0.12,
            ));
            if rh > 0.01 {
                ui.painter()
                    .rect_filled(row_r, CornerRadius::same(8), glass(0.08 * rh));
            }
            let num_col = if idx == 0 {
                ui_text_primary()
            } else {
                ui_text_muted()
            };
            ui.painter().text(
                pos2(row_r.left() + 8.0, row_r.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{:02}", idx + 1),
                if idx == 0 { bold(12.0) } else { semibold(11.5) },
                num_col,
            );
            let line = format!("{} - {}", trk.title, trk.artist);
            let txt_col = if idx == 0 {
                ui_text_primary()
            } else if idx == 1 {
                ui_text_secondary()
            } else {
                ui_text_muted()
            };
            let font = if idx == 0 {
                semibold(12.5)
            } else {
                regular(12.0)
            };
            text_elided(
                ui,
                pos2(row_r.left() + 30.0, row_r.center().y - 7.5),
                &line,
                font,
                lerp_color(txt_col, ui_text_primary(), rh),
                (list_w - 36.0).max(40.0),
            );
            if rresp.clicked() {
                clicked_index = Some(idx);
            }
        }
    }

    ui.add_space(18.0);
    clicked_index
}

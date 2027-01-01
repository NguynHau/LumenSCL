// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immersive Apple Music / PureTune full-stage Now Playing sheet:
//! - Mode 0 (Cover Focus): Centered rounded square cover art, bold title/artist,
//!   sleek white scrubber with centered quality label, and transport controls + Heart
//!   over the blurred cover.
//! - Mode 1 (Giant Synced Lyrics): Two-column Apple Music stage with left cover +
//!   compact controls and right frameless giant lyrics (`26pt` bold active line,
//!   pure CPU distance-based opacity falloff, translucent hover seek pill, smooth
//!   auto-scroll yielding to manual scroll — ZERO GPU blur shaders!).
//! - Mode 3 (Waveform): the cover stage with the scrubber drawn as the song's wide waveform.
//! - Mode 2 (Up Next Queue): Left cover + compact controls, right queue.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, ScrollArea, Sense, Ui, Vec2,
};

use crate::api::lyrics::TrackLyrics;
use crate::artwork::ArtworkCache;
use crate::audio::PlaybackSnapshot;
use crate::i18n::{tr, Language};
use crate::models::{PlayMode, StreamQuality, Track};
use crate::ui::artist_links::{render_artist_links, ArtistLinksStyle, ArtistTarget};
use crate::ui::display_text::display_rich_text;
use crate::ui::icons::{
    paint_heart, paint_lucide, paint_pause, paint_play, LUCIDE_AUDIO_LINES, LUCIDE_CHEVRON_DOWN,
    LUCIDE_COPY, LUCIDE_MIC, LUCIDE_MUSIC, LUCIDE_QUEUE, LUCIDE_SHUFFLE, LUCIDE_SKIP_BACK,
    LUCIDE_SKIP_FORWARD, LUCIDE_TRASH,
};
use crate::ui::lyrics_view::{render_lyrics_column, LyricsColumnProps};
use crate::ui::player_bar::{paint_play_mode, paint_seek_hover_pill};
use crate::ui::settings::primitives::pick_lang;
use crate::ui::theme::{
    anim_bool, bold, ease_out_cubic, format_duration_secs, glass, lerp_color, regular, semibold,
    shade, spring_scale, text_scale, with_alpha, with_dark_surface, AMBER_PREVIEW, NP_TEXT_MUTED,
    NP_TEXT_SECONDARY, TEXT_PRIMARY,
};
use crate::ui::titlebar::{drag_area, right_controls_width, TITLEBAR_HEIGHT};
use crate::ui::widgets::{
    attach_like_hover, chip_toggle, effective_track_like, finish_queue_drag, icon_button,
    icon_segments, paint_artwork_hero_on, paint_item_state, paint_spinner, soft_shadow,
    text_elided, track_row,
};
use crate::ui::wave_card::sample_waveform_bar;
use crate::waveform::{fallback_waveform_bars, WaveformCache, WAVEFORM_BARS};

pub struct NowPlayingProps<'a> {
    pub artwork: &'a mut ArtworkCache,
    pub waveform: &'a mut WaveformCache,
    pub current_track: Option<&'a Track>,
    pub current_quality: Option<StreamQuality>,
    pub snap: &'a PlaybackSnapshot,
    pub buffering: bool,
    pub play_mode: PlayMode,
    pub drag_seek: &'a mut Option<f64>,
    pub show_remaining_time: &'a mut bool,
    pub queue: &'a [Track],
    pub queue_index: Option<usize>,
    pub show_lyrics: &'a mut bool,
    pub karaoke_lyrics: bool,
    pub lyrics_style: crate::config::LyricsStyle,
    pub lyrics_sync_offset: f32,
    pub playback_speed: f32,
    pub enable_lyrics: bool,
    pub enable_radio: bool,
    pub lyrics: Option<&'a TrackLyrics>,
    pub lyrics_busy: bool,
    pub lyrics_error: Option<&'a str>,
    pub ai_lyrics_busy: bool,
    pub compact_rows: bool,
    pub accent: Color32,
    pub time: f64,
    pub slide_t: f32,
    pub dock_art_rect: Rect,
    pub frameless: bool,
    pub lang: Language,
}

#[derive(Default)]
pub struct NowPlayingAction {
    pub close: bool,
    pub toggle_play: bool,
    pub prev: bool,
    pub next: bool,
    pub cycle_play_mode: bool,
    pub seek_secs: Option<f64>,
    pub time_mode_toggled: bool,
    pub set_lyrics_offset: Option<f32>,
    pub toggle_like: Option<(u64, bool)>,
    pub copy_link: Option<String>,
    pub play_queue_index: Option<usize>,
    pub remove_queue_index: Option<usize>,
    pub play_next_track: Option<Track>,
    pub move_queue_item: Option<(usize, isize)>,
    pub shuffle_queue: bool,
    pub clear_queue: bool,
    pub open_artist: Option<ArtistTarget>,
    pub fetch_lyrics: bool,
    pub fetch_lyrics_force: bool,
    pub create_ai_lyrics: bool,
    pub lyrics_needs_smooth_pacing: bool,
    pub lyrics_next_wake_secs: Option<f64>,
    pub start_radio: bool,
}

const STAGE_MODE_ID: &str = "motly_np_stage_mode";
const PREV_LYRICS_ID: &str = "motly_np_prev_show_lyrics_v2";
const HEADER_H: f32 = 48.0;
const ART_MAX: f32 = 480.0;
const COLUMN_MAX: f32 = 540.0;
const SCRUB_H: f32 = 52.0;
const TRANSPORT_H: f32 = 66.0;
/// Height of the waveform with its times, which replaces the scrubber in waveform mode.
const WAVE_SCRUB_H: f32 = 142.0;
const WAVE_MAX_W: f32 = 1080.0;
const WAVE_BAR_PITCH: f32 = 5.0;
const TITLE_COVER: f32 = 27.0;
const TITLE_SPLIT: f32 = 23.0;
const ART_GAP: f32 = 26.0;
const ARTIST_SIZE: f32 = 16.5;

/// Height of the title and artist block under the cover.
fn meta_height(title_size: f32) -> f32 {
    (title_size + ARTIST_SIZE) * 1.4 * text_scale() + 14.0
}

/// Height of everything stacked under the cover.
fn controls_height(title_size: f32) -> f32 {
    ART_GAP + meta_height(title_size) + SCRUB_H + TRANSPORT_H
}

fn paint_stage_scrim(painter: &egui::Painter, rect: Rect, alpha: f32) {
    let top = shade(0.05 * alpha);
    let bottom = shade(0.32 * alpha);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StageMode {
    Cover = 0,
    Lyrics = 1,
    Queue = 2,
    Wave = 3,
}

pub fn render_now_playing(ui: &mut Ui, props: NowPlayingProps<'_>) -> NowPlayingAction {
    // Now Playing is always a velvety dark cinema stage, even when the library uses Apple Pearl Light.
    with_dark_surface(|| render_now_playing_inner(ui, props))
}

fn render_now_playing_inner(ui: &mut Ui, mut props: NowPlayingProps<'_>) -> NowPlayingAction {
    let mut action = NowPlayingAction::default();
    let s = tr(props.lang);
    if !props.enable_lyrics {
        *props.show_lyrics = false;
    }

    let open_t = props.slide_t.clamp(0.0, 1.0);
    let chrome_alpha = ((open_t - 0.16) / 0.56).clamp(0.0, 1.0);
    let slide_offset = (1.0 - open_t) * 28.0;
    let area = ui.max_rect().translate(vec2(0.0, slide_offset));
    let resting_area = ui.max_rect();

    // Top drag strip for frameless window (excluding top-right controls)
    let right_reserve = right_controls_width(props.frameless) + 12.0;
    if open_t > 0.5 {
        drag_area(
            ui,
            Rect::from_min_size(
                ui.max_rect().min,
                vec2((area.width() - right_reserve).max(80.0), TITLEBAR_HEIGHT),
            ),
            "now_playing",
            props.frameless,
        );
    }

    // Darken the blurred cover towards the bottom so the title and controls stay readable.
    let screen = ui.ctx().content_rect();
    paint_stage_scrim(&ui.painter().with_clip_rect(screen), screen, open_t);

    // Sync StageMode with external `props.show_lyrics` toggles (e.g. clicking Lyrics mic on Player Bar)
    let mode_id = Id::new(STAGE_MODE_ID);
    let prev_lyr_id = Id::new(PREV_LYRICS_ID);
    let mode_raw = ui.ctx().data_mut(|d| {
        let prev_lyr = d.get_temp::<bool>(prev_lyr_id).unwrap_or(false);
        let mut m = d
            .get_temp::<u8>(mode_id)
            .unwrap_or(if *props.show_lyrics { 1 } else { 0 });
        if *props.show_lyrics && !prev_lyr {
            m = 1;
        } else if !*props.show_lyrics && prev_lyr && m == 1 {
            m = 0;
        }
        if !props.enable_lyrics && m == 1 {
            m = 0;
        }
        d.insert_temp(prev_lyr_id, *props.show_lyrics);
        d.insert_temp(mode_id, m);
        m
    });
    let mut mode = match mode_raw {
        1 => StageMode::Lyrics,
        2 => StageMode::Queue,
        3 => StageMode::Wave,
        _ => StageMode::Cover,
    };

    // ── Minimal Top-Left Header (Close Chevron + Up Next) ───────────────────
    let top_pad = 12.0;
    let header_rect = Rect::from_min_size(
        pos2(area.left() + 18.0, area.top() + top_pad),
        // No miniplayer button here, so the switch may sit right beside the window buttons.
        vec2((area.width() + 16.0 - right_reserve).max(160.0), HEADER_H),
    );
    if chrome_alpha > 0.01 {
        let mut head_ui = ui.new_child(egui::UiBuilder::new().max_rect(header_rect));
        if chrome_alpha < 0.995 {
            head_ui.multiply_opacity(chrome_alpha);
        }
        head_ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;

            // Subtle chevron-down close trigger (matches Image 1 top-left)
            let (close_rect, close_resp) =
                ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
            let close_resp = close_resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(s.close_now_playing_esc_tip);
            let ch = anim_bool(
                ui.ctx(),
                close_resp.id.with("h"),
                close_resp.hovered(),
                0.14,
            );
            ui.painter()
                .circle_filled(close_rect.center(), 22.0, glass(0.13 * ch));
            paint_lucide(
                ui.ctx(),
                ui.painter(),
                LUCIDE_CHEVRON_DOWN,
                close_rect.center(),
                21.0,
                lerp_color(NP_TEXT_SECONDARY, Color32::WHITE, ch),
            );
            if close_resp.clicked() {
                action.close = true;
            }

            let in_queue = mode == StageMode::Queue;
            if np_queue_button(ui, s.up_next, props.queue.len(), in_queue, props.accent) {
                mode = if in_queue {
                    StageMode::Cover
                } else {
                    StageMode::Queue
                };
                set_stage_mode(ui.ctx(), mode, &mut props, &mut action);
            }

            if let Some(next) = stage_mode_switch(ui, mode, &props) {
                mode = next;
                set_stage_mode(ui.ctx(), mode, &mut props, &mut action);
            }

            // Copy SoundCloud link subtle button tucked in header
            if let Some(url) = props.current_track.and_then(|t| t.permalink_url.as_ref()) {
                let (cr, cresp) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
                let cresp = cresp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(s.copy_sc_link_tip);
                let lh = anim_bool(ui.ctx(), cresp.id.with("h"), cresp.hovered(), 0.14);
                if lh > 0.01 {
                    ui.painter()
                        .circle_filled(cr.center(), 20.0, glass(0.10 * lh));
                }
                paint_lucide(
                    ui.ctx(),
                    ui.painter(),
                    LUCIDE_COPY,
                    cr.center(),
                    18.0,
                    lerp_color(NP_TEXT_MUTED, Color32::WHITE, lh),
                );
                if cresp.clicked() {
                    action.copy_link = Some(url.clone());
                }
            }
            if let Some(track) = props.current_track {
                let (pr, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                crate::ui::local_playlists::add_to_playlist_button(
                    ui,
                    pr.center(),
                    42.0,
                    18.5,
                    Id::new("motly_np_playlist"),
                    track,
                    props.lang,
                    true,
                );
            }
        });
    }

    let Some(track) = props.current_track else {
        ui.add_space(140.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(s.nothing_playing)
                    .font(semibold(22.0))
                    .color(TEXT_PRIMARY),
            );
        });
        return action;
    };

    let pad_x = if resting_area.width() < 700.0 {
        16.0
    } else {
        40.0
    };
    let content = Rect::from_min_max(
        pos2(
            resting_area.left() + pad_x,
            resting_area.top() + top_pad + HEADER_H + 10.0,
        ),
        pos2(resting_area.right() - pad_x, resting_area.bottom() - 18.0),
    );

    let wide = content.width() >= 760.0;
    let (split_raw, _) = crate::ui::spring::spring_f32(
        ui.ctx(),
        Id::new("motly_np_split_sp"),
        if wide && matches!(mode, StageMode::Lyrics | StageMode::Queue) {
            1.0
        } else {
            0.0
        },
        280.0,
        33.5,
        0.002,
    );
    let split_t = split_raw.clamp(0.0, 1.0);
    let (wave_raw, _) = crate::ui::spring::spring_f32(
        ui.ctx(),
        Id::new("motly_np_wave_sp"),
        if mode == StageMode::Wave { 1.0 } else { 0.0 },
        240.0,
        31.0,
        0.002,
    );
    let wave_t = wave_raw.clamp(0.0, 1.0);

    if wide {
        render_unified_wide_stage(
            ui,
            content,
            track,
            mode,
            split_t,
            wave_t,
            &mut props,
            &mut action,
        );
    } else {
        match mode {
            StageMode::Cover | StageMode::Wave => {
                render_cover_focus_stage(ui, content, track, wave_t, &mut props, &mut action);
            }
            StageMode::Lyrics => {
                render_split_lyrics_stage(ui, content, track, &mut props, &mut action);
            }
            StageMode::Queue => {
                render_split_queue_stage(ui, content, track, &mut props, &mut action);
            }
        }
    }

    action
}

/// Unified Apple Music wide-stage renderer with:
/// 1. Shared-element avatar zoom/morph from Player Bar dock (`open_t`: 0.0 -> 1.0)
/// 2. Smooth horizontal glide of Album Cover + controls between Centered Cover Focus (`split_t = 0`)
///    and Left Split Lyrics / Queue (`split_t = 1`), plus click-on-cover toggle!
#[allow(clippy::too_many_arguments)]
fn render_unified_wide_stage(
    ui: &mut Ui,
    content: Rect,
    track: &Track,
    mode: StageMode,
    split_t: f32,
    wave_t: f32,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    let s = tr(props.lang);
    let open_t = props.slide_t.clamp(0.0, 1.0);
    let (play_scale_raw, _) = crate::ui::spring::spring_f32(
        ui.ctx(),
        Id::new("motly_np_art_breathe_sp"),
        if props.snap.is_playing { 1.0 } else { 0.0 },
        260.0,
        28.0,
        0.002,
    );
    let play_scale_t = play_scale_raw.clamp(0.0, 1.0);
    let breathe = 0.955 + 0.045 * play_scale_t;

    // Centered Cover Focus geometry
    let scrub_h = egui::lerp(SCRUB_H..=WAVE_SCRUB_H, wave_t);
    let center_ctrl_h = controls_height(TITLE_COVER) + scrub_h - SCRUB_H;
    let center_col_w = (content.width() - 24.0).clamp(240.0, COLUMN_MAX);
    let center_art = (content.height() - center_ctrl_h - 28.0)
        .min(center_col_w)
        .clamp(96.0, ART_MAX)
        * breathe;
    let center_top = (content.top()
        + ((content.height() - (center_art + center_ctrl_h)) * 0.6).max(4.0))
    .max(content.top());
    let center_cx = content.center().x;
    let center_cy = center_top + center_art * 0.5;

    // Left Split geometry
    let left_w = (content.width() * 0.42).clamp(290.0, 520.0);
    let left_rect = Rect::from_min_size(content.min, vec2(left_w, content.height()));
    let left_ctrl_h = controls_height(TITLE_SPLIT);
    let left_art = (left_rect.width() - 28.0)
        .min(left_rect.height() - left_ctrl_h - 28.0)
        .clamp(96.0, ART_MAX)
        * breathe;
    let left_top =
        left_rect.top() + ((left_rect.height() - (left_art + left_ctrl_h)) * 0.6).max(4.0);
    let left_cx = left_rect.center().x;
    let left_cy = left_top + left_art * 0.5;

    // Interpolate between Cover Focus and Split Left
    let stage_cx = egui::lerp(center_cx..=left_cx, split_t);
    let stage_cy = egui::lerp(center_cy..=left_cy, split_t);
    let stage_side = egui::lerp(center_art..=left_art, split_t);
    let stage_col_w = egui::lerp(
        center_col_w..=left_art.max(320.0).min(left_w - 16.0),
        split_t,
    );

    // Shared-element zoom directly between the exact 44×44 Player Bar avatar and Now Playing hero
    let origin_c = props.dock_art_rect.center();
    let origin_side = props
        .dock_art_rect
        .width()
        .max(crate::ui::player_bar::CAPSULE_ART_SIDE);
    let art_c = pos2(
        egui::lerp(origin_c.x..=stage_cx, open_t),
        egui::lerp(origin_c.y..=stage_cy, open_t),
    );
    let art_side = egui::lerp(origin_side..=stage_side, open_t);
    let art_radius = egui::lerp(crate::ui::player_bar::CAPSULE_ART_RADIUS..=22.0_f32, open_t);

    let base_art_rect = Rect::from_center_size(art_c, Vec2::splat(art_side));
    let art_resp = ui
        .interact(
            base_art_rect,
            Id::new("motly_np_hero_art_click"),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let press_sc = spring_scale(
        ui.ctx(),
        Id::new("motly_np_hero_art_spring"),
        art_resp.hovered() && open_t > 0.9,
        art_resp.is_pointer_button_down_on(),
    );
    let art_rect = Rect::from_center_size(art_c, Vec2::splat(art_side * press_sc));
    paint_np_hero_cover(ui, props.artwork, track, art_rect, art_radius, open_t);

    if art_resp.clicked() && open_t > 0.85 {
        let next = cover_click_target(mode, props.enable_lyrics);
        set_stage_mode(ui.ctx(), next, props, action);
    }

    // Meta + Scrubber + Transport smoothly glide and crossfade with the album cover
    let chrome_alpha = ((open_t - 0.18) / 0.54).clamp(0.0, 1.0);
    if chrome_alpha > 0.01 {
        let mut ctrl_ui = ui.new_child(egui::UiBuilder::new().max_rect(content));
        if chrome_alpha < 0.995 {
            ctrl_ui.multiply_opacity(chrome_alpha);
        }
        let ui = &mut ctrl_ui;
        let mut y = stage_cy + stage_side * 0.5 + ART_GAP + (1.0 - open_t) * 20.0;
        let title_sz = egui::lerp(TITLE_COVER..=TITLE_SPLIT, split_t);
        let wave_w = content.width().min(WAVE_MAX_W);
        let scrub_w = egui::lerp(stage_col_w..=wave_w, wave_t);
        let meta_rect = Rect::from_min_size(
            pos2(stage_cx - scrub_w * 0.5, y),
            vec2(scrub_w, meta_height(title_sz)),
        );
        let mut meta_ui = ui.new_child(egui::UiBuilder::new().max_rect(meta_rect));
        meta_ui.vertical_centered(|ui| {
            ui.add(
                egui::Label::new(display_rich_text(
                    ui,
                    &track.title,
                    bold(title_sz),
                    TEXT_PRIMARY,
                ))
                .truncate(),
            );
            ui.add_space(3.0);
            paint_clickable_artist(ui, track, ARTIST_SIZE, props.accent, props.lang, action);
        });
        y += meta_height(title_sz);

        let scrub_rect =
            Rect::from_min_size(pos2(stage_cx - scrub_w * 0.5, y), vec2(scrub_w, scrub_h));
        paint_np_scrubber(ui, scrub_rect, track, props, action, split_t < 0.5, wave_t);
        y += scrub_h;

        let trans_rect = Rect::from_min_size(
            pos2(stage_cx - stage_col_w * 0.5, y),
            vec2(stage_col_w, TRANSPORT_H),
        );
        paint_np_transport(ui, trans_rect, track, props, action, split_t >= 0.5);
        y += TRANSPORT_H;

        if split_t < 0.35
            && props.current_quality.is_some_and(StreamQuality::is_preview)
            && y + 18.0 <= content.bottom()
        {
            ui.painter().text(
                pos2(stage_cx, y + 8.0),
                Align2::CENTER_CENTER,
                s.preview_now_playing_note,
                semibold(13.0),
                AMBER_PREVIEW,
            );
        }
    }

    // Right column (Lyrics or Queue) glides smoothly in from the right as `split_t` -> 1.0
    // (pixel-snapped on X so bitmap glyphs never shimmer horizontally on 100%/125% displays).
    let right_alpha = (split_t * chrome_alpha).clamp(0.0, 1.0);
    if right_alpha > 0.02 {
        let ppp = ui.ctx().pixels_per_point().max(0.25);
        let slide_in_x = (((1.0 - split_t) * 28.0) * ppp).round() / ppp;
        let right_rect = Rect::from_min_max(
            pos2(left_rect.right() + 32.0 + slide_in_x, content.top()),
            pos2(content.right() + slide_in_x, content.bottom()),
        );
        let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
        if right_alpha < 0.99 {
            right_ui.multiply_opacity(right_alpha);
        }
        match mode {
            StageMode::Lyrics => {
                render_giant_lyrics_column(&mut right_ui, right_rect, props, action)
            }
            StageMode::Queue => render_queue_right_panel(&mut right_ui, right_rect, props, action),
            StageMode::Cover | StageMode::Wave => {}
        }
    }
}

/// "Up Next" button: bare icon and label, with the neutral selected fill while the queue is open.
fn np_queue_button(ui: &mut Ui, label: &str, count: usize, open: bool, accent: Color32) -> bool {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), semibold(15.5), Color32::PLACEHOLDER);
    let count = ui
        .painter()
        .layout_no_wrap(count.to_string(), regular(14.0), NP_TEXT_MUTED);
    let size = vec2(text.size().x + count.size().x + 66.0, 44.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let h = ease_out_cubic(anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12));
    paint_item_state(ui.painter(), rect, open, h);
    let fg = if open {
        Color32::WHITE
    } else {
        lerp_color(NP_TEXT_SECONDARY, Color32::WHITE, h)
    };
    let cy = rect.center().y;
    let icon_c = pos2(rect.left() + 24.0, cy);
    let icon_col = if open { accent } else { fg };
    paint_lucide(ui.ctx(), ui.painter(), LUCIDE_QUEUE, icon_c, 18.0, icon_col);
    let text_at = pos2(rect.left() + 43.0, cy - text.size().y * 0.5);
    let count_at = pos2(text_at.x + text.size().x + 8.0, cy - count.size().y * 0.5);
    ui.painter().galley(text_at, text, fg);
    ui.painter().galley(count_at, count, NP_TEXT_MUTED);
    resp.clicked()
}

/// Cover / waveform / lyrics switch beside the queue button in the header.
fn stage_mode_switch(
    ui: &mut Ui,
    mode: StageMode,
    props: &NowPlayingProps<'_>,
) -> Option<StageMode> {
    let cover = pick_lang(
        props.lang,
        ["Cover", "Ảnh bìa", "Cover", "Обложка", "Portada", "封面"],
    );
    let wave = pick_lang(
        props.lang,
        [
            "Waveform",
            "Sóng âm",
            "Wellenform",
            "Волна",
            "Forma de onda",
            "波形",
        ],
    );
    let lyrics = pick_lang(
        props.lang,
        [
            "Lyrics",
            "Lời bài hát",
            "Songtext",
            "Текст",
            "Letra",
            "歌词",
        ],
    );
    let modes = [StageMode::Cover, StageMode::Wave, StageMode::Lyrics];
    let items = [
        (LUCIDE_MUSIC, cover),
        (LUCIDE_AUDIO_LINES, wave),
        (LUCIDE_MIC, lyrics),
    ];
    let shown = if props.enable_lyrics { 3 } else { 2 };
    // The queue is not one of the three, so nothing is selected while it is open.
    let selected = modes[..shown].iter().position(|m| *m == mode);
    icon_segments(ui, "motly_np_mode", &items[..shown], selected, props.accent).map(|i| modes[i])
}

/// Remembers the stage mode, keeping `show_lyrics` in step and loading lyrics when needed.
fn set_stage_mode(
    ctx: &egui::Context,
    next: StageMode,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    let lyrics = next == StageMode::Lyrics;
    *props.show_lyrics = lyrics;
    if lyrics && props.lyrics.is_none() && !props.lyrics_busy {
        action.fetch_lyrics = true;
    }
    ctx.data_mut(|d| {
        d.insert_temp(Id::new(STAGE_MODE_ID), next as u8);
        d.insert_temp(Id::new(PREV_LYRICS_ID), lyrics);
    });
}

/// Clicking the cover flips between the song and its lyrics; from the queue it returns to the song.
fn cover_click_target(mode: StageMode, enable_lyrics: bool) -> StageMode {
    match mode {
        StageMode::Cover if enable_lyrics => StageMode::Lyrics,
        StageMode::Cover | StageMode::Lyrics => StageMode::Wave,
        StageMode::Wave | StageMode::Queue => StageMode::Cover,
    }
}

/// Light two-layer drop shadow: a wide soft fall-off plus a tight contact edge.
fn paint_cover_shadow(painter: &egui::Painter, rect: Rect, radius: f32, open_t: f32) {
    soft_shadow(painter, rect, radius, 60.0 * open_t, 0.38 * open_t);
    soft_shadow(painter, rect, radius, 16.0 * open_t, 0.24 * open_t);
}

/// Paints the shared-element Now Playing hero cover: uses `Order::Foreground` during open/close
/// flight so it glides cleanly over the floating Player Bar capsule into/out of its `44×44` slot.
fn paint_np_hero_cover(
    ui: &Ui,
    artwork: &mut ArtworkCache,
    track: &Track,
    art_rect: Rect,
    radius: f32,
    open_t: f32,
) {
    let cover_url = track
        .artwork_url
        .as_deref()
        .or(track.artist_avatar_url.as_deref());
    if open_t < 0.985 {
        let fly_painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new("motly_np_flying_art"),
        ));
        paint_cover_shadow(&fly_painter, art_rect, radius, open_t);
        paint_artwork_hero_on(ui.ctx(), &fly_painter, artwork, cover_url, art_rect, radius);
    } else {
        paint_cover_shadow(ui.painter(), art_rect, radius, open_t);
        paint_artwork_hero_on(ui.ctx(), ui.painter(), artwork, cover_url, art_rect, radius);
    }
}

/// Image 1 — Centered PureTune / Apple Music Cover Focus Stage.
fn render_cover_focus_stage(
    ui: &mut Ui,
    content: Rect,
    track: &Track,
    wave_t: f32,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    let s = tr(props.lang);
    let scrub_h = egui::lerp(SCRUB_H..=WAVE_SCRUB_H, wave_t);
    let ctrl_h = controls_height(TITLE_COVER) + scrub_h - SCRUB_H;
    let col_w = (content.width() - 24.0).clamp(240.0, COLUMN_MAX);
    let base_art = (content.height() - ctrl_h - 28.0)
        .min(col_w)
        .clamp(96.0, ART_MAX);
    let (play_scale_raw, _) = crate::ui::spring::spring_f32(
        ui.ctx(),
        Id::new("motly_np_art_breathe_sp"),
        if props.snap.is_playing { 1.0 } else { 0.0 },
        260.0,
        28.0,
        0.002,
    );
    let play_scale_t = play_scale_raw.clamp(0.0, 1.0);
    let art_side = base_art * (0.955 + 0.045 * play_scale_t);
    let total_block_h = art_side + ctrl_h;
    let top_y =
        (content.top() + ((content.height() - total_block_h) * 0.6).max(4.0)).max(content.top());
    let cx = content.center().x;

    // 1. Centered Giant Rounded Square Album Cover zooming to/from exact Player Bar avatar
    let open_t = props.slide_t.clamp(0.0, 1.0);
    let target_c = pos2(cx, top_y + art_side * 0.5);
    let origin_c = props.dock_art_rect.center();
    let origin_side = props
        .dock_art_rect
        .width()
        .max(crate::ui::player_bar::CAPSULE_ART_SIDE);
    let draw_c = pos2(
        egui::lerp(origin_c.x..=target_c.x, open_t),
        egui::lerp(origin_c.y..=target_c.y, open_t),
    );
    let draw_side = egui::lerp(origin_side..=art_side, open_t);
    let draw_r = egui::lerp(crate::ui::player_bar::CAPSULE_ART_RADIUS..=22.0_f32, open_t);
    let art_rect = Rect::from_center_size(draw_c, Vec2::splat(draw_side));
    let art_resp = ui
        .interact(art_rect, Id::new("motly_np_hero_art_click"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    paint_np_hero_cover(ui, props.artwork, track, art_rect, draw_r, open_t);
    if art_resp.clicked() && open_t > 0.85 {
        let mode = if wave_t > 0.5 {
            StageMode::Wave
        } else {
            StageMode::Cover
        };
        let next = cover_click_target(mode, props.enable_lyrics);
        set_stage_mode(ui.ctx(), next, props, action);
    }

    let chrome_alpha = ((open_t - 0.18) / 0.54).clamp(0.0, 1.0);
    if chrome_alpha <= 0.01 {
        return;
    }
    let mut ctrl_ui = ui.new_child(egui::UiBuilder::new().max_rect(content));
    if chrome_alpha < 0.995 {
        ctrl_ui.multiply_opacity(chrome_alpha);
    }
    let ui = &mut ctrl_ui;

    // 2. Centered Bold Title + Muted Clickable Artist
    let mut y = target_c.y + art_side * 0.5 + ART_GAP + (1.0 - open_t) * 20.0;
    let meta_rect = Rect::from_min_size(
        pos2(cx - col_w * 0.5, y),
        vec2(col_w, meta_height(TITLE_COVER)),
    );
    let mut meta_ui = ui.new_child(egui::UiBuilder::new().max_rect(meta_rect));
    meta_ui.vertical_centered(|ui| {
        ui.add(
            egui::Label::new(display_rich_text(
                ui,
                &track.title,
                bold(TITLE_COVER),
                TEXT_PRIMARY,
            ))
            .truncate(),
        );
        ui.add_space(3.0);
        paint_clickable_artist(ui, track, ARTIST_SIZE, props.accent, props.lang, action);
    });
    y += meta_height(TITLE_COVER);

    // 3. Centered Sleek White Scrubber + Elapsed · Quality Badge · Duration
    let scrub_w = egui::lerp(col_w..=content.width().min(WAVE_MAX_W), wave_t);
    let scrub_rect = Rect::from_min_size(pos2(cx - scrub_w * 0.5, y), vec2(scrub_w, scrub_h));
    paint_np_scrubber(ui, scrub_rect, track, props, action, true, wave_t);
    y += scrub_h;

    // 4. Centered Transport Controls (Play mode · Prev · Play/Pause · Next · Heart)
    let trans_rect = Rect::from_min_size(pos2(cx - col_w * 0.5, y), vec2(col_w, TRANSPORT_H));
    paint_np_transport(ui, trans_rect, track, props, action, false);
    y += TRANSPORT_H;

    if props.current_quality.is_some_and(StreamQuality::is_preview) && y + 18.0 <= content.bottom()
    {
        ui.painter().text(
            pos2(cx, y + 8.0),
            Align2::CENTER_CENTER,
            s.preview_now_playing_note,
            semibold(13.0),
            AMBER_PREVIEW,
        );
    }
}

/// Narrow-viewport Giant Synced & Karaoke Lyrics Stage (wide viewports use `render_unified_wide_stage`).
fn render_split_lyrics_stage(
    ui: &mut Ui,
    content: Rect,
    track: &Track,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    let ctrl_h = SCRUB_H + TRANSPORT_H + 6.0;
    // The full cover does not fit here, so a small one leads back to the song.
    let head = Rect::from_min_size(content.min, vec2(content.width(), 56.0));
    let head_resp = ui
        .interact(head, Id::new("motly_np_lyrics_head"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let thumb = Rect::from_min_size(head.min, Vec2::splat(56.0));
    let cover_url = track
        .artwork_url
        .as_deref()
        .or(track.artist_avatar_url.as_deref());
    paint_artwork_hero_on(
        ui.ctx(),
        ui.painter(),
        props.artwork,
        cover_url,
        thumb,
        12.0,
    );
    let text_x = thumb.right() + 14.0;
    let text_w = (head.right() - text_x).max(40.0);
    let title_at = pos2(text_x, head.top() + 7.0);
    text_elided(ui, title_at, &track.title, bold(17.0), TEXT_PRIMARY, text_w);
    let artist_at = pos2(text_x, head.top() + 9.0 + 22.0 * text_scale());
    text_elided(
        ui,
        artist_at,
        &track.artist,
        regular(13.5),
        NP_TEXT_SECONDARY,
        text_w,
    );
    if head_resp.clicked() {
        set_stage_mode(ui.ctx(), StageMode::Cover, props, action);
    }

    let lyrics_rect = Rect::from_min_max(
        pos2(content.left(), head.bottom() + 8.0),
        pos2(
            content.right(),
            (content.bottom() - ctrl_h).max(head.bottom() + 88.0),
        ),
    );
    let ctrl_r = Rect::from_min_max(
        pos2(content.left(), lyrics_rect.bottom() + 6.0),
        content.max,
    );
    let sc_r = Rect::from_min_size(ctrl_r.min, vec2(ctrl_r.width(), SCRUB_H));
    paint_np_scrubber(ui, sc_r, track, props, action, false, 0.0);
    let tr_r = Rect::from_min_size(
        pos2(ctrl_r.left(), sc_r.bottom()),
        vec2(ctrl_r.width(), TRANSPORT_H),
    );
    paint_np_transport(ui, tr_r, track, props, action, true);

    render_giant_lyrics_column(ui, lyrics_rect, props, action);
}

/// Mode 2 — Narrow-viewport Up Next Queue Stage (wide viewports use `render_unified_wide_stage`).
fn render_split_queue_stage(
    ui: &mut Ui,
    content: Rect,
    _track: &Track,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    render_queue_right_panel(ui, content, props, action);
}

fn render_queue_right_panel(
    ui: &mut Ui,
    right_rect: Rect,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    let s = tr(props.lang);

    let inner = right_rect;
    let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(inner));

    rui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{}  ·  {}", s.up_next, props.queue.len()))
                .font(bold(20.0))
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, LUCIDE_TRASH, s.clear_queue_tip).clicked() {
                action.clear_queue = true;
            }
            if icon_button(ui, LUCIDE_SHUFFLE, s.shuffle_upcoming_tip).clicked() {
                action.shuffle_queue = true;
            }

            if props.enable_radio {
                ui.add_space(4.0);
                if chip_toggle(ui, "Radio", false).clicked() {
                    action.start_radio = true;
                }
            }
        });
    });

    rui.add_space(8.0);
    ScrollArea::vertical()
        .id_salt("motly_np_queue")
        .auto_shrink([false, false])
        .show(&mut rui, |ui| {
            for (i, item) in props.queue.iter().enumerate() {
                let is_cur = props.queue_index == Some(i);
                let r = track_row(
                    ui,
                    ("np_q", i, item.id),
                    i,
                    item,
                    is_cur,
                    props.snap.is_playing,
                    true,
                    props.compact_rows,
                    props.artwork,
                    props.accent,
                    props.time,
                    props.lang,
                );
                if r.play {
                    action.play_queue_index = Some(i);
                }
                if r.play_next {
                    action.play_next_track = Some(item.clone());
                }
                if r.toggle_like {
                    let (liked, _) = effective_track_like(item);
                    action.toggle_like = Some((item.id, !liked));
                }
                if r.move_up {
                    action.move_queue_item = Some((i, -1));
                }
                if r.move_down {
                    action.move_queue_item = Some((i, 1));
                }
                if r.remove {
                    action.remove_queue_index = Some(i);
                }
                if r.copy_link {
                    action.copy_link = item.permalink_url.clone();
                }
                if let Some(aid) = r.open_artist {
                    action.open_artist = Some(aid);
                }
            }
            if let Some(moved) = finish_queue_drag(
                ui,
                props.queue,
                props.queue_index,
                props.snap.is_playing,
                props.artwork,
                props.accent,
                props.time,
                props.lang,
            ) {
                action.move_queue_item = Some(moved);
            }
            ui.add_space(24.0);
        });
}

/// Delegates the right-hand synced & Karaoke lyrics stage to the dedicated
/// `lyrics_view` Depth-Focus 60fps engine (constant slot height, smooth distance scale +
/// per-vertex viewport dissolve, monotonic phase-locked Karaoke clock).
fn render_giant_lyrics_column(
    ui: &mut Ui,
    rect: Rect,
    props: &NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
) {
    let out = render_lyrics_column(
        ui,
        rect,
        LyricsColumnProps {
            lyrics: props.lyrics,
            lyrics_busy: props.lyrics_busy,
            lyrics_error: props.lyrics_error,
            ai_busy: props.ai_lyrics_busy,
            position_secs: props.snap.position_secs,
            is_playing: props.snap.is_playing,
            playback_speed: props.playback_speed,
            karaoke_enabled: props.karaoke_lyrics,
            lyrics_style: props.lyrics_style,
            sync_offset_secs: props.lyrics_sync_offset,
            accent: props.accent,
            time: props.time,
            lang: props.lang,
        },
    );
    if out.seek_secs.is_some() {
        action.seek_secs = out.seek_secs;
    }
    if out.fetch_lyrics {
        action.fetch_lyrics = true;
    }
    if out.fetch_lyrics_force {
        action.fetch_lyrics_force = true;
    }
    action.create_ai_lyrics |= out.create_ai_lyrics;
    action.lyrics_needs_smooth_pacing = out.needs_smooth_pacing;
    action.lyrics_next_wake_secs = out.next_wake_secs;
    if let Some(off) = out.set_sync_offset {
        action.set_lyrics_offset = Some(off);
    }
}

fn paint_clickable_artist(
    ui: &mut Ui,
    track: &Track,
    font_size: f32,
    accent: Color32,
    lang: Language,
    action: &mut NowPlayingAction,
) {
    let max_w = ui.available_width().max(40.0);
    let (_, row_rect) = ui.allocate_space(vec2(max_w, font_size * 1.4 * text_scale()));
    let outcome = render_artist_links(
        ui,
        row_rect.min,
        row_rect.width(),
        Id::new(("motly_np_artist", track.id)),
        track,
        lang,
        &ArtistLinksStyle {
            font: regular(font_size),
            color: NP_TEXT_SECONDARY,
            hover_color: TEXT_PRIMARY,
            sep_color: with_alpha(NP_TEXT_SECONDARY, 0.72),
            underline_color: Some(with_alpha(accent, 0.82)),
            centered: true,
        },
    );
    if let Some(target) = outcome.clicked {
        action.open_artist = Some(target);
    }
}

/// Paints the song's waveform with its reflection; the played part is bright.
fn paint_np_waveform(
    ui: &Ui,
    rect: Rect,
    track: &Track,
    props: &mut NowPlayingProps<'_>,
    played: f32,
    hover: Option<f32>,
    alpha: f32,
) {
    let url = track.waveform_url.as_deref();
    let real = props.waveform.get_or_request(ui.ctx(), track.id, url);
    let fallback;
    let (bars, strength): (&[u8; WAVEFORM_BARS], f32) = match real.as_deref() {
        Some(bars) => (bars, 1.0),
        None => {
            fallback = fallback_waveform_bars(track.id);
            (&fallback, 0.6)
        }
    };
    let count = ((rect.width() / WAVE_BAR_PITCH) as usize).clamp(24, WAVEFORM_BARS);
    let pitch = rect.width() / count as f32;
    let bar_w = pitch * 0.6;
    let base = rect.top() + rect.height() * 0.7;
    let (up, down) = (base - rect.top(), rect.bottom() - base - 3.0);
    let head = played * count as f32;
    let ahead = hover.unwrap_or(0.0) * count as f32;
    let beat = if props.snap.is_playing {
        (props.time * 7.0).sin() as f32 * 0.09
    } else {
        0.0
    };
    for i in 0..count {
        let at = i as f32;
        let near = (-((at - head) / 5.0).powi(2)).exp();
        let level = f32::from(sample_waveform_bar(bars, i, count)) / 255.0;
        // Bars grow out of the baseline from the playhead outwards when the mode opens.
        let grown = (alpha * 2.0 - (at - head).abs() / count as f32).clamp(0.0, 1.0);
        let size = (level.max(0.06) * (1.0 + near * beat)).min(1.0) * ease_out_cubic(grown);
        let fill = (head - at).clamp(0.0, 1.0);
        let idle = if at < ahead { 0.46 } else { 0.25 };
        let light = egui::lerp(idle * strength..=0.96, fill) * alpha;
        let x = rect.left() + (at + 0.5) * pitch - bar_w * 0.5;
        let bar = |top: f32, bottom: f32| {
            Rect::from_min_max(pos2(x, top), pos2(x + bar_w, bottom.max(top + 1.5)))
        };
        let white = |a: f32| Color32::from_white_alpha((a * 255.0) as u8);
        let round = CornerRadius::same((bar_w * 0.5).round() as u8);
        ui.painter()
            .rect_filled(bar(base - up * size, base), round, white(light));
        ui.painter().rect_filled(
            bar(base + 3.0, base + 3.0 + down * size),
            round,
            white(light * 0.34),
        );
    }
}

/// Sleek Apple Music / PureTune monochrome white scrubber (`Image 1` style). `wave_t` turns it
/// into the waveform; both forms seek the same way.
fn paint_np_scrubber(
    ui: &mut Ui,
    rect: Rect,
    track: &Track,
    props: &mut NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
    show_center_quality: bool,
    wave_t: f32,
) {
    let s = tr(props.lang);
    let duration = props.snap.duration_secs.max(0.0);
    let display_pos = props
        .drag_seek
        .unwrap_or(props.snap.position_secs)
        .clamp(0.0, duration.max(1.0));
    let frac = if duration > 0.0 {
        (display_pos / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let bar_y = rect.top() + 11.0;
    let wave_rect = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 30.0));
    let hit = if wave_t > 0.5 {
        wave_rect
    } else {
        Rect::from_center_size(pos2(rect.center().x, bar_y), vec2(rect.width(), 22.0))
    };
    let resp = ui
        .interact(hit, Id::new("motly_np_scrubber"), Sense::click_and_drag())
        .on_hover_cursor(if duration > 0.0 {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        });
    let sh = ease_out_cubic(anim_bool(
        ui.ctx(),
        Id::new("motly_np_scrub_h"),
        resp.hovered() || resp.dragged(),
        0.14,
    ));
    let bar_h = 6.0 + 2.5 * sh;
    let bar_r = Rect::from_center_size(pos2(rect.center().x, bar_y), vec2(rect.width(), bar_h));
    let cr = CornerRadius::same(4);

    if wave_t > 0.01 {
        let hover = resp
            .hover_pos()
            .map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        paint_np_waveform(ui, wave_rect, track, props, frac, hover, wave_t);
    }
    let line_t = 1.0 - wave_t;
    ui.painter().rect_filled(
        bar_r,
        cr,
        Color32::from_rgba_unmultiplied(255, 255, 255, (42.0 * line_t) as u8),
    );
    let fill_w = rect.width() * frac;
    if fill_w > 1.0 {
        ui.painter().rect_filled(
            Rect::from_min_size(bar_r.min, vec2(fill_w, bar_h)),
            cr,
            Color32::from_rgba_unmultiplied(255, 255, 255, ((224.0 + 31.0 * sh) * line_t) as u8),
        );
    }

    let bar_r = if wave_t > 0.5 {
        let base = wave_rect.top() + wave_rect.height() * 0.7;
        Rect::from_min_max(pos2(rect.left(), base), pos2(rect.right(), base + 3.0))
    } else {
        bar_r
    };
    if props.buffering {
        let sweep = ((props.time * 0.9) % 1.0) as f32;
        let shim_w = rect.width() * 0.28;
        let s0 = (bar_r.left() + (rect.width() + shim_w) * sweep - shim_w)
            .clamp(bar_r.left(), bar_r.right());
        let s1 = (s0 + shim_w).clamp(bar_r.left(), bar_r.right());
        if s1 > s0 + 2.0 {
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(s0, bar_r.top()), pos2(s1, bar_r.bottom())),
                cr,
                with_alpha(props.accent, 0.55),
            );
        }
    }

    if sh > 0.02 && duration > 0.0 && wave_t < 0.5 {
        ui.painter()
            .circle_filled(pos2(bar_r.left() + fill_w, bar_y), 8.0 * sh, Color32::WHITE);
    }

    if duration > 0.0 && rect.width() > 0.0 {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - bar_r.left()) / rect.width()).clamp(0.0, 1.0) as f64 * duration;
            if resp.dragged_by(egui::PointerButton::Primary) {
                *props.drag_seek = Some(t);
            }
            if resp.drag_stopped_by(egui::PointerButton::Primary) || resp.clicked() {
                *props.drag_seek = None;
                action.seek_secs = Some(t);
            }
        }
        if sh > 0.02 {
            let ptr_pos = if resp.dragged_by(egui::PointerButton::Primary) {
                resp.interact_pointer_pos()
            } else {
                resp.hover_pos()
            };
            if let Some(hp) = ptr_pos {
                let hover_t =
                    ((hp.x - bar_r.left()) / rect.width()).clamp(0.0, 1.0) as f64 * duration;
                let over = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    Id::new("motly_np_seek_over"),
                ));
                paint_seek_hover_pill(
                    &over,
                    format_duration_secs(hover_t),
                    hp.x,
                    hit.top() - 11.0,
                    bar_r.left(),
                    bar_r.right(),
                    sh,
                );
            }
        }
    }

    // Row underneath scrubber: Elapsed | Optional Centered Quality Badge | Total/Remaining
    let time_y = egui::lerp(bar_y + 23.0..=rect.bottom() - 13.0, wave_t);
    crate::ui::theme::paint_tabular_time(
        ui.painter(),
        pos2(rect.left(), time_y),
        Align2::LEFT_CENTER,
        &format_duration_secs(display_pos),
        regular(14.0),
        NP_TEXT_MUTED,
    );

    if show_center_quality {
        let badge_txt = if let Some(q) = props.current_quality {
            Some(q.badge())
        } else if track.is_go_plus {
            Some("GO+")
        } else {
            None
        };
        if let Some(lbl) = badge_txt {
            let g = ui
                .painter()
                .layout_no_wrap(lbl.to_string(), regular(13.0), NP_TEXT_MUTED);
            let at = pos2(rect.center().x, time_y) - g.size() * 0.5;
            ui.painter().galley(at, g, NP_TEXT_MUTED);
        }
    }

    let right_str = if duration > 0.0 {
        if *props.show_remaining_time {
            format!(
                "-{}",
                format_duration_secs((duration - display_pos).max(0.0))
            )
        } else {
            format_duration_secs(duration)
        }
    } else {
        "0:00".to_string()
    };
    let right_font = regular(14.0);
    let right_metrics =
        crate::ui::theme::measure_tabular_time(ui.painter(), &right_str, &right_font);
    let r_rect = Rect::from_min_size(
        pos2(rect.right() - right_metrics.total_w - 4.0, time_y - 11.0),
        vec2(right_metrics.total_w + 8.0, 22.0),
    );
    let r_resp = ui
        .interact(r_rect, Id::new("motly_np_time_toggle"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(s.time_remaining_tip);
    crate::ui::theme::paint_tabular_time_with_metrics(
        ui.painter(),
        pos2(rect.right(), time_y),
        Align2::RIGHT_CENTER,
        &right_str,
        right_font,
        if r_resp.hovered() {
            Color32::WHITE
        } else {
            NP_TEXT_MUTED
        },
        right_metrics,
    );
    if r_resp.clicked() {
        *props.show_remaining_time = !*props.show_remaining_time;
        action.time_mode_toggled = true;
    }
}

/// Centered Apple Music / PureTune transport row (`Play mode · Prev · Play/Pause · Next · Heart`).
fn paint_np_transport(
    ui: &mut Ui,
    rect: Rect,
    track: &Track,
    props: &NowPlayingProps<'_>,
    action: &mut NowPlayingAction,
    compact: bool,
) {
    let s = tr(props.lang);
    let cx = rect.center().x;
    let cy = rect.center().y;
    let skip_dx = if compact { 74.0 } else { 88.0 };

    // Play mode (far left): one button cycling in order / shuffle / repeat one
    let mode = props.play_mode;
    if np_icon_btn(
        ui,
        pos2(rect.left() + 24.0, cy),
        46.0,
        20.0,
        "motly_np_play_mode",
        mode.label(props.lang),
        mode != PlayMode::InOrder,
        props.accent,
        |c, p, pt, sz, col| paint_play_mode(c, p, mode, pt, sz, col),
    ) {
        action.cycle_play_mode = true;
    }

    // Prev
    if np_icon_btn(
        ui,
        pos2(cx - skip_dx, cy),
        52.0,
        if compact { 24.0 } else { 27.0 },
        "motly_np_prev",
        &crate::i18n::keys(s.prev_tip),
        false,
        props.accent,
        |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_SKIP_BACK, pt, sz, col),
    ) {
        action.prev = true;
    }

    // Bold Play / Pause (pure white monochrome glyph with spring feedback, on a solid disc)
    let play_c = pos2(cx, cy);
    let play_hit = Rect::from_center_size(play_c, Vec2::splat(64.0));
    let play_resp = ui
        .interact(play_hit, Id::new("motly_np_play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if props.snap.is_playing {
            s.pause_space_tip
        } else {
            s.play_space_tip
        });
    let ph = ease_out_cubic(anim_bool(
        ui.ctx(),
        Id::new("motly_np_play_h"),
        play_resp.hovered(),
        0.14,
    ));
    let psc = spring_scale(
        ui.ctx(),
        Id::new("motly_np_play_sp"),
        play_resp.hovered(),
        play_resp.is_pointer_button_down_on(),
    );
    ui.painter().circle_filled(
        play_c,
        (if compact { 28.0 } else { 31.0 }) * psc,
        Color32::from_rgba_unmultiplied(255, 255, 255, (232.0 + 23.0 * ph) as u8),
    );
    let glyph_col = Color32::from_rgb(20, 20, 26);
    let glyph_sz = if compact { 12.0 } else { 13.5 };
    if props.buffering {
        paint_spinner(ui.painter(), play_c, glyph_sz, props.time, glyph_col);
    } else if props.snap.is_playing {
        paint_pause(ui.painter(), play_c, glyph_sz * psc, glyph_col);
    } else {
        paint_play(
            ui.painter(),
            play_c + vec2(2.0, 0.0),
            (glyph_sz + 0.8) * psc,
            glyph_col,
        );
    }
    if play_resp.clicked() {
        action.toggle_play = true;
    }

    // Next
    if np_icon_btn(
        ui,
        pos2(cx + skip_dx, cy),
        52.0,
        if compact { 24.0 } else { 27.0 },
        "motly_np_next",
        &crate::i18n::keys(s.next_tip),
        false,
        props.accent,
        |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_SKIP_FORWARD, pt, sz, col),
    ) {
        action.next = true;
    }

    // Heart (far right, crimson-pink filled when liked — matches Image 1!)
    let (liked, likes_count) = effective_track_like(track);
    let heart_c = pos2(rect.right() - 24.0, cy);
    let heart_r = Rect::from_center_size(heart_c, Vec2::splat(46.0));
    let hresp = attach_like_hover(
        ui.interact(heart_r, Id::new("motly_np_heart"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand),
        likes_count,
        if liked {
            s.unlike_track_tip
        } else {
            s.like_track_tip
        },
    );
    let hh = ease_out_cubic(anim_bool(
        ui.ctx(),
        hresp.id.with("h"),
        hresp.hovered(),
        0.14,
    ));
    let pop = spring_scale(
        ui.ctx(),
        hresp.id.with("sp"),
        hresp.hovered(),
        hresp.is_pointer_button_down_on(),
    );
    if hh > 0.01 {
        ui.painter().circle_filled(heart_c, 21.0, glass(0.12 * hh));
    }
    let hcol = if liked {
        props.accent
    } else {
        lerp_color(NP_TEXT_SECONDARY, Color32::WHITE, hh)
    };
    paint_heart(ui.ctx(), ui.painter(), heart_c, 20.0 * pop, liked, hcol);
    if hresp.clicked() {
        action.toggle_like = Some((track.id, !liked));
    }
}

#[allow(clippy::too_many_arguments)]
fn np_icon_btn(
    ui: &mut Ui,
    center: egui::Pos2,
    hit_size: f32,
    icon_size: f32,
    id_salt: &str,
    tooltip: &str,
    active: bool,
    accent: Color32,
    draw: impl FnOnce(&egui::Context, &egui::Painter, egui::Pos2, f32, Color32),
) -> bool {
    let rect = Rect::from_center_size(center, Vec2::splat(hit_size));
    let resp = ui
        .interact(rect, Id::new(id_salt), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    let h = ease_out_cubic(anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12));
    let sc = spring_scale(
        ui.ctx(),
        resp.id,
        resp.hovered(),
        resp.is_pointer_button_down_on(),
    );
    if h > 0.01 {
        ui.painter()
            .circle_filled(center, hit_size * 0.46, glass(0.11 * h));
    }
    let col = if active {
        accent
    } else {
        lerp_color(NP_TEXT_SECONDARY, Color32::WHITE, h)
    };
    draw(ui.ctx(), ui.painter(), center, icon_size * sc, col);
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_the_cover_cycles_through_the_three_views() {
        let next = |mode| cover_click_target(mode, true);
        assert!(next(StageMode::Cover) == StageMode::Lyrics);
        assert!(next(StageMode::Lyrics) == StageMode::Wave);
        assert!(next(StageMode::Wave) == StageMode::Cover);
        assert!(cover_click_target(StageMode::Cover, false) == StageMode::Wave);
    }
}

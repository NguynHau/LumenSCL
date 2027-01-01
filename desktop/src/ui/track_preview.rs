// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Short track lists of the Discover page: a few rows with "Show more", or one sliding row of
//! covers. Every other page shows its whole list.

use std::borrow::Cow;
use std::hash::Hash;

use egui::{pos2, vec2, Align2, Color32, CursorIcon, Id, Rect, Sense, Ui, Vec2};

use crate::artwork::ArtworkCache;
use crate::config::TrackLayout;
use crate::i18n::{playlist_subtitle, Language};
use crate::models::{Playlist, Track};
use crate::ui::discover_shelf::{slide_row, SlideRow};
use crate::ui::settings::primitives::pick_lang;
use crate::ui::theme::{
    anim_bool, ease_out_cubic, regular, semibold, text_scale, ui_text_muted, ui_text_primary,
    ui_text_secondary,
};
use crate::ui::wave_card::{track_wave_card, WAVE_ROW_GAP};
use crate::ui::widgets::{
    paint_artwork, paint_item_state, paint_play_disc, pill_button, render_tracks_in_layout,
    text_elided, track_grid_card, track_grid_metrics, track_row, TrackRowAction,
};
use crate::waveform::WaveformCache;

const LIST_ROWS: usize = 5;
const WAVE_ROWS: usize = 3;

/// Longest list shown without "Show more". `cols` is how many covers fit in one row.
fn preview_len(layout: TrackLayout, cols: usize) -> usize {
    match layout {
        TrackLayout::List => LIST_ROWS,
        TrackLayout::Wave => WAVE_ROWS,
        TrackLayout::Grid => cols,
    }
}

fn open_key(list: impl Hash) -> Id {
    Id::new(("motly_list_open", list))
}

fn is_open(ui: &Ui, list: impl Hash) -> bool {
    ui.ctx()
        .data(|d| d.get_temp::<bool>(open_key(list)))
        .unwrap_or(false)
}

/// "Show more" / "Show less" under or above a list.
fn more_button(ui: &mut Ui, list: impl Hash + Copy, open: bool, lang: Language, accent: Color32) {
    let label = if open {
        pick_lang(
            lang,
            [
                "Show less",
                "Thu gọn",
                "Weniger anzeigen",
                "Свернуть",
                "Ver menos",
                "收起",
            ],
        )
    } else {
        pick_lang(
            lang,
            [
                "Show more",
                "Xem thêm",
                "Mehr anzeigen",
                "Показать ещё",
                "Ver más",
                "查看更多",
            ],
        )
    };
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        if pill_button(ui, label, false, accent).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(open_key(list), !open));
        }
    });
    ui.add_space(6.0);
}

/// What the short form needs to draw tracks like the full list does.
#[derive(Clone, Copy)]
pub struct TrackPreview {
    pub layout: TrackLayout,
    pub current_id: Option<u64>,
    pub is_playing: bool,
    pub active_pos_secs: f64,
    pub compact: bool,
    pub accent: Color32,
    pub time: f64,
    pub lang: Language,
}

impl TrackPreview {
    fn is_long(&self, ui: &Ui, count: usize) -> bool {
        let (cols, ..) = track_grid_metrics(ui.available_width());
        count > preview_len(self.layout, cols)
    }

    /// Whether `list` is long and the user has not opened it yet.
    fn collapsed(&self, ui: &Ui, list: impl Hash, count: usize) -> bool {
        self.is_long(ui, count) && !is_open(ui, list)
    }

    /// Draws `tracks` in the short form, or whole once the user opened `list`.
    pub fn render(
        &self,
        ui: &mut Ui,
        list: impl Hash + Copy,
        tracks: &[Track],
        artwork: &mut ArtworkCache,
        waveform: &mut WaveformCache,
    ) -> Option<(usize, TrackRowAction)> {
        if self.collapsed(ui, list, tracks.len()) {
            return self.show(ui, list, tracks, artwork, waveform);
        }
        let hit = render_tracks_in_layout(
            ui,
            list,
            self.layout,
            tracks,
            self.current_id,
            self.is_playing,
            self.active_pos_secs,
            self.compact,
            artwork,
            waveform,
            self.accent,
            self.time,
            self.lang,
        );
        if self.is_long(ui, tracks.len()) {
            more_button(ui, list, true, self.lang, self.accent);
        }
        hit
    }

    fn show(
        &self,
        ui: &mut Ui,
        list: impl Hash + Copy,
        tracks: &[Track],
        artwork: &mut ArtworkCache,
        waveform: &mut WaveformCache,
    ) -> Option<(usize, TrackRowAction)> {
        let mut hit = None;
        match self.layout {
            TrackLayout::List => {
                for (idx, track) in tracks.iter().take(LIST_ROWS).enumerate() {
                    let act = track_row(
                        ui,
                        (list, idx, track.id),
                        idx,
                        track,
                        self.current_id == Some(track.id),
                        self.is_playing,
                        false,
                        self.compact,
                        artwork,
                        self.accent,
                        self.time,
                        self.lang,
                    );
                    if act.any_triggered() {
                        hit = Some((idx, act));
                    }
                }
            }
            TrackLayout::Wave => {
                for (idx, track) in tracks.iter().take(WAVE_ROWS).enumerate() {
                    let act = track_wave_card(
                        ui,
                        (list, idx, track.id),
                        track,
                        self.current_id == Some(track.id),
                        self.is_playing,
                        self.active_pos_secs,
                        None,
                        None,
                        artwork,
                        waveform,
                        self.accent,
                        self.lang,
                    );
                    if act.any_triggered() {
                        hit = Some((idx, act));
                    }
                    ui.add_space(WAVE_ROW_GAP);
                }
            }
            TrackLayout::Grid => {
                let (cols, card_w, gap, _) = track_grid_metrics(ui.available_width());
                let row = SlideRow {
                    lead: 0.0,
                    arrow_inset: 0.0,
                    step: (card_w + gap) * cols.clamp(2, 4) as f32,
                    gap,
                    cover_h: card_w,
                };
                slide_row(ui, list, row, |ui| {
                    for (idx, track) in tracks.iter().enumerate() {
                        let act = track_grid_card(
                            ui,
                            (list, idx, track.id),
                            card_w,
                            track,
                            self.current_id == Some(track.id),
                            self.is_playing,
                            None,
                            artwork,
                            self.accent,
                            self.time,
                            self.lang,
                        );
                        if act.any_triggered() {
                            hit = Some((idx, act));
                        }
                    }
                });
            }
        }
        more_button(ui, list, false, self.lang, self.accent);
        hit
    }
}

/// A mix, playlist or album in [`render_collection_rows`].
pub struct CollectionRow<'a> {
    pub title: &'a str,
    pub subtitle: Cow<'a, str>,
    pub cover: Option<&'a str>,
}

pub fn playlist_row(playlist: &Playlist, lang: Language) -> CollectionRow<'_> {
    CollectionRow {
        title: &playlist.title,
        subtitle: playlist_subtitle(lang, playlist.track_count, &playlist.creator).into(),
        cover: playlist.artwork_url.as_deref(),
    }
}

pub enum CollectionAction {
    Open(usize),
    Play(usize),
}

/// Mixes and playlists in the list and waveform layouts, which have no single waveform to draw:
/// slim rows, or fewer and larger ones. `shorten` hides the rest behind "Show more".
#[allow(clippy::too_many_arguments)]
pub fn render_collection_rows<'a>(
    ui: &mut Ui,
    list: impl Hash + Copy,
    layout: TrackLayout,
    shorten: bool,
    count: usize,
    row: impl Fn(usize) -> CollectionRow<'a>,
    artwork: &mut ArtworkCache,
    accent: Color32,
    lang: Language,
) -> Option<CollectionAction> {
    let large = layout == TrackLayout::Wave;
    let (row_h, cover_side, title_size) = if large {
        (100.0, 80.0, 17.0)
    } else {
        (58.0, 44.0, 14.0)
    };
    let limit = preview_len(layout, usize::MAX);
    let open = is_open(ui, list);
    let long = shorten && count > limit;
    let mut action = None;
    for idx in 0..if long && !open { limit } else { count } {
        let size = vec2(ui.available_width(), row_h);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let item = row(idx);
        let id = Id::new(("motly_collection_row", list, idx));
        let hovered = ui.rect_contains_pointer(rect);
        let h = ease_out_cubic(anim_bool(ui.ctx(), id.with("h"), hovered, 0.13));
        paint_item_state(ui.painter(), rect, false, h);
        ui.painter().text(
            pos2(rect.left() + 20.0, rect.center().y),
            Align2::CENTER_CENTER,
            idx + 1,
            regular(12.5),
            ui_text_muted(),
        );
        let cover = Rect::from_center_size(
            pos2(rect.left() + 40.0 + cover_side * 0.5, rect.center().y),
            Vec2::splat(cover_side),
        );
        let radius = if large { 12.0 } else { 8.0 };
        paint_artwork(ui, artwork, item.cover, cover, radius);

        let play_c = pos2(rect.right() - 32.0, rect.center().y);
        let play = ui
            .interact(
                Rect::from_center_size(play_c, Vec2::splat(40.0)),
                id.with("play"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if h > 0.05 {
            paint_play_disc(ui.painter(), play_c, 17.0, false, h);
        }

        let text_x = cover.right() + 14.0;
        let text_w = (rect.right() - 66.0 - text_x).max(40.0);
        let sub_size = if large { 13.5 } else { 12.0 };
        let (title_h, sub_h) = (
            title_size * 1.4 * text_scale(),
            sub_size * 1.4 * text_scale(),
        );
        let top = rect.center().y - (title_h + sub_h) * 0.5;
        text_elided(
            ui,
            pos2(text_x, top),
            item.title,
            semibold(title_size),
            ui_text_primary(),
            text_w,
        );
        text_elided(
            ui,
            pos2(text_x, top + title_h),
            &item.subtitle,
            regular(sub_size),
            ui_text_secondary(),
            text_w,
        );
        if play.clicked() {
            action = Some(CollectionAction::Play(idx));
        } else if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            action = Some(CollectionAction::Open(idx));
        }
    }
    if long {
        more_button(ui, list, open, lang, accent);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lists_have_five_rows_three_waves_or_one_row_of_covers() {
        assert_eq!(preview_len(TrackLayout::List, 6), 5);
        assert_eq!(preview_len(TrackLayout::Wave, 6), 3);
        assert_eq!(preview_len(TrackLayout::Grid, 6), 6);
    }

    #[test]
    fn a_long_list_stays_collapsed_until_opened() {
        let preview = TrackPreview {
            layout: TrackLayout::List,
            current_id: None,
            is_playing: false,
            active_pos_secs: 0.0,
            compact: false,
            accent: Color32::RED,
            time: 0.0,
            lang: Language::English,
        };
        egui::__run_test_ui(|ui| {
            assert!(!preview.collapsed(ui, "likes", 5));
            assert!(preview.collapsed(ui, "likes", 6));
            ui.data_mut(|d| d.insert_temp(open_key("likes"), true));
            assert!(!preview.collapsed(ui, "likes", 6));
            assert!(preview.collapsed(ui, "search", 6));
        });
    }
}

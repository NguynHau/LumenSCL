// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! User-made playlists stored only on this computer.
//!
//! They share `imported_playlists.json` and its ID namespace with imported playlists, so opening,
//! playing, removing tracks, deleting, and surviving sign-out all work the same way.
//!
//! Add buttons and track context menus are rendered from many views, so they leave their request
//! in one `egui` temp-data slot instead of a new field on every view's action struct.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2};

use crate::api::catalog::PlaylistWriteError;
use crate::api::importer::{ensure_unique_imported_playlist_id, next_imported_playlist_id};
use crate::artwork::ArtworkCache;
use crate::config::{read_file_to_string_bounded, write_atomic_private, MAX_LARGE_JSON_BYTES};
use crate::i18n::{tr, tracks_count, Language};
use crate::models::{AppEvent, NoticeKind, Playlist, Track};
use crate::ui::icons::{paint_lucide, LUCIDE_CHECK, LUCIDE_FOLDER_PLUS, LUCIDE_PLUS, LUCIDE_X};
use crate::ui::overlays::render_centered_glass_modal;
use crate::ui::settings::primitives::{framed_text_input, pick_lang};
use crate::ui::theme::{
    bold, glass, regular, semibold, shade, text_scale, ui_text_muted, ui_text_primary,
    ui_text_secondary,
};
use crate::ui::widgets::{icon_button, paint_artwork, paint_item_state, pill_button, text_elided};
use crate::ui::MotlyApp;

pub(super) const NEW_PLAYLIST_SPRING_KEY: &str = "motly_new_playlist_t";
const REQUEST_ID: &str = "motly_local_playlist_request";
const NAME_INPUT_ID: &str = "motly_new_playlist_name";
const MAX_NAME_CHARS: usize = 100;
const CREATE_MAX_W: f32 = 440.0;
const CREATE_H: f32 = 212.0;
const PICK_MAX_W: f32 = 500.0;
const PICK_MAX_H: f32 = 600.0;
const PICK_ROW_H: f32 = 62.0;
const PICK_HEADING_H: f32 = 34.0;

/// One playlist offered by the "Add to playlist" dialog.
struct Choice {
    id: u64,
    name: String,
    artwork_url: Option<String>,
    track_count: usize,
    /// Stored on this computer, as opposed to the user's SoundCloud account.
    local: bool,
    contains_track: bool,
}

#[derive(Clone)]
enum PlaylistRequest {
    /// Choose playlists for this track.
    Pick(Box<Track>),
    /// Create an empty playlist.
    New,
}

/// State of the playlist dialog: choosing playlists for a track, or naming a new one.
#[derive(Default)]
pub(super) struct NewPlaylistDialog {
    pub open: bool,
    picking: bool,
    name: String,
    /// Track to add to the chosen or newly created playlist.
    track: Option<Box<Track>>,
    focus_pending: bool,
}

impl NewPlaylistDialog {
    /// The track stays until the next request: the closing animation still draws it.
    pub fn close(&mut self) {
        self.open = false;
    }
}

enum DialogAction {
    None,
    Cancel,
    Create,
    StartCreate,
    Add(u64),
}

fn send_request(ctx: &egui::Context, request: PlaylistRequest) {
    ctx.data_mut(|d| d.insert_temp(Id::new(REQUEST_ID), Some(request)));
    ctx.request_repaint();
}

fn take_request(ctx: &egui::Context) -> Option<PlaylistRequest> {
    ctx.data_mut(|d| d.remove_temp::<Option<PlaylistRequest>>(Id::new(REQUEST_ID)))
        .flatten()
}

/// Asks the app to open the "New playlist" dialog without a track.
pub fn request_new_playlist(ctx: &egui::Context) {
    send_request(ctx, PlaylistRequest::New);
}

pub fn new_playlist_label(lang: Language) -> &'static str {
    pick_lang(
        lang,
        [
            "+ New Playlist",
            "+ Tạo playlist",
            "+ Neue Playlist",
            "+ Новый плейлист",
            "+ Nueva playlist",
            "+ 新建歌单",
        ],
    )
}

pub fn empty_playlist_text(lang: Language) -> (&'static str, &'static str) {
    (
        pick_lang(
            lang,
            [
                "This playlist is empty",
                "Playlist này chưa có bài nào",
                "Diese Playlist ist leer",
                "Плейлист пуст",
                "Esta playlist está vacía",
                "歌单为空",
            ],
        ),
        pick_lang(
            lang,
            [
                "Click the folder + button on any track to add it",
                "Bấm nút thư mục + ở bài hát bất kỳ để thêm",
                "Klicke bei einem Titel auf das Ordner-+-Symbol",
                "Нажмите значок папки с + у любого трека",
                "Pulsa el botón de carpeta + en cualquier pista",
                "点击任意歌曲上的文件夹 + 按钮即可添加",
            ],
        ),
    )
}

fn add_to_playlist_label(lang: Language) -> &'static str {
    pick_lang(
        lang,
        [
            "Add to playlist",
            "Thêm vào playlist",
            "Zur Playlist hinzufügen",
            "Добавить в плейлист",
            "Añadir a playlist",
            "添加到歌单",
        ],
    )
}

/// "Add to playlist" entry shared by every track context menu.
pub fn add_to_playlist_menu(ui: &mut Ui, track: &Track, lang: Language) {
    if ui.button(add_to_playlist_label(lang)).clicked() {
        send_request(ui.ctx(), PlaylistRequest::Pick(Box::new(track.clone())));
        ui.close();
    }
}

pub struct PlaylistButton {
    pub shown: bool,
    pub clicked: bool,
}

/// Icon button opening the "Add to playlist" dialog on a normal left click.
#[allow(clippy::too_many_arguments)]
pub fn add_to_playlist_button(
    ui: &mut Ui,
    center: Pos2,
    hit_size: f32,
    icon_size: f32,
    id: Id,
    track: &Track,
    lang: Language,
    visible: bool,
) -> PlaylistButton {
    playlist_button(
        ui, center, hit_size, icon_size, id, track, lang, visible, false,
    )
}

/// Same button on a dark disc, for use over cover art. Returns `true` when clicked.
pub fn add_to_playlist_cover_button(
    ui: &mut Ui,
    center: Pos2,
    id: Id,
    track: &Track,
    lang: Language,
    visible: bool,
) -> bool {
    playlist_button(ui, center, 26.0, 13.0, id, track, lang, visible, true).clicked
}

#[allow(clippy::too_many_arguments)]
fn playlist_button(
    ui: &mut Ui,
    center: Pos2,
    hit_size: f32,
    icon_size: f32,
    id: Id,
    track: &Track,
    lang: Language,
    visible: bool,
    on_cover: bool,
) -> PlaylistButton {
    let rect = Rect::from_center_size(center, Vec2::splat(hit_size));
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let shown = visible || resp.hovered();
    if !shown {
        return PlaylistButton {
            shown,
            clicked: false,
        };
    }
    let active = resp.hovered();
    let color = if on_cover {
        ui.painter().circle_filled(center, 12.0, shade(0.58));
        Color32::WHITE
    } else {
        if active {
            ui.painter()
                .circle_filled(center, hit_size * 0.48, glass(0.12));
        }
        if active {
            ui_text_primary()
        } else {
            ui_text_secondary()
        }
    };
    paint_lucide(
        ui.ctx(),
        ui.painter(),
        LUCIDE_FOLDER_PLUS,
        center,
        icon_size,
        color,
    );
    let clicked = resp.on_hover_text(add_to_playlist_label(lang)).clicked();
    if clicked {
        send_request(ui.ctx(), PlaylistRequest::Pick(Box::new(track.clone())));
    }
    PlaylistButton { shown, clicked }
}

/// Tracks the user added to their own SoundCloud playlists from this app.
///
/// The 1-click sign-in gateway has no playlist write route, so these are kept in
/// `playlist_additions.json` and merged into the playlist whenever SoundCloud returns it. They are
/// dropped once a token that may edit playlists has put them on SoundCloud.
#[derive(Default)]
pub(super) struct PlaylistAdditions {
    by_playlist: BTreeMap<u64, Vec<Track>>,
    /// The file exists but could not be read: never overwrite it.
    read_only: bool,
}

impl PlaylistAdditions {
    fn path(cfg_path: &Path) -> PathBuf {
        cfg_path.with_file_name("playlist_additions.json")
    }

    pub fn load(cfg_path: &Path, read_only: bool) -> Self {
        let path = Self::path(cfg_path);
        let by_playlist = match read_file_to_string_bounded(&path, MAX_LARGE_JSON_BYTES) {
            Ok(raw) => serde_json::from_str(&raw).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeMap::new()),
            Err(_) => None,
        };
        Self {
            read_only: read_only || by_playlist.is_none(),
            by_playlist: by_playlist.unwrap_or_default(),
        }
    }

    fn save(&self, cfg_path: &Path) -> Result<(), String> {
        if self.read_only {
            return Err("playlist_additions.json is read-only".to_string());
        }
        let json = serde_json::to_vec(&self.by_playlist).map_err(|e| e.to_string())?;
        if json.len() as u64 > MAX_LARGE_JSON_BYTES {
            return Err("playlist_additions.json is full".to_string());
        }
        write_atomic_private(&Self::path(cfg_path), &json, true)
    }

    /// Returns `false` when the track was already added.
    fn add(&mut self, playlist_id: u64, track: Track) -> bool {
        let list = self.by_playlist.entry(playlist_id).or_default();
        if list.iter().any(|t| t.id == track.id) {
            return false;
        }
        list.push(track);
        true
    }

    fn remove(&mut self, playlist_id: u64, track_id: u64) -> Option<Track> {
        let list = self.by_playlist.get_mut(&playlist_id)?;
        let idx = list.iter().position(|t| t.id == track_id)?;
        let track = list.remove(idx);
        if list.is_empty() {
            self.by_playlist.remove(&playlist_id);
        }
        Some(track)
    }

    fn track_ids(&self, playlist_id: u64) -> Vec<u64> {
        let tracks = self.by_playlist.get(&playlist_id).into_iter().flatten();
        tracks.map(|t| t.id).collect()
    }

    /// Appends the added tracks that SoundCloud's own list does not contain.
    pub fn merge(&self, playlist_id: u64, tracks: &mut Vec<Track>) {
        for track in self.by_playlist.get(&playlist_id).into_iter().flatten() {
            if !tracks.iter().any(|t| t.id == track.id) {
                tracks.push(track.clone());
            }
        }
    }

    /// Merges into every fully loaded playlist. Partially loaded ones are merged once their
    /// complete track list arrives, so they are still recognised as incomplete until then.
    pub fn merge_into_all(&self, playlists: &mut [Playlist]) {
        for pl in playlists {
            if self.by_playlist.contains_key(&pl.id) && pl.tracks.len() >= pl.track_count {
                self.merge(pl.id, &mut pl.tracks);
                pl.track_count = pl.tracks.len();
            }
        }
    }
}

fn playlist_write_error_text(lang: Language, error: &PlaylistWriteError) -> String {
    let kept = pick_lang(
        lang,
        [
            "Kept in this app only",
            "Bài vẫn được giữ trong app",
            "Bleibt nur in dieser App",
            "Осталось только в приложении",
            "Se queda solo en esta app",
            "仅保留在本应用",
        ],
    );
    let reason = match error {
        PlaylistWriteError::Refused => pick_lang(
            lang,
            [
                "SoundCloud refused the edit with this token",
                "SoundCloud không cho sửa playlist bằng token này",
                "SoundCloud lehnt die Änderung mit diesem Token ab",
                "SoundCloud отклонил изменение с этим токеном",
                "SoundCloud rechazó el cambio con este token",
                "SoundCloud 拒绝使用此令牌修改歌单",
            ],
        ),
        PlaylistWriteError::Incomplete => pick_lang(
            lang,
            [
                "SoundCloud did not return the full playlist, so it was left untouched",
                "SoundCloud không trả về đủ bài trong playlist nên app không sửa, tránh mất bài",
                "SoundCloud lieferte nicht die ganze Playlist, daher blieb sie unverändert",
                "SoundCloud вернул плейлист не полностью, поэтому он не изменён",
                "SoundCloud no devolvió la playlist completa y no se modificó",
                "SoundCloud 未返回完整歌单，因此未作修改",
            ],
        ),
        PlaylistWriteError::Full => pick_lang(
            lang,
            [
                "The playlist already has 500 songs",
                "Playlist đã đủ 500 bài",
                "Die Playlist hat bereits 500 Titel",
                "В плейлисте уже 500 треков",
                "La playlist ya tiene 500 canciones",
                "歌单已有 500 首歌曲",
            ],
        ),
        PlaylistWriteError::NotApplied => pick_lang(
            lang,
            [
                "SoundCloud did not apply the change",
                "SoundCloud nhận yêu cầu nhưng playlist chưa có bài này",
                "SoundCloud hat die Änderung nicht übernommen",
                "SoundCloud не применил изменение",
                "SoundCloud no aplicó el cambio",
                "SoundCloud 未应用此更改",
            ],
        ),
        PlaylistWriteError::Failed(detail) => detail,
    };
    format!("{reason}. {kept}.")
}

/// Trims and length-limits a typed name. Returns `None` when nothing usable is left.
fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_string())
}

/// Appends `track` unless it is already in the playlist.
fn add_track(pl: &mut Playlist, track: Track) -> bool {
    if pl.tracks.iter().any(|t| t.id == track.id) {
        return false;
    }
    if pl.artwork_url.is_none() {
        pl.artwork_url.clone_from(&track.artwork_url);
    }
    pl.tracks.push(track);
    pl.track_count = pl.tracks.len();
    true
}

/// Dialog listing the playlists a track can go into. It stays open after a choice, so one track
/// can be added to several playlists.
#[allow(clippy::too_many_arguments)]
fn render_picker(
    ctx: &egui::Context,
    track: &Track,
    choices: &[Choice],
    artwork: &mut ArtworkCache,
    accent: Color32,
    dominant_tint: Color32,
    lang: Language,
    open_t: f32,
) -> DialogAction {
    let mut act = DialogAction::None;
    let groups = [true, false].map(|local| choices.iter().any(|c| c.local == local));
    let headings = groups.iter().filter(|shown| **shown).count() as f32;
    let list_h = (choices.len() + 1) as f32 * PICK_ROW_H + headings * PICK_HEADING_H;
    let dismissed = render_centered_glass_modal(
        ctx,
        "motly_playlist_picker_scrim",
        "motly_playlist_picker_modal",
        PICK_MAX_W,
        (list_h + 118.0).min(PICK_MAX_H),
        dominant_tint,
        open_t,
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let text_k = text_scale();
            ui.horizontal(|ui| {
                let (cover, _) = ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
                let url = track
                    .artwork_url
                    .as_deref()
                    .or(track.artist_avatar_url.as_deref());
                paint_artwork(ui, artwork, url, cover, 12.0);
                let text_w = (ui.available_width() - 56.0).max(60.0);
                let (text, _) = ui.allocate_exact_size(vec2(text_w, 60.0), Sense::hover());
                let title_at = pos2(text.left() + 6.0, text.center().y - 24.0 * text_k);
                let label = add_to_playlist_label(lang);
                text_elided(
                    ui,
                    title_at,
                    label,
                    bold(18.0),
                    ui_text_primary(),
                    text_w - 6.0,
                );
                let sub_at = pos2(title_at.x, text.center().y + 3.0 * text_k);
                let (font, col) = (regular(13.5), ui_text_secondary());
                text_elided(ui, sub_at, &track.title, font, col, text_w - 6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if icon_button(ui, LUCIDE_X, tr(lang).win_close).clicked() {
                        act = DialogAction::Cancel;
                    }
                });
            });
            ui.add_space(14.0);
            egui::ScrollArea::vertical()
                .id_salt("motly_playlist_picker_list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if picker_row(ui, artwork, None, accent, lang) {
                        act = DialogAction::StartCreate;
                    }
                    for (local, shown) in [true, false].into_iter().zip(groups) {
                        if !shown {
                            continue;
                        }
                        let width = ui.available_width();
                        let (head, _) =
                            ui.allocate_exact_size(vec2(width, PICK_HEADING_H), Sense::hover());
                        let at = pos2(head.left() + 10.0, head.bottom() - 6.0 - 15.0 * text_k);
                        let (font, col) = (regular(12.0), ui_text_muted());
                        text_elided(ui, at, group_label(local, lang), font, col, width - 20.0);
                        for choice in choices.iter().filter(|c| c.local == local) {
                            if picker_row(ui, artwork, Some(choice), accent, lang) {
                                act = DialogAction::Add(choice.id);
                            }
                        }
                    }
                });
        },
    );
    if dismissed && matches!(act, DialogAction::None) {
        DialogAction::Cancel
    } else {
        act
    }
}

fn group_label(local: bool, lang: Language) -> &'static str {
    if local {
        pick_lang(
            lang,
            [
                "On this computer",
                "Trên máy này",
                "Auf diesem Computer",
                "На этом компьютере",
                "En este equipo",
                "此电脑",
            ],
        )
    } else {
        pick_lang(
            lang,
            [
                "SoundCloud (added in this app only)",
                "SoundCloud (chỉ thêm trong app)",
                "SoundCloud (nur in dieser App)",
                "SoundCloud (только в приложении)",
                "SoundCloud (solo en esta app)",
                "SoundCloud（仅在本应用中）",
            ],
        )
    }
}

/// One dialog row; `None` is the "New playlist" row. Returns `true` when it was chosen.
fn picker_row(
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    choice: Option<&Choice>,
    accent: Color32,
    lang: Language,
) -> bool {
    let size = vec2(ui.available_width(), PICK_ROW_H);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let done = choice.is_some_and(|c| c.contains_track);
    let id = Id::new(("motly_pick_row", choice.map(|c| c.id)));
    let mut resp = ui.interact(rect, id, Sense::click());
    if !done {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    let hover_t = if resp.hovered() && !done { 1.0 } else { 0.0 };
    paint_item_state(ui.painter(), rect, false, hover_t);

    let thumb =
        Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), Vec2::splat(46.0));
    let text_x = thumb.right() + 14.0;
    let text_w = (rect.right() - 48.0 - text_x).max(40.0);
    let text_k = text_scale();
    if let Some(choice) = choice {
        paint_artwork(ui, artwork, choice.artwork_url.as_deref(), thumb, 8.0);
        let name_at = pos2(text_x, rect.center().y - 19.0 * text_k);
        let (font, col) = (semibold(14.5), ui_text_primary());
        text_elided(ui, name_at, &choice.name, font, col, text_w);
        let sub_at = pos2(text_x, rect.center().y + 2.0 * text_k);
        let count = tracks_count(lang, choice.track_count);
        text_elided(ui, sub_at, &count, regular(12.5), ui_text_muted(), text_w);
    } else {
        ui.painter()
            .rect_filled(thumb, CornerRadius::same(8), glass(0.10));
        let (center, col) = (thumb.center(), ui_text_primary());
        paint_lucide(ui.ctx(), ui.painter(), LUCIDE_PLUS, center, 20.0, col);
        let name_at = pos2(text_x, rect.center().y - 10.0 * text_k);
        let label = new_playlist_label(lang).trim_start_matches("+ ");
        text_elided(ui, name_at, label, semibold(14.5), col, text_w);
    }
    if done || (choice.is_some() && hover_t > 0.0) {
        let (icon, col) = if done {
            (LUCIDE_CHECK, accent)
        } else {
            (LUCIDE_PLUS, ui_text_primary())
        };
        let center = pos2(rect.right() - 26.0, rect.center().y);
        paint_lucide(ui.ctx(), ui.painter(), icon, center, 18.0, col);
    }
    resp.clicked() && !done
}

fn render_dialog(
    ctx: &egui::Context,
    dialog: &mut NewPlaylistDialog,
    accent: Color32,
    dominant_tint: Color32,
    lang: Language,
    open_t: f32,
) -> DialogAction {
    let mut act = DialogAction::None;
    let dismissed = render_centered_glass_modal(
        ctx,
        "motly_new_playlist_scrim",
        "motly_new_playlist_modal",
        CREATE_MAX_W,
        CREATE_H,
        dominant_tint,
        open_t,
        |ui| {
            ui.label(
                egui::RichText::new(new_playlist_label(lang).trim_start_matches("+ "))
                    .font(bold(18.0))
                    .color(ui_text_primary()),
            );
            ui.add_space(6.0);
            let sub = match &dialog.track {
                Some(track) => track.title.as_str(),
                None => pick_lang(
                    lang,
                    [
                        "Saved on this computer only",
                        "Chỉ lưu trên máy này",
                        "Nur auf diesem Computer gespeichert",
                        "Хранится только на этом компьютере",
                        "Se guarda solo en este equipo",
                        "仅保存在此电脑上",
                    ],
                ),
            };
            let width = ui.available_width();
            let (line, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
            text_elided(ui, line.min, sub, regular(12.5), ui_text_secondary(), width);
            ui.add_space(8.0);

            let hint = pick_lang(
                lang,
                [
                    "Playlist name",
                    "Tên playlist",
                    "Playlist-Name",
                    "Название плейлиста",
                    "Nombre de la playlist",
                    "歌单名称",
                ],
            );
            let edit = framed_text_input(ui, NAME_INPUT_ID, &mut dialog.name, hint, width, accent);
            if std::mem::take(&mut dialog.focus_pending) {
                edit.request_focus();
            }
            let valid = clean_name(&dialog.name).is_some();
            if valid && edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                act = DialogAction::Create;
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let create = pick_lang(
                    lang,
                    ["Create", "Tạo", "Erstellen", "Создать", "Crear", "创建"],
                );
                let cancel = pick_lang(
                    lang,
                    ["Cancel", "Hủy", "Abbrechen", "Отмена", "Cancelar", "取消"],
                );
                ui.add_enabled_ui(valid, |ui| {
                    if pill_button(ui, create, true, accent).clicked() {
                        act = DialogAction::Create;
                    }
                });
                if pill_button(ui, cancel, false, accent).clicked() {
                    act = DialogAction::Cancel;
                }
            });
        },
    );
    if dismissed && matches!(act, DialogAction::None) {
        DialogAction::Cancel
    } else {
        act
    }
}

impl MotlyApp {
    /// Playlists the open dialog offers for `track_id`.
    fn playlist_choices(&self, track_id: u64) -> Vec<Choice> {
        self.playlists
            .iter()
            .filter_map(|p| {
                let local = self.is_imported_playlist(p.id);
                (local || self.owns_playlist(p)).then(|| Choice {
                    id: p.id,
                    name: p.title.clone(),
                    artwork_url: p.artwork_url.clone(),
                    track_count: p.track_count,
                    local,
                    contains_track: p.tracks.iter().any(|t| t.id == track_id),
                })
            })
            .collect()
    }

    /// Liked playlists of other people are listed too, but only the user's own can be extended.
    fn owns_playlist(&self, pl: &Playlist) -> bool {
        self.user.as_ref().is_some_and(|u| match pl.creator_id {
            Some(id) => id == u.id,
            None => pl.creator == u.username,
        })
    }

    /// Runs the request left by a context menu this frame, then draws the dialog.
    /// Returns the dialog's open animation progress.
    pub(super) fn update_local_playlists(&mut self, ctx: &egui::Context) -> f32 {
        if let Some(request) = take_request(ctx) {
            let track = match request {
                PlaylistRequest::Pick(track) => Some(track),
                PlaylistRequest::New => None,
            };
            self.new_playlist = NewPlaylistDialog {
                open: true,
                picking: track.is_some(),
                name: String::new(),
                track,
                focus_pending: true,
            };
        }

        let visible = self.new_playlist.open && !self.miniplayer_mode;
        let t = crate::ui::spring::overlay_open_spring(ctx, NEW_PLAYLIST_SPRING_KEY, visible);
        if self.miniplayer_mode || !(visible || t > 0.01) {
            return t;
        }
        let lang = self.config.language;
        let (accent, tint) = (self.accent_color, self.dominant_tint);
        let act = if self.new_playlist.picking {
            let Some(track) = self.new_playlist.track.clone() else {
                return t;
            };
            let choices = self.playlist_choices(track.id);
            render_picker(
                ctx,
                &track,
                &choices,
                &mut self.artwork,
                accent,
                tint,
                lang,
                t,
            )
        } else {
            render_dialog(ctx, &mut self.new_playlist, accent, tint, lang, t)
        };
        // Ignore clicks while the closing animation is still running.
        if self.new_playlist.open {
            match act {
                DialogAction::None => {}
                DialogAction::Cancel => self.new_playlist.close(),
                DialogAction::StartCreate => self.new_playlist.picking = false,
                DialogAction::Add(playlist_id) => {
                    if let Some(track) = self.new_playlist.track.clone() {
                        self.add_to_local_playlist(playlist_id, *track);
                    }
                }
                DialogAction::Create => {
                    if let Some(name) = clean_name(&self.new_playlist.name) {
                        let track = self.new_playlist.track.clone().map(|t| *t);
                        self.new_playlist.close();
                        self.create_local_playlist(name, track);
                    }
                }
            }
        }
        t
    }

    fn create_local_playlist(&mut self, name: String, track: Option<Track>) {
        if self.refuse_read_only_playlists() {
            return;
        }
        let id = ensure_unique_imported_playlist_id(
            next_imported_playlist_id(),
            &self.imported_playlist_ids,
            &self.playlists,
        );
        let mut playlist = Playlist {
            id,
            title: name,
            creator: "LumenSCL".to_string(),
            creator_id: None,
            is_album: false,
            artwork_url: None,
            track_count: 0,
            tracks: Vec::new(),
        };
        if let Some(track) = track {
            add_track(&mut playlist, track);
        }
        self.scan_text_script(&playlist.title);
        let title = playlist.title.clone();
        self.playlists.insert(0, playlist);
        self.imported_playlist_ids.insert(id);
        if let Err(e) = self.save_current_imported_playlists() {
            self.playlists.remove(0);
            self.imported_playlist_ids.remove(&id);
            self.toast_playlist_save_failed(&e);
            return;
        }
        let verb = pick_lang(
            self.config.language,
            [
                "Playlist created",
                "Đã tạo playlist",
                "Playlist erstellt",
                "Плейлист создан",
                "Playlist creada",
                "已创建歌单",
            ],
        );
        self.log_notice(NoticeKind::Success, format!("{verb}: {title}"));
    }

    fn add_to_local_playlist(&mut self, playlist_id: u64, track: Track) {
        if !self.is_imported_playlist(playlist_id) {
            self.add_to_soundcloud_playlist(playlist_id, track);
            return;
        }
        if self.refuse_read_only_playlists() {
            return;
        }
        let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) else {
            return;
        };
        let title = pl.title.clone();
        let prev_artwork = pl.artwork_url.clone();
        let lang = self.config.language;
        if !add_track(pl, track) {
            self.toast_already_in_playlist(&title);
            return;
        }
        if let Err(e) = self.save_current_imported_playlists() {
            if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                pl.tracks.pop();
                pl.track_count = pl.tracks.len();
                pl.artwork_url = prev_artwork;
            }
            self.toast_playlist_save_failed(&e);
            return;
        }
        let msg = pick_lang(
            lang,
            [
                "Added to",
                "Đã thêm vào",
                "Hinzugefügt zu",
                "Добавлено в",
                "Añadida a",
                "已添加到",
            ],
        );
        self.log_notice(NoticeKind::Success, format!("{msg}: {title}"));
    }

    /// Keeps the addition on this computer; see [`PlaylistAdditions`].
    fn add_to_soundcloud_playlist(&mut self, playlist_id: u64, track: Track) {
        let Some(idx) = self.playlists.iter().position(|p| p.id == playlist_id) else {
            return;
        };
        let title = self.playlists[idx].title.clone();
        let track_id = track.id;
        if self.playlists[idx].tracks.iter().any(|t| t.id == track_id)
            || !self.playlist_additions.add(playlist_id, track)
        {
            self.toast_already_in_playlist(&title);
            return;
        }
        if let Err(e) = self.playlist_additions.save(&self.cfg_path) {
            self.playlist_additions.remove(playlist_id, track_id);
            self.toast_playlist_save_failed(&e);
            return;
        }
        self.playlist_additions
            .merge_into_all(&mut self.playlists[idx..=idx]);
        if self.sync_playlist_additions(playlist_id, false) {
            return;
        }
        let msg = pick_lang(
            self.config.language,
            [
                "Added in this app. To sync, open Settings → Account",
                "Đã thêm trong app. Muốn đồng bộ, vào Cài đặt → Tài khoản",
                "In der App hinzugefügt. Synchronisieren: Einstellungen → Konto",
                "Добавлено в приложении. Синхронизация: Настройки → Аккаунт",
                "Añadida en la app. Para sincronizar: Ajustes → Cuenta",
                "已在应用内添加。如需同步，请打开 设置 → 账号",
            ],
        );
        self.log_notice(NoticeKind::Info, format!("{msg}: {title}"));
    }

    /// Token that may edit the user's SoundCloud playlists: the direct sign-in, or the secondary
    /// Web token once the user allowed it.
    fn playlist_write_token(&self) -> Option<String> {
        let secondary = self
            .config
            .web_discover_token
            .as_ref()
            .filter(|_| self.config.sync_playlists);
        self.config.oauth_token.as_ref().or(secondary).cloned()
    }

    /// Sends the songs added to one playlist to SoundCloud. Returns `false` when not allowed to.
    fn sync_playlist_additions(&self, playlist_id: u64, background: bool) -> bool {
        let Some(token) = self.playlist_write_token() else {
            return false;
        };
        let track_ids = self.playlist_additions.track_ids(playlist_id);
        let auth_gen = self.auth_session_gen;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            let result = client
                .add_tracks_to_playlist(&token, playlist_id, &track_ids)
                .await;
            let _ = tx.send(AppEvent::PlaylistSynced {
                auth_gen,
                playlist_id,
                track_ids,
                background,
                result,
            });
            wake();
        });
        true
    }

    /// Sends songs that were added while syncing was off or failing.
    pub(super) fn sync_pending_playlist_additions(&self) {
        for pl in self.playlists.iter().filter(|p| self.owns_playlist(p)) {
            if self.playlist_additions.by_playlist.contains_key(&pl.id) {
                self.sync_playlist_additions(pl.id, true);
            }
        }
    }

    pub(super) fn finish_playlist_sync(
        &mut self,
        playlist_id: u64,
        track_ids: &[u64],
        background: bool,
        result: Result<(), PlaylistWriteError>,
    ) {
        let lang = self.config.language;
        let title = self
            .playlists
            .iter()
            .find(|p| p.id == playlist_id)
            .map_or_else(String::new, |p| p.title.clone());
        if let Err(error) = result {
            // Background retries stay quiet: the songs are still in the app.
            if !background {
                let reason = playlist_write_error_text(lang, &error);
                self.log_notice(NoticeKind::Error, reason);
            }
            return;
        }
        for &id in track_ids {
            self.playlist_additions.remove(playlist_id, id);
        }
        if let Err(e) = self.playlist_additions.save(&self.cfg_path) {
            self.toast_playlist_save_failed(&e);
            return;
        }
        let msg = pick_lang(
            lang,
            [
                "Saved to SoundCloud",
                "Đã thêm lên SoundCloud",
                "Auf SoundCloud gespeichert",
                "Сохранено в SoundCloud",
                "Guardada en SoundCloud",
                "已同步到 SoundCloud",
            ],
        );
        self.log_notice(NoticeKind::Success, format!("{msg}: {title}"));
    }

    /// Drops a locally added track after the user removed it from a SoundCloud playlist.
    pub(super) fn forget_playlist_addition(
        &mut self,
        playlist_id: u64,
        track_id: u64,
    ) {
        let Some(track) = self.playlist_additions.remove(playlist_id, track_id) else {
            return;
        };
        if let Err(e) = self.playlist_additions.save(&self.cfg_path) {
            self.playlist_additions.add(playlist_id, track);
            self.toast_playlist_save_failed(&e);
        }
    }

    fn toast_already_in_playlist(&mut self, title: &str) {
        let msg = pick_lang(
            self.config.language,
            [
                "Already in",
                "Bài này đã có trong",
                "Bereits enthalten in",
                "Уже есть в",
                "Ya está en",
                "歌曲已在歌单中",
            ],
        );
        self.log_notice(NoticeKind::Info, format!("{msg}: {title}"));
    }

    /// Never overwrites a playlist file that could not be read at startup.
    fn refuse_read_only_playlists(&mut self) -> bool {
        let read_only = self.imported_playlists_read_only || self.migration_failed_read_only;
        if read_only {
            self.toast_playlist_save_failed("imported_playlists.json is read-only");
        }
        read_only
    }

    fn toast_playlist_save_failed(&mut self, error: &str) {
        let msg = format!(
            "{} ({error})",
            tr(self.config.language).toast_import_save_failed
        );
        self.log_notice(NoticeKind::Error, msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64, art: Option<&str>) -> Track {
        Track {
            id,
            title: format!("Track {id}"),
            artwork_url: art.map(str::to_string),
            ..Track::default()
        }
    }

    fn playlist() -> Playlist {
        Playlist {
            id: next_imported_playlist_id(),
            title: "Mine".to_string(),
            creator: "LumenSCL".to_string(),
            creator_id: None,
            is_album: false,
            artwork_url: None,
            track_count: 0,
            tracks: Vec::new(),
        }
    }

    #[test]
    fn adding_keeps_order_skips_duplicates_and_uses_first_available_cover() {
        let mut pl = playlist();
        assert!(add_track(&mut pl, track(1, None)));
        assert!(add_track(&mut pl, track(2, Some("https://a/2.jpg"))));
        assert!(add_track(&mut pl, track(3, Some("https://a/3.jpg"))));
        assert!(
            !add_track(&mut pl, track(2, None)),
            "duplicate must be refused"
        );
        assert_eq!(
            pl.tracks.iter().map(|t| t.id).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(pl.track_count, 3);
        assert_eq!(pl.artwork_url.as_deref(), Some("https://a/2.jpg"));
    }

    #[test]
    fn names_are_trimmed_limited_and_never_blank() {
        assert_eq!(
            clean_name("  Nhạc chill \n"),
            Some("Nhạc chill".to_string())
        );
        assert_eq!(clean_name(" \t\n "), None);
        let long = clean_name(&"ắ".repeat(500)).expect("name");
        assert_eq!(long.chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn created_playlist_survives_save_and_reload_even_when_empty() {
        let dir = std::env::temp_dir().join(format!("motly_local_pl_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let cfg = dir.join("config.json");
        let empty = playlist();
        let mut filled = playlist();
        add_track(&mut filled, track(7, None));
        crate::api::importer::save_imported_playlists_refs(&cfg, &[&empty, &filled]).expect("save");
        let loaded = crate::api::importer::load_imported_playlists(&cfg).expect("load");
        assert_eq!(loaded.len(), 2);
        assert!(loaded[0].tracks.is_empty());
        assert_eq!(loaded[1].tracks[0].id, 7);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dialog_creates_on_enter_only_with_a_name() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply_theme(&ctx);
        let mut dialog = NewPlaylistDialog {
            open: true,
            focus_pending: true,
            ..NewPlaylistDialog::default()
        };
        let mut frame = |events: Vec<egui::Event>| {
            let mut created = false;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                let act = render_dialog(
                    ctx,
                    &mut dialog,
                    Color32::RED,
                    Color32::BLACK,
                    Language::Vietnamese,
                    1.0,
                );
                created |= matches!(act, DialogAction::Create);
            });
            (created, dialog.name.clone())
        };
        let enter = || egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![]);
        frame(vec![]);
        let (created, name) = frame(vec![egui::Event::Text("Chill".to_string())]);
        assert_eq!(name, "Chill", "the name field must be focused on open");
        assert!(!created);
        assert!(frame(vec![enter()]).0);
    }

    /// Runs frames of `draw`, clicking `at` or the first text starting with `label`.
    fn click(label: &str, at: Option<Pos2>, mut draw: impl FnMut(&egui::Context)) -> egui::Context {
        let ctx = egui::Context::default();
        crate::ui::theme::apply_theme(&ctx);
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| draw(ctx))
        };
        frame(vec![]);
        frame(vec![]);
        let output = frame(vec![]);
        let pos = at
            .or_else(|| {
                output.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().starts_with(label) => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
            })
            .unwrap_or_else(|| panic!("not drawn: {label}"));
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        ctx
    }

    /// Clicks a row of the real dialog and returns what it asks for.
    fn click_picker(label: &str) -> DialogAction {
        let rt = tokio::runtime::Runtime::new().expect("runtime");
        let http = crate::api::test_http_client();
        let mut artwork = ArtworkCache::new(rt.handle().clone(), http, Default::default());
        let choice = |id, name: &str, local, contains_track| Choice {
            id,
            name: name.to_string(),
            artwork_url: None,
            track_count: 3,
            local,
            contains_track,
        };
        let choices = [
            choice(41, "Focus", true, true),
            choice(42, "Gym", false, false),
        ];
        let song = track(9, None);
        let mut result = DialogAction::None;
        click(label, None, |ctx| {
            let (accent, tint) = (Color32::RED, Color32::BLACK);
            let lang = Language::English;
            let act = render_picker(ctx, &song, &choices, &mut artwork, accent, tint, lang, 1.0);
            if !matches!(act, DialogAction::None) {
                result = act;
            }
        });
        result
    }

    #[test]
    fn soundcloud_additions_persist_and_merge_only_into_complete_lists() {
        let dir = std::env::temp_dir().join(format!("motly_pl_add_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let cfg = dir.join("config.json");
        let mut adds = PlaylistAdditions::load(&cfg, false);
        assert!(adds.add(5, track(1, None)));
        assert!(adds.add(5, track(9, None)));
        assert!(!adds.add(5, track(9, None)));
        adds.save(&cfg).expect("save");
        let mut adds = PlaylistAdditions::load(&cfg, false);

        let mut pl = playlist();
        pl.id = 5;
        pl.tracks = vec![track(1, None), track(2, None)];
        pl.track_count = 3;
        let mut list = [pl];
        adds.merge_into_all(&mut list);
        assert_eq!(list[0].tracks.len(), 2, "still waiting for the full list");
        list[0].track_count = 2;
        adds.merge_into_all(&mut list);
        adds.merge_into_all(&mut list);
        let ids: Vec<u64> = list[0].tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, [1, 2, 9]);
        assert_eq!(list[0].track_count, 3);

        assert!(adds.remove(5, 9).is_some());
        assert!(adds.remove(5, 9).is_none());

        std::fs::write(PlaylistAdditions::path(&cfg), "broken").expect("write");
        let broken = PlaylistAdditions::load(&cfg, false);
        assert!(broken.save(&cfg).is_err(), "unreadable file must be kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn button_and_menu_entry_open_the_dialog_for_their_track() {
        let song = track(9, None);
        let at = pos2(400.0, 300.0);
        for icon in [false, true] {
            let ctx = click("Add to playlist", icon.then_some(at), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let lang = Language::English;
                    if icon {
                        let id = Id::new("btn");
                        add_to_playlist_button(ui, at, 28.0, 14.0, id, &song, lang, true);
                    } else {
                        add_to_playlist_menu(ui, &song, lang);
                    }
                });
            });
            match take_request(&ctx) {
                Some(PlaylistRequest::Pick(track)) => assert_eq!(track.id, 9),
                _ => panic!("expected a pick request (icon: {icon})"),
            }
        }
    }

    #[test]
    fn dialog_rows_add_create_or_ignore_playlists_already_holding_the_track() {
        assert!(matches!(click_picker("Gym"), DialogAction::Add(42)));
        assert!(matches!(
            click_picker("New Playlist"),
            DialogAction::StartCreate
        ));
        assert!(matches!(click_picker("Focus"), DialogAction::None));
    }
}

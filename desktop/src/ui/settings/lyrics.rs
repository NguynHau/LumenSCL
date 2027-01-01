// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Settings -> Lyrics tab: Karaoke mode, stepped queue depth / motion style,
//! optional LyricsPlus (KPOE) mirror, and local lyrics disk cache management.

use egui::{vec2, Color32, Ui};

use crate::api::lyrics::{DEFAULT_LYRICSPLUS_MIRROR, GEMINI_KEY_PAGE};
use crate::config::{AppConfig, LyricsStyle};
use crate::i18n::tr;
use crate::ui::settings::primitives::{
    about_kv_row, framed_text_input_opts, pick_lang, section_card, setting_toggle_row,
    settings_button, settings_choice_btn, text_input_save_reset_row,
};
use crate::ui::settings::SettingsAction;
use crate::ui::theme::{regular, semibold, ui_text_muted, ui_text_primary, ui_text_secondary};
use crate::ui::widgets::card_divider;

#[allow(clippy::too_many_arguments)]
pub fn render_lyrics_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    lyricsplus_mirror_input: &mut String,
    gemini_key_input: &mut String,
    lyrics_cache_bytes: u64,
    lyrics_cache_tracks: usize,
    accent: Color32,
) {
    let lang = config.language;
    let s = tr(lang);

    // ── Card 1: Playback Display & Built-in Default Providers ────────────────
    section_card(ui, s.lyrics_settings_title, s.lyrics_settings_sub, |ui| {
        if setting_toggle_row(
            ui,
            "settings_lyrics_karaoke",
            s.lyrics_karaoke_toggle_title,
            s.lyrics_karaoke_toggle_sub,
            &mut config.karaoke_lyrics,
            accent,
        ) {
            action.config_changed = true;
        }

        card_divider(ui);

        ui.add(
            egui::Label::new(
                egui::RichText::new(s.lyrics_style_title)
                    .font(semibold(12.5))
                    .color(ui_text_primary()),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(s.lyrics_style_sub)
                    .font(regular(11.5))
                    .color(ui_text_secondary()),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for style in LyricsStyle::ALL {
                if settings_choice_btn(ui, style.label(lang), config.lyrics_style == style, accent)
                    .clicked()
                {
                    config.lyrics_style = style;
                    action.config_changed = true;
                }
            }
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(config.lyrics_style.description(lang))
                    .font(regular(11.5))
                    .color(ui_text_muted()),
            )
            .wrap(),
        );

        card_divider(ui);

        about_kv_row(
            ui,
            s.lyrics_default_sources_label,
            "LRCLIB v2 (Word & Line Sync) · NetEase (YRC / LRC) · Lyrist · Lyrics.ovh",
            false,
        );
    });

    render_gemini_card(ui, action, config, gemini_key_input, accent);

    // ── Card 2: Optional LyricsPlus (KPOE) Opt-in Source ─────────────────────
    section_card(ui, s.lyricsplus_card_title, s.lyricsplus_card_sub, |ui| {
        if setting_toggle_row(
            ui,
            "settings_enable_lyricsplus",
            s.lyricsplus_toggle_title,
            s.lyricsplus_toggle_sub,
            &mut config.enable_lyricsplus,
            accent,
        ) {
            action.config_changed = true;
            action.lyrics_source_changed = true;
        }

        card_divider(ui);

        ui.add(
            egui::Label::new(
                egui::RichText::new(s.lyricsplus_mirror_label)
                    .font(regular(12.0))
                    .color(ui_text_muted()),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        let (save, reset) = text_input_save_reset_row(
            ui,
            "lyricsplus_mirror_input",
            lyricsplus_mirror_input,
            DEFAULT_LYRICSPLUS_MIRROR,
            s.lyricsplus_save_btn,
            s.lyricsplus_reset_btn,
            160.0,
            380.0,
            accent,
        );
        if save {
            action.save_lyricsplus_mirror = true;
        }
        if reset {
            action.reset_lyricsplus_mirror = true;
        }
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(s.lyricsplus_privacy_note)
                    .font(regular(11.5))
                    .color(ui_text_muted()),
            )
            .wrap(),
        );
    });

    // ── Card 3: Zero-RAM Lyrics Disk Cache ───────────────────────────────────
    section_card(
        ui,
        s.lyrics_cache_card_title,
        s.lyrics_cache_card_sub,
        |ui| {
            let kb = lyrics_cache_bytes as f64 / 1024.0;
            let usage = if kb >= 1024.0 {
                format!("{:.2} MB · {lyrics_cache_tracks} / 128", kb / 1024.0)
            } else {
                format!("{kb:.1} KB · {lyrics_cache_tracks} / 128")
            };
            about_kv_row(ui, s.lyrics_cache_usage_label, &usage, false);
            ui.add_space(10.0);
            if settings_button(ui, s.lyrics_cache_clear_btn, false, accent).clicked() {
                action.clear_lyrics_cache = true;
            }
        },
    );
}

pub const GEMINI_KEY_INPUT_ID: &str = "motly_gemini_key_input";

fn render_gemini_card(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &AppConfig,
    key_input: &mut String,
    accent: Color32,
) {
    let lang = config.language;
    let title = pick_lang(
        lang,
        [
            "AI lyrics (Google Gemini)",
            "Tạo lời bằng AI (Google Gemini)",
            "KI-Songtexte (Google Gemini)",
            "Текст от ИИ (Google Gemini)",
            "Letras con IA (Google Gemini)",
            "AI 歌词（Google Gemini）",
        ],
    );
    let sub = pick_lang(
        lang,
        [
            "Gemini listens to the song and writes lyrics timed word by word. Start it with the button on the lyrics page.",
            "Gemini nghe bài hát rồi chép lời, khớp nhạc theo từng từ. Bấm nút tạo lời ở trang lời bài hát để chạy.",
            "Gemini hört den Song und schreibt den Text Wort für Wort im Takt. Start über die Taste auf der Songtext-Seite.",
            "Gemini слушает песню и записывает текст с точностью до слова. Запуск — кнопкой на странице текста.",
            "Gemini escucha la canción y escribe la letra sincronizada palabra por palabra. Se inicia con el botón de la página de letras.",
            "Gemini 会听歌并逐字同步写出歌词。在歌词页点击按钮开始。",
        ],
    );
    section_card(ui, title, sub, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            if config.gemini_api_key.is_some() {
                let saved = pick_lang(
                    lang,
                    [
                        "API key saved, encrypted on this computer",
                        "Đã lưu khóa API, mã hóa trên máy này",
                        "API-Schlüssel gespeichert, auf diesem Computer verschlüsselt",
                        "Ключ API сохранён и зашифрован на этом компьютере",
                        "Clave API guardada y cifrada en este equipo",
                        "API 密钥已保存并在本机加密",
                    ],
                );
                ui.label(
                    egui::RichText::new(saved)
                        .font(semibold(12.5))
                        .color(ui_text_primary()),
                );
                let remove = pick_lang(
                    lang,
                    [
                        "Remove key",
                        "Xóa khóa",
                        "Schlüssel entfernen",
                        "Удалить ключ",
                        "Quitar clave",
                        "移除密钥",
                    ],
                );
                if settings_button(ui, remove, false, accent).clicked() {
                    action.remove_gemini_key = true;
                }
                return;
            }
            let hint = pick_lang(
                lang,
                [
                    "Paste your Gemini API key",
                    "Dán khóa API Gemini vào đây",
                    "Gemini-API-Schlüssel einfügen",
                    "Вставьте ключ API Gemini",
                    "Pega tu clave API de Gemini",
                    "粘贴 Gemini API 密钥",
                ],
            );
            let save = pick_lang(
                lang,
                [
                    "Save key",
                    "Lưu khóa",
                    "Speichern",
                    "Сохранить",
                    "Guardar",
                    "保存",
                ],
            );
            let get = pick_lang(
                lang,
                [
                    "Get a free key",
                    "Lấy khóa miễn phí",
                    "Kostenlosen Schlüssel holen",
                    "Получить бесплатный ключ",
                    "Obtener clave gratis",
                    "获取免费密钥",
                ],
            );
            let w = (ui.available_width() - 250.0).clamp(160.0, 380.0);
            let edit =
                framed_text_input_opts(ui, GEMINI_KEY_INPUT_ID, key_input, hint, w, true, accent);
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if settings_button(ui, save, true, accent).clicked() || enter {
                action.save_gemini_key = true;
            }
            if settings_button(ui, get, false, accent).clicked() {
                action.open_external_url = Some(GEMINI_KEY_PAGE.to_string());
            }
        });
        ui.add_space(8.0);
        let note = pick_lang(
            lang,
            [
                "Creating lyrics sends the song's audio to Google. On the free plan Google may use it to improve its products. AI can mishear words.",
                "Khi tạo lời, âm thanh của bài hát được gửi tới Google. Với gói miễn phí, Google có thể dùng nó để cải thiện sản phẩm. AI có thể nghe nhầm chữ.",
                "Beim Erstellen wird der Ton des Songs an Google gesendet. Im kostenlosen Tarif darf Google ihn zur Produktverbesserung nutzen. Die KI kann sich verhören.",
                "При создании текста звук песни отправляется в Google. На бесплатном тарифе Google может использовать его для улучшения продуктов. ИИ может ошибаться.",
                "Al crear la letra, el audio de la canción se envía a Google. En el plan gratuito Google puede usarlo para mejorar sus productos. La IA puede equivocarse.",
                "生成歌词时会把歌曲音频发送给 Google。免费方案下 Google 可能将其用于改进产品。AI 可能听错。",
            ],
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(note)
                    .font(regular(11.5))
                    .color(ui_text_muted()),
            )
            .wrap(),
        );
    });
}

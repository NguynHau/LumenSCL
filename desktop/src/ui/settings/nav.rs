// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Row of Settings categories under the page title, drawn like the filters of other pages.

use egui::{vec2, Ui};

use crate::models::SettingsTab;
use crate::ui::widgets::chip_toggle;

#[derive(Clone, Copy)]
pub struct SettingsCategory {
    pub tab: SettingsTab,
    pub label: &'static str,
}

pub fn render_settings_tabs(
    ui: &mut Ui,
    categories: &[SettingsCategory],
    active_tab: SettingsTab,
) -> Option<SettingsTab> {
    let mut selected = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for cat in categories {
            if chip_toggle(ui, cat.label, cat.tab == active_tab).clicked() {
                selected = Some(cat.tab);
            }
        }
    });
    selected
}

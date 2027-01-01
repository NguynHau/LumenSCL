// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Small glass island in the middle of the window that shows the volume while the mouse wheel
//! turns over the player bar. The rest of the app stays as it is and keeps receiving the pointer.

use std::time::{Duration, Instant};

use egui::{pos2, vec2, Align2, Color32, Context, Id, LayerId, Order, Rect};

use crate::ui::glass_gl::{GlassPass, GlassVariant};
use crate::ui::icons::{paint_lucide, LUCIDE_VOLUME, LUCIDE_VOLUME_OFF};
use crate::ui::theme::{bold, text_scale, ui_text_primary, with_alpha};
use crate::ui::widgets::{paint_floating_glass_panel, paint_reading_veil};

/// How long the island stays after the last turn of the wheel.
const HOLD: Duration = Duration::from_millis(950);
const RADIUS: u8 = 22;

#[derive(Default)]
pub(super) struct VolumeIsland {
    last_turn: Option<Instant>,
}

impl VolumeIsland {
    pub(super) fn show(&mut self) {
        self.last_turn = Some(Instant::now());
    }

    /// Time until the island starts to fade, or `None` when it is not held on screen.
    pub(super) fn time_left(&self) -> Option<Duration> {
        HOLD.checked_sub(self.last_turn?.elapsed())
    }

    pub(super) fn paint(&self, ctx: &Context, volume: f32, tint: Color32) {
        let open = self.time_left().is_some();
        let t = crate::ui::spring::overlay_open_spring(ctx, "motly_volume_island_t", open);
        if t > 0.01 {
            paint_island(ctx, volume.clamp(0.0, 1.0), tint, t);
        }
    }
}

fn paint_island(ctx: &Context, volume: f32, tint: Color32, t: f32) {
    let screen = ctx.content_rect();
    let layer = LayerId::new(Order::Foreground, Id::new("motly_volume_island"));
    let painter = ctx.layer_painter(layer).with_clip_rect(screen);
    let scale = text_scale();
    let size = vec2(
        (320.0 * scale).min(screen.width() - 32.0),
        (64.0 * scale).max(64.0),
    );
    let rect = Rect::from_center_size(screen.center(), size);
    paint_floating_glass_panel(
        &painter,
        rect,
        RADIUS,
        232,
        tint,
        true,
        GlassVariant::RegularPanel,
        GlassPass::Foreground,
        t,
    );
    paint_reading_veil(&painter, rect, RADIUS, t);

    let ink = |alpha: f32| with_alpha(ui_text_primary(), alpha * t);
    let y = rect.center().y;
    let icon = if volume > 0.0 {
        LUCIDE_VOLUME
    } else {
        LUCIDE_VOLUME_OFF
    };
    let icon_at = pos2(rect.left() + 32.0, y);
    paint_lucide(ctx, &painter, icon, icon_at, 22.0, ink(1.0));
    painter.text(
        pos2(rect.right() - 22.0, y),
        Align2::RIGHT_CENTER,
        format!("{:.0}%", volume * 100.0),
        bold(17.0),
        ink(1.0),
    );
    // Same track and knob as `setting_slider`.
    let track = Rect::from_min_max(
        pos2(rect.left() + 58.0, y - 2.0),
        pos2(rect.right() - 30.0 - 46.0 * scale, y + 2.0),
    );
    let knob = pos2(egui::lerp(track.x_range(), volume), y);
    painter.rect_filled(track, 2.0, ink(0.16));
    painter.rect_filled(
        Rect::from_min_max(track.min, pos2(knob.x, track.bottom())),
        2.0,
        ink(0.72),
    );
    painter.circle_filled(
        knob + vec2(0.0, 1.0),
        8.5,
        Color32::from_black_alpha((70.0 * t) as u8),
    );
    painter.circle_filled(knob, 7.5, with_alpha(Color32::WHITE, t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_is_held_only_after_a_turn_of_the_wheel() {
        let mut island = VolumeIsland::default();
        assert!(island.time_left().is_none());
        island.show();
        assert!(island.time_left().is_some());
        island.last_turn = Instant::now().checked_sub(HOLD * 2);
        assert!(island.time_left().is_none());
    }
}

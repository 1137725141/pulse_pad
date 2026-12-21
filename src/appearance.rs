//! Apply appearance preferences without restarting any collector or changing pages.
use crate::renderer::luminance;
use crate::{App, Config, Session, Theme, ThemeMode};
use slint::{Color, ComponentHandle};

fn rgb(input: &str) -> Option<u32> {
    let text = input.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

pub fn hex(input: &str) -> Option<String> {
    rgb(input).map(|value| format!("#{value:06X}"))
}

// Custom accents double as small labels and solid button backgrounds. Keep
// the saved RGB untouched and adjust only the displayed shade on palette changes.
pub fn readable_tint(input: &str, light: bool, contrast: bool) -> Color {
    let Some(rgb) = rgb(input) else {
        return Color::default();
    };
    let raw = Color::from_argb_encoded(0xff00_0000 | rgb);
    let limit = match (light, contrast) {
        (true, false) => 0.11,
        (true, true) => 0.055,
        (false, false) => 0.42,
        (false, true) => 0.64,
    };
    let readable = |c| {
        if light {
            luminance(c) <= limit
        } else {
            luminance(c) >= limit
        }
    };
    if readable(raw) {
        return raw;
    }
    let end = if light { 0 } else { 255 };
    let anchor = Color::from_rgb_u8(end, end, end);
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..8 {
        let mid = (lo + hi) / 2.;
        if readable(anchor.mix(&raw, mid)) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    anchor.mix(&raw, hi)
}

pub fn apply(ui: &App, cfg: &Config, system_light: bool) -> bool {
    let theme = ui.global::<Theme>();
    let light = match cfg.theme {
        ThemeMode::Dark => false,
        ThemeMode::Light => true,
        ThemeMode::System => system_light,
    };
    let repaint = light != theme.get_light() || cfg.high_contrast != theme.get_high_contrast();
    theme.set_mode(cfg.theme);
    theme.set_custom_hex(cfg.custom_accent.as_str().into());
    theme.set_tint(cfg.accent);
    theme.set_high_contrast(cfg.high_contrast);
    theme.set_auto_fade(cfg.auto_fade);
    theme.invoke_apply(light);
    theme.set_panel_opacity(cfg.opacity(light) as f32);
    repaint
}

impl Session {
    pub(super) fn update_appearance(&self, ui: &App) {
        if !apply(ui, &self.cfg.borrow(), self.system_light.get())
            || self.view_paused.get()
            || !ui.window().is_visible()
            || ui.get_settings()
            || ui.get_pad()
            || ui.get_mini()
        {
            return;
        }
        // The plots are premultiplied bitmaps. Recolour the visible ones
        // immediately from their retained history, even when a host is offline.
        if ui.get_vps() {
            self.repaint_remote(ui);
        } else {
            self.monitor.borrow_mut().render(ui, &self.cfg.borrow());
            self.render_watches(ui);
            self.render_cards(ui);
        }
    }

    pub(super) fn repaint_remote(&self, ui: &App) {
        if let Some(i) = self.selected.get().checked_sub(1) {
            if let Some(m) = self.hosts.borrow_mut()[i].monitor.as_mut() {
                // Remote cards always use all four slots and the host's interface.
                m.render(ui, &Config::default());
            }
            self.render_cards(ui);
        }
        self.render_trend(ui, true);
    }
}

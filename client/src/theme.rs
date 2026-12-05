use aero::geom::Color;

pub mod hue {
    pub const PURPLE: f32 = 255.0;
    pub const BLUE: f32 = 200.0;
    pub const GREEN: f32 = 125.0;
    pub const PINK: f32 = 333.0;
    pub const ORANGE: f32 = 45.0;
}

// HSL to RGB, `h` in degrees, `s` and `l` in `0..=1`. `const` so the palette
// below is computed at compile time.
const fn hsl(h: f32, s: f32, l: f32) -> Color {
    const fn abs(v: f32) -> f32 {
        if v < 0.0 {
            -v
        } else {
            v
        }
    }

    let mut h = h;
    while h < 0.0 {
        h += 360.0;
    }
    while h >= 360.0 {
        h -= 360.0;
    }
    let c = (1.0 - abs(2.0 * l - 1.0)) * s;
    let hp = h / 60.0;
    let mut hp_mod2 = hp;
    while hp_mod2 >= 2.0 {
        hp_mod2 -= 2.0;
    }
    let x = c * (1.0 - abs(hp_mod2 - 1.0));
    let (r, g, b) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c / 2.0;
    Color::srgb(r + m, g + m, b + m)
}

/// The colour `t` of the way from `a` to `b`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::srgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub surface_alt: Color,
    pub surface: Color,
    pub disabled: Color,
    pub raised: Color,
    pub raised_hover: Color,
    pub divider: Color,
    pub border: Color,
    pub accent: Color,
    pub title: Color,
    pub avatar: Color,
    pub avatar_hover: Color,
    pub banner: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_muted: Color,
    pub text_disabled: Color,
    pub scrim_strong: Color,
}

impl Palette {
    pub const fn new(hue: f32) -> Self {
        Self {
            background: hsl(hue, 0.10, 0.08),
            surface_alt: hsl(hue, 0.10, 0.11),
            surface: hsl(hue, 0.10, 0.15),
            disabled: hsl(hue, 0.08, 0.13),
            raised: hsl(hue, 0.12, 0.22),
            raised_hover: hsl(hue, 0.15, 0.30),
            divider: hsl(hue, 0.15, 0.24),
            border: hsl(hue, 0.20, 0.38),
            accent: hsl(hue, 1.0, 0.70),
            title: hsl(hue, 0.90, 0.85),
            avatar: hsl(hue, 0.35, 0.30),
            avatar_hover: hsl(hue, 0.40, 0.40),
            banner: hsl(hue, 0.35, 0.14).with_alpha(0.96),
            text: hsl(hue, 0.30, 0.95),
            text_dim: hsl(hue, 0.25, 0.75),
            text_muted: hsl(hue, 0.10, 0.55),
            text_disabled: hsl(hue, 0.08, 0.38),
            scrim_strong: hsl(hue, 0.30, 0.03).with_alpha(0.88),
        }
    }
}

pub const GOLD: Color = Color::srgb(1.0, 0.8, 0.13);
pub const DANGER: Color = Color::srgb(0.95, 0.42, 0.42);
pub const WARNING: Color = Color::srgb(0.95, 0.62, 0.22);
pub const WARNING_TEXT: Color = Color::srgb(1.0, 0.85, 0.6);
pub const WARNING_BANNER: Color = Color::srgba(0.35, 0.18, 0.05, 0.96);
pub const LINK: Color = Color::srgb(0.6, 0.8, 1.0);

pub const RADIUS: f32 = 8.0;

/// The colors of the new look, from the Rouillo UI kit, for the screens already in it.
pub mod paper {
    use aero::geom::Color;

    const fn channel(rgb: u32, shift: u32) -> f32 {
        ((rgb >> shift) & 0xff) as f32 / 255.0
    }

    const fn hex(rgb: u32) -> Color {
        Color::srgb(channel(rgb, 16), channel(rgb, 8), channel(rgb, 0))
    }

    pub const CANVAS: Color = hex(0xe3e6ee);
    /// The grid over the canvas.
    pub const CANVAS_LINE: Color = hex(0xd1d5e0);
    /// The tilted sheet of each screen, and panels.
    pub const PAPER: Color = hex(0xffffff);
    /// The edges of green boxes, and their light fill.
    pub const GREEN_LIGHT: Color = hex(0x8fdc7d);
    /// The very pale ground of green panels.
    pub const GREEN_WASH: Color = hex(0xdff3d6);
    /// The back button.
    pub const BLUE_LIGHT: Color = hex(0x8fb0ff);
    /// A tab at rest, an empty gauge segment, a disabled button.
    pub const PAPER_2: Color = hex(0xf2f3f8);
    pub const INK: Color = hex(0x22213a);
    pub const INK_2: Color = hex(0x4b4c66);
    pub const INK_3: Color = hex(0x5a5c78);
    /// The selection, and it alone.
    pub const ACCENT: Color = hex(0xffd21f);
    pub const SUCCESS: Color = hex(0x187a34);
    pub const DANGER: Color = hex(0xb81f34);

    /// A section's color, with the darker one its text is outlined in and its tiles are edged with.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Hue {
        pub base: Color,
        pub shade: Color,
    }

    pub const GREEN: Hue = Hue { base: hex(0x35b23a), shade: hex(0x1c6b21) };
    pub const YELLOW: Hue = Hue { base: hex(0xf2b70f), shade: hex(0x8a6200) };
    pub const BLUE: Hue = Hue { base: hex(0x3a6ee0), shade: hex(0x1b3a8a) };
    pub const PURPLE: Hue = Hue { base: hex(0x8d4fd6), shade: hex(0x4f2489) };
    pub const RED: Hue = Hue { base: hex(0xe23a4e), shade: hex(0x8c1426) };
}

pub mod bar {
    use aero::geom::Color;

    pub const GREEN: Color = Color::srgb(0.53, 0.72, 0.05);
    pub const BLUE: Color = Color::srgb(0.2, 0.55, 0.85);
    pub const YELLOW: Color = Color::srgb(0.95, 0.66, 0.05);
    pub const RED: Color = Color::srgb(0.74, 0.14, 0.2);
}

/// The teams a lobby offers, from team 1. Above them, a team is one player.
const TEAMS: [(&str, Color); 4] =
    [("Rouge", bar::RED), ("Bleu", bar::BLUE), ("Vert", bar::GREEN), ("Jaune", bar::YELLOW)];

pub fn team(team: u8) -> Option<(&'static str, Color)> {
    TEAMS.get(usize::from(team).checked_sub(1)?).copied()
}

pub mod size {
    pub const SMALL: f32 = 15.0;
    pub const BODY: f32 = 18.0;
    pub const LABEL: f32 = 20.0;
    pub const EMPHASIS: f32 = 24.0;
    pub const HEADING: f32 = 30.0;
    pub const TITLE: f32 = 48.0;
}

pub mod game {
    use aero::geom::Color;
    use shared::PuyoType;

    pub const WELL_LANE: Color = Color::srgba(1.0, 1.0, 1.0, 0.018);
    pub const WELL_DOT: Color = Color::srgba(0.6, 0.6, 1.0, 0.14);
    pub const DEATH_CROSS: Color = Color::srgb(1.0, 0.3, 0.5);
    pub const GARBAGE_INK: Color = Color::srgb(0.3, 0.32, 0.42);
    pub const STAR: Color = Color::srgb(1.0, 0.78, 0.2);
    pub const MOON: Color = Color::srgb(0.95, 0.9, 0.6);
    #[cfg(debug_assertions)]
    pub const DEBUG_NET: Color = Color::srgb(1.0, 0.0, 1.0);
    #[cfg(debug_assertions)]
    pub const DEBUG_BOARDS: Color = Color::srgb(0.0, 1.0, 1.0);

    pub const fn puyo(puyo_type: PuyoType) -> Color {
        match puyo_type {
            PuyoType::Red => Color::srgb(0.94, 0.27, 0.33),
            PuyoType::Blue => Color::srgb(0.27, 0.56, 0.98),
            PuyoType::Yellow => Color::srgb(1.0, 0.8, 0.2),
            PuyoType::Green => Color::srgb(0.3, 0.82, 0.42),
            PuyoType::Purple => Color::srgb(0.68, 0.42, 0.95),
            PuyoType::Garbage => Color::srgb(0.8, 0.82, 0.9),
        }
    }

    pub const fn nuisance(points: u32) -> Color {
        match points {
            0..=12 => Color::srgb(0.3, 0.9, 0.3),
            13..=30 => Color::srgb(1.0, 0.8, 0.1),
            31..=60 => Color::srgb(1.0, 0.5, 0.0),
            _ => Color::srgb(1.0, 0.15, 0.15),
        }
    }

    pub const fn chain(count: u32) -> Color {
        match count {
            0 | 1 => Color::srgb(0.4, 1.0, 0.4),
            2 => Color::srgb(0.4, 0.8, 1.0),
            3 => Color::srgb(1.0, 0.9, 0.2),
            4 => Color::srgb(1.0, 0.5, 0.1),
            _ => Color::srgb(1.0, 0.2, 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Color, b: Color) -> bool {
        [a.r - b.r, a.g - b.g, a.b - b.b].iter().all(|d| d.abs() < 1e-3)
    }

    #[test]
    fn hsl_matches_known_colours() {
        assert!(close(hsl(0.0, 1.0, 0.5), Color::srgb(1.0, 0.0, 0.0)));
        assert!(close(hsl(120.0, 1.0, 0.5), Color::srgb(0.0, 1.0, 0.0)));
        assert!(close(hsl(240.0, 1.0, 0.5), Color::srgb(0.0, 0.0, 1.0)));
        assert!(close(hsl(300.0, 1.0, 0.25), Color::srgb(0.5, 0.0, 0.5)));
        assert!(close(hsl(42.0, 0.0, 0.3), Color::srgb(0.3, 0.3, 0.3)));
    }

    #[test]
    fn hues_wrap_around() {
        assert!(close(hsl(-60.0, 1.0, 0.5), hsl(300.0, 1.0, 0.5)));
        assert!(close(hsl(420.0, 1.0, 0.5), hsl(60.0, 1.0, 0.5)));
    }

    #[test]
    fn surfaces_get_lighter_in_order_in_every_section() {
        let luma = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        for h in [hue::PURPLE, hue::BLUE, hue::GREEN, hue::PINK, hue::ORANGE] {
            let p = Palette::new(h);
            let order = [p.background, p.surface_alt, p.surface, p.raised, p.raised_hover, p.border];
            assert!(order.windows(2).all(|w| luma(w[0]) < luma(w[1])), "hue {h}");
        }
    }
}

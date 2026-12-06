use aero::draw::Draw;
use aero::geom::{Color, Rect as Area};
use aero::math::{vec2, Affine2, Vec2};
use aero::text::Fonts;
use aero::theme::{Content, MenuItemLook, Painter, StepperLook, Theme, Visual};

use super::button::paint_icon;
use super::{faces, Face, Icon, Rect, Typeset};
use crate::theme::{self, paper, Palette};

const HOVER_GROW: f32 = 0.03;
const PRESS_SHRINK: f32 = 0.04;
const SHADOW_LAYERS: u8 = 4;
const SHADOW_ALPHA: f32 = 0.07;
const SHEEN_ALPHA: f32 = 0.05;
const BORDER_WIDTH: f32 = 1.5;
const TEXT_HEIGHT: f32 = 0.52;
const TEXT_MIN: f32 = 12.0;
const TEXT_PADDING: f32 = 24.0;
const UNDERLINE: f32 = 3.0;
const FIELD_BORDER: f32 = 2.0;
/// The room kept between a stepper's value and its buttons.
const VALUE_PADDING: f32 = 12.0;
/// How far a stepper's focus ring stands out of it.
const RING_GAP: f32 = 4.0;
/// A menu entry's height and text size, and its least width, in the kit's units.
const MENU_ROW: f32 = 40.0;
const MENU_TEXT: f32 = 18.0;
const MENU_WIDTH: f32 = 180.0;

/// How the game's widgets look: raised buttons that grow under the pointer, underlined tabs, links, in the colors of
/// the screen shown.
#[derive(Clone)]
pub struct Look {
    pub palette: Palette,
    /// The kit's scale on the paper screens, which menus follow: Aero draws them in the window's units.
    pub zoom: f32,
}

impl Look {
    /// `text` centred on `center`.
    fn write(&self, p: &mut Painter<'_>, (face, text, size): (Face, &str, f32), center: Vec2, color: Color) {
        let layout = p.fonts.layout_kept(text, &faces().style(face, size));
        p.draw.text_colored(p.fonts, &layout, center - layout.size() * 0.5, color);
    }

    /// Runs `paint` in the kit's units from `area`'s top left corner, giving it `area`'s size in them.
    fn in_kit(&self, p: &mut Painter<'_>, area: Area, paint: impl FnOnce(&mut Painter<'_>, Vec2)) {
        p.draw.push_transform(Affine2::from_scale_angle_translation(Vec2::splat(self.zoom), 0.0, area.min));
        paint(p, area.size() / self.zoom);
        p.draw.pop_transform();
    }
}

impl Theme for Look {
    fn menu(&self, p: &mut Painter<'_>, area: Area) {
        self.in_kit(p, area, |p, size| super::paper::panel(p.draw, Rect::new(0.0, 0.0, size.x, size.y)));
    }

    fn menu_item(&self, p: &mut Painter<'_>, area: Area, item: MenuItemLook<'_>, visual: Visual) {
        self.in_kit(p, area, |p, size| {
            if visual.hover > 0.0 {
                // A disabled entry takes the focus from the arrows, as in any menu, but stays grey.
                let fill = if visual.enabled { paper::ACCENT } else { paper::INK.with_alpha(0.08) };
                let fill = fill.with_alpha(fill.a * visual.hover);
                p.draw.rect(Rect::new(0.0, 1.0, size.x, size.y - 2.0)).color(fill);
            }
            let ink = if visual.enabled { paper::INK } else { paper::INK_3 };
            p.fonts.write(p.draw, Face::Text, item.label).left(14.0, size.y / 2.0).size(MENU_TEXT).color(ink);
        });
    }

    fn menu_item_size(&self, fonts: &mut Fonts, item: MenuItemLook<'_>) -> Vec2 {
        let width = fonts.width(Face::Text, item.label, MENU_TEXT) + 28.0;
        vec2(width.max(MENU_WIDTH), MENU_ROW) * self.zoom
    }

    fn button(&self, p: &mut Painter<'_>, area: Area, content: Content<'_>, visual: Visual) {
        let pal = &self.palette;
        let b = Rect::new(area.min.x, area.min.y, area.size().x, area.size().y);
        let center = area.center();
        let scale = 1.0 + HOVER_GROW * visual.hover - PRESS_SHRINK * visual.press;
        p.draw.push_transform(
            Affine2::from_translation(center)
                * Affine2::from_scale(Vec2::splat(scale))
                * Affine2::from_translation(-center),
        );

        if visual.enabled {
            let lift = 1.0 + visual.hover - visual.press;
            for i in 1..=SHADOW_LAYERS {
                let spread = f32::from(i);
                let shadow = Rect::new(
                    b.x() - spread,
                    b.y() - spread + spread * lift,
                    b.w() + 2.0 * spread,
                    b.h() + 2.0 * spread,
                );
                p.draw.rect(shadow).radius(theme::RADIUS + spread).color(Color::BLACK.with_alpha(SHADOW_ALPHA));
            }
        }

        let (fill, border, ink) = if visual.enabled {
            let fill = theme::mix(pal.raised, pal.raised_hover, visual.hover);
            (fill, theme::mix(pal.border, pal.accent, visual.hover), pal.text)
        } else {
            (pal.disabled, pal.divider, pal.text_disabled)
        };
        p.draw.rect(b).radius(theme::RADIUS).color(fill);
        p.draw
            .rect(Rect::new(b.x(), b.y(), b.w(), b.h() / 2.0))
            .radii([theme::RADIUS, theme::RADIUS, 0.0, 0.0])
            .color(Color::WHITE.with_alpha(SHEEN_ALPHA + SHEEN_ALPHA * visual.hover));
        if visual.flash > 0.0 {
            p.draw.rect(b).radius(theme::RADIUS).color(Color::WHITE.with_alpha(0.25 * visual.flash));
        }
        p.draw.rect(b).radius(theme::RADIUS).stroke(border, BORDER_WIDTH);

        match content {
            Content::Text(text) => {
                // As tall as the button allows, narrowed only if it would overflow.
                let tall = b.h() * TEXT_HEIGHT;
                let width = p.fonts.layout_kept(text, &faces().style(Face::Display, tall)).size().x;
                let room = b.w() - TEXT_PADDING;
                let size = if width > room { tall * room / width } else { tall }.max(TEXT_MIN);
                self.write(p, (Face::Display, text, size), center, ink);
            }
            Content::Paint(paint) => paint(p.draw, area, ink),
            // Aero may add kinds of content: they show nothing here until drawn.
            _ => {}
        }

        p.draw.pop_transform();
    }

    /// Its label, and an underline that grows from the centre on hover and spans the whole tab once selected.
    fn tab(&self, p: &mut Painter<'_>, area: Area, text: &str, selected: bool, visual: Visual) {
        let pal = &self.palette;
        let (cx, bottom) = (area.center().x, area.max.y);
        let reach = if selected { 1.0 } else { 0.35 * visual.hover };
        if reach > 0.0 {
            let w = area.size().x * reach;
            p.draw
                .rect(Rect::new(cx - w / 2.0, bottom - UNDERLINE, w, UNDERLINE))
                .radius(UNDERLINE / 2.0)
                .color(pal.accent);
        }
        let color = if selected { pal.text } else { theme::mix(pal.text_muted, pal.text, visual.hover) };
        let center = vec2(cx, area.center().y - UNDERLINE);
        self.write(p, (Face::Display, text, theme::size::HEADING), center, color);
    }

    /// A raised button with a minus or a plus at each end, and the value in gold between them, narrowed to fit. Greyed
    /// out, only the value shows: there is nothing to step. The focus, from the keyboard or a gamepad, rings it all.
    fn stepper(&self, p: &mut Painter<'_>, area: Area, look: StepperLook<'_>, visual: Visual) {
        let [less, more] = self.stepper_buttons(area);
        if visual.enabled {
            for (button, icon, button_visual) in [(less, Icon::Minus, look.decrease), (more, Icon::Plus, look.increase)]
            {
                let paint = |draw: &mut Draw, at: Area, color: Color| {
                    let center = at.center();
                    paint_icon(draw, icon, (center.x, center.y), at.size().min_element(), color);
                };
                self.button(p, button, Content::Paint(&paint), button_visual);
            }
        }
        let room = more.min.x - less.max.x - VALUE_PADDING;
        let full = theme::size::EMPHASIS;
        let width = p.fonts.layout_kept(look.text, &faces().style(Face::Display, full)).size().x;
        let size = if width > room { full * room / width } else { full };
        let center = vec2((less.max.x + more.min.x) / 2.0, area.center().y);
        self.write(p, (Face::Display, look.text, size), center, theme::GOLD);
        if visual.focused {
            let ring = Area { min: area.min - RING_GAP, max: area.max + RING_GAP };
            p.draw.rect(ring).radius(theme::RADIUS + RING_GAP).stroke(self.palette.accent, FIELD_BORDER);
        }
    }

    /// A text field's frame: the surface, outlined in the accent while it has the keyboard.
    fn field(&self, p: &mut Painter<'_>, area: Area, focused: bool) {
        let pal = &self.palette;
        let border = if focused { pal.accent } else { pal.border };
        p.draw.rect(area).radius(theme::RADIUS).color(pal.surface);
        p.draw.rect(area).radius(theme::RADIUS).stroke(border, FIELD_BORDER);
    }

    /// The link colour and an underline when hovered; plain text when disabled.
    fn link(&self, p: &mut Painter<'_>, area: Area, text: &str, visual: Visual) {
        let center = area.center();
        let color = theme::mix(self.palette.text, theme::LINK, visual.hover);
        self.write(p, (Face::Text, text, theme::size::BODY), center, color);
        if visual.hover > 0.01 {
            let w = area.size().x * 0.6 * visual.hover;
            p.draw
                .rect(Rect::new(center.x - w / 2.0, center.y + 12.0, w, 1.5))
                .color(theme::LINK.with_alpha(visual.hover));
        }
    }
}

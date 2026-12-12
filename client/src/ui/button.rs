use aero::draw::Draw;
use aero::geom::Color;
use aero::math::vec2;

use super::Rect;

const ICON_LENGTH: f32 = 0.36;
const ICON_THICKNESS: f32 = 0.09;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Minus,
    Plus,
    First,
    Previous,
    Next,
    Last,
    Play,
    Pause,
    Star,
    StarOutline,
}

pub(super) fn paint_icon(draw: &mut Draw, icon: Icon, (cx, cy): (f32, f32), size: f32, color: Color) {
    let (long, thick) = (size * ICON_LENGTH, size * ICON_THICKNESS);
    let bar = |draw: &mut Draw, x: f32, w: f32, h: f32| {
        draw.rect(Rect::new(x - w / 2.0, cy - h / 2.0, w, h)).radius(thick / 2.0).color(color);
    };
    let half = long / 2.0;
    // Pointing along `(dx, dy)`, a unit step on one axis.
    let chevron = |draw: &mut Draw, (x, y): (f32, f32), (dx, dy): (f32, f32)| {
        let (tx, ty) = (dx * half / 2.0, dy * half / 2.0);
        let (ax, ay) = (-dy * half, dx * half);
        let points = [vec2(x - tx - ax, y - ty - ay), vec2(x + tx, y + ty), vec2(x - tx + ax, y - ty + ay)];
        draw.path(|p| {
            p.move_to(points[0]).line_to(points[1]).line_to(points[2]);
        })
        .stroke(color, thick);
    };
    match icon {
        Icon::Minus => bar(draw, cx, long, thick),
        Icon::Plus => {
            bar(draw, cx, long, thick);
            bar(draw, cx, thick, long);
        }
        Icon::Previous | Icon::Next | Icon::First | Icon::Last => {
            let dir = if matches!(icon, Icon::Next | Icon::Last) { 1.0 } else { -1.0 };
            let edge = matches!(icon, Icon::First | Icon::Last);
            let tip = dir * half / 2.0;
            let to_bar = if edge { tip + 2.0 * thick * dir } else { 0.0 };
            let x = if edge { cx - (to_bar - tip) / 2.0 } else { cx };
            chevron(draw, (x, cy), (dir, 0.0));
            if edge {
                bar(draw, x + to_bar, thick, long);
            }
        }
        Icon::Play => {
            let left = cx - half * 0.7;
            draw.triangle(vec2(left, cy - half), vec2(left, cy + half), vec2(cx + half, cy)).color(color);
        }
        Icon::Pause => {
            bar(draw, cx - half * 0.45, thick * 1.4, long);
            bar(draw, cx + half * 0.45, thick * 1.4, long);
        }
        Icon::Star | Icon::StarOutline => {
            let star = draw.star(vec2(cx, cy), 5, half * 0.55, half * 1.2);
            if icon == Icon::StarOutline {
                star.stroke_with(color, super::pointed(thick * 0.7));
            } else {
                star.color(color);
            }
        }
    }
}

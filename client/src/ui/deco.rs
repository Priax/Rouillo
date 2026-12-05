use aero::draw::Draw;
use aero::geom::Color;

use super::Rect;

/// Draws a band across the top of the screen in `fill`, with a `line` along its foot. Its text is the caller's.
pub fn banner(draw: &mut Draw, rect: Rect, fill: Color, line: Color) {
    draw.rect(rect).color(fill);
    draw.rect(Rect::new(rect.x(), rect.bottom() - 2.0, rect.w(), 2.0)).color(line);
}

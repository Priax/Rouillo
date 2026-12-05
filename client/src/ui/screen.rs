use std::ops::{Deref, DerefMut};

use aero::math::{vec2, Affine2};

use super::Stage;

/// How far a new screen slides in from, rightwards.
const SLIDE: f32 = 40.0;

impl Stage {
    /// The screen's content over a backdrop already drawn: it fades and slides in while a transition runs.
    pub(super) fn content<'a, 'u>(&self, ui: &'a mut aero::ui::Ui<'u>) -> ScreenCanvas<'a, 'u> {
        let t = self.transition();
        ui.draw.push_alpha(t);
        ui.draw.push_transform(Affine2::from_translation(vec2((1.0 - t) * SLIDE, 0.0)));
        ScreenCanvas(ui)
    }
}

/// The frame while a screen draws on it, as the transition fades and slides it.
pub struct ScreenCanvas<'a, 'u>(&'a mut aero::ui::Ui<'u>);

impl<'u> Deref for ScreenCanvas<'_, 'u> {
    type Target = aero::ui::Ui<'u>;

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl DerefMut for ScreenCanvas<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0
    }
}

impl Drop for ScreenCanvas<'_, '_> {
    fn drop(&mut self) {
        self.0.draw.pop_transform();
        self.0.draw.pop_alpha();
    }
}

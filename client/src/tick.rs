use aero::input::{Input, KeyCode};

/// What a frame brings the screens.
#[derive(Clone, Copy)]
pub struct Tick<'a> {
    pub input: &'a Input,
    /// Seconds since the previous frame.
    pub dt: f32,
    back: bool,
    /// A text field has the keyboard: the keys type, they are no shortcuts.
    typing: bool,
    repeated: Option<KeyCode>,
}

impl<'a> Tick<'a> {
    /// `back` is a step back asked elsewhere than by Escape: a gamepad, the browser.
    /// `repeated` is the arrow key that went down or repeats this frame, from [`KeyRepeat::update`].
    pub fn new(input: &'a Input, dt: f32, (back, typing): (bool, bool), repeated: Option<KeyCode>) -> Self {
        let back = back || input.was_pressed(KeyCode::Escape);
        Self { input, dt, back, typing, repeated }
    }

    /// Whether `key` went down this frame, unless a text field took it.
    pub fn pressed(&self, key: KeyCode) -> bool {
        !self.typing && self.input.was_pressed(key)
    }

    /// Returns `true` if `key` went down this frame or repeats while held, faster the longer it is held.
    pub fn stepped(&self, key: KeyCode) -> bool {
        !self.typing && self.repeated == Some(key)
    }

    /// Ignores this frame's keys, which an earlier screen already used.
    pub const fn without_keys(mut self) -> Self {
        self.back = false;
        self.typing = true;
        self
    }

    pub const fn typing(&self) -> bool {
        self.typing
    }

    /// Escape, or what stands for it.
    pub const fn back(&self) -> bool {
        self.back
    }
}

const REPEATED: [KeyCode; 4] = [KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::ArrowUp, KeyCode::ArrowDown];
const FIRST_REPEAT: f32 = 0.4;
const FIRST_GAP: f32 = 0.12;
const MIN_GAP: f32 = 0.02;

/// The arrow key held down, and when it next repeats.
#[derive(Default)]
pub struct KeyRepeat {
    held: Option<Held>,
}

struct Held {
    key: KeyCode,
    time: f32,
    next: f32,
    gap: f32,
}

impl KeyRepeat {
    /// Returns the arrow key that went down this frame, or the one held if it repeats now.
    pub fn update(&mut self, input: &Input, dt: f32) -> Option<KeyCode> {
        if let Some(key) = REPEATED.into_iter().find(|&k| input.was_pressed(k)) {
            self.held = Some(Held { key, time: 0.0, next: FIRST_REPEAT, gap: FIRST_GAP });
            return Some(key);
        }
        let Some(held) = self.held.as_mut().filter(|h| input.is_down(h.key)) else {
            self.held = None;
            return None;
        };
        held.time += dt;
        if held.time < held.next {
            return None;
        }
        held.next = held.time + held.gap;
        held.gap = (held.gap * 0.85).max(MIN_GAP);
        Some(held.key)
    }
}

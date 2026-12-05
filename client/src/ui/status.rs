use aero::geom::Color;

use crate::theme;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Empty,
    Info(String),
    Success(String),
    Error(String),
}

impl Status {
    pub fn info(msg: impl Into<String>) -> Self {
        Self::Info(msg.into())
    }

    pub fn success(msg: impl Into<String>) -> Self {
        Self::Success(msg.into())
    }

    pub fn error(msg: impl Into<String>) -> Self {
        Self::Error(msg.into())
    }

    pub fn clear(&mut self) {
        *self = Self::Empty;
    }

    /// Returns the message and its color on paper, if there is one.
    pub fn shown_on_paper(&self) -> Option<(&str, Color)> {
        match self {
            Self::Empty => None,
            Self::Info(m) => Some((m, theme::paper::INK_2)),
            Self::Success(m) => Some((m, theme::paper::SUCCESS)),
            Self::Error(m) => Some((m, theme::paper::DANGER)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_message_decides_its_colour() {
        assert_eq!(Status::Empty.shown_on_paper(), None);
        let colour = |s: Status| s.shown_on_paper().map(|(_, c)| c);
        assert_eq!(colour(Status::error("Erreur réseau")), Some(theme::paper::DANGER));
        assert_eq!(colour(Status::success("Demande envoyée !")), Some(theme::paper::SUCCESS));
        assert_eq!(colour(Status::info("Erreur n'est qu'un mot ici")), Some(theme::paper::INK_2));
    }
}

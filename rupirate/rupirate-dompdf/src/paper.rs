//! Paper sizes and orientations, in millimetres.
//!
//! Dimensions are the ISO / North-American standards: A4 is 210 × 297 mm,
//! US Letter is 215.9 × 279.4 mm, Legal is 215.9 × 355.6 mm, A5 is
//! 148 × 210 mm, A3 is 297 × 420 mm. Landscape swaps width and height.

/// A paper size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaperSize {
    A4,
    Letter,
    Legal,
    A5,
    A3,
}

impl PaperSize {
    /// Parse a paper name, case-insensitively (`a4`, `letter`, `legal`,
    /// `a5`, `a3`). Unknown names return `None`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "a4" => Some(Self::A4),
            "letter" | "us-letter" => Some(Self::Letter),
            "legal" | "us-legal" => Some(Self::Legal),
            "a5" => Some(Self::A5),
            "a3" => Some(Self::A3),
            _ => None,
        }
    }

    /// The size's width and height in millimetres, portrait.
    pub fn dimensions_mm(self) -> (f32, f32) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::Letter => (215.9, 279.4),
            Self::Legal => (215.9, 355.6),
            Self::A5 => (148.0, 210.0),
            Self::A3 => (297.0, 420.0),
        }
    }

    /// The size's name, as the config accepts it.
    pub fn name(self) -> &'static str {
        match self {
            Self::A4 => "a4",
            Self::Letter => "letter",
            Self::Legal => "legal",
            Self::A5 => "a5",
            Self::A3 => "a3",
        }
    }
}

/// A page orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    Landscape,
}

impl Orientation {
    /// Parse an orientation name, case-insensitively. Unknown names fall
    /// back to portrait.
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "landscape" => Self::Landscape,
            _ => Self::Portrait,
        }
    }

    /// Apply the orientation to portrait dimensions.
    pub fn apply(self, width_mm: f32, height_mm: f32) -> (f32, f32) {
        match self {
            Self::Portrait => (width_mm, height_mm),
            Self::Landscape => (height_mm, width_mm),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_dimensions_are_standard() {
        assert_eq!(PaperSize::A4.dimensions_mm(), (210.0, 297.0));
        assert_eq!(PaperSize::Letter.dimensions_mm(), (215.9, 279.4));
        assert_eq!(PaperSize::Legal.dimensions_mm(), (215.9, 355.6));
        assert_eq!(PaperSize::A5.dimensions_mm(), (148.0, 210.0));
        assert_eq!(PaperSize::A3.dimensions_mm(), (297.0, 420.0));
    }

    #[test]
    fn paper_names_parse_case_insensitively() {
        assert_eq!(PaperSize::from_name("A4"), Some(PaperSize::A4));
        assert_eq!(PaperSize::from_name(" letter "), Some(PaperSize::Letter));
        assert_eq!(PaperSize::from_name("tabloid"), None);
    }

    #[test]
    fn landscape_swaps_dimensions() {
        assert_eq!(
            Orientation::Landscape.apply(210.0, 297.0),
            (297.0, 210.0)
        );
        assert_eq!(
            Orientation::Portrait.apply(210.0, 297.0),
            (210.0, 297.0)
        );
        assert_eq!(Orientation::from_name("LANDSCAPE"), Orientation::Landscape);
        assert_eq!(Orientation::from_name("sideways"), Orientation::Portrait);
    }
}

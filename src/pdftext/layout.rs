//! The text of a page, in the order in which the PDF prints it. Small letters above or below the
//! line are part of a number or formula: without a sign for them, 10²³ would read as 1023.

use pdf_extract::{MediaBox, OutputDev, OutputError, Transform};

/// Where the last sign was, next to its line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    #[default]
    Line,
    Raised,
    Lowered,
}

#[derive(Default)]
pub struct Text {
    pub out: String,
    /// The height of the page, because PDFs count from the bottom.
    height: f64,
    /// Whether the PDF put the next sign somewhere itself.
    moved: bool,
    place: Place,
    /// How far down the line is, and how large its letters are.
    line: (f64, f64),
    /// How far down the last sign was, and where it ended.
    down: f64,
    end: f64,
}

impl Text {
    pub fn new() -> Self {
        Self {
            end: f64::INFINITY,
            ..Self::default()
        }
    }

    /// Where a sign is, if it still belongs to the line.
    fn next_place(&self, x: f64, down: f64, size: f64) -> Option<Place> {
        let (line, large) = self.line;
        let up = (line - down) / large;
        let next_to = (-0.8..0.3).contains(&((x - self.end) / large));
        let small = size < large * 0.9;
        if next_to && small && (0.12..0.8).contains(&up) {
            Some(Place::Raised)
        } else if next_to && small && (-0.5..-0.04).contains(&up) {
            Some(Place::Lowered)
        } else if self.place != Place::Line && up.abs() < 0.04 && x > self.end - large * 0.3 {
            Some(Place::Line)
        } else {
            None
        }
    }
}

/// Do these small letters above the line mean something else there?
fn is_power(before: &str, letters: &str) -> bool {
    let (Some(last), Some(first)) = (before.chars().last(), letters.chars().next()) else {
        return false;
    };
    let on = last.is_alphanumeric() || matches!(last, ')' | ']' | '}' | '|');
    let number = first.is_ascii_digit() || matches!(first, '+' | '-' | '−' | '–');
    // "1st" and "2e" read well without it, "e^x" and "2^k" don't.
    let letter = first.is_alphabetic() && (!last.is_numeric() || "kijx".contains(letters));
    on && (number || letter)
}

impl OutputDev for Text {
    fn output_character(
        &mut self,
        at: &Transform,
        width: f64,
        _: f64,
        size: f64,
        letters: &str,
    ) -> Result<(), OutputError> {
        let (x, down) = (at.m31, self.height - at.m32);
        let size = size * ((at.m11 + at.m21) * (at.m12 + at.m22)).sqrt();
        if self.moved {
            let place = self.next_place(x, down, size).filter(|_| letters != "•");
            let mut marked = false;
            match (self.place, place) {
                (_, None) => {
                    let far = (down - self.down).abs();
                    if far > size * 1.5 {
                        self.out.push('\n');
                    }
                    if x < self.end && far > size * 0.5 {
                        self.out.push('\n');
                    }
                }
                (Place::Line | Place::Lowered, Some(Place::Raised)) => {
                    if is_power(&self.out, letters) {
                        self.out.push('^');
                        marked = true;
                    }
                }
                (Place::Raised, Some(Place::Lowered)) => self.out.push('_'),
                _ => {}
            }
            if x > self.end + size * 0.1 && !marked {
                self.out.push(' ');
            }
            self.place = place.unwrap_or_default();
            if self.place == Place::Line {
                self.line = (down, size);
            }
        }
        self.out += letters;
        self.moved = false;
        self.down = down;
        self.end = x + width * size;
        Ok(())
    }

    fn begin_page(
        &mut self,
        _: u32,
        page: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.height = page.ury - page.lly;
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        self.moved = true;
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

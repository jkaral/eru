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
    /// Whether the PDF put the next sign somewhere itself.
    moved: bool,
    place: Place,
    /// Where the line is, and how large its letters are.
    line: (Point, f64),
    /// Where the last sign ended, and which way it was written. `None` before the first one.
    last: Option<(Point, Way)>,
}

/// On the page, counted from the left and from the bottom.
type Point = (f64, f64);

/// Which way a text is written: (1, 0) is the usual one, and wide tables are often printed
/// sideways.
#[derive(Clone, Copy)]
struct Way(f64, f64);

impl Way {
    fn of(at: &Transform) -> Self {
        let long = at.m11.hypot(at.m12);
        if long > 0.0 {
            Self(at.m11 / long, at.m12 / long)
        } else {
            Self(1.0, 0.0)
        }
    }

    /// How far along its line a point is, and how far down, for someone who reads this way.
    fn see(self, (x, y): Point) -> (f64, f64) {
        (x * self.0 + y * self.1, x * self.1 - y * self.0)
    }

    fn is_like(self, other: Self) -> bool {
        self.0 * other.0 + self.1 * other.1 > 0.8
    }
}

impl Text {
    pub fn new() -> Self {
        Self::default()
    }

    /// Where a sign is, if it still belongs to the line. `gap` is how far it is from the last one.
    fn next_place(&self, gap: f64, down: f64, size: f64, way: Way) -> Option<Place> {
        let (line, large) = self.line;
        let up = (way.see(line).1 - down) / large;
        let next_to = (-0.8..0.3).contains(&(gap / large));
        let small = size < large * 0.9;
        if next_to && small && (0.12..0.8).contains(&up) {
            Some(Place::Raised)
        } else if next_to && small && (-0.5..-0.04).contains(&up) {
            Some(Place::Lowered)
        } else if self.place != Place::Line && up.abs() < 0.04 && gap > -large * 0.3 {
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
        let (here, way) = ((at.m31, at.m32), Way::of(at));
        let size = size * (at.m11 * at.m22 - at.m12 * at.m21).abs().sqrt();
        let (x, down) = way.see(here);
        if self.moved {
            let last = self.last.filter(|(_, last)| last.is_like(way));
            if last.is_none() && self.last.is_some() {
                self.out.push('\n');
            }
            let (end, before) = last.map_or((f64::INFINITY, 0.0), |(end, _)| way.see(end));
            let gap = x - end;
            let place = self.next_place(gap, down, size, way);
            let place = place.filter(|_| letters != "•");
            let mut marked = false;
            match (self.place, place) {
                (_, None) => {
                    let far = (down - before).abs();
                    if far > size * 1.5 {
                        self.out.push('\n');
                    }
                    if gap < 0.0 && far > size * 0.5 {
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
            if gap > size * 0.1 && !marked {
                self.out.push(' ');
            }
            self.place = place.unwrap_or_default();
            if self.place == Place::Line {
                self.line = (here, size);
            }
        }
        self.out += letters;
        self.moved = false;
        let wide = width * size;
        self.last = Some(((here.0 + wide * way.0, here.1 + wide * way.1), way));
        Ok(())
    }

    fn begin_page(
        &mut self,
        _: u32,
        _: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Print these words with letters of 10 by 5, the page turned by this many degrees.
    fn turned(degrees: f64, words: &[(f64, f64, &str)]) -> String {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut text = Text::new();
        for &(x, y, word) in words {
            text.begin_word().unwrap();
            for (i, letter) in word.chars().enumerate() {
                let x = x + 5.0 * i as f64;
                let (right, up) = (x * cos - y * sin + 300.0, x * sin + y * cos + 400.0);
                let at = Transform::row_major(cos, sin, -sin, cos, right, up);
                text.output_character(&at, 0.5, 0.0, 10.0, &letter.to_string())
                    .unwrap();
            }
        }
        text.out.trim().to_string()
    }

    #[test]
    fn text_that_is_printed_sideways_keeps_its_words_and_lines() {
        let words = [
            (0.0, 0.0, "Boiling"),
            (38.0, 0.0, "points"),
            (0.0, -14.0, "Propane"),
            (60.0, -14.0, "-42"),
        ];
        for degrees in [0.0, 90.0, 180.0, 270.0, 30.0] {
            assert_eq!(
                turned(degrees, &words),
                "Boiling points\nPropane -42",
                "{degrees}"
            );
        }
    }

    #[test]
    fn text_next_to_a_picture_starts_a_new_line() {
        let mut text = Text::new();
        for (at, letter) in [
            (Transform::row_major(1.0, 0.0, 0.0, 1.0, 100.0, 100.0), "a"),
            (Transform::row_major(0.0, 1.0, -1.0, 0.0, 105.0, 100.0), "b"),
        ] {
            text.begin_word().unwrap();
            text.output_character(&at, 0.5, 0.0, 10.0, letter).unwrap();
        }
        assert_eq!(text.out.split_whitespace().collect::<Vec<_>>(), ["a", "b"]);
    }
}

//! The boxes of a slide in the order people read them. A file has them in the order they were
//! made, so a box that was put at the top last comes at the end.

use super::pictures::Frame;
use crate::pdftext::from_right;

/// How much of a box may lie over the next one: the words don't fill it up to its edges.
const OVER: f32 = 0.15;
/// Slides with more boxes than this are drawings.
const MOST: usize = 200;

/// The texts from top to bottom, and columns one after the other. When it isn't known where one of
/// them is, they stay as they are.
pub fn read(boxes: Vec<(Option<Frame>, String)>) -> Vec<String> {
    let mut boxes = boxes;
    boxes.retain(|(_, text)| !text.is_empty());
    let frames: Option<Vec<Frame>> = boxes.iter().map(|(f, _)| f.map(upright)).collect();
    let mut texts: Vec<String> = boxes.into_iter().map(|(_, text)| text).collect();
    let Some(frames) = frames.filter(|f| f.len() <= MOST) else {
        return texts;
    };
    let mut letters = texts.iter().flat_map(|t| t.chars());
    let is_from_right = letters.find(|c| c.is_alphabetic()).is_some_and(from_right);
    let order = sorted((0..frames.len()).collect(), &frames, is_from_right);
    let mut take = |i: usize| std::mem::take(&mut texts[i]);
    order.into_iter().map(&mut take).collect()
}

/// A box on its side is as wide as it was high.
fn upright(f: Frame) -> Frame {
    if (f.turn.rem_euclid(180.0) - 90.0).abs() > 45.0 {
        return f;
    }
    Frame {
        x: f.x + (f.width - f.height) / 2.0,
        y: f.y + (f.height - f.width) / 2.0,
        width: f.height,
        height: f.width,
        turn: 0.0,
    }
}

/// Cuts the slide where nothing stands, into rows or columns, and those again. Boxes that lie on
/// each other stay in the order of the file.
fn sorted(boxes: Vec<usize>, frames: &[Frame], is_from_right: bool) -> Vec<usize> {
    if boxes.len() < 2 {
        return boxes;
    }
    let in_columns = |boxes: &[usize]| cut(boxes, |i| (frames[i].x, frames[i].width));
    let mut columns = in_columns(&boxes);
    if is_from_right {
        columns.reverse();
    }
    let mut rows = cut(&boxes, |i| (frames[i].y, frames[i].height));
    if columns.len() == 1 {
        // Two columns with a line across the slide below them: only the line is a row of its own.
        let mut joined: Vec<Vec<usize>> = vec![];
        for row in rows {
            let both = joined.last().map(|last| [&last[..], &row[..]].concat());
            match both.filter(|both| in_columns(both).len() > 1) {
                Some(mut both) => {
                    both.sort();
                    joined.pop();
                    joined.push(both);
                }
                None => joined.push(row),
            }
        }
        rows = joined;
    }
    let inside = |parts: Vec<Vec<usize>>| -> Option<Vec<usize>> {
        let all = parts.len() > 1;
        let parts = parts.into_iter().map(|p| sorted(p, frames, is_from_right));
        all.then(|| parts.flatten().collect())
    };
    // Six cards can be read either way. Whoever made them did it in an order that made sense.
    match (inside(columns), inside(rows)) {
        (Some(a), Some(b)) if moved(&b) < moved(&a) => b,
        (Some(a), _) => a,
        (None, Some(b)) => b,
        (None, None) => boxes,
    }
}

/// How many pairs of boxes come in another order than in the file.
fn moved(order: &[usize]) -> usize {
    let later = |at: usize| order[at + 1..].iter().filter(|i| **i < order[at]).count();
    (0..order.len()).map(later).sum()
}

/// The groups with nothing between them, in one direction.
fn cut(boxes: &[usize], side: impl Fn(usize) -> (f32, f32)) -> Vec<Vec<usize>> {
    let mut by_start = boxes.to_vec();
    by_start.sort_by(|a, b| side(*a).0.total_cmp(&side(*b).0));
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut end = f32::NEG_INFINITY;
    for i in by_start {
        let (from, long) = side(i);
        let edge = long * OVER;
        match groups.last_mut() {
            Some(group) if from + edge < end => group.push(i),
            _ => groups.push(vec![i]),
        }
        end = end.max(from + long - edge);
    }
    groups.iter_mut().for_each(|g| g.sort());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, width: f32, height: f32) -> Option<Frame> {
        Some(Frame {
            x,
            y,
            width,
            height,
            turn: 0.0,
        })
    }

    fn check(boxes: &[(Option<Frame>, &str)], order: &str) {
        let boxes = boxes.iter().map(|(f, text)| (*f, text.to_string()));
        assert_eq!(read(boxes.collect()).join(" "), order);
    }

    #[test]
    fn boxes_come_from_top_to_bottom_and_in_columns() {
        let (left, right) = (at(0.0, 100.0, 400.0, 50.0), at(500.0, 100.0, 400.0, 50.0));
        let (below, beside) = (at(0.0, 150.0, 400.0, 300.0), at(500.0, 150.0, 400.0, 300.0));
        let bottom = at(0.0, 480.0, 900.0, 40.0);
        // The lower box was made first.
        check(&[(below, "2"), (left, "1")], "1 2");
        check(
            &[
                (below, "2"),
                (left, "1"),
                (at(0.0, 120.0, 400.0, 100.0), "3"),
            ],
            "2 1 3",
        );
        // Two columns with a heading each, in whatever order they were made.
        let all = [
            (bottom, "e"),
            (below, "b"),
            (beside, "d"),
            (left, "a"),
            (right, "c"),
        ];
        check(&all, "a b c d e");
        check(
            &[(left, "a"), (below, "b"), (right, "c"), (beside, "d")],
            "a b c d",
        );
        // Whoever made them went row by row.
        check(
            &[(left, "a"), (right, "b"), (below, "c"), (beside, "d")],
            "a b c d",
        );
        // Arabic starts on the right.
        check(&[(left, "ب"), (right, "ا")], "ا ب");
        // Nobody knows where one of them is.
        check(&[(below, "2"), (None, "1"), (left, "")], "2 1");
    }

    #[test]
    fn a_box_on_its_side_is_where_its_words_are() {
        let turned = Frame {
            turn: 270.0,
            ..at(-180.0, 230.0, 400.0, 40.0).unwrap()
        };
        let text = at(60.0, 60.0, 600.0, 380.0);
        check(&[(text, "words"), (Some(turned), "side")], "side words");
    }
}

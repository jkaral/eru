//! Handouts: a page of a PDF with several slides on it, often three with lines for notes or six. Below
//! each slide stands its number, and often the course. That is no part of what the slide says.

/// The slides of each page of a PDF, like `slides`. Numbers alone on their lines are also in graphs and
/// fractions. They only count when they go on from page to page.
pub fn on_pages(pages: &[&str]) -> Vec<Option<Vec<String>>> {
    let found: Vec<_> = pages.iter().map(|page| slides(page)).collect();
    // Most pages have a number of their own too, so only those of other handouts count.
    let numbers = |at: Option<usize>| found.get(at?)?.as_ref()?.1;
    let goes_on = |at: usize, (first, last): (u32, u32)| {
        pages.len() == 1
            || numbers(at.checked_sub(1)).is_some_and(|before| before.1 + 1 == first)
            || numbers(Some(at + 1)).is_some_and(|next| next.0 == last + 1)
            // The last page can have a single slide.
            || at + 2 == pages.len()
                && pages[at + 1].lines().any(|l| lone(l.trim()) == Some(last + 1))
    };
    let is_sure: Vec<bool> = found
        .iter()
        .enumerate()
        .map(|(at, found)| {
            let on_page = found.as_ref().map(|(slides, numbers)| {
                numbers.is_none_or(|n| goes_on(at, n) && slides.iter().all(|s| says(s)))
            });
            on_page == Some(true)
        })
        .collect();
    let slides = found
        .into_iter()
        .map(|found| found.map(|(slides, _)| slides));
    let sure = slides.zip(is_sure);
    sure.map(|(slides, is_sure)| slides.filter(|_| is_sure))
        .collect()
}

/// Is there a word in it, and not only what stands on a graph?
fn says(slide: &str) -> bool {
    let letters = |word: &str| word.chars().filter(|c| c.is_alphabetic()).count();
    // Chinese and Japanese don't have spaces, and short words.
    slide.split_whitespace().any(|word| letters(word) >= 3) || slide.contains(|c| c >= '\u{2e80}')
}

/// Slides, and their first and last number if nothing stands next to it.
type Found = (Vec<String>, Option<(u32, u32)>);

/// The slides of a page, without their numbers and without what stands on each of them. None when the page
/// isn't a handout.
fn slides(page: &str) -> Option<Found> {
    let lines: Vec<&str> = page.lines().collect();
    let text = |at: usize| lines.get(at).map_or("", |l| l.trim());
    let times = |line: &str| lines.iter().filter(|l| l.trim() == line).count();
    let mut found: Vec<(usize, Number)> = vec![];
    for at in 0..lines.len() {
        // It is the last thing on its slide. The number of the page can come right behind the last one.
        let next = text(at + 1);
        let is_last = next.is_empty() || lone(next).is_some() || times(next) > 1;
        let Some(number) = number(text(at)).filter(|_| is_last) else {
            continue;
        };
        match found.last() {
            None => found.push((at, number)),
            Some((_, last)) if last.is_before(&number) => found.push((at, number)),
            Some(_) => {}
        }
    }
    let has_text = |from: usize, to: usize| (from..to).any(|at| !text(at).is_empty());
    let mut from = 0;
    for (at, _) in &found {
        // "1", "2" and "3" below each other are a list or a table.
        if !has_text(from, *at) {
            return None;
        }
        from = at + 1;
    }
    if found.len() < 2 {
        return None;
    }
    let numbered = |at: usize| found.iter().any(|(n, _)| *n == at);
    // The course or the teacher, on every slide.
    let is_on_each = |line: &str| {
        let is_beside = |at: usize| numbered(at + 1) || at > 0 && numbered(at - 1);
        let mut same = (0..lines.len()).filter(|at| text(*at) == line);
        times(line) >= found.len()
            && (found.len() > 2 || same.all(is_beside))
            && line.contains(char::is_alphabetic)
            && !line.starts_with(['|', '•', '-'])
    };
    let mut slides = vec![String::new()];
    for (at, line) in lines.iter().enumerate() {
        if numbered(at) {
            slides.push(String::new());
        } else if !is_on_each(text(at)) {
            let slide = slides.last_mut().expect("there is always one");
            *slide += line;
            slide.push('\n');
        }
    }
    let slides = slides.iter().map(|s| s.trim().to_string());
    // Below the last one only the number of the page and the date it was printed are left.
    let is_printed = |line: &str| lone(line).is_some() || super::is_print_date(line);
    let slides = slides.filter(|s| s.lines().any(|l| !l.is_empty() && !is_printed(l)));
    let (first, last) = (&found.first()?.1, &found.last()?.1);
    let alone = first.words.is_empty().then_some((first.is, last.is));
    Some((slides.collect(), alone))
}

/// The number of a slide, and the words next to it.
#[derive(PartialEq)]
struct Number<'a> {
    words: Vec<&'a str>,
    is: u32,
}

impl Number<'_> {
    fn is_before(&self, next: &Number) -> bool {
        self.words == next.words && self.is.checked_add(1) == Some(next.is)
    }
}

/// "3", "3/24" and "BIO 101 Fall 2026 3". "Exercise 3" has too few words: it is a title.
fn number(line: &str) -> Option<Number<'_>> {
    const FEWEST: usize = 3;
    if let Some(is) = lone(line) {
        return Some(Number { words: vec![], is });
    }
    let mut words: Vec<&str> = line.split_whitespace().collect();
    if let [is, "/" | "of", all] = words[..] {
        let is = lone(is).filter(|_| lone(all).is_some())?;
        return Some(Number {
            words: vec![all],
            is,
        });
    }
    if let Some((is, all)) = line.split_once('/') {
        // "1/1/2027 BIO 101 3" has a date, and its number behind it.
        if let Some(is) = lone(is).filter(|_| lone(all).is_some()) {
            return Some(Number {
                words: vec![all],
                is,
            });
        }
    }
    let at_end = words.last().and_then(|w| lone(w));
    let is = match at_end {
        Some(is) => words.pop().map(|_| is)?,
        None => lone(words.first()?).inspect(|_| {
            words.remove(0);
        })?,
    };
    let is_line = words.len() >= FEWEST && !line.ends_with('.');
    is_line.then_some(Number { words, is })
}

fn lone(word: &str) -> Option<u32> {
    let is_number = (1..=3).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit());
    word.parse().ok().filter(|_| is_number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slides(page: &str) -> Option<Vec<String>> {
        on_pages(&[page]).remove(0)
    }

    #[test]
    fn numbers_in_graphs_are_no_slides() {
        let graph = "y\nx\n\nFigure 3: Graph of a line\n\nHence the slope is\n1\n\nand it goes up by\n2\n\nevery time";
        let text = "The next page has words and no number.";
        assert_eq!(on_pages(&[text, graph, text]), [None, None, None]);
        let page = |a, b| format!("Ribosomes\n\nMake proteins\n{a}\n\nNucleus\n\nHolds DNA\n{b}\n");
        let (one, two) = (page(1, 2), page(3, 4));
        let all = on_pages(&[&one, &two, "Golgi\n\nPacks them\n5\n"]);
        assert_eq!(all.iter().filter(|p| p.is_some()).count(), 2);
        assert!(on_pages(&[&one, "Golgi\n\nPacks them\n3\n"])[0].is_some());
        assert_eq!(slides("x\ny\n1\n\nx0\n2\n"), None);
    }

    #[test]
    fn slides_on_a_page_lose_their_numbers() {
        let wanted = ["Ribosomes\n\n• Make proteins", "Mitochondria\n\n• Make ATP"];
        for (one, two) in [
            ("3", "4"),
            ("3/24", "4/24"),
            ("3 / 24", "4 / 24"),
            ("BIO 101 Fall 2026 3", "BIO 101 Fall 2026 4"),
            ("1/1/2027 BIO 101 3", "1/1/2027 BIO 101 4"),
            ("9 Dr. Smith, Cell biology", "10 Dr. Smith, Cell biology"),
        ] {
            let page = format!(
                "Ribosomes\n\n• Make proteins\n{one}\n\nMitochondria\n\n• Make ATP\n{two}\n"
            );
            assert_eq!(slides(&page).unwrap(), wanted, "{page}");
        }
        let printed = "A\n\nOne\n1\n\nB\n\nTwo\n2\n\n1/1/2027\n\n1\n";
        assert_eq!(slides(printed).unwrap(), ["A\n\nOne", "B\n\nTwo"]);
        let each = "A\n\nOne\nBIO 101\n1\n\nB\n\nTwo\nBIO 101\n2\n\nC\n\nThree\nBIO 101\n3\n1";
        assert_eq!(
            slides(each).unwrap(),
            ["A\n\nOne", "B\n\nTwo", "C\n\nThree"]
        );
    }

    #[test]
    fn the_course_can_stand_behind_the_number() {
        let two = "A\n\nOne\n1\nBIO 101, Dr. Smith\n\nB\n\nTwo\n2\nBIO 101, Dr. Smith\n";
        assert_eq!(slides(two).unwrap(), ["A\n\nOne", "B\n\nTwo"]);
    }

    #[test]
    fn other_pages_stay() {
        for page in [
            "",
            "Ribosomes\n\n• Make proteins\n3\n",
            "1\n\nSolve x + 2 = 5\n\n2\n\nSolve x + 3 = 5\n",
            "Year\n1\n2\n3\n",
            "Exercise 1\n\nSolve x + 2 = 5\n\nExercise 2\n\nSolve x + 3 = 5\n",
            "A\n\nText\n3\n\nB\n\nText\n7\n",
            "The mean is\n3\nand the median is\n4\nin all groups.\n",
        ] {
            assert_eq!(slides(page), None, "{page}");
        }
    }
}

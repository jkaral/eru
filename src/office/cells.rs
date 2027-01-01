//! Tables that only put texts next to each other: every cell begins with a heading, as in a summary of two
//! columns or a row of boxes. Each heading belongs above its own text, as it would without the table.

use super::{INNER, drawn_table, in_cell};

/// In front of a heading in a cell, until it is known what the table is.
pub const HEAD: char = '\u{1c}';
pub const HEAD_SIGN: &str = "\u{1c}";

/// What the cells of a table say, with their lines, row by row.
type Rows = [Vec<String>];

/// The table as texts below headings, when it is one of those.
pub fn apart(rows: &Rows) -> Option<String> {
    let said = |row: &Vec<String>| -> Vec<String> {
        let cells = row.iter().map(|c| c.trim());
        cells
            .filter(|c| !c.is_empty())
            .map(str::to_string)
            .collect()
    };
    let rows: Vec<Vec<String>> = rows.iter().map(said).filter(|r| !r.is_empty()).collect();
    let boxes = || {
        let is_box = |cell: &&String| cell.starts_with(HEAD) && cell.contains('\n');
        let all = || rows.iter().flatten();
        let others = all().filter(|c| !is_box(c));
        let are_pictures = { others }.all(|c| c.starts_with("[Picture") && !c.contains('\n'));
        (all().any(|c| is_box(&c)) && are_pictures).then(|| all().cloned().collect::<Vec<_>>())
    };
    // The heading on the left, and its text next to it.
    let beside = || {
        let is_pair = |row: &Vec<String>| {
            let [head, text] = &row[..] else {
                return false;
            };
            head.starts_with(HEAD)
                && head[HEAD.len_utf8()..].starts_with('#')
                && !head.contains('\n')
                && !text.starts_with(HEAD)
        };
        (rows.len() > 1 && rows.iter().all(is_pair))
            .then(|| rows.iter().map(|row| row.join("\n")).collect::<Vec<_>>())
    };
    let parts = boxes().or_else(beside)?;
    let parts = parts.iter().map(|part| part.replace([HEAD, INNER], ""));
    Some(parts.map(|part| format!("\n{}\n", part.trim())).collect())
}

/// A table in parts, each with a heading over all of its columns. Empty when it doesn't begin with one:
/// then the first row says what the columns are, for all of the parts.
pub fn parts(rows: &Rows) -> Option<String> {
    let heading = |row: &Vec<String>| {
        let mut said = row.iter().map(|c| c.trim()).filter(|c| !c.is_empty());
        let head = said.next()?.strip_prefix(HEAD)?;
        let is_over_all = row.len() > 1 && said.next().is_none() && !head.contains('\n');
        is_over_all.then(|| head.to_string())
    };
    heading(rows.first()?).filter(|_| rows.len() > 1)?;
    let mut out = String::new();
    let mut part: Vec<Vec<String>> = vec![];
    for row in rows {
        let Some(head) = heading(row) else {
            part.push(row.iter().map(|c| in_cell(c).replace('|', "\\|")).collect());
            continue;
        };
        if !part.is_empty() {
            drawn_table(std::mem::take(&mut part), &mut out);
        }
        out += &format!("\n{head}\n\n");
    }
    if !part.is_empty() {
        drawn_table(part, &mut out);
    }
    Some(out)
}

/// A line of a cell without the signs of a heading.
pub fn plain(line: &str) -> &str {
    let Some(head) = line.strip_prefix(HEAD) else {
        return line;
    };
    let head = head.trim_start_matches('#').trim_start();
    let bold = head.strip_prefix("**").and_then(|h| h.strip_suffix("**"));
    bold.unwrap_or(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[&[&str]]) -> Vec<Vec<String>> {
        let cells = |row: &&[&str]| row.iter().map(|c| c.replace('^', HEAD_SIGN)).collect();
        rows.iter().map(cells).collect()
    }

    #[test]
    fn boxes_are_texts_below_headings() {
        let boxes = rows(&[
            &["\n^## Cells\nSmall.\n- Know this\n", "^**Atoms**\nSmaller."],
            &["^## Stars\nLarge.", ""],
        ]);
        let wanted = "\n## Cells\nSmall.\n- Know this\n\n**Atoms**\nSmaller.\n\n## Stars\nLarge.\n";
        assert_eq!(apart(&boxes).unwrap(), wanted);
        let picture = rows(&[&["^## Cells\nSmall.", "[Picture: a cell]"]]);
        assert_eq!(
            apart(&picture).unwrap(),
            "\n## Cells\nSmall.\n\n[Picture: a cell]\n"
        );
        let beside = rows(&[&["^## Cells", "Small."], &["^## Stars", "Large."]]);
        assert_eq!(
            apart(&beside).unwrap(),
            "\n## Cells\nSmall.\n\n## Stars\nLarge.\n"
        );
    }

    #[test]
    fn a_table_of_words_stays_one() {
        for table in [
            rows(&[&["^**Cell**", "^**Part**"], &["Plant", "Wall"]]),
            rows(&[&["^**Cell**", "Small."], &["^**Star**", "Large."]]),
            rows(&[&["^## Cells\nSmall.", "Notes"]]),
            rows(&[&["Cell", "Small\nRound"]]),
            vec![],
        ] {
            assert_eq!(apart(&table), None);
            assert_eq!(parts(&table), None);
        }
    }

    #[test]
    fn a_heading_over_all_columns_parts_a_table() {
        let table = rows(&[
            &["^## In all cells", ""],
            &["Ribosome", "makes proteins"],
            &["^## Only in plants", ""],
            &["Wall", "gives shape"],
        ]);
        let wanted = "\n## In all cells\n\n| Ribosome | makes proteins |\n| --- | --- |\n\n\
                      \n## Only in plants\n\n| Wall | gives shape |\n| --- | --- |\n\n";
        assert_eq!(parts(&table).unwrap(), wanted);
        // Its first row says what the columns are.
        let named = rows(&[
            &["Part", "What"],
            &["^## In plants", ""],
            &["Wall", "shape"],
        ]);
        assert_eq!(parts(&named), None);
        assert_eq!(plain(&table[0][0]), "In all cells");
    }
}

# Line: handwriting reading

- **Goal:** eru reads real handwritten notes correctly, on an ordinary laptop, without slowing it down.
- **Code:** `src/reader.rs`, `src/vlm.rs`, `src/prep.rs`, `src/pdfscan.rs`, and the reading order in `src/ingest.rs`
- **Starts when:** the owner asks, someone reports a badly read page, or a promising new reader appears

## The test

Five of the owner's real pages (two history, physics, chemistry, maths), each with its correct text. They are private: they live in
the owner's Claude project files under `reader-test/`, never in this repository or on an outside service. Read the README there first.

1. Read every page with the reader eru uses now and with the change, on the same computer. Note the computer, the model,
   the picture width and the number of threads. `eru reader test <file> --page N` shows the text and time for one page.
   The readings saved as `REAL-*` in the results folder come from the build in pull request 13; compare later changes with those.
2. Score them: `python3 factory/score.py <correct text> <reading> [<reading> ...]`. It gives the share of the page's words found,
   and how many extra words the reading has.
3. Compare each reading with the page yourself. The score ignores word order, so it misses reversed statements and jumbled columns.

Chemistry and maths scores moved by about 10 points between similar runs. Run those pages three times, and treat a smaller gap as no difference.

There are no public pages yet, so GitHub's checks can't score readers. The IAM handwriting database can't be used here: its
terms allow [non-commercial research only](https://fki.tic.heia-fr.ch/databases/iam-handwriting-database).

Report these for every page:

| Measure | Why |
| --- | --- |
| Reversed statements ("refused" read as "did not refuse") | The worst mistake: the student learns the opposite |
| Invented text, such as a diagram that isn't there | It ends up in search and in answers |
| Words found, in percent | What is missing or misread can't be searched |
| Extra words | Misread or invented |
| Seconds per page, and the most memory used | It has to run on the laptop below |

Always score the text the page already has from Goodnotes as well. A reader that does worse than that text isn't worth running.

Neat samples and handwriting fonts hide problems: one reader got 1 word in 465 wrong on fonts, then reversed
statements on a real page. Include real handwriting before calling a reader better.

**Laptop to aim for:** a low-power 13th-generation Intel i7 (2 fast and 8 slow cores), built-in graphics, 16 GB of memory, with other programs open.

## Steps

1. Do the "Record" step from [README.md](README.md) for the last job.
2. Score the reader that eru uses now.
3. Pick the one problem that costs the student most, in the order of the table above.
4. Follow "How a job runs" in [README.md](README.md).

## Ready for review when

- it finds more of the words, or adds fewer extra ones, and gets worse at neither, beyond the margin above,
- no page has a new reversed statement or new invented text,
- it is no slower and uses no more memory.

More accurate but slower or heavier is a judgment call: show both numbers and ask.

## Owner's decisions

- eru runs on the user's computer, with no cloud APIs.
- No long test runs on the owner's laptop (2026-12-26).
- Switch the built-in reader to LightOnOCR-3, and read the pages with the worst text first (2026-12-26, pull request 13).

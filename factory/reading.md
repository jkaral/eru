# Line: handwriting reading

- **Goal:** eru reads real handwritten notes correctly, on an ordinary laptop, without slowing it down.
- **Code:** `src/reader.rs`, `src/vlm.rs`, `src/prep.rs`, `src/pdfscan.rs`, and the reading order in `src/ingest.rs`
- **Starts when:** the owner asks, someone reports a badly read page, or a promising new reader appears

## The test

The scoring test is still being put together, so for now:

- Use the same pages and the same way of counting for the numbers before and after.
- Name the computer, the model and the number of threads.
- `eru reader test <file> --page N` shows the text and the time for one page.

Report these for every page:

| Measure | Why |
| --- | --- |
| Reversed statements ("refused" read as "did not refuse") | The worst mistake: the student learns the opposite |
| Invented text, such as a diagram that isn't there | It ends up in search and in answers |
| Missing text | The student can't find it |
| Wrong words, out of all words | Overall accuracy |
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

- there are fewer mistakes in total,
- no page has a new reversed statement or new invented text,
- it is no slower and uses no more memory.

More accurate but slower or heavier is a judgment call: show both numbers and ask.

## Owner's decisions

- eru runs on the user's computer, with no cloud APIs.
- No long test runs on the owner's laptop (2026-12-26).

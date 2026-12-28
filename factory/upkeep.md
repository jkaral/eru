# Line: upkeep

- **Goal:** eru keeps working for people who don't know its code: no lost notes, no freezes, no broken downloads.
- **Code:** everything that isn't in [reading.md](reading.md)
- **Starts when:** a scheduled run finds a problem, an issue comes in, or a check fails on `main`

## Where to look for bugs, most important first

1. Notes or progress that can be lost or shown wrong, and anything that could let another program or website reach them
2. Reported issues, and checks that fail on `main`
3. Crashes, freezes and steps that wait for a slow drive
4. After a release: every download link, and the version and facts on the website against what the release does
5. Once a month: what `site/goodnotes-chatgpt-claude.html` and `site/notability-chatgpt-claude.html` say about other apps, against the pages they link to. Then change their date
6. Slow screens, searches and indexing, measured
7. Risky code without a test
8. Instructions in `CLAUDE.md` and `factory/` that are wrong, missing or longer than they need to be

For improvements, look for what a student meets most often and eru does poorly. [README.md](README.md) says when it's their turn.

## Proof

- A bug: a test that fails before the fix and passes after it. If a test can't show it, the exact steps before and after.
- Speed: the same measurement before and after, on the same computer and made-up notes, at least three runs each.
- A new test for old code: show that it fails when the code is broken on purpose.
- A link or a fact: the address and what it answered, or the line of code that shows it.

## Ready for review when

- the proof is in the pull request, and `cargo fmt`, clippy and the tests pass,
- it solves one problem completely, however large the change is.

## Owner's decisions

- eru runs on the user's computer, with no cloud APIs.
- The factory doesn't wait for a pull request to be approved before it opens the next one (2026-12-26).
- One main job a night with no size limit, a mix of bugs and noticeable improvements with bugs first, and an issue for every idea (2026-12-26).
- Making eru work with every app students use (#43) is the first of the main jobs, but not the only focus (2026-12-26).
- The owner releases and puts the website online. Pull requests merge by themselves, except the kinds listed under "Merging" in `README.md` (2026-12-28).

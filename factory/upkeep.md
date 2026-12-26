# Line: upkeep

- **Goal:** eru keeps working for people who don't know its code: no lost notes, no freezes, no broken downloads.
- **Code:** everything that isn't in [reading.md](reading.md)
- **Starts when:** a scheduled run finds a problem, an issue comes in, or a check fails on `main`

## Where to look, most important first

1. Notes or progress that can be lost or shown wrong, and anything that could let another program or website reach them
2. Reported issues, and checks that fail on `main`
3. Crashes, freezes and steps that wait for a slow drive
4. After a release: every download link, and the version and facts on the website against what the release does
5. Slow screens, searches and indexing, measured
6. Risky code without a test
7. Instructions in `CLAUDE.md` and `factory/` that are wrong, missing or longer than they need to be

## Proof

- A bug: a test that fails before the fix and passes after it. If a test can't show it, the exact steps before and after.
- Speed: the same measurement before and after, on the same computer and made-up notes, at least three runs each.
- A new test for old code: show that it fails when the code is broken on purpose.
- A link or a fact: the address and what it answered, or the line of code that shows it.

## Ready for review when

- the proof is in the pull request, and `cargo fmt`, clippy and the tests pass,
- the change is small enough to review in a few minutes. Split a larger one.

## Owner's decisions

- eru runs on the user's computer, with no cloud APIs.
- The factory doesn't wait for a pull request to be approved before it opens the next one (2026-12-26).
- The owner merges, releases and puts the website online.

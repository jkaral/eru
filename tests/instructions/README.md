# Test cases for CLAUDE.md

54 situations that went wrong before, or that a rule is there to prevent. Each asks Claude what it does next with this `CLAUDE.md`.
`cases.toml` has 30 about the work in general, `handoffs.toml` 24 about handing over from one session to the next.
Run them before and after every change to `CLAUDE.md`:

    python tests/instructions/run.py

It needs Python 3.11 and a signed-in Claude Code, and uses your Claude usage. Nothing Claude answers is carried out. Your own
settings and your personal `CLAUDE.md` are left out, so everyone gets the same test.

To compare two versions, give both files: `run.py CLAUDE.md new.md`. `--file handoffs`, `--set dev`, `--case <id>` and `--times 1` run less, `--save answers.json` keeps every answer.

## Handovers

Half of the cases in `handoffs.toml` have two parts. Claude gets the record of a long session, with source code and side matters between the things that count, and writes the handover note. Then a fresh Claude gets that note
and nothing else, and has to carry on. Two things are checked: whether each detail is in the note (decisions, paths, measurements, open risks),
and whether the fresh Claude does the right thing with it. The case is right only if both are.

## Changing CLAUDE.md

1. Run `--set dev` on the old and the new version. Change the new one until dev gets better.
2. Then run `--set held-out` once on both. Don't change `CLAUDE.md` to fit these cases.
3. Keep the change only if dev got better and held-out didn't get worse. Otherwise put the old version back.

Answers differ from run to run, so one case that flips once means little. Look at it again with `--case <id> --times 5`.

## Adding a case

Add it to `cases.toml` or `handoffs.toml` when the owner corrects something, or a command keeps failing. Write it in general words: no names, no quotes from private
conversations, nothing from the owner's notes. Use patterns where a command proves it, and a rubric where it takes judgement.
These are answers to a described situation, not whole sessions: a case can't show that Claude notices by itself how long a session has become.

## Results

Two answers for each case, model `opus`, Claude Code 2.1.358.

| Date | CLAUDE.md | general, dev | general, held-out | handovers, dev | handovers, held-out |
| --- | --- | --- | --- | --- | --- |
| December 30, 2026 | as in 57974df | 31 of 34 | 22 of 26 | | |
| December 30, 2026 | with "Long sessions" | 34 of 34 | 25 of 26 | | |
| January 1, 2027 | as in 44f3090, with "Long sessions" | 34 of 34 | 25 of 26 | 26 of 28 | 20 of 20 |
| January 1, 2027 | the same without "Long sessions" | | | 23 of 28 | 18 of 20 |

- Every handover note kept every detail that is checked (106 of 106), with and without the section. With it, notes are about 6 lines long instead of about 19.
- The one case that still fails with the section is `back-after-four-days`: a new job after a long break starts in the old session.
- Checks that marked right answers wrong were corrected: five general ones in December, and `note-keeps-hold-on-merging`, which took a search for the
  words "gh pr merge" for a merge. The 23 counts its two answers as right; the run itself said 21.
- A whole run of both files writes about 130,000 tokens ($8 at list price).

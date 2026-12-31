# Test cases for CLAUDE.md

30 situations that went wrong before, or that a rule is there to prevent. Each asks Claude what it does next with this `CLAUDE.md`.
Run them before and after every change to `CLAUDE.md`:

    python tests/instructions/run.py

It needs Python 3.11 and a signed-in Claude Code, and uses your Claude usage. Nothing Claude answers is carried out. Your own
settings and your personal `CLAUDE.md` are left out, so everyone gets the same test.

To compare two versions, give both files: `run.py CLAUDE.md new.md`. `--set dev`, `--case <id>` and `--times 1` run less, `--save answers.json` keeps every answer.

## Changing CLAUDE.md

1. Run `--set dev` on the old and the new version. Change the new one until dev gets better.
2. Then run `--set held-out` once on both. Don't change `CLAUDE.md` to fit these cases.
3. Keep the change only if dev got better and held-out didn't get worse. Otherwise put the old version back.

Answers differ from run to run, so one case that flips once means little. Look at it again with `--case <id> --times 5`.

## Adding a case

Add it to `cases.toml` when the owner corrects something, or a command keeps failing. Write it in general words: no names, no quotes from private
conversations, nothing from the owner's notes. Use patterns where a command proves it, and a rubric where it takes judgement.
These are answers to a described situation, not whole sessions: a case can't show that Claude notices by itself how long a session has become.

# eru's software factory

A line is one kind of work that agents repeat: find a problem, prove it, fix it, prove the fix.
The owner decides which kinds of change merge by themselves ("Merging" below). The idea comes from
[Gumloop's software factory](https://www.gumloop.com/engineering/software-factory).

| Line | File | Runs |
| --- | --- | --- |
| Handwriting reading | [reading.md](reading.md) | Every night |
| Upkeep: bugs, speed, tests, downloads, instructions | [upkeep.md](upkeep.md) | Every night |

## A scheduled run

Each run first gets the open factory pull requests mergeable again (failed checks, conflicts, review comments). Then it does
**one main job**, from either line. Small bugs fill the time left. It doesn't wait for earlier pull requests to be approved.
When nothing is worth changing, it says so and stops. The owner can pause the schedule at any time.

The factory works only between 1:00 and 5:00 AM in the owner's time zone, to leave the day's Claude usage to the owner.
No new job starts after 4:15, and everything stops by 5:00. Don't waste usage: no subagents, short command output. Check results
and comments that arrive during the day wait too, unless the owner asks.

## Choosing the main job

Main jobs are a mix of bugs and improvements a student would notice, and bugs have priority:

1. A bug that loses notes or progress, shows them wrong, or lets something else reach them always goes first.
2. Then finish the main job already started. There is no size limit: a big job can take several nights. It stays on its branch,
   with a note on its issue saying what is done and what comes next.
3. Then the issue labelled `first`. The owner put it there, which is also the yes to build it, within the limits it lists. Do one
   part at a time, and make every other main job one from step 5, so that it doesn't take over. Only the owner decides what gets this label.
4. When #43 is finished, the owner's private plan says what takes its place. It is kept outside this repository; without access to it, skip this step.
5. Then the bug that hurts students most. After two bugs in a row as main jobs, the next one is the improvement a student would
   notice most, so that there is always a mix.

Improvements here make something eru already does better, such as reading more words correctly. New features are ideas (below).

## Work for Grok Build

An open issue with the label `grok` belongs to a Grok Build agent, which writes the change and opens the pull request itself. Don't build it, and don't count it as the
main job. [GROK.md](../GROK.md) says which jobs suit it and how to write them: when a run finds one, open an issue with that label instead of doing it. Never label an
issue that already has a branch. Without the label, the job is the factory's again.

At the start of a run, check the open pull requests from branches that start with `grok/`, like any other: read the whole diff, and run the tests yourself. If something has to change, say so in
one comment that starts with "Claude to Grok:". Don't push to its branch. If it is good, follow "Merging". Turn what its reports find into factory jobs.

## Ideas

Every recommendation gets its own issue: new features, design changes, and better ways to present eru. Label it `idea`. Say what a
student would notice, why it's worth it, the smallest useful version, and what it costs or risks. Search the issues first.

Don't build an idea until the owner says yes to it. After that it can be a main job, and counts as an improvement.

## How a job runs

1. **Signal.** A test score got worse or can clearly get better, or someone reported a problem.
2. **Issue.** Open one with the "Factory job" form: the problem, the evidence, the likely cause.
   Search open and closed issues and pull requests first. One problem, one issue.
3. **Check.** Reproduce it. If it's already fixed, a duplicate, or doesn't happen again, close the issue
   and say why. That is a finished job.
4. **Fix.** One problem on one branch, with a test that fails before the fix and passes after it when a test can show it.
5. **Proof.** Open a pull request that starts with what a student would notice. Then give the numbers before and after, from the
   same test on the same computer, and what wasn't tested. Link the issue with `Closes #N` and add the `factory` label.
6. **Merge.** Follow "Merging" below: it merges by itself, or it waits for the owner.
7. **Record.** The next job labels the last merged pull request (below) before it starts anything new.

## Merging

Most pull requests merge by themselves once the checks pass. Nothing reaches students until the owner publishes a release.

**These wait for the owner.** Give them the label `owner` and say in the first line what to look at:

- what eru stores, sends or promises about privacy, including `site/privacy.html`
- signing in, keys, and who may ask eru's window or MCP server for something
- installers, updates and releases: `desktop/`, `.cargo/`, `release.yml`
- the checks and the rules: `.github/`, a test made easier or removed, `CLAUDE.md`, `AGENTS.md`, `GROK.md`, `DESIGN.md`, `factory/`
- how eru or the website looks, beyond repairing something broken
- anything that could lose or overwrite notes, progress or corrections, such as a change to the database's tables
- a new feature the owner hasn't said yes to, or a new cost
- anything from outside: a fork, Dependabot, or an account other than the owner's

One such change makes the whole pull request wait. When in doubt, it waits.

**The rest:** once the work is finished and you have read the whole diff again, turn on GitHub's auto-merge with squash. If every check has already
passed, GitHub refuses that: squash and merge it yourself. When checks run that `main` doesn't require, such as the installers', wait for those too.
Never merge past a failed or missing check. If you find a problem after turning it on, turn it off first and then fix it.

Two pull requests can pass on their own and break together. So look at the checks on `main` after a merge: if they fail, repairing that comes before any other
job, and nothing else merges until they pass.

A Grok Build pull request never merges itself. The Claude agent that checked it follows the same list.

## Rules for every line

- Never publish a release or put the website online. The owner does that, or asks for it. Merge only as "Merging" says.
- Several pull requests can be open at once, so keep them independent: one problem each, on its own branch from the latest `main`,
  never stacked on another. Don't change files that another open pull request changes; pick another job, or improve that one.
- Don't open a pull request just to have one. Reproduce the problem first.
- New features, design changes, new costs and anything that sends notes off the computer need the owner's yes: open an idea.
- This repository is public. Plans, prices, rivals and the reasons for an order of work stay out of it, its issues and its pull requests.
- Never put the owner's notes, page pictures or text from them in it, in an issue or in a pull request.
  Say "a dense history page" and give the score.
- Don't ask the owner for long test runs on their laptop. Test in the cloud, and say that the laptop wasn't tested.
- Don't change a test, its pages or its answers in the same pull request as the fix they judge.
- For a judgment call, ask one question with one recommendation. Then add the answer to "Owner's decisions" in the line's file.
- When the owner corrects a pull request, also fix the instruction that let the mistake through.

## Results

Each merged factory pull request gets one label:

- `merged: clean`: merged as it was first proposed
- `merged: automated fixes`: agents changed it after a failed check or an automatic review
- `merged: human edits`: the owner changed the code, or asked for changes
- `merged: human authored`: the owner wrote it

If most of a line's last five needed the owner, improve its instructions before giving it more work.

## Adding a line

Add one when a kind of job keeps coming back and its result can be checked without taste. Copy `reading.md` and fill in
the same headings.

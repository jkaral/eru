# eru's software factory

A line is one kind of work that agents repeat: find a problem, prove it, fix it, prove the fix.
The owner decides what gets merged. The idea comes from
[Gumloop's software factory](https://www.gumloop.com/engineering/software-factory).

| Line | File | Runs |
| --- | --- | --- |
| Handwriting reading | [reading.md](reading.md) | By hand, until the owner puts it on a schedule |

## How a job runs

1. **Signal.** A test score got worse or can clearly get better, or someone reported a problem.
2. **Issue.** Open one with the "Factory job" form: the problem, the evidence, the likely cause.
   Search open and closed issues and pull requests first. One problem, one issue.
3. **Check.** Reproduce it. If it's already fixed, a duplicate, or doesn't happen again, close the issue
   and say why. That is a finished job.
4. **Fix.** One problem on one branch, with a test that fails before the fix and passes after it when a test can show it.
5. **Proof.** Open a pull request with the numbers before and after, from the same test on the same computer,
   and what wasn't tested. Link the issue with `Closes #N` and add the `factory` label.
6. **Review.** The owner reviews and merges.
7. **Record.** The next job labels the last merged pull request (below) before it starts anything new.

## Rules for every line

- Never merge, publish a release or put the website online. The owner does that, or asks for it.
- One factory pull request open per line. If one is waiting for review, work on that one or stop.
- This repository is public. Never put the owner's notes, page pictures or text from them in it, in an issue or in a pull request.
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

Add one when a job has been done by hand several times, its result can be checked without taste, and no
factory pull requests are waiting. Copy `reading.md` and fill in the same headings. Run it by hand three times before
putting it on a schedule. Next in line: checking every download link and the website after a release.

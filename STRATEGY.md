# eru's strategy: moat, marketing and price

Researched on December 26, 2026. This file explains why the issues below exist, and in what order to build them. It guides the owner's
pull requests and the factory's, once [#43](https://github.com/jkaral/eru/issues/43) is finished. `DESIGN.md` still wins on taste, and
`factory/README.md` on how work is done.

**How to read it.** Facts have a link. "Judgement" means nobody has tested it. Prices and rivals change: check a claim at its source before
repeating it in public.

## The short version

1. **eru has no moat today.** The code is open, the handwriting model is public, and connecting notes to AI apps is becoming a standard
   feature. Notability already does it, handwriting included.
2. **The moat to build is the student's own record**: what they recalled, what they got wrong, what they corrected, and when their exams are,
   across every notes app and every AI app. It grows with use, and a rival can't recreate it from the same PDFs.
3. **The next feature should be practising from your own pages, without an AI app.** It builds that record, works for students who don't
   have a desktop AI app, and is the thing worth paying for.
4. **Charge for exams, not for access.** Keep everything in 0.8 free. If students come back, sell practice and exam plans for every course
   for about $25 once.
5. **Get the first users in person, not from posts.** Watch 10 students first. Then use one video format, a few pages that answer real
   searches, and the app stores.

The biggest risk is that Goodnotes lets AI apps read its library. Assume it will, and build what still matters afterwards.

## The issues

Queue for the factory after #43, in this order:

| Order | Issue | Moat | Reach | Worth paying for |
| --- | --- | :-: | :-: | :-: |
| 1 | [#46 Practise from your own pages, without an AI app](https://github.com/jkaral/eru/issues/46) | ● | ● | ● |
| 2 | [#47 Exam dates: a plan that counts back from each exam](https://github.com/jkaral/eru/issues/47) | ● | | ● |
| 3 | [#48 Take your whole study record with you](https://github.com/jkaral/eru/issues/48) | ● | | |
| 4 | [#49 Correct a word eru misread](https://github.com/jkaral/eru/issues/49) | ● | | |
| 5 | [#51 Compare eru with Gemini Notebook, ChatGPT and Claude](https://github.com/jkaral/eru/issues/51) | ● | ● | |
| 6 | [#50 Website: answer what students search for](https://github.com/jkaral/eru/issues/50) | | ● | |
| 7 | [#52 Offer eru in Claude's plugin directory](https://github.com/jkaral/eru/issues/52) | | ● | |
| 8 | [#54 An end-of-term picture worth sharing](https://github.com/jkaral/eru/issues/54) | | ● | |
| 9 | [#53 Send practice questions to Anki](https://github.com/jkaral/eru/issues/53) | | | ● |

For the owner, and not waiting for #43:

- [#56 Watch 10 students use eru](https://github.com/jkaral/eru/issues/56). The most important one: it can prove the rest of this file wrong.
- [#57 Decide what eru charges for](https://github.com/jkaral/eru/issues/57). The free promise has to be settled before #46 is released.
- [#39 Microsoft Store](https://github.com/jkaral/eru/issues/39). Free, and it removes the warning most Windows users meet first.
- [#58 Spring plan](https://github.com/jkaral/eru/issues/58). The marketing calendar.

Not decided: [#55 What the syllabus covers and your notes don't](https://github.com/jkaral/eru/issues/55) needs evidence from the student sessions.
[#38 Updates inside the app](https://github.com/jkaral/eru/issues/38) matters more with every new user, and still waits for the owner's yes.

## What changed in the market

**Notability already does eru's main job for its own users.** Its [connector](https://support.gingerlabs.com/en-us/articles/18567238-connect-notability-to-claude-chatgpt-and-other-ai-apps)
lets Claude, ChatGPT, Cursor and others read the whole library, including recognized handwriting. It needs the Plus plan or higher, which
was [$19.99 a year](https://www.wrenapp.ai/blog/notability-price) in November. The help page describes it as working, while the
[December update notes](https://apps.apple.com/us/app/id360593530) still said "coming".

**Goodnotes doesn't yet.** Its app for ChatGPT and Claude [creates new documents only](https://support.goodnotes.com/hc/en-us/articles/15790373823887).
But it has the parts: it [answers questions from handwritten notes and makes spaced flashcards](https://www.goodnotes.com/blog/ai-note-taking-apps)
inside its own app. No plan to open the library was found, which doesn't mean there is none.

**The free substitutes got better.**

| Instead of eru | What it does | Where it falls short |
| --- | --- | --- |
| Gemini Notebook (was NotebookLM) | Free, [reads scanned PDFs](https://getsidenote.app/blog/notebooklm-cant-read-scanned-pdfs), makes quizzes | 50 sources in a free notebook. Messy writing is unreliable, says a competitor. Updating PDFs by itself isn't documented |
| Claude with Google Drive | On every plan | [Reads text only](https://support.claude.com/en/articles/10166901-use-google-workspace-connectors.md), so it depends on the rough text hidden in the PDF |
| ChatGPT with a file attached | [Reportedly reads pictures in PDFs since October](https://getsidenote.app/blog/why-cant-chatgpt-read-my-pdf) | One file at a time |
| Small open-source connectors | Goodnotes and Notability versions exist | 0 to 4 stars on GitHub, and the Goodnotes ones are mostly Mac only |
| Doing nothing, or rereading | Free and familiar | No idea what is due |

**So stop saying, or never say:** "AI apps can't read handwriting", "the only", "the first". **Safe to say:** one place for all your notebooks, kept up to
date, read on your own computer, with whichever AI app you have.

### What this means for who comes first

1. **Students who write in Goodnotes on a tablet and have a laptop.** Goodnotes doesn't let their AI apps read what they wrote.
2. **Students with notes in more than one app.** No notes app wants to solve this.
3. **Notability users without Plus.** Don't aim at those who have it.

How many students that is can't be said honestly. Goodnotes claims [25 million monthly users](https://www.goodnotes.com/for-ai-assistants) of all kinds.
No reliable share was found for students who write on a tablet, or who have an AI app on their computer. That second number is probably the tightest limit,
which is one more reason for #46.

## The moat

### What isn't one

| | Why not |
| --- | --- |
| Reading handwriting | The model is public. A better one comes out every few months |
| Connecting to AI apps | Notability did it. Goodnotes can |
| Quizzes and flashcards | Goodnotes, Notability and Gemini Notebook have them |
| The code | MIT: anyone may copy it |
| Being on the computer | Any app can add that. Alone it isn't enough |

Investors who write about this agree on the main point: [the AI itself isn't what protects a product](https://podscripts.co/podcasts/a16z-podcast/why-ai-moats-still-matter-and-how-theyve-changed),
and being the place where the record is kept can. [NFX](https://nfx.com/post/ai-defensibility) adds that early companies have few defences, and that speed comes first.

### What could become one

Judged with Hamilton Helmer's seven powers. The ratings are judgement.

| Power | Now | Later | What builds it |
| --- | --- | --- | --- |
| **Switching costs**: the student's record | None | The strongest, after about one term | #46, #47, #49 |
| **Counter-positioning**: rivals would hurt themselves by copying it | Real | Real while eru stays neutral | #43, #48 |
| **Brand**: trusted with private notes | None | Slow. One broken promise ends it | #48, #51, #57 |
| Process: a tested way to improve reading | A start | Possible | `factory/` |
| Network effects | None | Only if students share something | Not now |
| Scale, or something only eru owns | None | Unlikely | |

**The record.** Anyone can read a student's PDFs again. Nobody else can know that they failed the same induction question twice, fixed page 12, and
have an exam on April 21. There is evidence that such history is useful: Anki's scheduler, tuned to a person's own reviews, predicted better than the
standard settings for [84.3% of collections](https://expertium.github.io/Benchmark.html). That is about flashcards. Whether it holds for notebooks is unknown.

**Neutrality.** Goodnotes gains nothing by reading Notability files. OpenAI gains nothing by helping Claude. eru can do both. That is
reasoning about their interests, not something they have said. It also has a limit: whoever controls the source can close it. So eru reads official
backups, not private file formats, and works with several notes apps.

**Don't lock anyone in.** It sounds like it works against a moat, but the record only gets built if people trust the place it's kept in.
Granola [closed the local file](https://www.getvoibe.com/resources/granola-encrypted-notes.md) that other tools read, and was criticised for it (a competitor's account).
Students should stay because their record is useful in eru, and be able to leave with it (#48).

**What works against it.** Students graduate, so eru needs new ones every year. And one person maintaining eru is a risk to its users: Anki's creator
[handed the project over](https://forums.ankiweb.net/t/ankis-growing-up/68610) in 2026, citing stress. Open code and a full export are the answer to "what if eru stops?"

### How to tell whether it's working

- After a term, do students with a longer record come back more than new ones?
- If Goodnotes opened its library tomorrow, would the 10 test students still open eru? Ask them (#56).

If both answers are no, there is no moat, and eru is a good free tool. That is fine to know.

## What makes it worth paying for

### Nobody pays for "your AI can read your notes"

- A vendor's survey found [11% of students paying for an AI service](https://www.flytedesk.com/insights/student-ai-usage-a-market-forming-in-real-time-on-campus), and 60% who wouldn't
  consider it (1,575 students, May 2025).
- Notability includes it in a $20-a-year plan, along with a whole notes app.
- On Goodnotes' own board, letting students [use their own AI subscription](https://feedback.goodnotes.com/forums/191274-customer-suggestions-for-goodnotes-apple/suggestions/51591650--ai-connectivity-external-ai-use-mcp-or-api)
  has 5 votes. [Reminders](https://feedback.goodnotes.com/forums/191274-customer-suggestions-for-goodnotes-apple/suggestions/19097443-introduce-a-reminder-date-time-feature-within) have 1,086. Older ideas
  have had longer to collect votes, but the gap is large.

### The job worth money: "am I ready for this exam?"

| What students say or do | Source |
| --- | --- |
| 60% have avoided going over their notes because they were messy | [Notability survey](https://www.businesswire.com/news/home/20260728014278/en/Gen-Z-to-AI-Organize-My-Notes-Dont-Write-Them), 503 US students, July 2026 |
| 43% often finish an assignment without understanding it | [Notability survey](https://www.mactech.com/2026/12/10/study-students-still-prefer-handwriting-notes-to-ai-generated-anything/), 524 US students, October 2026 |
| 79% would rather have an AI study assistant than one that gives answers | Same |
| 46% use AI to study for exams or quizzes | [Inside Higher Ed](https://www.insidehighered.com/news/students/academics/2025/08/29/survey-college-students-views-ai), 1,047 US students, July 2025 |
| 57% of those who use Notability's quizzes are still active in week eight, against 37% of all users | [Anthropic's customer story](https://claude.com/customers/notability). Keen students choose quizzes, so it isn't proof |

The learning research points the same way:

- **Testing yourself beats rereading**: [g = 0.50 and 0.70](https://pmc.ncbi.nlm.nih.gov/articles/PMC10409703) in two meta-analyses.
- **Spreading it out beats cramming**: [d = 0.54 in classrooms](https://pmc.ncbi.nlm.nih.gov/articles/PMC12189222/), with large differences between studies.
- **Being handed answers can hurt.** Students who lost access to a plain AI tutor [did 17% worse](https://ideas.repec.org/a/nas/journl/v122y2025pe2422633122.html) than those who never had it.
  A version with guard rails mostly avoided that. So eru asks first and shows the page after.

None of this tested eru, or quizzes made from a student's own handwriting. **Never promise better grades.** The honest line is: "Practise from your own pages, spread out until the exam."

### What to charge

**Recommendation: "eru for exams", $25 once.** The decision is the owner's, in #57.

| Free, always | Paid |
| --- | --- |
| Everything in 0.8: reading, search, AI apps, dashboard, reviews, lessons | Practise and exam plans for every course |
| Saving and moving your record | Saving questions for Anki |
| Practise and exam plan for one course | |

Why this shape:

- **The student feels the value before paying.** One course is a real exam, not a trial that runs out. In education apps only
  [28.5% of first payments](https://www.revenuecat.com/state-of-subscription-apps-2026-education) come on the first day.
- **Once fits a program that runs on your own computer.** eru has no server to pay for, and "no subscription" is something its rivals can't easily say.
- **The price has company.** [AnkiMobile is $24.99 once](https://www.mindomax.com/quizlet-plus-cost), Notability Plus $19.99 a year, [Goodnotes Pro $35.99 a year](https://www.goodnotes.com/pricing).
- **Nothing is taken away.** Notability tried that in 2021 and [reversed it](https://macrumors.com/2021/11/03/notability-changes-subscription-strategy-outcry) after an outcry.

What it could bring in, at the [2.1% median](https://www.revenuecat.com/state-of-subscription-apps-2026/) for free apps with a paid version, and $23.25 left per sale after
[5% + $0.50](https://flaviocopes.com/payment-provider-fees/), before tax:

| Downloads | Sales | Left over |
| ---: | ---: | ---: |
| 1,000 | 21 | $488 |
| 10,000 | 210 | $4,883 |
| 50,000 | 1,050 | $24,413 |

That rate comes from phone apps with subscriptions, so it's an example and not a forecast. The closest case, a one-person Mac app that transcribes on the computer,
[made about $100,000 from 57,574 downloads](https://startupsemail.substack.com/p/100000-revenue-with-a-simple-mac), or $1.74 each. Either way,
reach limits the income much more than the price does. $1,000 a month would take about 43 sales, or 2,000 new downloads every month.

**Turned down:** selling access to AI apps (Notability bundles it), a monthly plan (no running costs to justify it), ads or selling data (ends the trust), and
paid cloud sync (the owner's rule, though it is what [Obsidian mostly lives on](https://everstood.com/teardowns/obsidian), by an outside estimate).

## How to market it

### The position

> For students who write their notes by hand, eru is the practice partner that has read all of them. It asks you about your own pages, remembers what you didn't know, and
> works across your notes apps and the AI apps you already have. It runs on your computer.

- **Now, with 0.8:** keep "Your AI has never read your notes". It is true for the first audience, and says the problem in one line.
- **Once #46 is out:** test it against "Practise from your own pages". Ask the students in #56 to say back what eru does.
- **Privacy is a reason to believe, not the headline.** The evidence disagrees: 18% of [UK students](https://www.hepi.ac.uk/wp-content/uploads/2026/03/HEPI-Report-199-Gen-AI-Survey-2026.pdf)
  name it as a reason to use AI less, while 76% in Notability's survey wouldn't share their notes with an AI tool. With an AI app connected, the pages it looks up do leave the computer. Only Practise is fully local, so
  only there can eru say "nothing leaves your computer".

### The funnel, and where it leaks

Finding eru → downloading it on a computer → the security warning → backup from the tablet → the handwriting download → an AI app → the first answer.

Seven steps is a lot. More visitors won't fix that, so in this order: remove the warning (#39), drop the AI app as a requirement (#46), and only then spend time on reach.
The first good moment should come within ten minutes, from **one** notebook, before all handwriting is read.

### Channels

| Channel | Why | Evidence | When |
| --- | --- | --- | --- |
| **Classmates, in person** | Quizlet began with [seven classmates](https://betterworld.mit.edu/spectrum/issues/summer-2009/quiz-yourself/), Turbo AI with [friends](https://techcrunch.com/2025/10/23/20-year-old-dropouts-built-ai-notetaker-turbo-ai-to-5-million-users) | Good, but only from winners | January |
| **Microsoft Store** | Found by searching, and no warning | Free. Traffic unknown | January |
| **One video format, weekly** | Handwriting and pixel plants are recognisable on screen | Weak for a program that needs a computer: [one founder's story](https://www.indiehackers.com/post/how-this-chrome-extension-acquired-150k-users-with-tiktok-2bec088c92) | February |
| **Pages that answer a search** | Goodnotes' gap is exact and can be checked | Few good results today. Volume unknown | February |
| **Claude's plugin directory** | [Shows installs](https://claude.com/docs/plugins/submit), eru's first real user count | Traffic unknown | March |
| **One trusted small voice** | A single newsletter [beat 150 other partners](https://review.firstround.com/how-notion-does-marketing-a-deep-dive-into-its-community-influencers-growth-playbooks.md) for Notion | One company's claim | After #46 |
| **Online communities** | They already know how to connect an AI app | Reach developers more than students | One at a time, after the sessions |

Not now: ambassadors, paid creators, ads. They come after students stay.

**The one video:** "I asked my own notes." A question on screen, the messy page, the answer in the student's words, on a laptop. Fifteen to thirty seconds, the same every week. Always "I made this".

### Psychology, used honestly

| Idea | Use it here | Don't |
| --- | --- | --- |
| **Fresh starts.** Students' gym visits rose [47% at the start of a semester and 33% at the start of a week](https://faculty.wharton.upenn.edu/wp-content/uploads/2014/06/Dai_Fresh_Start_2014_Mgmt_Sci.pdf) | Post and offer the study plan in the first week of term and on Mondays | Expect the same numbers here |
| **Loss aversion.** The wilting plant | Wilt slowly, recover fast, never lose progress | Use a dying plant to sell something, or to scold |
| **Streaks.** One Duolingo change raised two-week retention by [3.3%](https://blog.duolingo.com/improving-the-streak) | Keep it in the background | Build the product on it |
| **Showing a flaw** makes the rest believable | "It will get some words wrong. Here is the page." | Hide the limits in the questions |
| **People value what they helped make** | Corrections (#49), `??` marks, their own garden | Add work before the first result |
| **Now beats later** | A result from one notebook in ten minutes | Lead with "by the end of term" |
| **Free makes people ask what the catch is** | Answer it: open code, no account, one paid extra | Say "free forever" about something that may cost money |
| **What others do** | Real download counts, and students who agreed to be quoted | Invented numbers, fake scarcity, unlabelled ads |

That last row matters this month: the UK's ad regulator [ruled against three AI study apps](https://www.itv.com/news/2026-12-08/watchdog-bans-misleading-ai-revision-ads-shared-by-educational-influencers), including Turbolearn,
for unlabelled influencer ads and grade claims without evidence. An honest tone now sets eru apart.

### Four advisors who disagree

A simulation from general knowledge of their books, not quotes. None of them has seen eru.

| Lens | What it says about eru |
| --- | --- |
| **April Dunford** (positioning) | Start from what students would use instead. Against Gemini Notebook, "reads your notes" is a tie. "Every notebook, remembers what you didn't know" isn't |
| **Seth Godin** (smallest audience) | Make ten Goodnotes students love it so much that they show it. Ignore everyone else |
| **Alex Hormozi** (the offer) | The result is good, but the wait and the effort ruin it. Cut setup before you touch the price |
| **Byron Sharp** (the dissenter) | Loyalty follows size. Reach many light users, and be easy to recognise and easy to find |

**Godin against Sharp** is depth against reach. With no users yet, depth wins, until 4 of 10 students still use eru on day 21. Then Sharp is right, and the pixel plants, the same in every video, are how
people will remember eru. **Dunford against Hormozi** is what to fix first, the message or the setup. The setup, because students who can't get through it never test the message.

## When to change this plan

| If this happens | Then |
| --- | --- |
| Goodnotes lets AI apps read its library | Drop "connect Goodnotes" from the message that day. Lead with practice and notes from several apps |
| Fewer than 4 of 10 students still use eru on day 21 | Stop marketing and find out why |
| eru loses the comparison in #51 on reading | Stop selling reading. Use the best free reader available and compete on practice |
| Students use Practise, but nobody pays | Stay free and offer a way to support eru |
| Students won't practise without an AI app | #46 was the wrong bet. Go back to the connected apps, where Notability is the rival |

Once a month, check Goodnotes' and Notability's help pages above, and whether Gemini Notebook updates PDFs by itself.

## What this research couldn't settle

- Reddit blocked automated reading, so its students aren't in here. Nor are App Store reviews.
- Several numbers come from companies about themselves, or from competitors: Notability, Goodnotes, Turbo AI, Flytedesk, Sidenote. They are linked, so judge for yourself.
- Pages were read with a tool that summarises them. The facts that the conclusions rest on most, about Goodnotes, Notability and conversion rates, were checked a second time.
- Nothing was found on how many people search for these questions, how many installs a directory brings, or whether shared pictures bring users to a study tool.
- Licensing and trademark remarks are general knowledge, not legal advice.

# Product Marketing Context

**Document version:** v3
**Last updated:** 2026-12-26

Drafted from the code, the README and the website, for the owner to correct. Lines marked (guess) have no evidence from users yet.

## Product Overview
**One-liner:** eru lets your AI apps answer from your own handwritten notes.
**What it does:** Reads Goodnotes, Notability and Obsidian notes on the student's computer, makes them searchable for AI apps over MCP, and shows what to look at next.
**Product category:** Study tool for students who take notes by hand and use AI
**Product type:** Desktop app, Windows, macOS and Linux
**Business model:** Free, open source (MIT). A paid part for exams is proposed, not decided (#57)

## Target Audience
**Primary use case:** Getting help from an AI app that knows what was covered in *this* class.
**Jobs to be done:**
- Quiz me on what I wrote, not on the subject in general
- Find the page I half remember
- Tell me what I've left alone for too long

**First audience:** students who write in Goodnotes on a tablet and have a laptop. Then those with notes in more than one app. Not Notability
Plus users: Notability's own connector already does this for them.

## Problems & Pain Points
**Core problem:** The notes took hours, and the AI app has never seen them, so it answers like a textbook.
**Why alternatives fall short:**
- Photographing or pasting pages into a chat: slow, one page at a time, every time
- Rereading: no sense of what is due (guess: the most common alternative is doing nothing)
- Cloud note tools: the notes have to be uploaded

## Competitive Landscape
Checked 2026-12-26, with sources in `STRATEGY.md`. Check again before repeating any of it in public.
- **Notability's connector:** reads the whole library, handwriting included. Only its own notes, from the Plus plan up
- **Goodnotes' app for ChatGPT and Claude:** only creates new documents. Could change at any time
- **Gemini Notebook:** free and reads scanned PDFs. Sources are picked by hand, 50 in a free notebook
- **Claude with Google Drive:** reads text only, so it depends on the rough text in the PDF

## Differentiation
- Reads handwriting and diagrams, and passes on the picture itself
- Everything runs on the student's computer
- Works with the note app and the AI app they already have

## Objections
| Objection | Response |
|-----------|----------|
| Who sees my notes? | The index stays on the computer. The AI app you choose receives the pages it looks up |
| My computer warns me about it | True: eru isn't code-signed yet. Say so before they meet the warning |
| Does it work with the ChatGPT or Claude website? | No, it needs their desktop apps. Say so next to the download, not only in the questions |
| Will it read my writing? | Neat writing works best. The AI app can also see the page |

**Anti-persona:** people who only use AI in the browser, or only have a tablet

## Switching Dynamics
**Push:** generic answers, pasting pages. **Pull:** answers from your own page. **Habit:** rereading before the exam. **Anxiety:** privacy, setup, the install warning

## Brand Voice
Plain, short, honest about limits. See `DESIGN.md`. **Avoid:** MCP and other jargon above the fold, naming one AI brand as if eru belonged to it, "AI apps can't read handwriting" (no longer true), any promise about grades

## Proof Points
No users or reviews to quote yet, and none may be invented. The proof is the product: the scene people can press, and the film.

## Goals
**Key action on the website:** download. **First value in the app (guess):** an AI app has answered one question from the notes.
eru collects no usage data, so neither can be measured inside the app. Download counts per release are on GitHub.

## Decisions
- **Order of the page:** why (hero, three reasons), what (three steps), try it, see it, download, questions. The strongest alternative is doing nothing, so the page opens with the gap, not with features.
- **The dashboard opens with one thing to do now**; figures about the past come below it. New users see the steps left until the first answer, with the notes they added already counted.
- **First run asks for the notes first.** The name is an optional field on that screen, not a step of its own.

- **Backup comes before opening eru** in every set of steps. Goodnotes has to stay on the screen until its first backup is done, and eru finds nothing before that.
- **The big button in the first step uses the folders eru found.** Before, people could press Next four times and end up without notes. "Not now" is next to it.

## Learnings
Nothing from users yet. From walking through it (2026-12-26): the biggest losses came after the click on Download, not before it. To test first, by asking 5 students: the headline "Your AI has never read your notes" against the earlier "Your handwritten notes, for any AI agent".

## Changelog
- v3 (2026-12-26): competitors, first audience and claims to avoid, from the research in `STRATEGY.md`
- v2 (2026-12-26): review of the website, README and first run
- v1 (2026-12-26): first draft

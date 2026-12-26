# Product Marketing Context

**Document version:** v1
**Last updated:** 2026-12-26

Drafted from the code, the README and the website, for the owner to correct. Lines marked (guess) have no evidence from users yet.

## Product Overview
**One-liner:** eru lets your AI apps answer from your own handwritten notes.
**What it does:** Reads Goodnotes, Notability and Obsidian notes on the student's computer, makes them searchable for AI apps over MCP, and shows what to look at next.
**Product category:** Study tool for students who take notes by hand and use AI
**Product type:** Desktop app, Windows, macOS and Linux
**Business model:** Free, open source (MIT)

## Target Audience
**Primary use case:** Getting help from an AI app that knows what was covered in *this* class.
**Jobs to be done:**
- Quiz me on what I wrote, not on the subject in general
- Find the page I half remember
- Tell me what I've left alone for too long

## Problems & Pain Points
**Core problem:** The notes took hours, and the AI app has never seen them, so it answers like a textbook.
**Why alternatives fall short:**
- Photographing or pasting pages into a chat: slow, one page at a time, every time
- Rereading: no sense of what is due (guess: the most common alternative is doing nothing)
- Cloud note tools: the notes have to be uploaded

## Differentiation
- Reads handwriting and diagrams, and passes on the picture itself
- Everything runs on the student's computer
- Works with the note app and the AI app they already have

## Objections
| Objection | Response |
|-----------|----------|
| Who sees my notes? | The index stays on the computer. The AI app you choose receives the pages it looks up |
| My computer warns me about it | True: eru isn't code-signed yet. Say so before they meet the warning |
| Will it read my writing? | Neat writing works best. The AI app can also see the page |

**Anti-persona:** people who only use AI in the browser, or only have a tablet

## Switching Dynamics
**Push:** generic answers, pasting pages. **Pull:** answers from your own page. **Habit:** rereading before the exam. **Anxiety:** privacy, setup, the install warning

## Brand Voice
Plain, short, honest about limits. See `DESIGN.md`. **Avoid:** MCP and other jargon above the fold, naming one AI brand as if eru belonged to it

## Proof Points
No users or reviews to quote yet, and none may be invented. The proof is the product: the scene people can press, and the film.

## Goals
**Key action on the website:** download. **First value in the app (guess):** an AI app has answered one question from the notes.
eru collects no usage data, so neither can be measured inside the app. Download counts per release are on GitHub.

## Decisions
- **Order of the page:** why (hero, three reasons), what (three steps), try it, see it, download, questions. The strongest alternative is doing nothing, so the page opens with the gap, not with features.
- **The dashboard opens with one thing to do now**; figures about the past come below it. New users see the steps left until the first answer, with the notes they added already counted.
- **First run asks for the notes first.** The name is an optional field on that screen, not a step of its own.

## Learnings
None yet. To test first, by asking 5 students: the headline "Your AI has never read your notes" against the earlier "Your handwritten notes, for any AI agent".

## Changelog
- v1 (2026-12-26): first draft

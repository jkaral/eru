# eru

**Your AI has never read your notes. eru lets it.**

You took the notes by hand, and your AI app answers like a textbook because it has never seen them. eru reads your Goodnotes, Notability and Obsidian notes on your own computer, handwriting included, and lets Claude, ChatGPT, Cursor and other AI apps look things up in them.

[![eru's website: stop letting your agents guess the material](site/img/share.png)](https://jkaral.github.io/eru/)

Ask things like:

- "Explain Dijkstra the way I wrote it in my notes."
- "Quiz me on the pages I marked with ??."
- "What did I study this week, and what have I left alone for too long?"

It's free, and there is no account. eru never changes your files, and your notes stay on your computer, except for the pages your AI app looks up: those go to that app's AI service, like anything else you type into it.

You need a computer (Windows, macOS or Linux) and an AI app installed on it. chatgpt.com and claude.ai in a browser can't reach programs on your computer.

## Quick start

**1. Install eru.** One download, nothing else to install:

| Your computer | Download | Then |
|---|---|---|
| Windows 10 or 11 | [eru-windows-setup.exe](https://github.com/jkaral/eru/releases/latest/download/eru-windows-setup.exe) | Open it and follow the steps. |
| Mac (Apple or Intel) | [eru-macos.dmg](https://github.com/jkaral/eru/releases/latest/download/eru-macos.dmg) | Open it and drag eru into Applications. |
| Ubuntu 22.04+, Debian 12+ | [eru-linux-x64.deb](https://github.com/jkaral/eru/releases/latest/download/eru-linux-x64.deb) | `sudo apt install ./eru-linux-x64.deb` |

eru doesn't have a paid publisher certificate yet, so your computer warns you the first time:

- **Windows:** "Windows protected your PC". Click **More info**, then **Run anyway**.
- **Mac:** open eru once and close the warning. Then go to **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to eru.

<details>
<summary>Without an installer (any Linux, or only the command line)</summary>

Download `eru-windows-x64.zip`, `eru-macos-apple-silicon.tar.gz`, `eru-macos-intel.tar.gz` or `eru-linux-x64.tar.gz` from the [latest release](https://github.com/jkaral/eru/releases/latest), unpack it, and move `eru` somewhere permanent (for example `~/bin` or `C:\Tools`). On a Mac, run `xattr -d com.apple.quarantine ./eru` once.
Running it without a command opens eru in your browser.
</details>

**2. Turn on backups in your note app** (once):

- *Goodnotes:* on your iPad, menu in the top right corner → Cloud & Backup → **Automatic Backup** → Google Drive (or Dropbox / OneDrive), format **PDF**. Keep Goodnotes on the screen until the first backup is done. This is separate from iCloud Sync and doesn't use iCloud storage.
- *Notability:* Settings → Connectors → **Auto-Backup** → Google Drive, Dropbox or OneDrive, format **PDF**.
- *Obsidian, Notable, Logseq:* nothing to do, your vault is already a folder.

For Goodnotes and Notability, also install the desktop app of the cloud service you chose, so the files reach your computer. (Or [connect Google Drive directly](#google-drive-sign-in).)

**3. Open eru** from the Start menu or Applications. In its window you can add your notes folders, connect your AI apps, read your notes and see your study stats. Your AI apps can use your notes even when the window is closed.

Prefer the terminal? Run setup instead:

```sh
eru setup            # from a zip: ./eru setup, or .\eru.exe setup on Windows
```

It finds your note folders by itself (Goodnotes and Notability backups in Google Drive, OneDrive, Dropbox or iCloud Drive, and Obsidian vaults), offers to connect Google Drive directly, connects Claude Desktop, Cursor and Claude Code if you have them, and indexes your notes. Then restart your AI app.

From then on, whenever eru or your AI app is open, eru keeps your notes up to date in the background. `eru status` shows what's indexed.

On Windows and Mac you can turn on **Keep eru running** in Settings. eru then starts with your computer and stays next to the clock when you close its window, so new notes come in without opening anything. Its menu shows when your notes last changed, or what needs your attention, such as a notes folder it can't open. (The Microsoft Store version can't do this yet.)

<details>
<summary>Doing it by hand instead</summary>

```sh
eru init "<notes folder>" "<another folder>"
eru connect claude-desktop      # or cursor, claude-code
eru index
```
</details>

## Handwriting

eru reads handwritten pages on your own computer. Pick whichever fits:

| Reader | Where | Setup |
|---|---|---|
| **Built-in (LightOnOCR-3 0.8B)** | Mac, Windows, Linux | Click **Download handwriting reader** in eru's Settings (or `eru reader download`). One download, about 1 GB, and about 1.4 GB of memory while it reads; if it's interrupted, it continues where it stopped. Nothing else to install. |
| **Windows text recognition** | Windows | None: built into Windows. Rough on handwriting, so eru reads the pages again once you download the built-in reader. |
| **Apple Vision** | Mac | None: built into macOS. Reads handwriting but doesn't describe diagrams. |
| **Ollama** | Mac, Windows, Linux | Optional, if you already use it: `ollama pull qwen3-vl:8b-instruct` (larger and more accurate). Plain `qwen3-vl:8b` works too, but it thinks about every page first and is much slower. |

eru picks automatically (built-in, then Ollama, then the one that comes with your Mac or Windows). Goodnotes PDFs contain Goodnotes' own handwriting recognition, which is rough, so eru uses its own reading instead. On pages where Goodnotes found more than 200 characters (without spaces), eru keeps that text too and adds its own reading after it. If eru can't read a page, Goodnotes' text stays. Each page is read once and remembered. Reading runs on your CPU, so the first pass over a big notebook can take a while: expect from half a minute to two minutes per page on a laptop, depending on how much is written. It waits until you haven't touched the computer for 3 minutes and it is plugged in, and stops when you come back; click **Read handwriting now** in Settings if you don't want to wait. (On Linux it only waits for the power cable.) To check yours, run `eru reader test notes.pdf --page 3`.

You don't have to wait for that. Your notes are usable at once with the text they already have, and eru reads the rest in the background: pages without any text first, then pages where Goodnotes' own text makes no sense, which is mostly math and science. Pages where that text is good enough are read when you or your assistant opens them. Until a page is read, your assistant gets its picture along with the text. It can save what it reads there, and from then on that page is searchable for all your AI apps. Settings shows how many pages were read that way and can remove those readings.

When the first result of a search is a handwritten page, eru also sends the page image itself, so your assistant sees your exact writing and diagrams.

To choose a reader yourself, edit the config file (`eru status` shows where it is):

```toml
[reader]
backend = "builtin"          # auto | builtin | apple | windows | ollama | none
```

### Search by meaning

Turn on **Search by meaning** in Settings to find pages that say the same thing in other words, for example a page about Dijkstra when you search for "cheapest route". It is one 37 MB download (bge-small-en-v1.5) and runs on your computer. It works best with English notes.

## Your AI apps

Open **AI Apps** in eru's window and click **Connect**, or run `eru connect <app>`. eru then says what the app needs: quit Claude Desktop and ChatGPT completely and reopen them, restart Cursor, reload VS Code, or start a new session or chat in the others. **Test** starts eru the way the app does and checks that it answers.

| App | Command | Notes |
|---|---|---|
| Claude Desktop | `eru connect claude-desktop` | |
| ChatGPT desktop app, Codex | `eru connect chatgpt` | They share one settings file (`~/.codex/config.toml`) |
| Cursor | `eru connect cursor` | |
| Claude Code | `eru connect claude-code` | |
| VS Code (Copilot) | `eru connect vscode` | |
| Gemini CLI | `eru connect gemini-cli` | Only uses eru in folders you trust; it asks when you open one |
| Grok Build | `eru connect grok` | Also uses the eru you connected to Claude Code or Cursor. Disconnecting it stops that too |
| Muse Code | `eru connect muse-code` | Only uses eru in folders you trust; it asks when you open one |
| OpenClaw | `eru connect openclaw` | Everyone you let message your OpenClaw can ask about your notes |
| Anything else with MCP | | Copy the settings from **AI Apps** |

chatgpt.com and claude.ai in a browser can't reach programs on your computer. Use their desktop apps, or click **Create Report** and paste the report into the chat.

| Tool | What your assistant gets |
|---|---|
| `get_study_overview` | One answer with what changed lately, your courses, lessons and exams with dates, reviews due and weak spots |
| `search_notes` | Matching pages with highlighted excerpts, plus the page image when the first result is handwritten |
| `read_notes` | The full text of a notebook or some of its pages, with page images when asked, or while their handwriting is still being read |
| `list_notebooks` | Every notebook, how many pages it has, how many of those are handwritten, and when it last changed |
| `get_lessons` | Your courses and lessons, with status, dates and where the notes are |
| `save_lessons` | Adds or updates lessons, when you ask for it |
| `mark_reviewed` | Notes that you went over a notebook |
| `save_reading` | Saves what a handwritten page says, after it read the page's picture |
| `save_questions` | Saves questions about your notes, which eru asks you again later under Review |
| `save_confidence` | Saves how well you knew a topic, from 0 to 100, after it quizzed you |
| `get_recent_study_activity` | Which notebooks changed and when, how many pages changed, and notebooks you haven't reviewed lately |
| `get_weak_spots` | Pages you revised many times or marked with `??`, `#review`, `review:` or words like “I don’t get this”, and topics you aren't sure of yet |

When an app connects, eru also tells it which notebooks changed in the last week and which are due for review. Many apps connect once, when you open them.

Apps that show MCP prompts also get `quiz-me`, `explain-from-my-notes` and `plan-my-week`.

**AI Apps** lists what each app looked up in your notes. That list stays on your computer.

## What to look at next

The first time eru opens, it asks what you are studying, which areas matter most and how you like to work: a little often, one catch-up a week, or exams coming up. **Review** uses that to rank your notebooks by how long you haven't opened them: 3 days, a week, 2 weeks, a month or 2 months. Areas that matter most and topics you were shaky on come back sooner. Change your answers any time in **Settings → How you learn**.

It also shows your weak spots. A button opens the page, and the arrows there go to the ones before and after it. After an AI app has quizzed you, or you practise here, it shows how sure you were of the topics you were shaky on and how that changed since the first time. A score an AI app saves is that app's own judgement of your answers. Practising here saves whether you knew it, partly, or not.

## Google Drive sign-in

With Google Drive connected, eru downloads your backups itself, so you **don't need the Google Drive app** on your computer. It asks only for read access, downloads only PDF, Word, PowerPoint, LibreOffice, Markdown and Obsidian Canvas files, Google Docs and Google Slides, and only when they change (it checks every 2 minutes while eru or your AI app is running). It starts with the folders named Goodnotes or Notability, and you choose others in eru's Settings.

Google requires every app that reads Drive to have its own sign-in key. Until eru ships with one, make your own once (about 5 minutes, free):

1. Go to [console.cloud.google.com](https://console.cloud.google.com), create a project (any name, e.g. "eru").
2. **APIs & Services → Library**: search **Google Drive API** and click **Enable**.
3. **APIs & Services → OAuth consent screen** (or "Google Auth Platform"): choose **External**, fill in the app name and your email. Under **Test users** (Audience), add your own Gmail address.
4. **APIs & Services → Credentials → Create credentials → OAuth client ID**, application type **Desktop app**. Copy the **client ID** and **client secret**.
5. Run `eru setup`, paste them when asked, and approve in the browser window that opens. Google will warn that the app is unverified: that's expected for your own key; click **Continue**.

To check for changes right away: `eru drive sync`.

## How it works

AI apps talk to eru through [MCP](https://modelcontextprotocol.io), so any app that supports it can use your notes.

```
note app → Google Drive (or a synced folder) → eru (watch) → SQLite on your computer → eru (serve) → your AI app
```

- PowerPoint and Word files are read directly, without Office: headings, text, tables, formulas and speaker notes. A slide is a page, and a document is one long page. What is written on a slide with a pen, and big pictures with words in them, are read like handwriting: on the slide's own page, or on extra pages behind a document. "[Picture]" stands where a picture is. Files with a password can't be read. LibreOffice's documents and slides (`.odt`, `.odp`) are read the same way. A mind map from Obsidian Canvas is one page: its cards by group, and what the arrows connect.
- PDF pages are rendered to images (pure Rust, no extra software). A page with little typed text is treated as handwritten, and so is one whose text is hidden the way a note app hides its own reading of the handwriting. A scanned article that already has a full reading is left as it is.
- A handwritten page is recognized by its picture, and a typed page by its text and its picture. When that changes, it is logged with the time, and coming back at least three hours later counts as a revision. Pages are recognized by their fingerprint, so they keep their history when you move them or rename a notebook. The review list and weak spots come from that history.
- Several AI apps can run eru at once: only one of them indexes, the others just answer.

## Build from source

You need [Rust](https://rustup.rs), CMake, a C++ compiler and Clang (LLVM). The last three are for the built-in handwriting reader, which takes several minutes to build.

```sh
cargo install --git https://github.com/jkaral/eru eru
```

With `--no-default-features` behind it, eru builds without that reader and needs only Rust and a C compiler.

## Roadmap

- [x] Markdown and typed PDFs, keyword search, revision tracking
- [x] PowerPoint slides (with speaker notes) and Word documents, LibreOffice files, Obsidian Canvas
- [x] Recent changes, neglected notebooks, weak spots
- [x] Handwriting via Apple Vision or Ollama, page images returned to the assistant
- [x] `eru connect` for Claude Desktop, ChatGPT desktop, Cursor, Claude Code and VS Code; prebuilt downloads
- [x] A list of what AI apps looked up
- [x] `eru setup`: finds note folders, connects apps, first index
- [x] Google Drive direct download (no Drive app needed)
- [ ] Ship eru with its own Google sign-in key
- [ ] OneDrive and Dropbox direct download
- [ ] Goodnotes' own database on Mac (no backup needed)
- [x] Windows built-in text recognition (no download needed on Windows)
- [x] Built-in handwriting reader (LightOnOCR-3 via llama.cpp), no Ollama needed
- [x] eru's window: setup, study dashboard, search
- [x] Desktop app with installers for Windows, macOS and Ubuntu
- [ ] No "unknown publisher" warning when installing (Microsoft Store version for Windows, Apple signing for Mac)
- [x] Search by meaning (local embeddings)
- [x] Keeps running next to the clock (Windows and Mac)
- [ ] Apple Notes reader (macOS)
- [ ] Web mode so claude.ai and chatgpt.com in a browser can connect

## License

MIT

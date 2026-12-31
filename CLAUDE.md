# eru

Local app that turns a student's notes (Goodnotes/Notability PDF backups, Obsidian/Markdown) into
context AI apps can use over MCP, plus a study dashboard. Everything runs on the user's computer:
no cloud APIs (the owner's requirement). Rust, one binary, Windows/macOS/Linux.

**Before changing how anything looks or reads, read `DESIGN.md`** (the owner's taste; it wins over general advice).
The owner's plans are private and not in this repository. **Before planning or building anything, read the owner's plan** and build toward it. It is in the project's shared files, at `strategy/STRATEGY.md`, with one file per job in
`strategy/issues/`. If a job doesn't fit the plan, say so before starting. If you can't open the plan, ask the owner; don't guess.
Never put plans, prices, rivals or the reasons for an order of work in code,
commits, issues or pull requests: say what a student would notice and how it was tested.
`.agents/product-marketing.md` says who eru is for and why the website and dashboard are ordered as they are.

## Commands

- `eru` (no args) / `eru ui`: local web window at 127.0.0.1 (first-run questions, dashboard, review, AI apps, settings with the notebook list, search)
- `eru setup`: terminal setup; `eru index`, `eru watch`, `eru serve` (MCP over stdio), `eru status`
- `eru connect|disconnect claude-desktop|chatgpt|cursor|claude-code|vscode|gemini-cli|grok|muse-code|openclaw`, `eru reader download`, `eru reader test <file>`, `eru drive login|sync`

## Code map (src/)

- `ingest.rs`: finds files, skips unchanged (size+mtime), extracts in parallel (rayon) and saves all pages at once with the text there is.
  Then it reads handwriting page by page (pages someone just opened, pages without text, areas that matter most, newest), looking for changed files every 5 minutes.
  Slow readers skip pages whose own text is mostly ordinary words (`readable`) until someone opens them (`read_opened`, which `watch.rs` calls every 3 seconds).
  A file gets the reader's name only when all its pages are read; until then it is tried again. Forgets deleted files, but not when their whole drive is missing
- `idle.rs`: is the computer free (not used for 3 minutes, plugged in)? Slow readers wait for that, and stop in the middle of a page and free
  their memory when the user comes back (`Pace` in `ingest.rs`). The owner complained about eru slowing their laptop down, so keep it light.
  "Read handwriting now" and `eru index` don't wait
- `office.rs`: text of .docx and .pptx (zip and XML). A slide is a page with its speaker notes, a document is one page.
  Their notebooks keep the file ending in the name, so slides and the same lecture as a PDF stay apart.
  `office/pictures.rs` draws ink and big pictures on sheets for the handwriting reader (not the slide's own text). What is read goes
  behind the slide's text and the line `IN_PICTURES` or `BY_HAND`; the reader's descriptions of photos are thrown away
- `pdfscan.rs`: visible vs invisible (OCR) text per page decides which pages need handwriting reading.
  Goodnotes stores poor handwriting OCR as invisible text; scanned articles keep their OCR.
- `render.rs`: PDF pages to PNG (hayro, pure Rust). Of a PDF that changed, only the pages that are drawn from something else than last time are drawn again (`render/same.rs`)
- `reader.rs`: handwriting readers (auto order: built-in, Ollama, then Apple Vision or Windows.Media.Ocr); results cached by image hash.
  The Windows one is rough: it never replaces text a page already has, and its pages are read again by a better reader
- `vlm.rs`: built-in reader, LightOnOCR-3 0.8B via llama.cpp (`llama-cpp-2`, feature `builtin-reader`, default on).
  Model downloads to `<data_dir>/models`. Whoever still has the old one (Qwen3-VL 2B) keeps it until they download this one.
  Chosen by the owner in Dec 2026 after tests on five of their pages. It uses half the cores: with a thread on every core, reading
  all but stops as soon as another program needs one. `eru reader test --model qwen3-vl|glm-ocr` compares other models
- `llama.rs`: what the two models share: starting llama.cpp once, and downloads that continue where they stopped
- `embed.rs`: search by meaning (bge-small-en-v1.5, 37 MB, optional download), mixed with keyword search. `ALIKE` was set by
  measuring: related pages score 0.58 to 0.73, unrelated ones up to 0.52
- `finding.rs` finds formulas however they are written, notebooks by name, and words in Chinese, Japanese, Korean and Thai; `spelling.rs` finds words with a letter wrong
- `prep.rs`: makes the built-in reader fast: crops blank paper, sizes the image, stops the model when it loops.
  Time per page grows with image tokens and output length; `eru reader test <file> --page N` measures both.
  Words the model gave less than an even chance get "[?]" behind them (`mark_unsure`), and AI apps are told what that means
- `db.rs`: SQLite (pages, events, files, read_cache, FTS5). Sessions come from edit events and say when notes changed, never how long someone studied (a backup can bring in weeks of pages at once).
  A handwritten page counts as revised when its picture changes, not when it is read better.
  `reviews` holds "Reviewed" clicks, `recalls` the scores AI apps save, `asked` the opened pages to read next.
  Text an AI app saved is in `read_cache` with a reader called `ai:<app>`; it wins over every other reader. `kept` holds small notes between eru
  processes. The schema is prepared once per process
- `history.rs`: recognizes pages by their hash, so study history, scores and lessons follow a page that moved and a notebook that was renamed.
  Files that are gone leave their history (no text) in `gone` for 90 days
- `corrections.rs`: words the student corrected next to the picture of a page. They belong to that picture and count for more than any
  reader or AI app (`settled`). When the page changes, eru reads it again and offers the old correction
- `review.rs`: ranks notebooks by how long they weren't opened, using the study plan (`Plan` in `config.rs`) and those scores.
  Waits of 1, 3, 7, 14, 30, 60 days, shorter for exams, areas that matter most and shaky topics
- `exams.rs`: exam dates (`Area.exam`): spreads a course's notebooks over the days that are left, at most 5 a day, and writes the `.ics` file.
  `review::fitted_wait` keeps every wait within a third of the time until the exam
- `practise.rs`: practising in eru's own window: up to 5 pages, shaky ones first, covered until the student looks. How it went is saved
  in `recalls`, like the scores AI apps give. `questions` holds the ones AI apps leave with `save_questions`, asked instead of the page's first line.
  A practice test is 10 pages mixed from the notebooks of one area; it saves scores, but doesn't count as reviewing
- `lessons.rs`: courses (folders) and lessons (every notebook until someone splits it up). The window has no screen for them: AI apps read and save them
- `server.rs`: the MCP tools and prompts (rmcp). Answers stay under about 1 MB, the most AI apps accept. `whats_new` tells an app what
  changed when it connects. `save_reading` needs the id that came with the page's picture. Every call is
  noted in `agent_calls`, which the AI Apps screen shows
- `connect.rs`: edits each AI app's own settings file. ChatGPT desktop shares `~/.codex/config.toml` with Codex. Claude
  Desktop from the Microsoft Store reads a private copy under `%LOCALAPPDATA%\Packages\Claude_*`, so both are written
- `watch.rs`: one eru process at a time keeps the index up to date (`watch.lock`); it restarts when the settings change
- `http.rs`: the small local web server. It replaced tiny_http, which could leave a request waiting forever
- `ui.rs` + `ui.html`: the window's requests (only answers its own page: Host and Origin are checked) and the single-page UI (vanilla JS, no build step).
  Sections draw at once from what is already loaded, then refresh. `ui.rs` must never make a request wait for a cloud drive
  or Ollama: `slow()` checks those in the background. One strong blue, white panels and buttons with round corners, a ground of small blocks on top, Jersey 25 and Schibsted Grotesk.
  Screens are redrawn after a click, so `flow()` plays the change from what was chosen before (`.glider` is the pill that
  slides). Controls move with `scale` and `translate`, and stay still for people who turn motion off.
  With `--app` it also tells the desktop app whether to stay and how eru is doing (`tell_app`), and `problems` lists what keeps notes from arriving.
  The dashboard opens with `nowPanel()`: the first steps until an AI app has answered (`plan.settled` ends them), then the notebook to open next.
  The ground of blocks is one canvas for all screens (`#ground`, drawn by `site/blocks.js`); `lay()` makes it as long as what lies on it. Notebooks are covers (`cover()`, `spine()`):
  `SUBJECTS` lists their pictures (`PICTURES` in `blocks.js`), `MEANS` finds the one a subject's name asks for, `mix()` gives each subject its own, and `dress()` fills every `.blocks` on the screen.
  Small pictures are pixel art, drawn from text grids in `PIX`. No small headline above a title.
  Loads nothing from the internet: fonts are in `assets/` and `site/fonts/`, icons are Lucide symbols at the bottom of the page
- `update.rs`: asks GitHub once a day for the latest release, unless turned off. The desktop app installs it when asked (`desktop/src/update.rs`)
- `drive.rs`: Google Drive OAuth (PKCE, read-only) and mirror sync; key baked in from
  `ERU_GOOGLE_CLIENT_ID/SECRET` repo secrets at release build time
- `store.rs`: the Microsoft Store version's own data folder and the fixed address AI apps start it by
- `detect.rs`, `setup.rs`, `config.rs`

## Desktop app (desktop/)

- Tauri window around the `eru` program: runs `eru ui --app` next to it and shows its page. Its own Cargo workspace.
  `eru ui` must keep printing its address on the first line; the app reads it, and the `always-on` and `status` lines after it.
- Always-on (Windows and macOS, not the Store version): `stay.rs` is the icon next to the clock, `login.rs` starts eru with the computer.
  Off until the user turns it on. See `desktop/README.md`.
- Installers: `eru-windows-setup.exe`, `eru-macos.dmg` (both Mac types), `eru-linux-x64.deb`. See `desktop/README.md`.
- No extra runtimes: `.cargo/config.toml` builds Microsoft's C++ runtime in, llama.cpp is built without OpenMP,
  and Linux builds run on Ubuntu 22.04 so they start on older systems. Keep all three.

## Website (site/)

- Plain HTML, CSS and JS, no build step, nothing loaded from other sites. To preview: `python3 -m http.server -d site`.
- The look is blue blocks (see `DESIGN.md`). `site/blocks.js` turns a small picture into blocks that stand up, one pixel for each: `Blocks.field` for the big grounds (WebGL, blocks pop up around
  the cursor, draws only while something moves; with `wave` it keeps moving while it is on the screen), `Blocks.piece` for small ones that lie still, `Blocks.logo` for the moving "e" at the top. eru's window uses the same file. Words, pictures and examples are eru's own.
  No invented reviews or users. `site/img/logos/` holds the real logos of apps eru works with, unchanged. Talk about AI agents in general, not one brand.
- The brain at the top (`Blocks.brain`) stands where `.brain` keeps a place for it. It is the only picture whose blocks have colours of their own. Without WebGL or JavaScript the ground is plain blue.
- `img/app.webp` and `img/app-phone.webp` are pictures of the real window with made-up notes. Take them again when the dashboard changes.
- The top bar is liquid glass (`site/glass.js`, a port of github.com/stormaref/LiquidGlassSkill; keep its licence header). It bends the page in Chromium
  and is frosted elsewhere. It is there from the very top of the page. `.dim` turns its letters light over dark sections: add new dark sections there, and white boxes inside them to `white`.
- The apps rows name some that need an extra step (exporting notes, or pasting a report). The line under them and the questions say so; keep that true.
- One path that leads to the download: the claim with a "Get eru" button that names no single system, the window, three promises, what it does, try asking, the apps, download with
  the checklist, questions, the button again. The big button fetches the file and goes to the steps. Facts about limits and privacy live in the questions, each answered in 35 to 40 words.
- Not used any more: `alive.js`, `tiles.js`, `pixels.js`, the pictures of the shelf and the desk, `demo.mp4`, and every font except Jersey 25 and Schibsted Grotesk.
- Download buttons point at `releases/latest/download/<file>`, so they always get the newest release: keep the file names
  in `release.yml` the same, and publish a release before describing new features on the site.
- `privacy.html` must stay true to what the code does: update it (and its date) when eru stores or sends something new.
  Google checks it when it reviews the Drive sign-in. `404.html` links start with `/eru/`, because it is shown at any address; change them if the site moves.
- `.github/workflows/site.yml` puts it online with GitHub Pages (started by hand). `site/img/share.png` is the link preview.

## Working on it

- `cargo build --no-default-features` builds fast without llama.cpp; the full build compiles llama.cpp (needs CMake, a C++ compiler; several minutes).
- Before pushing: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. CI runs these on all three OSes.
- `tests/program.rs` runs the real program the way AI apps and the desktop app do; `tests/browser/` opens the website and eru's window in a browser
  (`node tests/browser/site.js`, `node tests/browser/window.js target/debug/eru`, both need Playwright). They set `ERU_HOME`, which keeps eru's settings
  and data in that folder: never start eru in a test without it, or it uses the real notes of whoever runs the test.
- `main` can't be changed until `test (ubuntu-latest)`, `test (macos-latest)` and `test (windows-latest)` pass, so keep those names in `ci.yml` and never
  skip them for some files. Actions are pinned to a commit with the version behind it; Dependabot proposes newer ones once a month.
  The guide for all of this is GitHub's [effective CI](https://learn.github.com/well-architected/productivity/recommendations/effective-ci/).
- Finished pull requests from Claude agents merge by themselves (auto-merge, squash), except the kinds that wait for the owner: see "Merging" in `factory/README.md`.
- Releases: publishing a GitHub release (tag `vX.Y.Z`) builds, tries out and attaches downloads (`.github/workflows/release.yml`). Pull requests that touch packaging run the same steps without publishing.
  Until its downloads are attached a release counts as a pre-release, so the website keeps offering the one before it.
  If only its last step fails, `attach.yml` puts the files it built on the release.
- The owner uses Windows 11 with Goodnotes backing up to `G:\My Drive\GoodNotes` (Google Drive for desktop).

## Long sessions

- Long sessions cost the most: every step sends the whole conversation again. From about 200k tokens of context on, don't start another job in the same session.
  The same goes before a long break, at any size: when the owner leaves for the night or the day.
- First finish the small step you are in and push it. Then hand over in at most six lines: the goal, what was decided, the branch or pull request
  and its state, what is left, and the exact next step. End by proposing a fresh session for the next job.
- If nobody is there to answer, start the fresh session or thread yourself, or ask the coordinator for it. If you can't, carry on: work doesn't stop for this rule.
- Questions and one-line fixes are answered right away, however long the session is. Below 200k tokens, take the next job without mentioning any of this.

## Software factory (factory/)

- Jobs that agents repeat, called lines. Read `factory/README.md` and the line's own file before working on one; handwriting reading
  (accuracy, speed, choice of model) and upkeep (everything else) are the two so far. Keep a line's details there, not here.
- The repository is public: never put the owner's notes, or pictures or text from them, in code, issues or pull requests.

## Roadmap

1. Verify the built-in reader and Windows text recognition on Windows; check speed there with `eru reader test`; try a GPU (Vulkan) build
2. Desktop app: updates from inside the app, always-on for the Store version (needs a startup task)
3. Remove the "unknown publisher" warning when someone installs eru. The owner's goal (Dec 2026): it looks completely
   unprofessional, so it has to be fixed eventually. Options are in `desktop/README.md`.
   - Windows ("Windows protected your PC"): a free Microsoft Store version is the only route that removes it right away. The package is built with
     every release; what's left is the owner's Store account and submission (`desktop/store/README.md`). A signing certificate only makes it fade as more people install eru.
   - macOS (refuses to open the first time): Apple Developer Program, $99 a year. `release.yml` already signs once the
     Apple secrets are set.
4. OneDrive/Dropbox direct sync, Apple Notes reader, Goodnotes' own data on a Mac (private format: needs a Mac and a sample file)
5. v2 web mode so claude.ai and chatgpt.com in a browser can connect (HTTP + tunnel + sign-in). This sends notes through a
   tunnel service, so it needs the owner's decision

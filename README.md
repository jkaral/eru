# eru

**Your notes, available to your AI assistant.**

eru reads the notes you already take (handwritten Goodnotes and Notability notebooks, Obsidian, and anything else that saves PDFs or Markdown to a folder), keeps a searchable index on your own computer, and lets Claude Desktop, Claude Code or Cursor look things up in them through [MCP](https://modelcontextprotocol.io).

Ask things like:

- "Implement Dijkstra the way I wrote it in my algorithms notes."
- "What did I study this week, and what haven't I reviewed in a while?"
- "Explain red-black trees, starting from the parts I struggled with."

Everything runs locally. No cloud APIs and no accounts.

## Quick start

**1. Download eru** from the [latest release](https://github.com/jkaral/eru/releases/latest) and unzip it.

| Your computer | File |
|---|---|
| Mac with Apple chip (M1 or newer) | `eru-macos-apple-silicon.tar.gz` |
| Older Intel Mac | `eru-macos-intel.tar.gz` |
| Windows | `eru-windows-x64.zip` |
| Linux | `eru-linux-x64.tar.gz` |

Move the `eru` file somewhere permanent (for example `~/bin` or `C:\Tools`) and open a terminal there.

> **Mac:** the first time, macOS will block it because it isn't from the App Store. Run `xattr -d com.apple.quarantine ./eru` once, or right-click it in Finder → Open.

**2. Get your notes into a folder.**

- *Goodnotes:* Settings → Auto-Backup → choose iCloud Drive, Google Drive, Dropbox or OneDrive, format **PDF**.
- *Notability:* Settings → Auto-backup → Google Drive, Dropbox or OneDrive, format **PDF**.
- *Obsidian, Notable, Logseq:* your vault is already a folder.

**3. Point eru at it** (as many folders as you like):

```sh
./eru init "/Users/you/Library/Mobile Documents/com~apple~CloudDocs/Goodnotes" ~/Documents/Obsidian
```

**4. Connect your AI app:**

```sh
./eru connect claude-desktop    # or: cursor, claude-code
```

Restart the app. That's it: whenever the app is open, eru keeps your notes indexed in the background. To index right away (and see progress), run `./eru index`. `./eru status` shows what's indexed.

## Handwriting

Handwritten pages are turned into images and read on your computer:

| Reader | Where | What it does | Setup |
|---|---|---|---|
| **Apple Vision** | Mac | Reads handwriting well. Doesn't describe diagrams. | None: built into macOS |
| **Ollama + Qwen3-VL** | Mac, Windows, Linux | Reads handwriting, writes math as LaTeX, describes diagrams | Install [Ollama](https://ollama.com), then `ollama pull qwen3-vl:8b` (about 6 GB; works best with 8 GB of graphics memory or an Apple Silicon Mac) |

eru picks automatically: Ollama if it's running with the model, otherwise Apple Vision on a Mac. Each page is read once and remembered, so only new or changed pages are read again.

Whatever the reader, when a search hits a handwritten page, eru also sends **the page image itself**, so your assistant sees your exact handwriting and diagrams.

To choose a reader yourself, edit the config file (`eru status` shows where it is):

```toml
[reader]
backend = "ollama"          # auto | apple | ollama | none
ollama_model = "qwen3-vl:8b"
```

## What your assistant gets

| Tool | What it returns |
|---|---|
| `search_notes` | Matching pages with highlighted snippets, plus the page image for handwritten pages |
| `get_recent_study_activity` | Study sessions per notebook (when, how long, pages touched) and notebooks you haven't reviewed lately |
| `get_weak_spots` | Pages you revised many times or marked with `??`, `#review` or `review:` |

## How it works

```
note app → synced folder → eru (watch) → SQLite on your computer → eru (serve) → your AI app
```

- PDF pages are rendered to images (pure Rust, no extra software). Pages with little or no typed text are treated as handwritten and read by the reader above.
- Each page's text and image are fingerprinted. A changed fingerprint counts as a revision, and every change is logged with a time. Study sessions and weak spots come from that history.
- Several AI apps can run eru at once: only one of them indexes, the others just answer.

## Build from source

```sh
cargo install --git https://github.com/jkaral/eru
```

## Roadmap

- [x] Markdown and typed PDFs, keyword search, revision tracking
- [x] Study sessions, neglected notebooks, weak spots
- [x] Handwriting via Apple Vision or Ollama, page images returned to the assistant
- [x] `eru connect` for Claude Desktop, Cursor and Claude Code; prebuilt downloads
- [ ] Windows built-in text recognition (no download needed on Windows)
- [ ] `eru setup --enhanced`: Qwen3-VL running inside eru, no Ollama needed
- [ ] Search by meaning (local embeddings)
- [ ] Apple Notes reader (macOS)
- [ ] Web mode so claude.ai and ChatGPT can connect

## License

MIT

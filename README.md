# eru

**Your notes, available to your AI assistant.**

eru reads the notes you already take (Goodnotes, Notability, Obsidian and anything else that saves PDFs or Markdown to a folder), keeps a small searchable index on your own computer, and lets Claude Code, Cursor or Claude Desktop look things up in them through [MCP](https://modelcontextprotocol.io).

Ask things like:

- "Implement Dijkstra the way I wrote it in my algorithms notes."
- "What did I study this week, and what haven't I reviewed in a while?"
- "Explain red-black trees, starting from the parts I struggled with."

Everything runs locally. No cloud APIs, no accounts, one program to install.

## What it gives your assistant

| Tool | What it returns |
|---|---|
| `search_notes` | Matching pages from your notes, with highlighted snippets (and, optionally, the page image) |
| `get_recent_study_activity` | Study sessions per notebook (when, how long, pages touched) and notebooks you haven't reviewed lately |
| `get_weak_spots` | Pages you revised many times or marked with `??`, `#review` or `review:` |

## Install

Requires [Rust](https://rustup.rs). Prebuilt downloads will come with the first release.

```sh
cargo install --git https://github.com/jkaral/eru
```

## Set up

1. **Get your notes into a folder.**
   - *Goodnotes:* Settings → Auto-Backup → choose iCloud Drive, Google Drive, Dropbox or OneDrive, format **PDF**.
   - *Notability:* Settings → Auto-backup → Google Drive, Dropbox or OneDrive, format **PDF**.
   - *Obsidian, Notable, Logseq:* your vault is already a folder.
2. **Point eru at it** (as many folders as you like):
   ```sh
   eru init ~/Google\ Drive/Goodnotes ~/Documents/Obsidian
   ```
3. **Index and keep watching:**
   ```sh
   eru watch
   ```
4. **Connect your assistant.**
   - *Claude Code:* `claude mcp add eru -- eru serve`
   - *Cursor / Claude Desktop:* add to the MCP config:
     ```json
     { "mcpServers": { "eru": { "command": "eru", "args": ["serve"] } } }
     ```

`eru status` shows your folders, the database location and how many pages are indexed.

## How it works

```
note app → synced folder → eru watch → SQLite (FTS5) → eru serve → your AI app
```

- **watch** notices changed files, splits them into pages, and stores each page's text with a content hash. A page whose hash changes counts as a revision, and every change is logged with a timestamp. Study sessions and weak spots are worked out from that history.
- **serve** answers MCP tool calls over stdin/stdout from the same database.

## Status and roadmap

v0.1 works end to end for **Markdown and typed PDFs**.

- [x] Folder watching, page-level change tracking, keyword search
- [x] Study sessions, neglected notebooks, weak spots
- [x] MCP server for Claude Code, Cursor and Claude Desktop
- [ ] Handwriting, standard: the OS's built-in text recognition (Apple Vision, Windows OCR)
- [ ] Handwriting + diagrams, enhanced: `eru setup --enhanced` downloads Qwen3-VL (~5 GB) once and runs it inside eru; uses Ollama instead if you already have it
- [ ] Page images, so the assistant sees your diagrams exactly
- [ ] Search by meaning (local embeddings + sqlite-vec)
- [ ] Apple Notes reader (macOS)
- [ ] v2: web mode so claude.ai and ChatGPT can connect (HTTP + Cloudflare Tunnel + sign-in)
- [ ] Prebuilt downloads for macOS, Windows and Linux

Until handwriting reading lands, handwritten PDF pages are tracked for study activity but have no searchable text.

## License

MIT

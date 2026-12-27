# eru

Say "quiz me on cell biology" and Claude asks you questions from your own notes, one at a time. It tells you what you got right, shows which page each answer is on, and remembers what you were unsure of, so that it comes back sooner.

## You need the eru app

This plugin has instructions only. Your notes are read by [eru](https://jkaral.github.io/eru/), a free app for Windows, macOS and Linux that reads Goodnotes and Notability backups, handwriting included, and Obsidian or other Markdown notes.

1. Install eru and choose your notes folder.
2. In eru, open **AI Apps** and click **Connect** next to Claude Desktop or Claude Code.
3. Restart Claude and ask it to quiz you.

To add the plugin in Claude Code, type `/plugin install eru --marketplace jkaral/eru`.

Without the app, Claude tells you this and doesn't make up questions.

## Where it works

Where Claude can use programs on your computer: Claude Desktop and Claude Code. It can't work on claude.ai in a browser or on a phone, because your notes stay on your computer.

## What happens to your notes

The plugin runs no program, stores nothing and contacts nobody. The eru app keeps its index and your quiz scores on your computer. When Claude looks something up, eru hands it the matching parts of your notes, and Claude sends those to Anthropic like the rest of your conversation. More in [eru's privacy page](https://jkaral.github.io/eru/privacy.html).

# eru in the Microsoft Store: text to paste

Limits checked on **December 25, 2026** against learn.microsoft.com (links at the end). The headings are the field names
in Partner Center for an MSIX app. Text in a block is ready to paste. Everything else is a note for you.

## Before you submit

- **The capability `unvirtualizedResources` may be refused.** Microsoft's documentation says it is for certain PC games
  and for apps packaged with an external location, and "not intended to be used for other scenarios". A refusal fails
  certification, with feedback. See "Restricted capabilities" for a way to do without it.
- The Store package (MSIX) has to exist and be tried on Windows first. Check that every step in "Notes for
  certification" works in that package, and that connected AI apps can still start eru after an update.
- `privacy.html` gives `%APPDATA%\eru` as the data folder. If the package lets Windows redirect AppData, the real folder
  is a different one, so update that page.

## Product name

```
eru
```

If it is taken, use one of these. Microsoft wants a unique name without marketing or descriptive text.

1. `eru Notes`
2. `eru Study`

The name has to match the one in the package. It can only be checked by reserving it in Partner Center.

## Properties

### Category

**Education**. Leave the subcategory empty, or pick the closest one Partner Center offers. If you add a secondary
category, use **Productivity**.

### Privacy policy URL

Required, because eru is a desktop app that can read personal files.

```
https://jkaral.github.io/eru/privacy.html
```

### Website

```
https://jkaral.github.io/eru/
```

### Support contact info

```
https://github.com/jkaral/eru/issues
```

Issues are public, so the description asks people to leave their notes out of them.

### Product declarations

If Partner Center asks about live generative AI, suggested answer: **yes**. The optional handwriting reader is an AI
model that writes out what is on a page. Store policy 11.16 also asks for a mention in the listing and a way to report
bad output, and the description has both.

### System requirements

Tick only what eru really needs. Suggested: **keyboard** and **mouse** as minimum. Leave memory, graphics and processor
empty until they have been measured on Windows.

## Store listing (English)

### Description

Required, up to 10,000 characters. Microsoft wants dependencies on other software at the start, so keep the second
paragraph where it is.

```
eru reads the notes you already take and makes them available to the AI apps you use. Ask your assistant about something from class, and it can look it up in your own notes first.

To ask questions about your notes you need a separate AI app that supports MCP, such as Claude Desktop, the ChatGPT desktop app, Cursor or VS Code. Those apps may need their own account. Searching your notes, lessons, progress and review work in eru without one.

YOUR NOTES, AS THEY ARE
eru works with folders of PDF, Markdown and text files. That includes PDF backups from Goodnotes and Notability, and Obsidian vaults. You keep writing where you write now. eru picks up new and changed pages and never changes your notes.

HANDWRITING
eru can use the text recognition that comes with Windows, which is rough on handwriting. For better results, you can download eru's handwriting reader once, about 1.9 GB. It is a generative AI model that runs on your own computer and writes out what is on each page. A page takes roughly 10 to 40 seconds, depending on your computer and how much is written. It can make mistakes, so eru also gives your assistant the picture of a handwritten page.

SEARCH
Search all your notebooks from one window. If you want to find pages that say the same thing in other words, turn on search by meaning. It is an optional 37 MB download and works best with English notes.

LESSONS, PROGRESS AND REVIEW
Every notebook starts out as a lesson in its course. Mark lessons as learned, give them dates, or plan ones you have no notes for yet. Progress shows your study time per week, estimated from when your notes changed. Review ranks your notebooks by how long you haven't opened them, and brings back the areas that matter most to you sooner.

YOUR AI APPS
Click Connect next to an app, then quit that app completely and open it again. You can then ask things like "What did I study this week?" or "Explain red-black trees, starting from the parts I struggled with." eru shows you what each app looked up. Click Disconnect to take eru out again.

PRIVACY
eru runs on your computer. It has no account, no ads and no tracking. When you ask a connected AI app about your notes, the pages it looks up go to that app's AI service, like anything else you type into it. If you connect Google Drive, which is optional, eru asks for read-only access and downloads your notes straight to your computer.

eru is free and open source under the MIT license. If something doesn't work, or the handwriting reader writes something inappropriate, report it at https://github.com/jkaral/eru/issues. Issues are public, so please leave your notes out of them.

eru is independent. It is not affiliated with the makers of the apps named here, and their names belong to their owners.
```

### What's new in this version

Optional, up to 1,500 characters. **Leave it empty for the first submission**, as Microsoft asks. For a later update,
fill this in and describe only what changed in that release:

```
[What changed, in one or two full sentences.]
[What was fixed, in one or two full sentences.]
```

### Product features

Optional, up to 20, each up to 200 characters. Paste one line into each box.

```
Search handwritten and typed notes from one window.
Read PDF, Markdown and text files from the folders you choose, without changing them.
Use PDF backups from Goodnotes and Notability, and Obsidian vaults.
Let AI apps that support MCP look things up in your notes.
Connect Claude Desktop, the ChatGPT desktop app, Cursor, Claude Code or VS Code with one click, and disconnect them the same way.
See what each connected app looked up in your notes.
Give your assistant the picture of a handwritten page, so it can see your drawings.
Read handwriting on your own computer with an optional 1.9 GB download.
Find pages that say the same thing in other words with an optional 37 MB download.
Keep track of courses and lessons, with dates and what you have learned.
See your study time per week, compared with your own goal.
Get a review list based on how long you haven't opened each notebook.
Find weak spots: pages you revised many times or marked with ??.
Make a study report to paste into an AI chat in your browser.
Connect Google Drive with read-only access, if you want eru to download your backups itself.
Use eru without an eru account, ads or tracking.
```

Before the Store version goes out, check the Google Drive line. Without eru's own Google sign-in key, people have to
make one themselves, so remove that line and the Drive sentence in the description if the key isn't there yet.

### Screenshots

One is required, Microsoft recommends at least four, and the most is 10 for desktop.

- **Format:** PNG, 1366 x 768 pixels or larger (up to 3840 x 2160), at most 50 MB each. Use 1920 x 1080 for all of them.
- **Captions:** optional, up to 200 characters.
- Keep the important part in the top two thirds. Don't add logos or marketing text. Use made-up notes, never real ones.

Take these six in the Windows app:

| Screen | Caption |
|---|---|
| Dashboard | Your recent study, courses and what to look at next. |
| Search, with a handwritten page open | Search your notes and open the page you wrote. |
| AI Apps | Connect an AI app, and see what it looked up. |
| Lessons | Keep track of your courses and lessons. |
| Progress | See your study time per week. |
| Review | Find the notebooks you haven't opened in a while. |

### Store logos

Upload a **1:1 app tile icon, 300 x 300 PNG**. Microsoft strongly recommends it for apps. Poster art and box art are for
games and Xbox. Trailers are optional.

### Short description

Optional but recommended, up to 1,000 characters. Only the first 270 show in some places, so this stays below that.

```
eru makes your handwritten and typed notes searchable on your own computer, and lets AI apps that support MCP look things up in them. It also keeps track of your lessons, study time and what to review next.
```

### Additional system requirements

Optional, up to 11 items for each kind of hardware, each up to 200 characters.

Minimum hardware:

```
A 64-bit (x64) processor
```

Recommended hardware:

```
About 1.9 GB of free disk space for the optional handwriting reader
```

The minimum Windows version comes from the package. If it uses `unvirtualizedResources`, that is Windows 10 version 1903
(build 18362) or newer.

### Keywords (formerly "Search terms")

Up to 7, each up to 40 characters, and at most 21 separate words in total. Store policy doesn't allow the names of other
products here, so leave out Goodnotes, Obsidian, Claude and the like.

```
handwritten notes
note search
study tracker
MCP server
lesson planner
handwriting to text
student notes
```

### Copyright and trademark info

Optional, up to 200 characters.

```
Copyright (c) 2026 jkaral. Released under the MIT license. Other product names belong to their owners.
```

### Additional license terms

Optional, up to 10,000 characters or one web address. If you leave it empty, Microsoft's standard terms apply.

```
https://github.com/jkaral/eru/blob/main/LICENSE
```

### Developed by

Optional, up to 255 characters.

```
jkaral
```

## Age ratings

These are suggestions. Microsoft's page doesn't list the questions, so the wording will differ and some may not appear.
Read each one and answer for the version you submit. Your publisher name and email address are shared with IARC, the
organization behind the ratings.

| Question is about | Suggested answer | Why |
|---|---|---|
| Kind of app | The utility or productivity choice (not a game, not social) | It searches and organizes the user's own notes. |
| Violence, fear, sexual content, bad language, drugs, gambling | No | eru comes with none of it. It only shows the user's own files. |
| Users talking to each other or sharing content | No | There are no profiles, chats or feeds in eru. |
| Sharing personal information with others | Read the wording closely. If it covers passing on data the user asks to send, answer yes. | eru's makers receive nothing, but a connected AI app gets the pages it looks up and sends them to its own service. |
| Sharing the user's location | No | eru doesn't ask for it. |
| Buying things | No | eru sells nothing. |
| Open access to the internet | No | eru is not a web browser. It goes online only for downloads, Google Drive and an Ollama address the user sets. |
| AI-generated content, if asked | Yes | The optional handwriting reader is a generative model that writes out the user's own pages. |

## Submission options

### Notes for certification

Microsoft gives no character limit on its page and asks for short, simple instructions.

```
Hello, and thank you for testing eru. You don't need an account, a password or another app for these steps.

1. Make a folder, for example C:\eru-test. Put a Markdown file (.md) or a PDF with typed text in it. For example, make biology.md with this line: Photosynthesis turns light into sugar.
2. Open eru. In the first-run questions, go to "Where are your notes?". Paste C:\eru-test into "Or paste a folder path" and click "Add folder". If you skipped the questions, the same field is in Settings.
3. Finish the questions. If the note doesn't show up after a moment, open Settings and click "Read my notes now".
4. Type photosynthesis into "Search your notes". Your note appears in the results.

Optional downloads: the handwriting reader (about 1.9 GB) and search by meaning (37 MB) are AI models from Hugging Face. eru downloads them only when the user asks for them. They are data files, not programs, and they run on this computer. The steps above don't need them. Google Drive sign-in is optional too.

Connecting an AI app: eru edits another app's own settings file only when the user clicks Connect or Disconnect for that app. It adds or removes its own entry, leaves the other settings in place, and keeps a copy of the earlier file next to it. The connected app then starts eru on this computer to search the notes. To test this you need an AI app such as Claude Desktop, which may ask for its own account.

eru declares runFullTrust because it is a desktop program that reads the folders the user chooses. It declares unvirtualizedResources because Connect must write to the real settings file of Claude Desktop in AppData. Otherwise Windows can redirect a new file to a private copy that Claude Desktop never sees. The section on restricted capabilities explains both in more detail.
```

### Restricted capabilities

Required, because the package declares both. Microsoft asks for the reason for each one.

**runFullTrust**

```
eru is a desktop program (Win32), not a UWP app. Its window starts a second program from the same package, which reads the PDF, Markdown and text files in folders the user chooses, keeps a search index, and shows eru's page from a local address (127.0.0.1) that only this computer can reach. AI apps that the user connects also start that program to search the notes. This needs a normal desktop process with the user's own rights. eru doesn't ask for administrator rights.
```

**unvirtualizedResources**

```
eru's main purpose is to let the user's AI apps search their notes. To do that, eru has to add an entry to the AI app's own settings file. For Claude Desktop, this is claude_desktop_config.json in the user's AppData folder.

That file may not exist yet. With file system virtualization on, Windows would put a file that eru creates there into a private copy for eru. Claude Desktop would never see it, and Connect would appear to work but do nothing.

eru writes to another app's settings only when the user clicks Connect or Disconnect for that app. It changes only its own entry and keeps a copy of the earlier file. Disconnect removes the entry again. We ask to turn off virtualization for files only, not for the registry.
```

Notes for you:

- The last sentence is only true if the manifest turns off `FileSystemWriteVirtualization` and leaves
  `RegistryWriteVirtualization` alone. Check it before pasting. Windows 11 can also limit this to single folders with
  `ExcludedDirectories`, which makes the request smaller.
- **If Microsoft refuses it:** since Windows 10 version 1903, a packaged app's changes to AppData files that already
  exist go to the real file. Only new files are redirected. So eru could ask the user to create Claude Desktop's
  settings file first, then edit it. This needs a test on Windows, and probably a code change, because the copy eru
  keeps next to the file would still be redirected.

## Where the limits come from

- [Store listing info for MSIX apps](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/add-and-edit-store-listing-info)
- [Additional information: keywords, copyright, license terms](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/add-additional-information)
- [Screenshots and images](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images)
- [Submission sections and required fields](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/create-app-submission)
- [Submission options](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/manage-submission-options)
- [Age ratings](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/age-ratings)
- [Store policies](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies)
- [Restricted capabilities](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations)
- [How Windows redirects AppData](https://learn.microsoft.com/en-us/windows/msix/desktop/flexible-virtualization)

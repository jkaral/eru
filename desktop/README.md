# eru's desktop app

A small [Tauri](https://tauri.app) window around the `eru` program. It starts `eru ui --app`, shows that page in its
own window, and stops it when the window closes, unless the user turned on *Keep eru running* (Windows and macOS). AI apps are connected to `eru` itself (installed next to the app), so
they work whether or not the window is open.

| Download | Installs to | Asks for |
|---|---|---|
| `eru-windows-setup.exe` | `%LOCALAPPDATA%\eru` (only for you, no administrator needed) | nothing else: no Visual C++ runtime; adds WebView2 if Windows 10 lacks it |
| `eru-macos.dmg` | Applications, one file for Apple and Intel Macs | macOS 11 or newer |
| `eru-linux-x64.deb` | `/usr/bin` | Ubuntu 22.04 or newer, Debian 12 or newer |

The install folder stays the same between versions, because AI apps remember the full path of `eru`.

## Keeping eru running

`eru ui --app` prints its address first and then, whenever they change, `always-on true|false` and `status <text>`. The app
reads those lines:

- **On:** it starts with the computer (`login.rs`: the user's own `Run` key on Windows, a LaunchAgent on a Mac) with `--hidden`,
  so without a window. Closing the window removes it from memory and leaves an icon next to the clock (`stay.rs`).
  If `eru` stops by itself, it is started again, after 30 seconds at first and up to an hour when it keeps failing.
- **Off, or not asked yet:** closing the window stops everything.

Linux has no icon, because many desktops don't show one. The Microsoft Store version isn't offered it either: a Store
app has to ask Windows for a startup task instead, which isn't built yet.

## Build it here

```sh
cargo build --release                                   # in the main folder
mkdir -p desktop/binaries
cp target/release/eru desktop/binaries/eru-$(rustc -vV | sed -n 's/host: //p')   # add .exe on Windows
cd desktop && npx @tauri-apps/cli@2 build
```

Linux needs `libwebkit2gtk-4.1-dev` and `librsvg2-dev`. `release.yml` does all of this, then installs and opens every
installer on Windows, macOS and Ubuntu (`try/`) before a release gets its files.

## Warnings about an unknown publisher

The builds aren't signed yet, so Windows shows "Windows protected your PC" and macOS refuses the first time.

- **macOS:** join the Apple Developer Program ($99 a year), create a *Developer ID Application* certificate, and add
  these repository secrets: `APPLE_CERTIFICATE` (the .p12 file in base64), `APPLE_CERTIFICATE_PASSWORD`,
  `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (an app-specific password) and `APPLE_TEAM_ID`. The next
  release is then signed and checked by Apple without further changes.
- **Windows:** only the Microsoft Store removes the warning right away. With a certificate (SignPath Foundation, free for
  open source but needs approval, or Azure Artifact Signing, about $10 a month, individuals in the US and Canada only)
  it fades as more people install eru. The Store package is ready for submission, see `store/README.md`. See also
  [Microsoft's comparison](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options).

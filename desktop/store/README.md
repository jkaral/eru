# eru in the Microsoft Store

Windows warns about an unknown publisher when someone runs `eru-windows-setup.exe`. Apps from the Microsoft Store are signed
by Microsoft, so they install without that warning. Every release builds a Store package, `store-eru.msix`, and tries it out.

## Only you can do this (once)

1. Open an individual developer account at <https://storedeveloper.microsoft.com>. It's free and asks for a government ID and a
   selfie.
2. In [Partner Center](https://partner.microsoft.com/dashboard), choose **Apps and games > New product > MSIX or PWA app**
   and reserve the name `eru`. If it's taken, `LISTING.md` has other names; `DisplayName` in `AppxManifest.xml` has to match.
3. Open **Product management > Product identity** and copy three values to GitHub, in
   [Settings > Secrets and variables > Actions > Variables](https://github.com/jkaral/eru/settings/variables/actions):

   | GitHub variable | Partner Center |
   |---|---|
   | `STORE_NAME` | Package/Identity/Name |
   | `STORE_PUBLISHER` | Package/Identity/Publisher (starts with `CN=`) |
   | `STORE_PUBLISHER_NAME` | Package/Properties/PublisherDisplayName |

4. Update `site/privacy.html`: the Store version keeps its data in `%LOCALAPPDATA%\Packages\<eru's package>\LocalState`, and
   Windows deletes it with the app.

## For every version

1. After the Release workflow finishes, open its run in the
   [Actions tab](https://github.com/jkaral/eru/actions/workflows/release.yml), download `store-eru.msix` under **Artifacts**,
   and unzip it. It isn't signed, so it doesn't open on a computer. The Store signs it.
2. Upload it in Partner Center, paste the text from `LISTING.md`, add screenshots, and submit. Microsoft then checks the app.

## What is different in this version

- Windows changes the install folder with every update, so AI apps start eru by its fixed address,
  `%LOCALAPPDATA%\Microsoft\WindowsApps\eru.exe`. See `src/store.rs`.
- It has its own data folder. Someone who already uses the normal version starts over: they add their folders and connect
  their AI apps again, and should uninstall the normal version.
- Windows hides new files it makes in AppData from other apps. It can change an existing settings file of Claude Desktop or
  VS Code, but if there is none, eru explains how to make the app create it.
- The Store wants versions that start with at least 1, so 0.8.0 is 1.8.0 there.

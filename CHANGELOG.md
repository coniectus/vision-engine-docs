# Changes

## 0.10.2

- Fixed a file-in-use error during Windows updates when `vw-docs.exe mcp` is already running in the background.

## 0.10.1

- The Windows installer (`-setup.exe`) now installs `vw-docs.exe` beside the app and adds it to your `PATH`, so `vw-docs mcp` works right away.

## 0.10.0

New pages:

- **Explain** reads a script line by line and says what it does. It marks misspelled names, wrong values and old ways, shows what to use now, and says when a script needs the server or the player's side. Everything stays on your computer.
- **Read from screen**: draw a box around code in any program, and the app reads it. It is off until you turn it on, and you see the text before anything is explained. You can also paste a picture. The box is for Windows, pasting works everywhere.
- **Map**: all classes in one picture. What is used together stands together.
- **Web API**: every public address of the Roblox web, with who can use it and an example to copy. The app itself never asks for a key.
- **Examples**: every script of the documentation in one list, with search.
- **App for your game** in Export: pick what it should do and get a small working web app.

Better than before:

- Search understands questions, like "how do I make a door open". It looks at guides and examples too.
- On Windows a small search box opens over other programs with Ctrl+Shift+F8. You can change the key or turn it off in the settings.
- Pages of classes show their most used members first.
- New icons.
- A message about an update no longer gets in the way of scrolling.

## 0.9.3

- The app runs on Linux: a `.deb` package for Ubuntu, Debian and Mint, and an AppImage for the others. It has the same window, tray and exports as on Windows.
- The AppImage updates itself when you say so. With the `.deb`, you get the new file from the download page.
- The command line tool has a Linux version too.

## 0.9.2

- What's new shows its releases in groups of a hundred, so the page is short again. A number typed into the field opens that release with Enter.
- A narrow window has that field too.
- A message says so when the older release notes arrive, since that takes a few minutes the first time.
- Members without a description use the whole line, and long ones no longer break inside a word.

## 0.9.1

- What's new goes back to release 308. Before, a new library had only the ten newest releases. The older ones arrive once, with the next update.

## 0.9.0

The first public version.

- All classes, members, enums and guides of the Roblox engine, without internet.
- Search by name or by what you want to do.
- Exports for Luau, TypeScript, JSON and Markdown.
- Menus in more than 140 languages, pages in 57 of them.
- New versions from inside the app.

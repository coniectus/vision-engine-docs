<div align="center">

<img src="docs/images/logo.svg" width="88" alt="">

# Vision Engine Docs

**The Roblox engine reference, on your desktop.**

[![Version](docs/images/pills/version.svg)](https://github.com/coniectus/vision-engine-docs/releases/latest)
[![Downloads](docs/images/pills/downloads.svg)](https://github.com/coniectus/vision-engine-docs/releases)
[![Runs on Windows and Linux](docs/images/pills/system.svg)](https://github.com/coniectus/vision-engine-docs/releases/latest)
[![License: noncommercial](docs/images/pills/license.svg)](LICENSE)

[Download](https://github.com/coniectus/vision-engine-docs/releases/latest) · [Watch it with sound](https://coniectus.github.io/vision-engine-docs/) · [Languages](#languages) · [Exports](#exports) · [Privacy](#privacy)

<a href="https://coniectus.github.io/vision-engine-docs/"><img src="docs/images/showcase.webp" width="860" alt="A tour of the app: a question about opening a door, a code example, the map of all classes, a web address with an example, a script explained line by line with a typo found, a page in Chinese, and an export"></a>

</div>

All of the Roblox engine docs in one small app for Windows and Linux: about 980 classes, 9,300 members, 680 enums and 1,000 guides. It works offline, and it is free for any noncommercial use.

<table>
<tr>
<td width="50%" valign="top">

### Finds things fast
Type a name, or ask a question like "how do I make a door open".

<img src="docs/images/search.webp" alt="Search results for how do I make a door open">

</td>
<td width="50%" valign="top">

### Shows how things connect
All classes on one map. What is used together stands together.

<img src="docs/images/map.webp" alt="The map of the engine with its regions">

</td>
</tr>
<tr>
<td valign="top">

### Explains a script
Paste one, or a picture of one. It says what each line does, and finds misspelled names and old ways.

<img src="docs/images/explain.webp" alt="A script with an explanation beside each line">

</td>
<td valign="top">

### Knows the web API too
Every public address, who can use it, and an example to copy.

<img src="docs/images/web-api.webp" alt="The list of web addresses">

</td>
</tr>
<tr>
<td valign="top">

### Speaks your language
Menus in more than 140 languages. Pages in 57, translated on your computer.

<img src="docs/images/japanese.webp" alt="The page of Humanoid in Japanese">

</td>
<td valign="top">

### Knows what changed
Every Roblox release, with what is live and what is still pending.

<img src="docs/images/news.webp" alt="The changes in release 751">

</td>
</tr>
<tr>
<td valign="top">

### Works with your editor
Luau definitions, TypeScript, JSON or Markdown, with the steps to use them.

<img src="docs/images/export.webp" alt="The export page with its formats">

</td>
<td valign="top">

### Dark or light
Follows your taste, and text can be made larger.

<img src="docs/images/light.webp" alt="The page of TweenService in the light theme">

</td>
</tr>
</table>

It looks for new Roblox docs when you open it, at most once an hour. If an update fails, your old library stays. Pictures and videos load only if you turn them on.

## Download

Get the latest version from [Releases](https://github.com/coniectus/vision-engine-docs/releases).

| System | File | |
| --- | --- | --- |
| Windows 10 and 11 | `-setup.exe` | Installs the app and adds a Start menu entry |
| Windows 10 and 11 | `-portable.zip` | Unzip it and open it, nothing is installed |
| Ubuntu 22.04, Debian 12, Mint 21 or newer | `.deb` | Installs the app and adds a menu entry |
| Other Linux | `.AppImage` | One file. Allow it to run as a program, then open it |

All of them are for 64-bit Intel and AMD computers. On Linux, the app was tested on Linux Mint 22.

The app tells you when there is a new version, and downloads one only when you say so. The `.deb` does not look by itself, so get the new file from the same page. **Settings > App version > Check for updates** looks at any time.

### Is this safe?

Windows can say "unknown publisher" when you open it. That means the app has no paid signature yet, not that something was found. Choose **More info**, then **Run anyway**.

You do not have to take my word for the rest:

- **The code is public.** Everything in the app is in this repository, and you can [build it yourself](#build-from-source).
- **GitHub builds the downloads**, not my computer. Each file has a proof of which code it was made from. With the [GitHub command line](https://cli.github.com) you can check a file yourself:
  ```
  gh attestation verify VisionEngineDocs-0.10.0-setup.exe --repo coniectus/vision-engine-docs
  ```
- **Checksums** are in `SHA256SUMS.txt` of each release.
- **It needs no administrator rights on Windows.** It installs only for you, and the portable one installs nothing.
- **It never touches Roblox.** It does not need your Roblox account, and it does not read or change the game or Studio. **Read from screen** is off until you turn it on, and then it only sees the box that you draw.
- **Updates are signed.** The app refuses one that was not made by this project.

## Languages

The app starts in the language of your computer, and you can pick another one in the settings.

The pages are translated by a small model from Mozilla, the one Firefox uses. Names, code and Roblox terms stay in English, and one click shows the original.

The menus were translated by machine. Those marked **Rough** come from a smaller model and have more wrong words. If a word is wrong in your language, [tell me](https://github.com/coniectus/vision-engine-docs/issues/new/choose).

## Exports

Take the whole library with you, or only the classes you pick and what they need.

| Format | Good for |
| --- | --- |
| Luau definitions | Autocomplete and type checks in your editor |
| TypeScript | roblox-ts and other TypeScript projects |
| JSON with a schema | Your own tools |
| Markdown | Reading, wikis and notes |
| App for your game | A small web app of your own, with the parts you pick |

Each export shows its files first and explains how to use them.

## Privacy

- No account, no ads, no tracking.
- It connects to Roblox and GitHub to fetch the public docs, and to GitHub to look for a new version. You can turn both off.
- A language for the pages comes from Mozilla, only when you ask for it. The translation itself runs on your computer.
- Pictures, videos and sounds are off until you turn them on. YouTube has its own switch.
- Your searches stay on your computer. So do your scripts and pictures of your screen: they are read there, never sent and never saved.
- "Read from screen" is off until you turn it on. It only sees the box you draw.

## Use with AI tools

The command line tool answers questions about the engine for assistants that support MCP, from the same offline library.

```
vw-docs mcp
```

## Build from source

You need Rust, Node.js and the [Tauri requirements](https://tauri.app/start/prerequisites/) for your system.

```
git clone https://github.com/coniectus/vision-engine-docs
cd vision-engine-docs/viewer
npm install
npm run tauri build -- --no-bundle
```

## Bugs and ideas

Found a bug or miss something? [Open an issue](https://github.com/coniectus/vision-engine-docs/issues/new/choose). Code from others is not accepted for now, see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Free for any noncommercial use under the [PolyForm Noncommercial License 1.0.0](LICENSE). For commercial use, ask first.

Roblox documentation and libraries keep their own licenses, listed in [NOTICE.md](NOTICE.md).

Not made or approved by Roblox Corporation.

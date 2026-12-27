<img src="docs/images/logo.svg" width="72" alt="" align="left">

# Vision Engine Docs

The Roblox engine reference, on your desktop.

[Download](https://github.com/coniectus/vision-engine-docs/releases) · [Exports](#exports) · [Privacy](#privacy) · [License](#license)

> [!NOTE]
> The first version is being prepared. There is nothing to download yet.

![A class page with a code example and its members](docs/images/entry.png)

## What it does

All of the Roblox engine docs in one small Windows app: about 980 classes, 9,300 members, 680 enums and 1,000 guides.

- **Finds things fast.** Type a name, or what you want to do, like "how to tween".
- **Works offline.** The library is on your computer after the first download.
- **Stays current.** It looks for new Roblox docs once when you open it. If an update fails, your old library stays.
- **Shows what changed** in each Roblox release.
- **Pictures and videos are your choice.** They load only if you turn them on.

## Download

Get the latest version from [Releases](https://github.com/coniectus/vision-engine-docs/releases). For Windows 10 and 11, 64-bit.

- **Installer**: adds a Start menu entry.
- **Portable**: unzip it and open it, nothing is installed.

> [!WARNING]
> The app has no paid signature yet, so Windows can say "unknown publisher". Choose **More info**, then **Run anyway**. Checksums are listed with each release.

## Exports

Take the whole library with you, or only the classes you pick and what they need.

| Format | Good for |
| --- | --- |
| Luau definitions | Autocomplete and type checks in your editor |
| TypeScript | roblox-ts and other TypeScript projects |
| JSON with a schema | Your own tools |
| Markdown | Reading, wikis and notes |

Each export shows its files first and explains how to use them.

## Privacy

- No account, no ads, no tracking.
- It connects to Roblox and GitHub to fetch the public docs.
- Pictures, videos and sounds are off until you turn them on. YouTube has its own switch.
- Your searches stay on your computer.

## Use with AI tools

The command line tool answers questions about the engine for assistants that support MCP, from the same offline library.

```
vw-docs mcp
```

## Build from source

You need Rust, Node.js and the [Tauri requirements](https://tauri.app/start/prerequisites/) for Windows.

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

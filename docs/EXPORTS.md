# Engine Library Exports

`vw_docs_core::export` builds deterministic files for external tools and readers from the local SQLite store or the published Vision Docs Package. Both the viewer and CLI call the same dispatch (`export.list`, `export.preview`, `export.write`).

## Formats

| Format | Files | Intended use |
| --- | --- | --- |
| `luau-types` | `roblox.d.luau`, `README.md` | `luau-lsp` (compared with `1.71.0`) and strict Luau type checks |
| `json` | `roblox.json`, `roblox.schema.json`, `README.md` | Scripts and tools in any language, validated against Draft 2020-12 schema |
| `typescript` | `roblox.d.ts`, `README.md` | `roblox-ts` and TypeScript projects (`tsc --strict --noEmit`) |
| `markdown` | `index.md` grouped by kind, `<kind>-<name>.md`, `guide-<path>.md` with `.` for `/`, `README.md` | Offline reading, wikis, and reference context |
| `vdp` | `roblox-engine-api.vdp.json`, `roblox-engine-api.facts.json`, `latest.json`, `README.md` | Vision apps consuming the full published package |

`vdp` uses the package beside the database first, then `pkg/published` beside the app. Without either it is not listed. It reports the package's Roblox engine version and notes when that version is older than the local library.

## Scopes and Determinism

- `{"all": true}` exports every stored entry.
- `{"roots": [{"kind": "...", "name": "..."}], "withRelated": true|false}` exports the chosen roots, optionally closing over base classes, `DataModel`/`ServiceProvider`, `RBXScriptSignal`/`RBXScriptConnection`, and referenced class, enum, and datatype names.
- Inputs are ordered deterministically so identical store contents and scopes produce identical bytes.

## Luau and TypeScript Type Details

- **Luau (`roblox.d.luau`)**: Line 1 carries `--#METADATA#` (`CREATABLE_INSTANCES`, `SERVICES`) for `luau-lsp 1.71.0`. `Instance.new` and `ServiceProvider.GetService` keep their plain signatures so `luau-lsp` resolves all creatable classes and services from metadata without overload masking.
- **Enums, Events, Variadics, Reserved Names, Operators**: Luau enums emit `Enum<Name>` (`extends EnumItem`), `Enum<Name>_INTERNAL` (`extends Enum` with `GetEnumItems`, `FromName`, `FromValue`), and `type ENUM_LIST`. Events emit `RBXScriptSignal<...>`. Datatype math operations map to Luau metamethods (`__add`, `__sub`, `__mul`, etc.) when signatures exist. Variadic `Tuple` parameters map to `...: unknown` in Luau methods (`...unknown` in function types) and `...args: unknown[]` in TypeScript. Reserved words and spaced names use `_<name>_<idx>` for parameters, `["name"]` in Luau extern types/enums, and quoted keys in TypeScript.

## Previews, Guides, and Safe Writes

- `export.preview` returns the file list with byte sizes and opening lines, three short `howTo` steps naming the target folder (`The files are in <folder>.`), and a runnable `example` referencing the chosen root entries. Choosing `vdp` with specific `roots` includes a `note` stating that the package always contains everything.
- `export.write` includes a `README.md` (at most 25 lines) covering what the bundle is, the engine version (when known), how to use it (with valid single-line JSON for VS Code), and how to renew it.
- Writes reject `..` segments, symlinks, junctions, and destinations inside the published package. Each changed file is written to a temp file, flushed, any differing existing file is moved to `replaced-<timestamp>/`, and the temp file is renamed into place.

## Running Export Checks

```powershell
cargo test -p vw-docs-core --test export -j 4
node tools/check-luau-export.cjs <path/to/luau-lsp.exe> <path/to/official.d.luau>
```

To run the 1,305-scope seeded check against a read-only copy of `vw-docs.sqlite`:

```powershell
$env:VW_EXPORT_COPY = "vw-docs.sqlite"
cargo test -p vw-docs-core --lib -j 4 export::tests::seeded_scopes -- --ignored --nocapture
```

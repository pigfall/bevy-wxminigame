English | [简体中文](https://github.com/pigfall/bevy-wxminigame/blob/main/README.md)

# bevy-wxminigame

[![crates.io](https://img.shields.io/crates/v/bevy-wxminigame.svg)](https://crates.io/crates/bevy-wxminigame)
[![docs.rs](https://docs.rs/bevy-wxminigame/badge.svg)](https://docs.rs/bevy-wxminigame)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/pigfall/bevy-wxminigame/blob/main/LICENSE-MIT)
[![Bevy 0.20](https://img.shields.io/badge/Bevy-0.20-FA9E33)](https://bevyengine.org)

Runtime glue, build CLI and in-browser packager for exporting [Bevy](https://bevyengine.org) 0.20 games to **WeChat Mini Games** (微信小游戏). The same Bevy game source runs as a normal desktop app and can be compiled to WebAssembly (`wasm32-unknown-unknown`) and packaged as a WeChat mini game that runs in WeChat DevTools and on devices.

The project has three parts:

- **Runtime**: `WechatMinigamePlugin` and Rust-side helpers such as `storage` that wire Bevy windows, rendering and persistence to the WeChat `wx` APIs and `WXWebAssembly`.
- **Build CLI**: `bevy-wechatminigame prep-wasm` builds the wasm, runs wasm-bindgen, patches the glue and post-processes the wasm in one command.
- **Browser packager**: <https://export-bevy-to-wechat.tangbe.me/> Brotli-compresses the wasm in the browser and assembles the mini game package into a `minigame.zip` you can import into WeChat DevTools.

## Features

- **One codebase for desktop and WeChat**: the only platform-specific code sits behind `#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]`; game logic is written once.
- **Window setup out of the box**: `WechatMinigamePlugin` configures the primary window for the real WeChat viewport and `#bevy-canvas`, defaults every camera to `Msaa::Off` (4x MSAA at full device DPR is the dominant mobile rendering cost) and dismisses `wx.showLoading` after the first rendered frames. Insert `MinigameRenderSettings` to opt back into MSAA.
- **Storage**: `bevy_wxminigame::storage::load` / `save` go through the adapter's `localStorage` shim, backed by `wx.getStorageSync` / `wx.setStorageSync`. On desktop they are no-ops, so save code needs no cfg branches.
- **Audio**: the adapter's `AudioContext` facade routes Bevy `bevy_audio` output through `wx.createWebAudioContext()`, so `AudioPlayer` with a decoder such as Ogg Vorbis works as usual.
- **CLI pipeline**: `prep-wasm` builds the wasm, runs wasm-bindgen (`no-modules` target), patches the glue for `WXWebAssembly`, strips the wasm Global exports iOS rejects, runs `wasm-opt` when available, and fails the build if the wasm does not link `WechatMinigamePlugin`.
- **In-browser packaging**: upload `game_wasm.js`, `game_wasm_bg.wasm` and your assets; the packager Brotli-compresses the wasm in the browser and emits a mini game package with `adapter.js`, `game.json`, `project.config.json` and the wasm subpackage.
- **No font asset needed**: Bevy's `2d` feature set enables `default_font`, so text uses the embedded font.

## Quick start

Requires Rust 1.97.1 or newer (see `rust-version` in `Cargo.toml`).

### 1. Install the tools

```bash
rustup target add wasm32-unknown-unknown

# wasm-bindgen-cli must match the version in this repository's Cargo.lock (currently 0.2.130)
cargo install wasm-bindgen-cli --version 0.2.130

# install the build CLI
cargo install --git https://github.com/pigfall/bevy-wxminigame
```

`wasm-opt` (Binaryen) is optional. Without it the export succeeds with a warning and a larger wasm.

### 2. Build the wasm

From your game directory (the one with `Cargo.toml`):

```bash
bevy-wechatminigame prep-wasm
```

It reads `features` from `[package.metadata.wxminigame]`, builds `wasm32-unknown-unknown` in release mode (`--no-default-features --features wechat-minigame`) and writes two files to `dist/`:

- `dist/game_wasm.js` — the patched JS glue
- `dist/game_wasm_bg.wasm` — the uncompressed wasm module

Useful options: `--out-dir <dir>` (default `<game>/dist`), `--profile <profile>` (default `release`), `--manifest-path <Cargo.toml>`, `--skip-cargo` (reuse an existing wasm), `--skip-wasm-opt`, `--wasm-bindgen <path>`, `--wasm-opt <path>` and `--dry-run` (print the resolved paths and build command without writing anything).

### 3. Package in the browser

Open <https://export-bevy-to-wechat.tangbe.me/> (the page switches between English and Chinese):

1. Upload `dist/game_wasm.js` (*Choose JS glue*) and `dist/game_wasm_bg.wasm` (*Choose wasm*), or a zip containing both (*Choose artifact zip*).
2. Upload your assets folder or an assets zip.
3. Click *Import Cargo.toml* and pick your game's `Cargo.toml` to prefill `app-name`, `project-name` and other fields from `[package.metadata.wxminigame]`, then set the AppID (the default `touristappid` is enough for the DevTools simulator; previewing on a device or uploading requires your own AppID).
4. Click *Package mini game zip* to download `minigame.zip`.

Unzip `minigame.zip` and import the unzipped directory in WeChat DevTools with compile type `game`.

See the [example README](https://github.com/pigfall/bevy-wxminigame/blob/main/examples/tap-demo/README.md) for the full export steps with the example's settings.

## Claude Code Skill: one-sentence export

This repository ships a Claude Code skill at [`skills/bevy-wxminigame-export`](https://github.com/pigfall/bevy-wxminigame/blob/main/skills/bevy-wxminigame-export/SKILL.md). Once installed, just tell Claude “export this game to a WeChat mini game” and it will: wire up `bevy-wxminigame` if needed → check the toolchain → build the wasm with `bevy-wechatminigame prep-wasm` → launch headless Edge/Chrome to drive the [browser packager](https://export-bevy-to-wechat.tangbe.me/) (import `Cargo.toml`, upload glue / wasm / assets, click package) → download and unzip `minigame.zip`.

Install (copy into your Claude Code skills directory):

```bash
# user-level (all projects)
cp -r skills/bevy-wxminigame-export ~/.claude/skills/
# or project-level
mkdir -p .claude/skills && cp -r skills/bevy-wxminigame-export .claude/skills/
```

```powershell
# Windows PowerShell
Copy-Item -Recurse skills\bevy-wxminigame-export $HOME\.claude\skills\
```

Requirements: Node.js 18+ and Edge/Chrome (the `scripts/pack.mjs` helper drives a headless browser over CDP with no npm dependencies; set `BROWSER_PATH` if the browser is not found). The packager is a static front-end page — no login required.

## Example: tap-demo

[`examples/tap-demo`](https://github.com/pigfall/bevy-wxminigame/tree/main/examples/tap-demo) is an interactive example game: tap (or click) the orange square to score, a miss resets the current score, the best score is saved with `storage`, and a looping background track plays. The same source runs as a plain desktop Bevy app and exports to a WeChat mini game. See the [example README](https://github.com/pigfall/bevy-wxminigame/blob/main/examples/tap-demo/README.md) for details.

## Using the crate in your own game

Put the runtime crate behind a `wechat-minigame` feature so desktop and web builds do not compile it:

```toml
[dependencies]
bevy-wxminigame = { git = "https://github.com/pigfall/bevy-wxminigame", optional = true }

[features]
wechat-minigame = ["dep:bevy-wxminigame"]

[package.metadata.wxminigame]
app-name = "My Game"
project-name = "my-game"
features = ["wechat-minigame"]
```

Add the plugin **after** `DefaultPlugins` — it reconfigures the primary window that `WindowPlugin` just spawned (viewport size, `#bevy-canvas`, `fit_canvas_to_parent`):

```rust
app.add_plugins(DefaultPlugins);

// Must be added after DefaultPlugins
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.add_plugins(bevy_wxminigame::WechatMinigamePlugin);
```

Other entry points:

- Custom or secondary windows: call `bevy_wxminigame::configure_window(&mut window)` (the plugin logs a console warning when a window is not configured).
- Keep MSAA: override `MinigameRenderSettings` after adding the plugin:

```rust
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.insert_resource(bevy_wxminigame::MinigameRenderSettings {
    msaa: Msaa::Sample4,
});
```

- Save data:

```rust
bevy_wxminigame::storage::save("key", "value");
let value = bevy_wxminigame::storage::load("key");
```

- Host tools that only need the build-side modules (`config` / `glue` / `wasm` / `tools` / `prep`) can depend on the crate with `default-features = false` to avoid pulling in Bevy.

## `[package.metadata.wxminigame]` reference

Every field is optional. `prep-wasm` reads the build fields; the rest take effect when the web packager imports `Cargo.toml`:

| Field | Description |
|---|---|
| `features` | Cargo features enabled for the wasm build, default `["wechat-minigame"]` |
| `no-default-features` | Whether to pass `--no-default-features` to the wasm build, default `true` |
| `app-name` / `project-name` | Mini game display name and project name |
| `appid` | WeChat mini game AppID, default `touristappid` (simulator only) |
| `device-orientation` | Screen orientation, default `landscape` |
| `subpackage` | wasm subpackage directory |
| `assets` / `extra-js` | Assets directory and extra JS files |
| `min-base-library` / `loading-title` / `log-prefix` | Minimum base library version, loading text, log prefix |
| `brotli-quality` / `main-size-mib` / `total-size-mib` | Brotli compression quality and main/total package size limits |
| `ios-high-performance` / `ios-high-performance-plus` | iOS high-performance mode flags |
| `audio-ogg` / `audio-quality` / `audio-mono-*` | Audio transcoding and compression options |
| `out-dir` / `wasm-artifact` / `render-dpr-cap` | Packager output directory, wasm artifact name and render DPR cap |

## How it works

```
Bevy game (Rust)
  │  cargo build --target wasm32-unknown-unknown --features wechat-minigame
  ▼
wasm + wasm-bindgen glue
  │  bevy-wechatminigame prep-wasm: patch glue, strip Global exports, wasm-opt
  ▼
dist/game_wasm.js + dist/game_wasm_bg.wasm
  │  browser packager: Brotli compression, assemble the mini game package
  ▼
minigame.zip → WeChat DevTools / WeChat (WXWebAssembly)
```

- WeChat mini games have no DOM. The platform work lives in the export package's JS adapter, `adapter.js`: it installs the DOM / WASM / WebGL shims and a browser-shaped `AudioContext` facade. This repository provides the Rust-side surface it needs plus the build-side tooling.
- `prep-wasm` patches the wasm-bindgen glue for `WXWebAssembly` and strips the wasm Global exports that iOS rejects.
- The packager Brotli-compresses the wasm in the browser, validates the package size limits, and ships the wasm as a mini game subpackage.
- Audio plays through `wx.createWebAudioContext()`, and storage persists through `wx.getStorageSync` / `wx.setStorageSync`.

## FAQ

**Which Bevy version is supported?**
Bevy 0.20 (see `Cargo.toml`).

**Why does `prep-wasm` fail saying the wasm does not link `WechatMinigamePlugin`?**
The `wasm32` + `wechat-minigame` build does not call `add_plugins(WechatMinigamePlugin)`, or that code is compiled out by cfg. This check is intentional — it catches a missing plugin.

**Do I need a font asset for text?**
No. Bevy's `2d` feature set includes `default_font` and uses the embedded font.

**The wasm is too big. What can I do?**
Install `wasm-opt` (Binaryen) so `prep-wasm` can optimize the size. The packager Brotli-compresses the wasm in the browser and fails validation when the package size limits are exceeded.

**Why is MSAA off by default?**
4x MSAA at full device DPR is the dominant mobile rendering cost. Use `MinigameRenderSettings` to turn it on.

**Can I preview on a real device?**
Yes, but device preview and uploads require your own WeChat mini game AppID; `touristappid` only works in the DevTools simulator.

## License

Dual-licensed under [MIT](https://github.com/pigfall/bevy-wxminigame/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/pigfall/bevy-wxminigame/blob/main/LICENSE-APACHE), at your option.

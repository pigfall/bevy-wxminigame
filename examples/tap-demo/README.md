# Tap Demo

An interactive example game that shows how to use `bevy-wxminigame`. The same
source runs as a normal desktop Bevy app and exports to a WeChat mini game
package.

The only platform-specific code is compiled for WeChat wasm builds:

```rust
app.add_plugins(DefaultPlugins);

// Must be added after DefaultPlugins: it reconfigures the primary window
// that WindowPlugin just spawned.
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.add_plugins(bevy_wxminigame::WechatMinigamePlugin);
```

`WechatMinigamePlugin` configures the primary window for the real WeChat
viewport and `#bevy-canvas`, defaults every camera to `Msaa::Off`, and
dismisses `wx.showLoading` after the first rendered frames. `storage::load` /
`storage::save` go through the adapter's `localStorage` shim, which is backed
by `wx.getStorageSync` / `wx.setStorageSync`.

The example's only asset is `assets/audio/bgm.ogg`, a looping background
track played with Bevy's `AudioPlayer` and `PlaybackSettings::LOOP`. The `audio`
feature enables `bevy_audio` with the Ogg Vorbis decoder; on WeChat the
adapter's `AudioContext` facade routes Bevy's audio output through
`wx.createWebAudioContext()`. The text needs no font asset because the Bevy
`2d` feature set enables `default_font`, so it uses Bevy's embedded font.

## Export to a WeChat mini game

The export has two stages: the `bevy-wechatminigame` CLI builds the game for
`wasm32-unknown-unknown` and prepares the wasm-bindgen output, then the browser
packager at <https://export-bevy-to-wechat.tangbe.me/> assembles it into a
WeChat mini game package.

### 1. Prerequisites

```bash
rustup target add wasm32-unknown-unknown
```

Install the wasm-bindgen CLI matching the version in this repository's
`Cargo.lock` (currently `0.2.130`):

```bash
cargo install wasm-bindgen-cli --version 0.2.130
```

`wasm-opt` (Binaryen) is optional. Without it the export succeeds with a
warning and a larger wasm.

### 2. Install the `bevy-wechatminigame` CLI

```bash
cargo install --git https://github.com/pigfall/bevy-wxminigame
```

From a checkout of this repository you can install the same binary locally by
running `cargo install --path .` in the repository root.

### 3. Build the wasm

From this directory:

```bash
bevy-wechatminigame prep-wasm
```

Or from the repository root, pointing at the example's manifest:

```bash
bevy-wechatminigame prep-wasm --manifest-path examples/tap-demo/Cargo.toml
```

The CLI builds `wasm32-unknown-unknown` in release mode with
`--no-default-features --features wechat-minigame` (the `features` list comes
from `[package.metadata.wxminigame]` in `Cargo.toml`), runs `wasm-bindgen
--target no-modules --no-typescript --out-name game_wasm`, patches the glue for
WXWebAssembly, removes the wasm Global exports that iOS rejects, and runs
`wasm-opt` when it is available. It writes two files to `dist/`:

- `dist/game_wasm.js` — the patched JS glue
- `dist/game_wasm_bg.wasm` — the uncompressed wasm module

The build fails if the wasm does not link `WechatMinigamePlugin`, which catches
a missing `add_plugins` call in the `wasm32` / `wechat-minigame` build.

Useful options: `--out-dir <dir>` (default `<game>/dist`), `--profile
<profile>` (default `release`), `--skip-cargo` to reuse an existing wasm,
`--skip-wasm-opt`, and `--dry-run` to print the resolved paths and build
command without writing anything.

### 4. Package in the web packager

Open <https://export-bevy-to-wechat.tangbe.me/> (the page switches between
English and Chinese). Packaging runs entirely in the browser:

1. **Upload Bevy build artifacts.** Upload `dist/game_wasm.js` with *Choose JS
   glue* and `dist/game_wasm_bg.wasm` with *Choose wasm*, or drop both files
   onto the page, or upload a zip containing the two files with *Choose
   artifact zip*. The packager needs the uncompressed `game_wasm_bg.wasm`;
   Brotli compression is done in the browser.
2. **Assets and extra files.** Upload `examples/tap-demo/assets` with *Choose
   assets folder* (or a zip of it with *Choose assets zip*). Its only file is
   `audio/bgm.ogg`, the looping background music. The text uses Bevy's
   embedded default font, so no font asset is needed. For a game with extra JS
   files, add them here too.
3. **Configuration.** Click *Import Cargo.toml* and choose
   `examples/tap-demo/Cargo.toml` to prefill the form from
   `[package.metadata.wxminigame]` (`app-name = "Tap Demo"`,
   `project-name = "tap-demo"`). Set the AppID: the default `touristappid` is
   enough for the DevTools simulator, while previewing on a device or
   uploading requires your own AppID. `device-orientation` defaults to
   `landscape`, which matches this example. The *Advanced configuration*
   fields (subpackage directory, minimum base library, Brotli quality, package
   size limits, iOS high-performance flags) can stay at their defaults.
4. **Export.** Click *Package mini game zip*. The packager validates the inputs
   and configuration, patches the glue, removes wasm Global exports,
   Brotli-compresses the wasm, assembles the mini game package (`adapter.js`,
   `game.json`, `project.config.json`, and the wasm subpackage), and downloads
   `minigame.zip`.

Unzip `minigame.zip` and import the unzipped directory in WeChat DevTools with
compile type `game`.

## Using the crate in your own game

Add the runtime crate behind a `wechat-minigame` feature. Reference it from a
git (or path) source; the in-repo example uses `path = "../.."` because it
lives inside this repository.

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

`prep-wasm` writes to `dist/` by default; pass `--out-dir` to change that.
Other `[package.metadata.wxminigame]` fields (`appid`, `subpackage`,
`device-orientation`, ...) can be filled in here and are picked up when you
import `Cargo.toml` in the web packager.

Then add `WechatMinigamePlugin` after `DefaultPlugins` as shown above, and call
`bevy_wxminigame::configure_window(&mut window)` for any secondary window you
create (the plugin logs a console warning when one is not configured). To keep
MSAA enabled on a camera, override `MinigameRenderSettings` after adding the
plugin:

```rust
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.insert_resource(bevy_wxminigame::MinigameRenderSettings {
    msaa: Msaa::Sample4,
});
```

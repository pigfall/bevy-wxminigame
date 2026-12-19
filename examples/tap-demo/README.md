# Tap Demo

An interactive example game that shows how to use `bevy-wxminigame`. The same
source runs as a normal desktop Bevy app and exports to a WeChat mini game
package.

Tap or click the orange square to score. A miss resets the current score, and
the best score is saved with `bevy_wxminigame::storage` so it survives across
runs in WeChat.

## What it demonstrates

| Feature | Where |
| --- | --- |
| `bevy_wxminigame::WechatMinigamePlugin` | `src/main.rs`, added after `DefaultPlugins` |
| `bevy_wxminigame::storage::load` / `save` | `load_best_score` / `save_best_score` in `src/main.rs` |
| `wechat-minigame` Cargo feature | `Cargo.toml` |
| `[package.metadata.wxminigame]` export settings | `Cargo.toml` |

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

The example has no `assets/` directory: the Bevy `2d` feature set enables
`default_font`, so the text uses Bevy's embedded font.

## Run on desktop

From the repository root:

```bash
cargo run -p tap-demo
```

On desktop the plugin is not compiled and the storage helpers are not linked,
so the best score starts fresh on every launch.

## Export to a WeChat mini game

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

### 2. Install the exporter

The full package pipeline (adapter JS, `game.json`, brotli compression, package
size checks) lives in
[`bevy-wxminigame-tool`](https://github.com/pigfall/bevy-wxminigame-tool):

```bash
git clone https://github.com/pigfall/bevy-wxminigame-tool
cargo install --path bevy-wxminigame-tool/crates/wxminigame-export
```

If the tool repository is already cloned next to this one, use
`cargo install --path ../bevy-wxminigame-tool/crates/wxminigame-export`.

### 3. Export

From this directory:

```bash
cd examples/tap-demo
cargo wxminigame export
```

The exporter builds the game for `wasm32-unknown-unknown` with
`--no-default-features --features wechat-minigame`, runs wasm-bindgen, patches
the glue, and writes the package to `examples/tap-demo/minigame/` (git-ignored).

Import `minigame/` in WeChat DevTools with compile type `game`. The default
`touristappid` is enough for the simulator. To preview on a device, pass your
own AppID:

```bash
cargo wxminigame export --appid wx1234567890abcdef
```

or set `WECHAT_APPID`. `cargo wxminigame export --dry-run` prints the resolved
paths and build command without building anything.

Because the example has no `assets/` directory, the exporter prints
`warning: assets directory ... not found; packaging without assets`. That is
expected: the font is embedded in the wasm.

### Wasm preparation only

This crate also ships a `bevy-wechatminigame` CLI that runs the wasm half of
the pipeline and writes `game_wasm.js` + `game_wasm_bg.wasm` to `dist/` for a
web packager. Build it first instead of wrapping it in `cargo run`, because it
invokes Cargo itself:

```bash
cargo build --bin bevy-wechatminigame
./target/debug/bevy-wechatminigame prep-wasm --manifest-path examples/tap-demo/Cargo.toml
```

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
out-dir = "minigame"
```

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

See the [tool repository documentation](https://github.com/pigfall/bevy-wxminigame-tool/blob/main/docs/summary.md)
for the full export configuration reference.

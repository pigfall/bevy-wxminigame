# bevy-wxminigame

Runtime glue and build helpers for [Bevy](https://bevyengine.org) 0.20 games
exported to WeChat mini games.

This crate is the game-side half of the export pipeline. The host-side
exporter, which assembles the complete mini game package, lives in
[`bevy-wxminigame-tool`](https://github.com/pigfall/bevy-wxminigame-tool)
(`cargo wxminigame export`).

## What it provides

- `WechatMinigamePlugin` — add it **after** `DefaultPlugins`. It configures the
  primary window for the WeChat viewport and `#bevy-canvas`, applies
  `MinigameRenderSettings` to every camera (`Msaa::Off` by default), dismisses
  `wx.showLoading` after the first rendered frames, and warns about extra
  windows that were not configured.
- `configure_window` — manual window configuration for custom/secondary
  windows, or when the plugin is added before `DefaultPlugins`.
- `storage::load` / `storage::save` — UTF-8 key-value persistence through the
  adapter's `localStorage` shim; no-ops on native targets so shared game code
  needs no `cfg` branches.
- Build-side helpers (`config`, `glue`, `wasm`, `tools`, `prep`) and the
  `bevy-wechatminigame` `prep-wasm` CLI, shared with the exporter. They compile
  without Bevy, so host tools depend on this crate with
  `default-features = false`.

## Example

[`examples/tap-demo`](examples/tap-demo) is a small interactive game that uses
the plugin and storage helpers and runs both on desktop and in WeChat. From the
repository root:

```bash
cargo run -p tap-demo
```

See the [example README](examples/tap-demo/README.md) for what it demonstrates
and the full export steps.

## Cargo features

- `runtime` (default) — enables the Bevy runtime plugin and window helpers.
  Disable it (`default-features = false`) when only the build-side modules are
  needed, for example in the host exporter.

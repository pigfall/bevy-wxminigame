[English](README.en.md) | 简体中文

# bevy-wxminigame

用于将 [Bevy](https://bevyengine.org) 0.20 游戏导出到微信小游戏的运行时胶水和构建辅助工具。

本 crate 是导出流水线中游戏端的一半。宿主端的打包器负责在浏览器中组装完整的微信小游戏包，位于
<https://export-bevy-to-wechat.tangbe.me/>。

## 提供的内容

- `WechatMinigamePlugin` — 请在 `DefaultPlugins` **之后**添加。它会针对微信视口和
  `#bevy-canvas` 配置主窗口，将 `MinigameRenderSettings` 应用到每个相机（默认
  `Msaa::Off`），在首批帧渲染完成后关闭 `wx.showLoading`，并对未配置的额外窗口发出告警。
- `configure_window` — 用于自定义/次要窗口，或在插件先于 `DefaultPlugins` 添加时手动配置窗口。
- `storage::load` / `storage::save` — 通过适配器的 `localStorage` 垫片实现 UTF-8 键值持久化；
  在原生平台上为空操作，因此共享的游戏代码无需 `cfg` 分支。
- 构建端辅助模块（`config`、`glue`、`wasm`、`tools`、`prep`），供 `bevy-wechatminigame`
  的 `prep-wasm` CLI 使用。它们无需 Bevy 即可编译，因此宿主工具可以以
  `default-features = false` 依赖本 crate。

## 示例

[`examples/tap-demo`](examples/tap-demo) 是一个小型交互式游戏，使用本插件和存储辅助函数，
既可运行在桌面端，也可运行在微信中。在仓库根目录执行：

```bash
cargo run -p tap-demo
```

它演示的内容以及完整的导出步骤见[示例 README](examples/tap-demo/README.md)。

## Cargo 特性

- `runtime`（默认）— 启用 Bevy 运行时插件和窗口辅助函数。当只需要构建端模块时（例如在宿主
  构建工具中），请禁用它（`default-features = false`）。

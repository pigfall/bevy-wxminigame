[English](https://github.com/pigfall/bevy-wxminigame/blob/main/README.en.md) | 简体中文

# bevy-wxminigame

[![crates.io](https://img.shields.io/crates/v/bevy-wxminigame.svg)](https://crates.io/crates/bevy-wxminigame)
[![docs.rs](https://docs.rs/bevy-wxminigame/badge.svg)](https://docs.rs/bevy-wxminigame)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/pigfall/bevy-wxminigame/blob/main/LICENSE-MIT)
[![Bevy 0.20](https://img.shields.io/badge/Bevy-0.20-FA9E33)](https://bevyengine.org)

用于将 [Bevy](https://bevyengine.org) 0.20 游戏导出到**微信小游戏**（WeChat Mini Game）的 Rust 运行时胶水、构建 CLI 和浏览器端打包器。同一份 Bevy 游戏代码可以照常在桌面端运行，也可以编译为 WebAssembly（`wasm32-unknown-unknown`）后打包成微信小游戏，在微信开发者工具模拟器和真机上运行。

项目由三部分组成：

- **运行时**：`WechatMinigamePlugin` 和 `storage` 等 Rust 侧胶水，把 Bevy 窗口、渲染与存档接到微信小游戏的 `wx` API 和 `WXWebAssembly` 上。
- **构建 CLI**：`bevy-wechatminigame prep-wasm` 一条命令完成 cargo wasm 构建、wasm-bindgen、glue 修补和 wasm 后处理。
- **浏览器打包器**：<https://export-bevy-to-wechat.tangbe.me/> 在浏览器内完成 Brotli 压缩和小游戏包组装，产出可直接导入微信开发者工具的 `minigame.zip`。

## 特性

- **桌面 / 微信同源代码**：平台相关代码只有几行，并且全部放在 `#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]` 之后，游戏逻辑只写一份。
- **开箱即用的窗口配置**：`WechatMinigamePlugin` 把主窗口配置成真实的微信视口尺寸和 `#bevy-canvas`，默认关闭所有相机的 MSAA（全 DPR 下的 4x MSAA 是移动端最大的渲染开销），并在首批帧渲染后关闭 `wx.showLoading`。需要时可以添加 `MinigameRenderSettings` 重新打开 MSAA。
- **存档**：`bevy_wxminigame::storage::load` / `save` 通过适配层的 `localStorage` shim 落到 `wx.getStorageSync` / `wx.setStorageSync`，桌面端为无操作，存档代码不需要分支。
- **音频**：导出包的适配层提供 `AudioContext` 门面，把 Bevy `bevy_audio` 的输出路由到 `wx.createWebAudioContext()`，`AudioPlayer` 搭配 Ogg Vorbis 等解码器可以直接使用。
- **CLI 构建流水线**：`prep-wasm` 自动完成 wasm 构建、wasm-bindgen（`no-modules` 目标）、针对 `WXWebAssembly` 的 glue 修补、移除 iOS 拒绝的 wasm Global exports，并在检测到 `wasm-opt` 时做体积优化；如果 wasm 没有链接 `WechatMinigamePlugin`，构建会直接失败。
- **浏览器内打包**：上传 `game_wasm.js`、`game_wasm_bg.wasm` 和游戏资源，浏览器里完成 Brotli 压缩，生成包含 `adapter.js`、`game.json`、`project.config.json` 和 wasm 分包的小游戏包。
- **无需字体资源**：Bevy `2d` feature 自带内嵌默认字体（`default_font`），文字不需要额外准备字体文件。

## 快速开始

需要 Rust 1.97.1 及以上（见 `Cargo.toml` 的 `rust-version`）。

### 1. 安装工具

```bash
rustup target add wasm32-unknown-unknown

# wasm-bindgen-cli 版本需与本仓库 Cargo.lock 一致（当前 0.2.130）
cargo install wasm-bindgen-cli --version 0.2.130

# 安装构建 CLI
cargo install --git https://github.com/pigfall/bevy-wxminigame
```

`wasm-opt`（Binaryen）是可选的：没有它构建仍然成功，只是会给出警告并且 wasm 体积更大。

### 2. 构建 wasm

在你的游戏目录（包含 `Cargo.toml`）运行：

```bash
bevy-wechatminigame prep-wasm
```

它会读取 `[package.metadata.wxminigame]` 里的 `features`，以 release 模式构建 `wasm32-unknown-unknown`（`--no-default-features --features wechat-minigame`），并把两个文件写入 `dist/`：

- `dist/game_wasm.js` — 修补后的 JS glue
- `dist/game_wasm_bg.wasm` — 未压缩的 wasm 模块

常用选项：`--out-dir <dir>`（默认 `<游戏目录>/dist`）、`--profile <profile>`（默认 `release`）、`--manifest-path <Cargo.toml>`、`--skip-cargo`（复用已有 wasm）、`--skip-wasm-opt`、`--wasm-bindgen <path>`、`--wasm-opt <path>`、`--dry-run`（只打印解析出的路径和构建命令）。

### 3. 在浏览器里打包

打开 <https://export-bevy-to-wechat.tangbe.me/>（页面支持中英文切换）：

1. 上传 `dist/game_wasm.js`（*Choose JS glue*）和 `dist/game_wasm_bg.wasm`（*Choose wasm*），或者上传包含两者的 zip（*Choose artifact zip*）；
2. 上传游戏资源目录或资源 zip；
3. 点击 *Import Cargo.toml* 导入游戏的 `Cargo.toml`，自动填充 `app-name`、`project-name` 等配置，并填写 AppID（默认 `touristappid` 只够模拟器使用；真机预览或上传需要自己的 AppID）；
4. 点击 *Package mini game zip*，下载 `minigame.zip`。

解压 `minigame.zip`，在微信开发者工具中以 `game` 编译类型导入解压后的目录即可。

完整的导出步骤和示例参数见[示例 README](https://github.com/pigfall/bevy-wxminigame/blob/main/examples/tap-demo/README.md)。

## Claude Code Skill：一句话导出

仓库内置了 Claude Code skill [`skills/bevy-wxminigame-export`](https://github.com/pigfall/bevy-wxminigame/blob/main/skills/bevy-wxminigame-export/SKILL.md)。安装后直接对 Claude 说“帮我把这个游戏导出到微信小游戏”，它会自动完成：检查并接入 `bevy-wxminigame` → 检查工具链 → `bevy-wechatminigame prep-wasm` 构建 wasm → 启动无头 Edge/Chrome 操作[在线打包器](https://export-bevy-to-wechat.tangbe.me/)（导入 `Cargo.toml`、上传 glue / wasm / assets、点击打包）→ 下载并解压 `minigame.zip`。

安装（复制到 Claude Code 的 skills 目录）：

```bash
# 用户级（所有项目可用）
cp -r skills/bevy-wxminigame-export ~/.claude/skills/
# 或项目级
mkdir -p .claude/skills && cp -r skills/bevy-wxminigame-export .claude/skills/
```

```powershell
# Windows PowerShell
Copy-Item -Recurse skills\bevy-wxminigame-export $HOME\.claude\skills\
```

依赖：Node.js 18+ 和 Edge/Chrome（脚本 `scripts/pack.mjs` 通过 CDP 驱动无头浏览器，无需 npm 依赖；找不到浏览器时用环境变量 `BROWSER_PATH` 指定）。打包器是纯前端页面，不需要登录。

## 示例：tap-demo

[`examples/tap-demo`](https://github.com/pigfall/bevy-wxminigame/tree/main/examples/tap-demo) 是一个交互式示例游戏：点击（触摸）橙色方块得分，点空会重置当前分数，最高分通过 `storage` 保存，同时播放循环背景音乐。同一份源码既作为普通桌面 Bevy 应用运行，也能导出为微信小游戏。详见[示例 README](https://github.com/pigfall/bevy-wxminigame/blob/main/examples/tap-demo/README.md)。

## 在项目中使用

把 runtime crate 放在 `wechat-minigame` feature 后面，桌面和 Web 构建就不会编译它：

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

在 `DefaultPlugins` **之后**添加插件——它会重新配置 `WindowPlugin` 刚创建的主窗口（视口尺寸、`#bevy-canvas`、`fit_canvas_to_parent`）：

```rust
app.add_plugins(DefaultPlugins);

// 必须在 DefaultPlugins 之后添加
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.add_plugins(bevy_wxminigame::WechatMinigamePlugin);
```

其他入口：

- 自定义/额外窗口：调用 `bevy_wxminigame::configure_window(&mut window)`（插件发现未配置的窗口时会在控制台打印警告）。
- 保留 MSAA：在添加插件后覆盖 `MinigameRenderSettings`：

```rust
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.insert_resource(bevy_wxminigame::MinigameRenderSettings {
    msaa: Msaa::Sample4,
});
```

- 存档：

```rust
bevy_wxminigame::storage::save("key", "value");
let value = bevy_wxminigame::storage::load("key");
```

- 只需要构建侧模块（`config` / `glue` / `wasm` / `tools` / `prep`）而不想引入 Bevy 的主机工具，可以用 `default-features = false` 依赖本 crate。

## `[package.metadata.wxminigame]` 配置

所有字段都是可选的。`prep-wasm` 读取构建字段，其余字段在浏览器打包器导入 `Cargo.toml` 时生效：

| 字段 | 说明 |
|---|---|
| `features` | `prep-wasm` 构建 wasm 时启用的 Cargo features，默认 `["wechat-minigame"]` |
| `no-default-features` | 构建 wasm 时是否传 `--no-default-features`，默认 `true` |
| `app-name` / `project-name` | 小游戏显示名称和项目名 |
| `appid` | 微信小游戏 AppID，默认 `touristappid`（仅模拟器可用） |
| `device-orientation` | 屏幕方向，默认 `landscape`（横屏） |
| `subpackage` | wasm 分包目录 |
| `assets` / `extra-js` | 资源目录和额外 JS 文件 |
| `min-base-library` / `loading-title` / `log-prefix` | 最低基础库版本、加载文案、日志前缀 |
| `brotli-quality` / `main-size-mib` / `total-size-mib` | Brotli 压缩质量和主包/总包体积上限 |
| `ios-high-performance` / `ios-high-performance-plus` | iOS 高性能模式相关开关 |
| `audio-ogg` / `audio-quality` / `audio-mono-*` | 音频转码/压缩选项 |
| `out-dir` / `wasm-artifact` / `render-dpr-cap` | 打包器使用的输出目录、wasm 文件名和 DPR 上限 |

## 工作原理

```
Bevy 游戏 (Rust)
  │  cargo build --target wasm32-unknown-unknown --features wechat-minigame
  ▼
wasm + wasm-bindgen glue
  │  bevy-wechatminigame prep-wasm：修补 glue、移除 Global exports、wasm-opt
  ▼
dist/game_wasm.js + dist/game_wasm_bg.wasm
  │  浏览器打包器：Brotli 压缩、组装小游戏包
  ▼
minigame.zip → 微信开发者工具 / 微信（WXWebAssembly）
```

- 微信小游戏没有 DOM，平台相关的工作由导出包里的 JS 适配层 `adapter.js` 完成：它安装 DOM / WASM / WebGL shim 和浏览器形状的 `AudioContext` 门面；本仓库提供它需要的 Rust 侧接口和构建侧工具。
- `prep-wasm` 针对 `WXWebAssembly` 修补 wasm-bindgen glue，并移除 iOS 拒绝的 wasm Global exports。
- 打包器在浏览器内完成 Brotli 压缩并校验包体积限制，wasm 以小游戏分包的形式分发。
- 音频通过 `wx.createWebAudioContext()` 输出，存储通过 `wx.getStorageSync` / `wx.setStorageSync` 持久化。

## 常见问题（FAQ）

**支持哪些 Bevy 版本？**
当前针对 Bevy 0.20（见 `Cargo.toml`）。

**为什么 `prep-wasm` 报错说 wasm 没有链接 `WechatMinigamePlugin`？**
说明 `wasm32` + `wechat-minigame` 的构建里没有调用 `add_plugins(WechatMinigamePlugin)`，或者这段代码被 `cfg` 条件编译掉了。这是故意设计的检查，用来发现漏加插件。

**文字需要准备字体资源吗？**
不需要。Bevy `2d` feature 集包含 `default_font`，使用内嵌字体。

**wasm 太大怎么办？**
安装 `wasm-opt`（Binaryen）让 `prep-wasm` 做体积优化；打包器会在浏览器内做 Brotli 压缩，并在超过包体积限制时给出校验错误。

**为什么插件默认关闭 MSAA？**
全设备 DPR 下的 4x MSAA 是移动端最大的渲染开销。需要时用 `MinigameRenderSettings` 单独打开。

**能用真机预览吗？**
可以，但真机预览和上传需要你自己的微信小游戏 AppID；`touristappid` 只适用于开发者工具模拟器。

## 许可证

以 [MIT](https://github.com/pigfall/bevy-wxminigame/blob/main/LICENSE-MIT) 或 [Apache-2.0](https://github.com/pigfall/bevy-wxminigame/blob/main/LICENSE-APACHE) 双许可，任选其一。

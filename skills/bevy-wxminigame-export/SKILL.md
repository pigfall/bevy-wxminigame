---
name: bevy-wxminigame-export
description: 将 Bevy (Rust) 游戏导出/打包为微信小游戏（WeChat Mini Game）。接入 bevy-wxminigame（Cargo.toml 依赖与 feature、main.rs 的 WechatMinigamePlugin）、运行 `bevy-wechatminigame prep-wasm` 构建 wasm，再用无头 Edge/Chrome 自动操作 https://export-bevy-to-wechat.tangbe.me/ 在线打包器生成 minigame.zip 并解压成可导入微信开发者工具的目录。用户说“把游戏导出/打包到微信小游戏”“export Bevy game to WeChat mini game”“生成 minigame.zip”时使用。
---

# Bevy → 微信小游戏 导出

把当前 Bevy 游戏按三步导出成微信小游戏：

1. 接入 `bevy-wxminigame`（Cargo.toml + main.rs）
2. `bevy-wechatminigame prep-wasm` 构建 `dist/game_wasm.js` + `dist/game_wasm_bg.wasm`
3. 运行本 skill 的 `scripts/pack.mjs`，用无头 Edge/Chrome 自动操作在线打包器 <https://export-bevy-to-wechat.tangbe.me/>，下载 `minigame.zip` 并解压

参考仓库：<https://github.com/pigfall/bevy-wxminigame>（crates.io / docs.rs 同名 `bevy-wxminigame`）。

## 1. 定位游戏项目

- 找到游戏的 `Cargo.toml`（含 `[package]` 和 `bevy` 依赖）与 `src/main.rs`。若用户没指明且目录有歧义，先问清楚路径。
- 下文用 `$GAME` 表示游戏目录（`Cargo.toml` 所在目录），Windows 下在 Git Bash 里用 `/c/...` 或普通路径都可以。

## 2. 检查并接入 bevy-wxminigame

检查 `$GAME/Cargo.toml`，缺少则补上（保留游戏已有依赖）：

```toml
[dependencies]
bevy-wxminigame = { version = "0.1", optional = true }
# 若 crates.io 不可用可用 git 源：
# bevy-wxminigame = { git = "https://github.com/pigfall/bevy-wxminigame", optional = true }

[features]
wechat-minigame = ["dep:bevy-wxminigame"]

[package.metadata.wxminigame]
app-name = "<游戏显示名>"
project-name = "<项目名>"
features = ["wechat-minigame"]
```

- 如果游戏用了音频（`bevy_audio`），在 `wechat-minigame` feature 里同时加上需要的 bevy 子 feature，例如 `"bevy/bevy_audio", "bevy/wav", "bevy/vorbis"`（桌面构建不受影响）。
- 检查 `$GAME/src/main.rs`：`WechatMinigamePlugin` 必须在 `DefaultPlugins` **之后**添加，并加 cfg：

```rust
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
app.add_plugins(bevy_wxminigame::WechatMinigamePlugin);
```

- 可选能力（按需提示用户）：`bevy_wxminigame::storage::load/save` 存档、`bevy_wxminigame::MinigameRenderSettings { msaa: Msaa::Sample4 }` 重新开启 MSAA、`bevy_wxminigame::configure_window(&mut window)` 配置额外窗口。
- 如果游戏已有 `[package.metadata.wxminigame]`（如 `appid`、`device-orientation`），保留即可，打包器会自动读取。

## 3. 检查工具链

```bash
rustup target list --installed | grep -q wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown

# wasm-bindgen-cli 版本必须与游戏 Cargo.lock 中 wasm-bindgen 一致
grep -A1 'name = "wasm-bindgen"' "$GAME/Cargo.lock" | head -4   # 取 version
wasm-bindgen --version                                          # 不一致则安装对应版本
cargo install wasm-bindgen-cli --version <version>

# 构建 CLI
bevy-wechatminigame --version || cargo install bevy-wxminigame
```

`wasm-opt`（Binaryen）可选：没有也不影响构建，只是 wasm 更大。

## 4. 构建 wasm

```bash
cd "$GAME" && bevy-wechatminigame prep-wasm
# 或在任意目录：bevy-wechatminigame prep-wasm --manifest-path "$GAME/Cargo.toml"
```

产物：`$GAME/dist/game_wasm.js` 和 `$GAME/dist/game_wasm_bg.wasm`（release、wasm32-unknown-unknown、`--no-default-features --features wechat-minigame`，已修补 glue、移除 iOS 拒绝的 Global exports、可选 wasm-opt）。

常用选项：`--out-dir <dir>`、`--profile <profile>`、`--skip-cargo`、`--skip-wasm-opt`、`--dry-run`。

## 5. 浏览器自动打包

运行（Node 18+，无需安装任何 npm 依赖）：

```bash
node "<skill 目录>/scripts/pack.mjs" \
  --manifest "$GAME/Cargo.toml" \
  --glue "$GAME/dist/game_wasm.js" \
  --wasm "$GAME/dist/game_wasm_bg.wasm" \
  --assets "$GAME/assets" \
  --out "$GAME/minigame.zip" \
  --unzip "$GAME/minigame"
```

- `--assets`：资源目录（不存在可省略）；脚本会自动压成 zip 后通过打包器的 *Choose assets zip* 上传。**注意：打包器要求上传的 assets zip 里是 assets 目录的内容本身**（如 `audio/bgm.ogg`），脚本已按此处理。
- `--appid <AppID>`：覆盖 AppID（默认读 `[package.metadata.wxminigame].appid`，缺省 `touristappid` 只能用于模拟器）。
- `--out` 默认 `$GAME/minigame.zip`；`--unzip` 可选（省略则只产出 zip）。
- 脚本会：启动无头 Edge/Chrome（找不到时用环境变量 `BROWSER_PATH` 指定）→ 打开打包器 → 导入 Cargo.toml 预填配置 → 上传 glue/wasm/assets → 点击「打包输出小游戏 zip」→ 读取生成的 zip 字节写入本地 → 解压 → 输出 JSON 结果（zip 路径、大小、解压目录、文件列表）后关闭浏览器。
- 可用 `--headful` 打开可见窗口（调试用），`--timeout <ms>` 调整等待打包完成时间（默认 300000）。

## 6. 报告结果

成功后告诉用户：

- `minigame.zip` 和解压目录（默认 `$GAME/minigame/`）的路径；目录内含 `adapter.js`、`game.json`、`project.config.json` 和 wasm 分包（默认 `bevy/`）。
- 下一步：在微信开发者工具中「导入项目」，目录选解压后的目录，编译类型选 `game`（小游戏）。
- 真机预览/上传需要用户自己的微信小游戏 AppID（`touristappid` 仅模拟器可用）；包体积上限默认主包 4 MiB、总包 30 MiB，最低基础库 2.24.0。iOS 真机可用打包器高级配置里的 `iOSHighPerformance` 开关（可在 `[package.metadata.wxminigame]` 里设置 `ios-high-performance = true`）。

## 故障排查

| 现象 | 处理 |
|---|---|
| `prep-wasm` 报 wasm 未链接 `WechatMinigamePlugin` | `src/main.rs` 漏加插件或被 cfg 条件编译掉了，回到第 2 步 |
| wasm-bindgen 版本不匹配报错 | 按 `Cargo.lock` 的 `wasm-bindgen` 版本安装 `wasm-bindgen-cli` |
| 编译失败提示缺少 `wasm32-unknown-unknown` | `rustup target add wasm32-unknown-unknown` |
| 打包器页面报配置校验错误（`.error-list`） | 检查 `app-name` / `project-name` / `main-size-mib` / `total-size-mib` 等配置；脚本会把错误信息打印出来 |
| 包体积超限 | 安装 `wasm-opt` 后重新 `prep-wasm`；或在 `[package.metadata.wxminigame]` 调 `brotli-quality` / `main-size-mib` |
| `pack.mjs` 报找不到浏览器 | 传 `BROWSER_PATH` 指向 Edge/Chrome 可执行文件 |
| `pack.mjs` 超时 | 大 wasm 的 Brotli 压缩较慢，增大 `--timeout`；用 `--headful` 观察页面 |

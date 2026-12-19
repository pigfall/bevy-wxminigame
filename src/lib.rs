//! Runtime glue and build helpers for Bevy games exported to WeChat mini games.
//!
//! The platform work lives in the export package's JS adapter: it installs the
//! DOM/WASM/WebGL shims and a browser-shaped `AudioContext` over
//! `wx.createWebAudioContext()`. This crate provides:
//!
//! - the small Rust surface a game needs (behind the default `runtime` feature):
//!   - [`WechatMinigamePlugin`] configures the primary window (viewport/canvas),
//!     dismisses `wx.showLoading` after the first frames, warns about
//!     additional windows that were not configured, and applies
//!     [`MinigameRenderSettings`] (MSAA off by default); add it after
//!     `DefaultPlugins`;
//!   - [`configure_window`] does the window part manually for custom/secondary
//!     windows or when the plugin is added before `DefaultPlugins`;
//!   - [`storage`] reads/writes through the adapter's `localStorage` shim.
//! - build-side logic shared with `wxminigame-export` and the bundled
//!   `bevy-wechatminigame` binary: manifest parsing ([`config`]), wasm-bindgen
//!   glue patching ([`glue`]), wasm post-processing ([`wasm`]), tool discovery
//!   ([`tools`]) and the wasm preparation pipeline ([`prep`]). These modules
//!   compile without Bevy, so the host exporter depends on this crate with
//!   `default-features = false`.
//!
//! Add the crate behind a `wechat-minigame` feature so web/desktop builds do
//! not compile it:
//!
//! ```toml
//! [features]
//! wechat-minigame = ["native-audio", "bevy/vorbis", "dep:bevy-wxminigame"]
//!
//! [dependencies]
//! bevy-wxminigame = { version = "0.1", optional = true }
//! ```

pub mod config;
pub mod glue;
pub mod prep;
pub mod storage;
pub mod tools;
pub mod wasm;

#[cfg(feature = "runtime")]
mod runtime;

#[cfg(feature = "runtime")]
pub use runtime::*;

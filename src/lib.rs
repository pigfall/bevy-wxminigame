//! Runtime glue for Bevy games exported to WeChat mini games.
//!
//! The platform work lives in the export package's JS adapter: it installs the
//! DOM/WASM/WebGL shims and a browser-shaped `AudioContext` over
//! `wx.createWebAudioContext()`. This crate only provides the small Rust
//! surface a game needs:
//!
//! - [`WechatMinigamePlugin`] configures the primary window (viewport/canvas),
//!   dismisses `wx.showLoading` after the first frames, warns about additional
//!   windows that were not configured, and applies [`MinigameRenderSettings`]
//!   (MSAA off by default); add it after `DefaultPlugins`;
//! - [`configure_window`] does the window part manually for custom/secondary
//!   windows or when the plugin is added before `DefaultPlugins`;
//! - [`storage`] reads/writes through the adapter's `localStorage` shim.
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

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};

#[cfg(target_arch = "wasm32")]
use bevy::window::WindowResolution;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};

/// Global installed by the mini game adapter; must match the export package.
#[cfg(target_arch = "wasm32")]
const API_GLOBAL: &str = "BevyMiniGame";

pub mod storage;

/// Apply the mini game canvas selector and the logical viewport size.
///
/// [`WechatMinigamePlugin`] calls this automatically for the primary window.
/// Call it manually only when the game creates custom/secondary windows, uses
/// `primary_window: None`, or configures the window before adding the plugin.
pub fn configure_window(window: &mut Window) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some((width, height)) = viewport_size() {
            window.resolution = WindowResolution::new(width, height);
        }
        window.fit_canvas_to_parent = true;
        window.canvas = Some("#bevy-canvas".to_string());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = window;
}

/// Configures the primary window and dismisses `wx.showLoading` after the
/// first rendered frames.
///
/// Add this **after** `DefaultPlugins`: `WindowPlugin` spawns the primary
/// window during plugin build, and this plugin updates it before winit creates
/// the web canvas. If the game adds it before `DefaultPlugins`, the primary
/// window does not exist yet, so call [`configure_window`] manually in that
/// case.
#[derive(Default, Clone, Copy)]
pub struct WechatMinigamePlugin;

/// Rendering defaults applied to every camera on the WeChat mini game.
///
/// 4x MSAA at the full device DPR is the dominant mobile rendering cost.
/// The plugin inserts this resource and applies it every frame; a game can
/// override it after adding the plugin:
///
/// ```ignore
/// app.insert_resource(bevy_wxminigame::MinigameRenderSettings {
///     msaa: Msaa::Sample4,
/// });
/// ```
#[derive(Resource, Debug, Clone, Copy)]
pub struct MinigameRenderSettings {
    pub msaa: Msaa,
}

impl Default for MinigameRenderSettings {
    fn default() -> Self {
        Self { msaa: Msaa::Off }
    }
}

impl Plugin for WechatMinigamePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        {
            {
                let world = app.world_mut();
                let mut query = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
                if let Ok(mut window) = query.single_mut(world) {
                    configure_window(&mut *window);
                } else {
                    warn_console(
                        "[bevy-wxminigame] no primary window found; add WechatMinigamePlugin \
                         after DefaultPlugins, or call configure_window manually",
                    );
                }
            }
            app.init_resource::<MinigameRenderSettings>();
            app.add_systems(PostUpdate, apply_render_settings);
            app.add_systems(Last, hide_loading_after_first_frames);
            app.add_observer(warn_unconfigured_window);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = app;
    }
}

/// Keep mobile cameras at the configured MSAA level. This runs every frame so
/// cameras spawned after startup are covered too.
#[cfg(target_arch = "wasm32")]
fn apply_render_settings(
    settings: Res<MinigameRenderSettings>,
    mut cameras: Query<&mut Msaa, With<Camera>>,
) {
    for mut msaa in &mut cameras {
        if *msaa != settings.msaa {
            *msaa = settings.msaa;
        }
    }
}

/// A window is considered configured when it targets the adapter's canvas and
/// follows its parent size. `configure_window` sets both.
fn window_is_configured(window: &Window) -> bool {
    window.canvas.as_deref() == Some("#bevy-canvas") && window.fit_canvas_to_parent
}

/// Only the primary window is configured automatically. Secondary windows are
/// created by the game, and Bevy does not allow changing `window.canvas` after
/// the winit window exists, so surface the mistake instead of failing silently.
///
/// This is an `On<Add<Window>>` observer, not a per-frame system: it runs only
/// when a `Window` component is added.
#[cfg(target_arch = "wasm32")]
fn warn_unconfigured_window(event: On<Add<Window>>, windows: Query<&Window>) {
    let entity = event.entity;
    let Ok(window) = windows.get(entity) else {
        return;
    };
    if !window_is_configured(window) {
        warn_console(&format!(
            "[bevy-wxminigame] window {entity:?} is not configured for WeChat; \
             only the primary window is configured automatically. \
             Call configure_window(&mut window) when creating additional windows."
        ));
    }
}

/// Logical viewport in CSS pixels, as exposed by the adapter.
#[cfg(target_arch = "wasm32")]
pub fn viewport_size() -> Option<(u32, u32)> {
    let api = mini_game_api()?;
    let width = call_number(&api, "viewportWidth")?;
    let height = call_number(&api, "viewportHeight")?;
    if width < 1.0 || height < 1.0 {
        return None;
    }
    Some((width as u32, height as u32))
}

#[cfg(target_arch = "wasm32")]
fn mini_game_api() -> Option<JsValue> {
    let global = js_sys::global();
    let api = js_sys::Reflect::get(&global, &JsValue::from_str(API_GLOBAL)).ok()?;
    if api.is_null() || api.is_undefined() {
        None
    } else {
        Some(api)
    }
}

#[cfg(target_arch = "wasm32")]
fn call_number(api: &JsValue, name: &str) -> Option<f64> {
    let function = js_sys::Reflect::get(api, &JsValue::from_str(name)).ok()?;
    let function = function.dyn_ref::<js_sys::Function>()?;
    function.call0(api).ok()?.as_f64()
}

#[cfg(target_arch = "wasm32")]
fn warn_console(message: &str) {
    let global = js_sys::global();
    let Ok(console) = js_sys::Reflect::get(&global, &JsValue::from_str("console")) else {
        return;
    };
    let Ok(warn) = js_sys::Reflect::get(&console, &JsValue::from_str("warn")) else {
        return;
    };
    if let Some(function) = warn.dyn_ref::<js_sys::Function>() {
        let _ = function.call1(&console, &JsValue::from_str(message));
    }
}

/// `game.js` keeps `wx.showLoading` visible until a few frames have rendered.
/// `App::run` returns after winit's event loop is set up, so a system is the
/// reliable place to dismiss it.
#[cfg(target_arch = "wasm32")]
fn hide_loading_after_first_frames(mut frames: Local<u32>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *frames += 1;
    if *frames < 3 {
        return;
    }
    *done = true;
    let Some(api) = mini_game_api() else {
        return;
    };
    let Ok(hide) = js_sys::Reflect::get(&api, &JsValue::from_str("hideLoading")) else {
        return;
    };
    if let Some(function) = hide.dyn_ref::<js_sys::Function>() {
        let _ = function.call0(&api);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_configured_and_unconfigured_windows() {
        let mut window = Window::default();
        assert!(!window_is_configured(&window));

        window.canvas = Some("#bevy-canvas".to_string());
        window.fit_canvas_to_parent = true;
        assert!(window_is_configured(&window));

        window.canvas = Some("#other-canvas".to_string());
        assert!(!window_is_configured(&window));
    }
}

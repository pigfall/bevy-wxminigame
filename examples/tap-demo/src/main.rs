//! Tap Demo: an interactive Bevy 0.20 example for `bevy-wxminigame`.
//!
//! Tap (or click) the orange square to score points while a looping background
//! track plays from `assets/audio/bgm.ogg`. A miss resets the current score,
//! and the best score is saved with `bevy_wxminigame::storage` so it survives
//! across runs in the WeChat mini game. The game logic is the same on desktop
//! and in WeChat; only the `wechat-minigame` feature adds the runtime plugin
//! and the storage calls.

use bevy::audio::Volume;
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowResolution};

/// Size of the square target in logical pixels.
const TARGET_SIZE: f32 = 72.0;
/// Gap kept between the target and the window edges.
const EDGE_MARGIN: f32 = 64.0;
/// Space reserved at the top of the screen for the HUD text.
const HUD_HEIGHT: f32 = 96.0;
/// Storage key for the best score (only used by the WeChat storage helpers).
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
const BEST_SCORE_KEY: &str = "tap-demo.best-score";

fn main() {
    let mut app = App::new();

    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Tap Demo".into(),
            // Desktop window size. On WeChat, `WechatMinigamePlugin` replaces
            // this with the real CSS viewport size before the canvas is
            // created.
            resolution: WindowResolution::new(844, 390),
            ..default()
        }),
        ..default()
    }));

    // Must be added AFTER `DefaultPlugins`: `WindowPlugin` spawns the primary
    // window during plugin build, and this plugin reconfigures that window
    // (viewport size, `#bevy-canvas`, fit-to-parent) before winit creates the
    // canvas. It also defaults every camera to `Msaa::Off` and dismisses
    // `wx.showLoading` after the first rendered frames.
    //
    // On non-wasm builds the code is compiled out, so the same app runs on
    // desktop and in the browser.
    #[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
    app.add_plugins(bevy_wxminigame::WechatMinigamePlugin);

    // To opt back into MSAA (4x MSAA at full phone DPR is the dominant mobile
    // rendering cost, which is why the plugin defaults to `Msaa::Off`), insert
    // the settings resource after adding the plugin:
    //
    // #[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
    // app.insert_resource(bevy_wxminigame::MinigameRenderSettings {
    //     msaa: Msaa::Sample4,
    // });

    app.insert_resource(ClearColor(Color::srgb(0.06, 0.08, 0.14)))
        .insert_resource(Game::new())
        .add_systems(Startup, setup)
        .add_systems(Update, (handle_taps, update_score_text).chain())
        .run();
}

/// Game state: current score, best score and a tiny dependency-free RNG.
#[derive(Resource)]
struct Game {
    score: u32,
    best: u32,
    rng: u32,
}

impl Game {
    fn new() -> Self {
        Self {
            score: 0,
            best: load_best_score(),
            rng: 0x9e37_79b9,
        }
    }

    /// xorshift32: good enough to pick target positions without adding a
    /// dependency.
    fn next_random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng & 0xffff) as f32 / u16::MAX as f32
    }

    /// A random target position inside the window, below the HUD.
    fn next_target_position(&mut self, width: f32, height: f32) -> Vec2 {
        let margin = TARGET_SIZE * 0.5 + EDGE_MARGIN;
        let min_x = -width * 0.5 + margin;
        let max_x = width * 0.5 - margin;
        let min_y = -height * 0.5 + margin;
        let max_y = height * 0.5 - margin - HUD_HEIGHT;

        let rx = self.next_random();
        let ry = self.next_random();
        let x = min_x + (max_x.max(min_x) - min_x) * rx;
        let y = min_y + (max_y.max(min_y) - min_y) * ry;
        Vec2::new(x, y)
    }
}

#[derive(Component)]
struct Target;

#[derive(Component)]
struct ScoreText;

fn score_text(game: &Game) -> String {
    format!("Score: {}    Best: {}", game.score, game.best)
}

fn setup(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut game: ResMut<Game>,
) {
    commands.spawn(Camera2d);

    // Looping background music. The `audio` Bevy feature includes the Ogg
    // Vorbis decoder; on WeChat the adapter's `AudioContext` facade routes
    // Bevy's audio output to `wx.createWebAudioContext()`.
    commands.spawn((
        AudioPlayer::new(asset_server.load("audio/bgm.ogg")),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.6)),
    ));

    let (width, height) = windows
        .single()
        .map(|window| (window.width(), window.height()))
        .unwrap_or((844.0, 390.0));

    commands.spawn((
        Target,
        Sprite::from_color(Color::srgb(0.98, 0.62, 0.2), Vec2::splat(TARGET_SIZE)),
        Transform::from_translation(game.next_target_position(width, height).extend(0.0)),
    ));

    // No font asset handle: Bevy's `default_font` feature (enabled by `2d`)
    // embeds a font, so the mini game package needs no asset files for text.
    commands.spawn((
        ScoreText,
        Text2d::new(score_text(&game)),
        TextFont {
            font_size: FontSize::Px(30.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(0.0, height * 0.5 - HUD_HEIGHT * 0.45, 10.0),
    ));
    commands.spawn((
        Text2d::new("Tap the square - a miss resets your score"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.65, 0.72, 0.85)),
        Transform::from_xyz(0.0, height * 0.5 - HUD_HEIGHT * 0.95, 10.0),
    ));
}

fn update_score_text(game: Res<Game>, mut texts: Query<&mut Text2d, With<ScoreText>>) {
    if !game.is_changed() {
        return;
    }
    for mut text in &mut texts {
        text.0 = score_text(&game);
    }
}

fn handle_taps(
    mut game: ResMut<Game>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    mut targets: Query<&mut Transform, With<Target>>,
) {
    // On WeChat, touches arrive as Bevy touch input (the adapter maps touch
    // events to pointer events, which winit turns into `TouchInput`); on
    // desktop they arrive as mouse clicks. Hosts that report one tap as both
    // a touch and a mouse press should only score once, so prefer the touch.
    let mut taps: Vec<Vec2> = Vec::new();
    for touch in touches.iter_just_pressed() {
        taps.push(touch.position());
    }
    if taps.is_empty() && mouse.just_pressed(MouseButton::Left) {
        if let Ok(window) = windows.single() {
            if let Some(cursor) = window.cursor_position() {
                taps.push(cursor);
            }
        }
    }
    if taps.is_empty() {
        return;
    }

    let Ok((camera, camera_transform)) = cameras.single() else {
        return;
    };
    let Ok(mut target_transform) = targets.single_mut() else {
        return;
    };
    let (width, height) = windows
        .single()
        .map(|window| (window.width(), window.height()))
        .unwrap_or((844.0, 390.0));
    let half_target = Vec2::splat(TARGET_SIZE * 0.5);

    for screen_position in taps {
        let Ok(world_position) = camera.viewport_to_world_2d(camera_transform, screen_position)
        else {
            continue;
        };
        let target_position = target_transform.translation.truncate();
        if (world_position - target_position)
            .abs()
            .cmple(half_target)
            .all()
        {
            game.score += 1;
            if game.score > game.best {
                game.best = game.score;
                save_best_score(game.best);
            }
            target_transform.translation = game.next_target_position(width, height).extend(0.0);
        } else {
            game.score = 0;
        }
    }
}

/// Read the saved best score. On WeChat this goes through the adapter's
/// `localStorage` shim (backed by `wx.*StorageSync`); on native it returns 0.
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
fn load_best_score() -> u32 {
    bevy_wxminigame::storage::load(BEST_SCORE_KEY)
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}

#[cfg(not(all(target_arch = "wasm32", feature = "wechat-minigame")))]
fn load_best_score() -> u32 {
    0
}

/// Persist the best score. Storage helpers are no-ops on native targets, so
/// shared game code can call them without cfg branches; here the cfg only
/// avoids depending on the crate when the `wechat-minigame` feature is off.
#[cfg(all(target_arch = "wasm32", feature = "wechat-minigame"))]
fn save_best_score(score: u32) {
    bevy_wxminigame::storage::save(BEST_SCORE_KEY, &score.to_string());
}

#[cfg(not(all(target_arch = "wasm32", feature = "wechat-minigame")))]
fn save_best_score(_score: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_stays_inside_the_window_below_the_hud() {
        let mut game = Game {
            score: 0,
            best: 0,
            rng: 0x9e37_79b9,
        };
        let (width, height) = (844.0, 390.0);
        let margin = TARGET_SIZE * 0.5 + EDGE_MARGIN;
        for _ in 0..1000 {
            let position = game.next_target_position(width, height);
            assert!(position.x >= -width * 0.5 + margin);
            assert!(position.x <= width * 0.5 - margin);
            assert!(position.y >= -height * 0.5 + margin);
            assert!(position.y <= height * 0.5 - margin - HUD_HEIGHT);
        }
    }
}

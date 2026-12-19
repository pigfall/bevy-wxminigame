use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// `[package.metadata.wxminigame]` in the game's Cargo.toml. Every field is
/// optional; defaults are applied by the consumer (`wxminigame-export` uses
/// the full config, the `prep-wasm` CLI only reads the build fields).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct GameConfig {
    pub app_name: Option<String>,
    pub project_name: Option<String>,
    pub appid: Option<String>,
    pub out_dir: Option<PathBuf>,
    pub subpackage: Option<String>,
    pub features: Option<Vec<String>>,
    pub no_default_features: Option<bool>,
    pub assets: Option<PathBuf>,
    pub extra_js: Vec<PathBuf>,
    pub device_orientation: Option<String>,
    pub min_base_library: Option<String>,
    pub loading_title: Option<String>,
    pub log_prefix: Option<String>,
    pub brotli_quality: Option<u32>,
    pub main_size_mib: Option<f64>,
    pub total_size_mib: Option<f64>,
    pub wasm_artifact: Option<String>,
    pub render_dpr_cap: Option<f64>,
    pub ios_high_performance: Option<bool>,
    pub ios_high_performance_plus: Option<bool>,
    pub audio_ogg: Option<bool>,
    pub audio_quality: Option<u32>,
    pub audio_mono_prefix: Option<String>,
    pub audio_mono_quality: Option<u32>,
}

/// One parsed manifest: the game package name, target hints and wxminigame
/// metadata. Targets are parsed locally so the build tools never need to run a
/// `cargo metadata` subprocess (which can block on Cargo's registry locks).
#[derive(Debug, Clone)]
pub struct ManifestInfo {
    pub package_name: String,
    pub project_dir: PathBuf,
    pub config: GameConfig,
    pub bin_name: Option<String>,
    pub lib_name: Option<String>,
    pub has_main_rs: bool,
}

impl ManifestInfo {
    /// Cargo features enabled for the wasm build.
    pub fn features(&self) -> Vec<String> {
        self.config
            .features
            .clone()
            .unwrap_or_else(|| vec!["wechat-minigame".to_string()])
    }

    /// Whether `--no-default-features` is passed to `cargo build`.
    pub fn no_default_features(&self) -> bool {
        self.config.no_default_features.unwrap_or(true)
    }
}

/// Walk up from `start` to the nearest manifest that declares `[package]`.
pub fn find_manifest(start: &Path) -> Result<PathBuf> {
    let mut dir = start
        .canonicalize()
        .with_context(|| format!("resolve {}", start.display()))?;
    loop {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() && manifest_has_package(&candidate)? {
            return Ok(candidate);
        }
        let Some(parent) = dir.parent() else {
            break;
        };
        if parent == dir {
            break;
        }
        dir = parent.to_path_buf();
    }
    bail!(
        "could not find a Cargo.toml with [package] above {}; pass --manifest-path",
        start.display()
    );
}

pub fn load_manifest(path: &Path) -> Result<ManifestInfo> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    let package = value
        .get("package")
        .and_then(toml::Value::as_table)
        .with_context(|| format!("{} has no [package]", path.display()))?;
    let package_name = package
        .get("name")
        .and_then(toml::Value::as_str)
        .with_context(|| format!("{} has no package.name", path.display()))?
        .to_string();

    let config = match package
        .get("metadata")
        .and_then(|metadata| metadata.get("wxminigame"))
        .cloned()
    {
        Some(value) => {
            let config: GameConfig = value.try_into().with_context(|| {
                format!("parse [package.metadata.wxminigame] in {}", path.display())
            })?;
            config
        }
        None => GameConfig::default(),
    };

    let project_dir = path
        .parent()
        .with_context(|| format!("{} has no parent", path.display()))?
        .to_path_buf();

    // `[[bin]]` is a top-level array of tables. An implicit bin target also
    // exists when src/main.rs is present; it uses the package name.
    let bin_name = value
        .get("bin")
        .and_then(toml::Value::as_array)
        .and_then(|bins| bins.first())
        .and_then(|bin| bin.get("name"))
        .and_then(toml::Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            value
                .get("bin")
                .and_then(toml::Value::as_array)
                .is_some()
                .then(|| package_name.clone())
        });
    let has_main_rs = project_dir.join("src").join("main.rs").is_file();
    let lib_name = value
        .get("lib")
        .and_then(|lib| lib.get("name"))
        .and_then(toml::Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            value
                .get("lib")
                .is_some()
                .then(|| package_name.replace('-', "_"))
        });

    Ok(ManifestInfo {
        package_name,
        project_dir,
        config,
        bin_name,
        lib_name,
        has_main_rs,
    })
}

pub fn resolve_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

/// Cargo's target directory for this project: `CARGO_TARGET_DIR`, else the
/// nearest workspace root's `target/`, else `<project>/target/`.
pub fn target_dir(project_dir: &Path) -> PathBuf {
    if let Some(value) = env::var_os("CARGO_TARGET_DIR") {
        let path = PathBuf::from(value);
        return if path.is_absolute() {
            path
        } else {
            project_dir.join(path)
        };
    }

    let mut dir = project_dir.to_path_buf();
    loop {
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file() {
            if let Ok(text) = fs::read_to_string(&manifest) {
                if let Ok(value) = toml::from_str::<toml::Value>(&text) {
                    if value.get("workspace").is_some() {
                        return dir.join("target");
                    }
                }
            }
        }
        let Some(parent) = dir.parent() else {
            break;
        };
        if parent == dir {
            break;
        }
        dir = parent.to_path_buf();
    }
    project_dir.join("target")
}

/// wasm-bindgen version resolved in Cargo.lock (nearest ancestor), if present.
pub fn wasm_bindgen_lock_version(project_dir: &Path) -> Option<String> {
    let mut dir = project_dir.to_path_buf();
    loop {
        let lock = dir.join("Cargo.lock");
        if lock.is_file() {
            let text = fs::read_to_string(&lock).ok()?;
            let value: toml::Value = toml::from_str(&text).ok()?;
            let packages = value.get("package")?.as_array()?;
            return packages
                .iter()
                .find(|package| {
                    package.get("name").and_then(toml::Value::as_str) == Some("wasm-bindgen")
                })
                .and_then(|package| package.get("version"))
                .and_then(toml::Value::as_str)
                .map(str::to_string);
        }
        let parent = dir.parent()?;
        if parent == dir {
            return None;
        }
        dir = parent.to_path_buf();
    }
}

fn manifest_has_package(path: &Path) -> Result<bool> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    Ok(value.get("package").is_some())
}

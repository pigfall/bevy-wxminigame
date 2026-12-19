//! Build a Bevy game's wasm and prepare `game_wasm.js` + `game_wasm_bg.wasm`
//! for WeChat mini game packaging.
//!
//! Used by the `bevy-wechatminigame prep-wasm` CLI.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::config::{ManifestInfo, target_dir, wasm_bindgen_lock_version};
use crate::{glue, tools, wasm};

/// Options for one wasm preparation run.
pub struct PrepareOptions<'a> {
    pub manifest: &'a ManifestInfo,
    pub manifest_path: &'a Path,
    /// Directory that receives `game_wasm.js` and `game_wasm_bg.wasm`.
    pub out_dir: &'a Path,
    /// Directory shown as `out:` in the dry-run plan; defaults to `out_dir`.
    pub plan_out_dir: Option<&'a Path>,
    pub profile: &'a str,
    /// Explicit wasm-bindgen CLI path; falls back to `WASM_BINDGEN` / PATH.
    pub wasm_bindgen: Option<&'a Path>,
    /// Explicit wasm-opt binary path; falls back to `WASM_OPT` / PATH.
    pub wasm_opt: Option<&'a Path>,
    /// Use an already-built wasm file instead of building with Cargo.
    pub prebuilt_wasm: Option<&'a Path>,
    pub skip_cargo: bool,
    pub skip_wasm_opt: bool,
    /// Clear `out_dir` before writing the prepared artifacts.
    pub clean_out_dir: bool,
    pub dry_run: bool,
    /// Extra line printed in the dry-run plan (for example the appid).
    pub appid: Option<&'a str>,
}

/// Paths of the prepared artifacts, ready for compression or upload.
#[derive(Debug, Clone)]
pub struct PreparedWasm {
    pub glue_js: PathBuf,
    pub wasm: PathBuf,
}

/// Build (unless skipped or prebuilt) and prepare the wasm artifacts in
/// [`PrepareOptions::out_dir`].
///
/// Returns `Ok(None)` for a dry run after printing the resolved plan.
pub fn prepare_wasm(options: &PrepareOptions<'_>) -> Result<Option<PreparedWasm>> {
    let manifest = options.manifest;
    let target_dir = target_dir(&manifest.project_dir);
    let (wasm_path, artifact_name) = match options.prebuilt_wasm {
        Some(path) => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            (path.to_path_buf(), name)
        }
        None => artifact_path(manifest, &target_dir, options.profile)?,
    };

    let cargo = tools::find_tool("cargo", "CARGO", &[]);
    let wasm_bindgen = resolve_tool(options.wasm_bindgen, "wasm-bindgen", "WASM_BINDGEN");
    let expected_bindgen = wasm_bindgen_lock_version(&manifest.project_dir);
    println!("  wasm artifact: {}", wasm_path.display());

    if options.dry_run {
        print_plan(
            options,
            cargo.as_deref(),
            wasm_bindgen.as_deref(),
            &wasm_path,
            &artifact_name,
        );
        return Ok(None);
    }

    let wasm_bindgen = wasm_bindgen.context(
        "wasm-bindgen CLI not found; install it with `cargo install wasm-bindgen-cli --version <version>`",
    )?;
    check_wasm_bindgen_version(&wasm_bindgen, expected_bindgen.as_deref())?;

    if options.prebuilt_wasm.is_some() {
        println!("+ using prebuilt wasm ({})", wasm_path.display());
    } else if !options.skip_cargo {
        let cargo = cargo.context("cargo not found on PATH")?;
        cargo_build(&cargo, manifest, options.manifest_path, options.profile)?;
    } else {
        println!("+ skipping cargo build (skip-cargo)");
    }
    if !wasm_path.is_file() {
        if options.prebuilt_wasm.is_some() {
            bail!("wasm file not found: {}", wasm_path.display());
        }
        bail!(
            "missing wasm artifact {}; run without --skip-cargo",
            wasm_path.display()
        );
    }
    if !wasm::wasm_links_plugin(&wasm_path)? {
        bail!(
            "{} does not link bevy_wxminigame::WechatMinigamePlugin; add \
             `app.add_plugins(bevy_wxminigame::WechatMinigamePlugin)` to the game \
             for wasm32 / the wechat-minigame feature",
            wasm_path.display()
        );
    }

    if options.clean_out_dir {
        tools::reset_dir(options.out_dir)?;
    } else {
        fs::create_dir_all(options.out_dir)
            .with_context(|| format!("create {}", options.out_dir.display()))?;
    }
    let scratch = target_dir.join("wxminigame-prep");
    tools::reset_dir(&scratch)?;

    // wasm-bindgen decides whether to run its externref transform from the
    // wasm's `target_features` section. The build disables reference-types but
    // wasm-ld still advertises it (see wasm::repair_reference_types_for_bindgen),
    // so feed wasm-bindgen a repaired copy instead of touching the artifact.
    let patched_input = scratch.join("input.wasm");
    let patched = wasm::repair_reference_types_for_bindgen(&wasm_path, &patched_input)?;
    let bindgen_input = if patched { &patched_input } else { &wasm_path };
    if patched {
        println!("  stripped reference-types from wasm target features");
    }

    let mut bindgen = Command::new(&wasm_bindgen);
    bindgen
        .arg("--target")
        .arg("no-modules")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(options.out_dir)
        .arg("--out-name")
        .arg("game_wasm")
        .arg(bindgen_input);
    tools::run(&mut bindgen, "wasm-bindgen")?;
    if patched {
        if let Err(error) = fs::remove_file(&patched_input) {
            println!(
                "warning: could not remove {}: {error}",
                patched_input.display()
            );
        }
    }

    let glue_path = options.out_dir.join("game_wasm.js");
    let glue_text =
        fs::read_to_string(&glue_path).with_context(|| format!("read {}", glue_path.display()))?;
    fs::write(&glue_path, glue::patch_glue(&glue_text)?)?;

    let wasm_glue = options.out_dir.join("game_wasm_bg.wasm");
    let removed = wasm::strip_global_exports(&wasm_glue)?;
    if !removed.is_empty() {
        println!("  removed global exports: {}", removed.join(", "));
    }

    if options.skip_wasm_opt {
        println!("+ skipping wasm-opt (skip-wasm-opt)");
    } else if let Some(wasm_opt) = resolve_tool(options.wasm_opt, "wasm-opt", "WASM_OPT") {
        optimize_wasm(&wasm_opt, &wasm_glue)?;
    } else {
        println!("warning: wasm-opt not found; using unoptimized wasm");
    }

    Ok(Some(PreparedWasm {
        glue_js: glue_path,
        wasm: wasm_glue,
    }))
}

fn resolve_tool(explicit: Option<&Path>, name: &str, env_var: &str) -> Option<PathBuf> {
    explicit
        .filter(|path| path.is_file())
        .map(Path::to_path_buf)
        .or_else(|| tools::find_tool(name, env_var, &[]))
}

fn print_plan(
    options: &PrepareOptions<'_>,
    cargo: Option<&Path>,
    wasm_bindgen: Option<&Path>,
    wasm_path: &Path,
    artifact_name: &str,
) {
    let manifest = options.manifest;
    println!("\n=== plan ===");
    println!(
        "  out: {}",
        options.plan_out_dir.unwrap_or(options.out_dir).display()
    );
    if let Some(appid) = options.appid {
        println!("  appid: {appid}");
    }
    println!("  profile: {}", options.profile);
    println!("  artifact: {}", wasm_path.display());
    println!("  artifact name: {artifact_name}");
    let cargo_display = cargo
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "<not found>".to_string());
    println!("  cargo: {cargo_display}");
    println!(
        "  wasm-bindgen: {}",
        wasm_bindgen
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<not found>".to_string())
    );
    if options.prebuilt_wasm.is_some() {
        println!("  build: skipped (--wasm)");
    } else {
        let profile_args = if options.profile == "release" {
            "--release".to_string()
        } else {
            format!("--profile {}", options.profile)
        };
        println!(
            "  build: {cargo_display} build {profile_args} --target wasm32-unknown-unknown{} --features {}",
            if manifest.no_default_features() {
                " --no-default-features"
            } else {
                ""
            },
            manifest.features().join(",")
        );
    }
}

fn cargo_build(
    cargo: &Path,
    manifest: &ManifestInfo,
    manifest_path: &Path,
    profile: &str,
) -> Result<()> {
    let mut command = Command::new(cargo);
    command.current_dir(&manifest.project_dir).arg("build");
    if profile == "release" {
        command.arg("--release");
    } else {
        command.arg("--profile").arg(profile);
    }
    command
        .arg("--target")
        .arg("wasm32-unknown-unknown")
        .arg("--manifest-path")
        .arg(manifest_path);
    if manifest.no_default_features() {
        command.arg("--no-default-features");
    }
    let features = manifest.features();
    if !features.is_empty() {
        command.arg("--features").arg(features.join(","));
    }

    // Performance settings for the shipped release build. The game is
    // CPU-bound in wasm (Bevy schedule + wgpu command encoding), so optimize
    // for speed; strip/wasm-opt/brotli still keep the package compact.
    // Override with WXMINIGAME_RELEASE_OPT_LEVEL=s for a size-first build.
    // Custom profiles carry their own settings in Cargo.toml (a fast dev
    // profile must not get LTO or single-codegen-unit linking, which is what
    // makes release builds slow).
    if profile == "release" {
        let opt_level =
            env::var("WXMINIGAME_RELEASE_OPT_LEVEL").unwrap_or_else(|_| "3".to_string());
        command
            .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", opt_level)
            .env("CARGO_PROFILE_RELEASE_LTO", "thin")
            .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
            .env("CARGO_PROFILE_RELEASE_PANIC", "abort")
            .env("CARGO_PROFILE_RELEASE_STRIP", "symbols");
    }

    let mut rustflags = env::var("RUSTFLAGS").unwrap_or_default();
    if !rustflags.contains("target-feature=-reference-types") {
        rustflags.push_str(" -C target-feature=-reference-types");
    }
    command.env("RUSTFLAGS", rustflags.trim());

    tools::run(&mut command, "cargo build")
}

fn artifact_path(
    manifest: &ManifestInfo,
    target_dir: &Path,
    profile: &str,
) -> Result<(PathBuf, String)> {
    let (file_stem, artifact_name) = if let Some(name) = &manifest.config.wasm_artifact {
        (name.trim_end_matches(".wasm").to_string(), name.clone())
    } else if let Some(name) = &manifest.bin_name {
        (name.to_string(), name.to_string())
    } else if manifest.has_main_rs {
        (manifest.package_name.clone(), manifest.package_name.clone())
    } else if let Some(name) = &manifest.lib_name {
        (name.replace('-', "_"), name.to_string())
    } else {
        bail!(
            "package {} has no bin/lib target; set wasm-artifact in metadata",
            manifest.package_name
        );
    };

    let path = target_dir
        .join("wasm32-unknown-unknown")
        .join(profile_dir(profile))
        .join(format!("{file_stem}.wasm"));
    Ok((path, artifact_name))
}

/// Cargo's artifact directory for a profile: the `dev` profile writes to
/// `debug`, everything else uses the profile name as-is.
fn profile_dir(profile: &str) -> &str {
    match profile {
        "dev" | "test" => "debug",
        other => other,
    }
}

fn check_wasm_bindgen_version(cli: &Path, expected: Option<&str>) -> Result<()> {
    let output = Command::new(cli)
        .arg("--version")
        .output()
        .with_context(|| format!("run {} --version", cli.display()))?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if let Some(expected) = expected {
        if !text.contains(expected) {
            bail!(
                "wasm-bindgen CLI is `{text}` but the game uses {expected}; \
                 install with `cargo install wasm-bindgen-cli --version {expected}`"
            );
        }
    }
    println!("+ wasm-bindgen ({text})");
    Ok(())
}

fn optimize_wasm(wasm_opt: &Path, wasm: &Path) -> Result<()> {
    let optimized = wasm.with_extension("opt.wasm");
    println!("+ wasm-opt -O4");
    let status = Command::new(wasm_opt)
        .arg("-O4")
        .arg("--enable-bulk-memory")
        .arg("--enable-nontrapping-float-to-int")
        .arg("--enable-sign-ext")
        .arg("--enable-multivalue")
        .arg("--enable-mutable-globals")
        .arg("-o")
        .arg(&optimized)
        .arg(wasm)
        .status();
    match status {
        Ok(status) if status.success() && optimized.is_file() => {
            fs::remove_file(wasm)?;
            fs::rename(&optimized, wasm)?;
        }
        _ => println!("warning: wasm-opt failed; using unoptimized wasm"),
    }
    Ok(())
}

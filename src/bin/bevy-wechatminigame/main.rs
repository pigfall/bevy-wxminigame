use std::env;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use bevy_wxminigame::config::{find_manifest, load_manifest, resolve_path};
use bevy_wxminigame::prep::{PrepareOptions, prepare_wasm};

#[derive(Debug, Parser)]
#[command(
    name = "bevy-wechatminigame",
    version,
    about = "Prepare Bevy wasm for the WeChat mini game web packager",
    after_help = "Run from the game directory:\n  bevy-wechatminigame prep-wasm\n  bevy-wechatminigame prep-wasm --out-dir dist"
)]
struct Cli {
    #[command(subcommand)]
    command: CliCommand,
}

#[derive(Debug, Subcommand)]
enum CliCommand {
    /// Build wasm and prepare game_wasm.js + game_wasm_bg.wasm for the web packager
    PrepWasm(PrepWasmArgs),
}

#[derive(Debug, Args)]
struct PrepWasmArgs {
    /// Cargo.toml of the game (default: search upward from the current directory)
    #[arg(long)]
    manifest_path: Option<PathBuf>,
    /// Output directory for game_wasm.js and game_wasm_bg.wasm (default: <game>/dist)
    #[arg(long)]
    out_dir: Option<PathBuf>,
    /// Cargo profile to build (default: release)
    #[arg(long)]
    profile: Option<String>,
    /// wasm-bindgen CLI path (default: PATH)
    #[arg(long)]
    wasm_bindgen: Option<PathBuf>,
    /// wasm-opt binary path (default: PATH)
    #[arg(long)]
    wasm_opt: Option<PathBuf>,
    /// Reuse the existing wasm for the selected profile
    #[arg(long)]
    skip_cargo: bool,
    /// Skip wasm-opt size optimization
    #[arg(long)]
    skip_wasm_opt: bool,
    /// Print the resolved paths and build command without writing files
    #[arg(long)]
    dry_run: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        CliCommand::PrepWasm(args) => prep_wasm(&args),
    }
}

fn prep_wasm(args: &PrepWasmArgs) -> Result<()> {
    let cwd = env::current_dir().context("get working directory")?;
    let manifest = match &args.manifest_path {
        Some(path) => path
            .canonicalize()
            .with_context(|| format!("resolve manifest {}", path.display()))?,
        None => find_manifest(&cwd)?,
    };
    let info = load_manifest(&manifest)?;
    let out_dir = resolve_path(
        &info.project_dir,
        &args
            .out_dir
            .clone()
            .unwrap_or_else(|| PathBuf::from("dist")),
    );

    println!(
        "wxminigame prep-wasm: {} -> {}",
        info.package_name,
        out_dir.display()
    );
    println!("  manifest: {}", manifest.display());
    println!("  features: {}", info.features().join(", "));

    let profile = args.profile.as_deref().unwrap_or("release").to_string();
    let prepared = prepare_wasm(&PrepareOptions {
        manifest: &info,
        manifest_path: &manifest,
        out_dir: &out_dir,
        plan_out_dir: None,
        profile: &profile,
        wasm_bindgen: args.wasm_bindgen.as_deref(),
        wasm_opt: args.wasm_opt.as_deref(),
        prebuilt_wasm: None,
        skip_cargo: args.skip_cargo,
        skip_wasm_opt: args.skip_wasm_opt,
        clean_out_dir: false,
        dry_run: args.dry_run,
        appid: None,
    })?;

    let Some(prepared) = prepared else {
        println!("\ndry run: no files written");
        return Ok(());
    };

    println!("\nprepared: {}", out_dir.display());
    println!("  {}", prepared.glue_js.display());
    println!("  {}", prepared.wasm.display());
    println!("upload these two files (or a zip of them) to the web packager");
    Ok(())
}

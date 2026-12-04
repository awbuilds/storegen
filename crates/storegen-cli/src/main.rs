// SPDX-License-Identifier: MIT
//! Storegen command-line interface.

#![forbid(unsafe_code)]

use std::error::Error as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use serde_json::json;

use storegen_core::capture::{self, CaptureRequest, MAX_CAPTURE_BYTES};
use storegen_core::error::{Error, Result};
use storegen_core::locale::Locale;
use storegen_core::manifest::Manifest;
use storegen_core::model::Platform;
use storegen_core::project::{Project, init};
use storegen_core::recent::{self, RecentProjects};
use storegen_core::render::{
    RenderOptions, RenderSummary, check_committed_files, check_manifest, render_all,
};
use storegen_core::validation::validate_project;
use storegen_templates::RuneRenderer;

#[derive(Parser, Debug)]
#[command(
    name = "storegen",
    version,
    about = "Generate Google Play and App Store marketing assets without a browser",
    long_about = "Storegen renders screenshots, feature graphics, and icons from one project file. It is native, deterministic, offline, and designed to run in CI."
)]
struct Cli {
    /// Emit one machine-readable JSON object on stdout.
    #[arg(long, global = true)]
    json: bool,

    /// Print render progress and debug logs.
    #[arg(long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Create a new store-assets project.
    Init(InitArgs),
    /// Import an existing app-store-screenshots.json deck.
    Import(ImportArgs),
    /// Capture a screenshot from a connected Android device.
    Capture(CaptureArgs),
    /// Render every planned asset.
    Render(RenderArgs),
    /// Render 16:9 promo stills for every screenshot slide.
    Promo(PromoArgs),
    /// Validate project configuration and rendered assets against store presets.
    Validate(ValidateArgs),
    /// Open the native Storegen Studio editor.
    Edit(EditArgs),
    /// Open a read-only native preview window.
    Preview(PreviewArgs),
    /// List or manage recent Storegen projects.
    Projects(ProjectsArgs),
    /// Report environment, preset, and project health.
    Doctor(DoctorArgs),
}

#[derive(Args, Debug)]
struct InitArgs {
    /// Application name used in the project and demo assets.
    name: String,
    /// Destination directory (defaults to ./store-assets).
    #[arg(long, default_value = "store-assets")]
    dir: PathBuf,
    /// Application package identifier.
    #[arg(long)]
    package: Option<String>,
    /// Replace an existing project.toml.
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct ImportArgs {
    /// Path to the legacy app-store-screenshots.json.
    legacy: PathBuf,
    /// Destination project directory.
    #[arg(long, default_value = "store-assets")]
    out: PathBuf,
    /// Replace an existing project.toml.
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct CaptureArgs {
    /// Project directory or project.toml path.
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// Capture only this slide id (defaults to the first matching screenshot slide).
    #[arg(long = "only")]
    only: Option<String>,
    /// android or ios; defaults to the first enabled platform.
    #[arg(long)]
    platform: Option<String>,
    /// Device alias; defaults to the first device on the platform.
    #[arg(long)]
    device: Option<String>,
    /// Locale tag; defaults to the project default locale.
    #[arg(long)]
    locale: Option<String>,
    /// Copy the capture into every locale enabled for the platform.
    #[arg(long)]
    all_locales: bool,
    /// Read a PNG/JPEG file instead of talking to adb (for CI and scripted assets).
    #[arg(long)]
    from: Option<PathBuf>,
    /// adb executable (defaults to `adb` on PATH).
    #[arg(long)]
    adb: Option<PathBuf>,
    /// Device serial when more than one device is connected.
    #[arg(long)]
    serial: Option<String>,
    /// List connected devices and exit.
    #[arg(long)]
    list: bool,
}

#[derive(Args, Debug)]
struct RenderArgs {
    /// Project directory or project.toml path.
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// Override the output directory.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Render only Android or iOS.
    #[arg(long)]
    platform: Option<String>,
    /// Render only one device alias.
    #[arg(long)]
    device: Option<String>,
    /// Render only one locale.
    #[arg(long)]
    locale: Option<String>,
    /// Render only one or more slide ids.
    #[arg(long = "only")]
    only: Vec<String>,
    /// Verify that fresh outputs match the committed manifest.
    #[arg(long)]
    check: bool,
    /// Ignore the incremental cache.
    #[arg(long)]
    force: bool,
    /// Merge this render's entries into the existing manifest instead of replacing it.
    #[arg(long)]
    merge_manifest: bool,
}

#[derive(Args, Debug)]
struct PromoArgs {
    /// Project directory or project.toml path.
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// Override the promo output directory (defaults to <output>/promo).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Render only Android or iOS.
    #[arg(long)]
    platform: Option<String>,
    /// Render only one device alias.
    #[arg(long)]
    device: Option<String>,
    /// Render only one locale.
    #[arg(long)]
    locale: Option<String>,
    /// Render only one or more slide ids.
    #[arg(long = "only")]
    only: Vec<String>,
    /// Verify that promo outputs match the promo manifest.
    #[arg(long)]
    check: bool,
    /// Ignore the incremental cache.
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct ValidateArgs {
    #[arg(long, default_value = ".")]
    project: PathBuf,
    #[arg(long)]
    out: Option<PathBuf>,
    /// Treat warnings as failures.
    #[arg(long)]
    strict: bool,
}

#[derive(Args, Debug)]
struct EditArgs {
    /// Project directory or project.toml path. Omit to use the current folder or recent projects.
    #[arg(long)]
    project: Option<PathBuf>,
    /// Arguments passed through to Rune (for example: -- --snap out.png).
    #[arg(last = true)]
    rune_args: Vec<String>,
}

#[derive(Args, Debug)]
struct PreviewArgs {
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// Slide id to preview.
    #[arg(long)]
    only: Option<String>,
}

#[derive(Args, Debug)]
struct ProjectsArgs {
    /// Remove one project path from the recent list.
    #[arg(long)]
    forget: Option<PathBuf>,
    /// Remove every recent project.
    #[arg(long, conflicts_with = "forget")]
    clear: bool,
}

#[derive(Args, Debug)]
struct DoctorArgs {
    #[arg(long, default_value = ".")]
    project: PathBuf,
}

fn main() -> ExitCode {
    let options = Cli::parse();
    install_panic_hook();
    let json = options.json;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(options)));
    match result {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(error)) => {
            if matches!(&error, Error::Reported) {
                return ExitCode::FAILURE;
            }
            if json {
                let chain = error_chain(&error);
                println!(
                    "{}",
                    json!({
                        "ok": false,
                        "error": error.to_string(),
                        "chain": chain,
                    })
                );
            } else {
                eprintln!("error: {error}");
                let mut source = error.source();
                while let Some(cause) = source {
                    eprintln!("  caused by: {cause}");
                    source = cause.source();
                }
            }
            ExitCode::FAILURE
        }
        Err(payload) => {
            if json {
                println!(
                    "{}",
                    json!({
                        "ok": false,
                        "error": "internal panic",
                        "detail": panic_message(payload),
                    })
                );
            } else {
                eprintln!(
                    "error: Storegen hit an internal error and recovered. No files were partially written by that step."
                );
            }
            ExitCode::FAILURE
        }
    }
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown location".to_string());
        eprintln!("storegen: internal panic caught at {location}");
        if std::env::var_os("RUST_BACKTRACE").is_some() {
            default_hook(info);
        }
    }));
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

fn error_chain(error: &Error) -> Vec<String> {
    let mut chain = Vec::new();
    let mut source = error.source();
    while let Some(cause) = source {
        chain.push(cause.to_string());
        source = cause.source();
    }
    chain
}

fn run(cli: Cli) -> Result<()> {
    init_tracing(cli.verbose);
    match cli.command {
        Command::Init(args) => run_init(args, cli.json),
        Command::Import(args) => run_import(args, cli.json),
        Command::Capture(args) => run_capture(args, cli.json),
        Command::Render(args) => run_render(args, cli.json),
        Command::Promo(args) => run_promo(args, cli.json),
        Command::Validate(args) => run_validate(args, cli.json),
        Command::Edit(args) => {
            storegen_app::run_editor(args.project.as_deref(), &args.rune_args)?;
            if cli.json {
                println!("{}", json!({"ok": true, "editor": true}));
            }
            Ok(())
        }
        Command::Preview(args) => {
            storegen_app::run_preview(&args.project, args.only.as_deref())?;
            if cli.json {
                println!("{}", json!({"ok": true, "preview": true}));
            }
            Ok(())
        }
        Command::Projects(args) => run_projects(args, cli.json),
        Command::Doctor(args) => run_doctor(args, cli.json),
    }
}

fn init_tracing(verbose: bool) {
    let filter = if verbose {
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("storegen=debug,info"))
    } else {
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("storegen=warn"))
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

fn run_init(args: InitArgs, json_output: bool) -> Result<()> {
    let package = args
        .package
        .unwrap_or_else(|| format!("dev.storegen.{}", storegen_core::fsutil::slug(&args.name)));
    let project = init(&args.dir, &args.name, &package, args.force)?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "project": project.root,
                "name": project.config.project.name,
                "slides": project.config.slides.len(),
                "next": ["storegen render", "storegen validate --strict"]
            })
        );
    } else {
        println!(
            "Created {} at {}",
            project.config.project.name,
            project.root.display()
        );
        println!(
            "Next: storegen render --project {} --verbose",
            project.root.display()
        );
        println!(
            "Then: storegen validate --project {} --strict",
            project.root.display()
        );
    }
    Ok(())
}

fn run_import(args: ImportArgs, json_output: bool) -> Result<()> {
    let report = storegen_import::import(&args.legacy, &args.out, args.force)?;
    if json_output {
        println!("{}", json!({"ok": true, "report": report}));
    } else {
        println!("Imported {} slides from {}", report.slides, report.source);
        println!("Screenshots copied: {}", report.screenshots_copied);
        if !report.warnings.is_empty() {
            println!("Warnings:");
            for warning in &report.warnings {
                println!("  - {warning}");
            }
        }
        if !report.unmapped.is_empty() {
            println!("Unmapped fields (not silently dropped):");
            for field in &report.unmapped {
                println!("  - {}: {} ({})", field.path, field.reason, field.value);
            }
        }
        println!(
            "Next: storegen render --project {} --verbose",
            args.out.display()
        );
    }
    Ok(())
}

fn run_capture(args: CaptureArgs, json_output: bool) -> Result<()> {
    let adb = args.adb.unwrap_or_else(|| PathBuf::from("adb"));
    if args.list {
        let devices = capture::adb_devices(&adb)?;
        if json_output {
            println!("{}", json!({"ok": true, "devices": devices}));
        } else if devices.is_empty() {
            println!(
                "No Android devices found. Start an emulator or run `adb connect <host:port>`."
            );
        } else {
            for device in devices {
                println!(
                    "{:<24} {:<10} {}",
                    device.serial,
                    device.state,
                    device.model.unwrap_or_default()
                );
            }
        }
        return Ok(());
    }

    let mut project = Project::load(&args.project)?;
    let platform = match args.platform {
        Some(platform) => Platform::parse(&platform)?,
        None => project
            .config
            .enabled_platforms()
            .first()
            .map(|(platform, _)| *platform)
            .ok_or_else(|| {
                Error::Config("no platform is enabled; enable android or ios first".to_string())
            })?,
    };
    if args.from.is_none() && platform != Platform::Android {
        return Err(Error::Capture(
            "live capture uses adb and is Android only; pass --from for an iOS simulator screenshot"
                .to_string(),
        ));
    }
    let platform_config = project.config.platform.get(platform).ok_or_else(|| {
        Error::Config(format!(
            "{} is not configured in this project",
            platform.as_str()
        ))
    })?;
    let device = args
        .device
        .or_else(|| platform_config.devices.first().cloned())
        .unwrap_or_else(|| "phone".to_string());
    let locale_tag = args
        .locale
        .unwrap_or_else(|| project.config.project.default_locale.clone());
    let locale = Locale::new(&locale_tag)?;
    let request = CaptureRequest {
        platform,
        device,
        locale,
        slide: args.only,
        all_locales: args.all_locales,
    };

    let report = if let Some(from) = args.from {
        let metadata = std::fs::metadata(&from).map_err(Error::io_read(&from))?;
        if metadata.len() > MAX_CAPTURE_BYTES as u64 {
            return Err(Error::Capture(format!(
                "{} is {} MB; the limit is {} MB",
                from.display(),
                metadata.len() / (1024 * 1024),
                MAX_CAPTURE_BYTES / (1024 * 1024)
            )));
        }
        let bytes = std::fs::read(&from).map_err(Error::io_read(&from))?;
        capture::capture_bytes(
            &mut project,
            &bytes,
            &request,
            &format!("file:{}", from.display()),
        )?
    } else {
        capture::capture_from_adb(&mut project, &request, &adb, args.serial.as_deref())?
    };

    if json_output {
        println!("{}", json!({"ok": true, "capture": report}));
    } else {
        println!("Captured {} from {}", report.slide, report.source);
        println!(
            "  {}x{} · {} → {}",
            report.width,
            report.height,
            report.path,
            report.locales.join(", ")
        );
        if report.updated_project {
            println!("  Updated project.toml screenshot path");
        }
        for warning in &report.warnings {
            println!("  warning: {warning}");
        }
        println!(
            "Next: storegen render --project {} --only {}",
            project.root.display(),
            report.slide
        );
    }
    Ok(())
}

fn run_render(args: RenderArgs, json_output: bool) -> Result<()> {
    let project = Project::load(&args.project)?;
    let mut plan = project.plan()?;
    filter_plan(&mut plan, &args)?;
    if plan.jobs.is_empty() {
        return Err(Error::Message(
            "no render jobs matched the filters".to_string(),
        ));
    }
    let real_output_root = args.out.clone().unwrap_or_else(|| project.output_root());
    let expected = if args.check {
        Some(
            Manifest::load(&real_output_root.join("manifest.json"))?.ok_or_else(|| {
                Error::Message(format!(
                    "--check needs {}",
                    real_output_root.join("manifest.json").display()
                ))
            })?,
        )
    } else {
        None
    };
    let temp_dir = if args.check {
        Some(tempfile::tempdir().map_err(|error| {
            Error::Message(format!("could not create check directory: {error}"))
        })?)
    } else {
        None
    };
    let output_root = temp_dir
        .as_ref()
        .map(|dir| dir.path().to_path_buf())
        .unwrap_or_else(|| real_output_root.clone());

    let total = plan.jobs.len();
    if !json_output {
        let destination = if args.check {
            "a temporary check directory".to_string()
        } else {
            real_output_root.display().to_string()
        };
        println!(
            "Rendering {total} asset(s) for {} into {destination}",
            project.config.project.name
        );
    }
    let mut renderer = RuneRenderer::new()?;
    let summary = render_all(
        &project,
        &mut renderer,
        &plan.jobs,
        &RenderOptions {
            force: args.force || args.check,
            output_root: output_root.clone(),
            update_cache: !args.check,
            merge_manifest: args.merge_manifest && !args.check,
            cache_prefix: "",
        },
    )?;

    if let Some(expected) = expected {
        let mut problems = check_manifest(&expected, &summary.manifest);
        problems.extend(check_committed_files(&expected, &real_output_root));
        if !problems.is_empty() {
            if json_output {
                println!(
                    "{}",
                    json!({"ok": false, "check": false, "problems": problems})
                );
            } else {
                eprintln!("render --check failed:");
                for problem in &problems {
                    eprintln!("  - {problem}");
                }
            }
            return Err(if json_output {
                Error::Reported
            } else {
                Error::Message("committed outputs do not match this render".to_string())
            });
        }
        if json_output {
            println!(
                "{}",
                json!({"ok": true, "check": true, "assets": summary.manifest.outputs.len()})
            );
        } else {
            println!(
                "render --check passed: {} committed asset(s) match.",
                summary.manifest.outputs.len()
            );
        }
        return Ok(());
    }

    if json_output {
        println!(
            "{}",
            json!({"ok": true, "render": render_json(&summary, &real_output_root)})
        );
    } else {
        println!(
            "Rendered {} asset(s), skipped {} cached asset(s).",
            summary.rendered, summary.skipped
        );
        if !summary.warnings.is_empty() {
            for warning in &summary.warnings {
                println!("warning: {warning}");
            }
        }
        println!(
            "Manifest: {}",
            real_output_root.join("manifest.json").display()
        );
    }
    Ok(())
}

fn render_json(summary: &RenderSummary, output_root: &std::path::Path) -> serde_json::Value {
    json!({
        "rendered": summary.rendered,
        "skipped": summary.skipped,
        "warnings": summary.warnings,
        "output_root": output_root,
        "outputs": summary.manifest.outputs.iter().map(|output| {
            json!({
                "path": output.path,
                "width": output.width,
                "height": output.height,
                "blake3": output.blake3,
                "template_version": output.template_version,
                "kind": output.kind,
                "slide": output.slide,
                "warnings": output.warnings,
            })
        }).collect::<Vec<_>>(),
    })
}

fn filter_plan(plan: &mut storegen_core::model::Plan, args: &RenderArgs) -> Result<()> {
    let platform = args.platform.as_deref().map(Platform::parse).transpose()?;
    let locale = args.locale.as_deref();
    if let Some(platform) = platform {
        plan.jobs.retain(|job| job.platform == platform);
    }
    if let Some(device) = &args.device {
        plan.jobs
            .retain(|job| job.device.eq_ignore_ascii_case(device));
    }
    if let Some(locale) = locale {
        plan.jobs
            .retain(|job| job.locale.as_str().eq_ignore_ascii_case(locale));
    }
    if !args.only.is_empty() {
        plan.jobs.retain(|job| {
            args.only
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&job.slide.id))
        });
    }
    Ok(())
}

fn run_promo(args: PromoArgs, json_output: bool) -> Result<()> {
    let project = Project::load(&args.project)?;
    let mut plan = project.plan_promo()?;
    filter_promo_plan(&mut plan, &args)?;
    if plan.jobs.is_empty() {
        return Err(Error::Message(
            "no promo jobs matched the filters".to_string(),
        ));
    }
    let real_output_root = args
        .out
        .clone()
        .unwrap_or_else(|| project.output_root().join("promo"));
    let expected = if args.check {
        Some(
            Manifest::load(&real_output_root.join("manifest.json"))?.ok_or_else(|| {
                Error::Message(format!(
                    "--check needs {}",
                    real_output_root.join("manifest.json").display()
                ))
            })?,
        )
    } else {
        None
    };
    let temp_dir = if args.check {
        Some(tempfile::tempdir().map_err(|error| {
            Error::Message(format!("could not create check directory: {error}"))
        })?)
    } else {
        None
    };
    let output_root = temp_dir
        .as_ref()
        .map(|dir| dir.path().to_path_buf())
        .unwrap_or_else(|| real_output_root.clone());
    let total = plan.jobs.len();
    if !json_output {
        let destination = if args.check {
            "a temporary check directory".to_string()
        } else {
            real_output_root.display().to_string()
        };
        println!(
            "Rendering {total} promo frame(s) for {} into {destination}",
            project.config.project.name
        );
    }
    let mut renderer = RuneRenderer::new()?;
    let summary = render_all(
        &project,
        &mut renderer,
        &plan.jobs,
        &RenderOptions {
            force: args.force || args.check,
            output_root: output_root.clone(),
            update_cache: !args.check,
            merge_manifest: false,
            cache_prefix: "promo/",
        },
    )?;
    if let Some(expected) = expected {
        let mut problems = check_manifest(&expected, &summary.manifest);
        problems.extend(check_committed_files(&expected, &real_output_root));
        if !problems.is_empty() {
            if json_output {
                println!(
                    "{}",
                    json!({"ok": false, "check": false, "problems": problems})
                );
            } else {
                eprintln!("promo --check failed:");
                for problem in &problems {
                    eprintln!("  - {problem}");
                }
            }
            return Err(if json_output {
                Error::Reported
            } else {
                Error::Message("promo outputs do not match this render".to_string())
            });
        }
        if json_output {
            println!(
                "{}",
                json!({"ok": true, "check": true, "assets": summary.manifest.outputs.len()})
            );
        } else {
            println!(
                "promo --check passed: {} frame(s) match.",
                summary.manifest.outputs.len()
            );
        }
        return Ok(());
    }
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "promo": render_json(&summary, &real_output_root),
            })
        );
    } else {
        println!(
            "Rendered {} promo frame(s), skipped {} cached.",
            summary.rendered, summary.skipped
        );
        println!(
            "Manifest: {}",
            real_output_root.join("manifest.json").display()
        );
        for warning in &summary.warnings {
            println!("warning: {warning}");
        }
    }
    Ok(())
}

fn filter_promo_plan(plan: &mut storegen_core::model::Plan, args: &PromoArgs) -> Result<()> {
    let platform = args.platform.as_deref().map(Platform::parse).transpose()?;
    if let Some(platform) = platform {
        plan.jobs.retain(|job| job.platform == platform);
    }
    if let Some(device) = &args.device {
        plan.jobs
            .retain(|job| job.device.eq_ignore_ascii_case(device));
    }
    if let Some(locale) = &args.locale {
        plan.jobs
            .retain(|job| job.locale.as_str().eq_ignore_ascii_case(locale));
    }
    if !args.only.is_empty() {
        plan.jobs.retain(|job| {
            args.only
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&job.slide.id))
        });
    }
    Ok(())
}

fn run_validate(args: ValidateArgs, json_output: bool) -> Result<()> {
    let project = Project::load(&args.project)?;
    let plan = project.plan()?;
    let output_root = args.out.clone().unwrap_or_else(|| project.output_root());
    let manifest = Manifest::load(&output_root.join("manifest.json"))?;
    let report = validate_project(
        &project,
        &plan,
        &output_root,
        manifest.as_ref(),
        args.strict,
    )?;
    if json_output {
        println!(
            "{}",
            json!({"ok": report.ok(args.strict), "report": report})
        );
    } else {
        for issue in &report.issues {
            let label = match issue.severity {
                storegen_core::validation::Severity::Error => "error",
                storegen_core::validation::Severity::Warning => "warning",
            };
            let path = issue
                .path
                .as_deref()
                .map(|path| format!(" ({path})"))
                .unwrap_or_default();
            println!("{label} [{}] {}{}", issue.code, issue.message, path);
        }
        println!("{}", report.summary());
    }
    if report.ok(args.strict) {
        Ok(())
    } else if json_output {
        Err(Error::Reported)
    } else {
        Err(Error::Message(format!(
            "validation failed with {} error(s) and {} warning(s)",
            report.errors, report.warnings
        )))
    }
}

#[derive(Debug, Serialize)]
struct DoctorReport {
    ok: bool,
    version: &'static str,
    repository: &'static str,
    website: &'static str,
    rune_rev: &'static str,
    os: &'static str,
    arch: &'static str,
    rust_version: &'static str,
    gpu: String,
    adb: String,
    fonts: &'static str,
    network: bool,
    telemetry: bool,
    presets_version: String,
    presets_updated: String,
    preset_age_days: Option<i64>,
    project: Option<serde_json::Value>,
}

fn run_projects(args: ProjectsArgs, json_output: bool) -> Result<()> {
    let path = recent::default_path().ok_or_else(|| {
        Error::Config(
            "no user config directory; set STOREGEN_CONFIG_DIR to manage recent projects"
                .to_string(),
        )
    })?;
    let mut recent = RecentProjects::load(&path);

    if args.clear {
        let cleared = recent.projects.len();
        recent.clear();
        recent.save(&path)?;
        if json_output {
            println!("{}", json!({"ok": true, "cleared": cleared}));
        } else {
            println!("Cleared {cleared} recent project(s)");
        }
        return Ok(());
    }

    if let Some(root) = args.forget {
        let target = root.canonicalize().unwrap_or_else(|_| root.clone());
        let removed = recent.forget(&target);
        recent.save(&path)?;
        if json_output {
            println!(
                "{}",
                json!({"ok": true, "forgot": target, "removed": removed})
            );
        } else if removed {
            println!("Forgot {}", target.display());
        } else {
            println!("{} is not in recent projects", target.display());
        }
        return Ok(());
    }

    if json_output {
        let projects: Vec<_> = recent
            .projects
            .iter()
            .map(|project| {
                json!({
                    "name": project.name,
                    "path": project.path,
                    "opened_at": project.opened_at,
                    "opened": project.opened_label(),
                })
            })
            .collect();
        println!(
            "{}",
            json!({"ok": true, "config": path, "projects": projects})
        );
    } else if recent.projects.is_empty() {
        println!("No recent projects. Run `storegen edit` or `storegen init` first.");
    } else {
        println!("Recent projects:");
        for (index, project) in recent.projects.iter().enumerate() {
            println!("  {}. {}", index + 1, project.name);
            println!("     {}", project.path.display());
            if let Some(opened) = project.opened_label() {
                println!("     opened {opened}");
            }
        }
    }
    Ok(())
}

fn run_doctor(args: DoctorArgs, json_output: bool) -> Result<()> {
    let gpu = match RuneRenderer::new() {
        Ok(_) => "headless Metal/wgpu device ready".to_string(),
        Err(error) => format!("unavailable: {error}"),
    };
    let adb = match capture::adb_devices(std::path::Path::new("adb")) {
        Ok(devices) => {
            let ready = devices
                .iter()
                .filter(|device| device.state == "device")
                .count();
            match ready {
                0 => "available; no device connected (optional, for storegen capture)".to_string(),
                count => format!("available; {count} device(s) ready"),
            }
        }
        Err(_) => {
            "not found (optional; install Android platform-tools for storegen capture)".to_string()
        }
    };
    let presets = storegen_core::preset::Presets::builtin()?;
    let project = if args.project.join("project.toml").is_file() || args.project.is_file() {
        let project = Project::load(&args.project)?;
        let plan = project.plan()?;
        Some(json!({
            "path": project.root,
            "name": project.config.project.name,
            "slides": project.config.slides.len(),
            "jobs": plan.jobs.len(),
            "output": project.output_root(),
            "output_writable": output_writable(&project),
        }))
    } else {
        None
    };
    let report = DoctorReport {
        ok: !gpu.starts_with("unavailable"),
        version: env!("CARGO_PKG_VERSION"),
        repository: "https://github.com/awbuilds/storegen",
        website: "https://awbuilds.github.io/storegen/",
        rune_rev: storegen_templates::RUNE_REV,
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        rust_version: env!("CARGO_PKG_RUST_VERSION"),
        gpu,
        adb,
        fonts: "Inter (embedded in Rune, SIL OFL 1.1)",
        network: false,
        telemetry: false,
        presets_version: presets.version.clone(),
        presets_updated: presets.updated.clone(),
        preset_age_days: presets.age_days(),
        project,
    };
    if json_output {
        println!("{}", json!({"ok": report.ok, "doctor": report}));
    } else {
        println!(
            "Storegen {} (Rune {})",
            report.version,
            &report.rune_rev[..12]
        );
        println!("Website: {}", report.website);
        println!("Platform: {} {}", report.os, report.arch);
        println!("GPU: {}", report.gpu);
        println!("adb: {}", report.adb);
        println!("Fonts: {}", report.fonts);
        println!(
            "Network: {}  Telemetry: {}",
            report.network, report.telemetry
        );
        println!(
            "Presets: {} (updated {})",
            report.presets_version, report.presets_updated
        );
        if let Some(days) = report.preset_age_days {
            println!("Preset age: {days} day(s)");
            if days > 120 {
                println!(
                    "warning: preset definitions are more than 120 days old; check store requirements"
                );
            }
        }
        if let Some(project) = &report.project {
            println!("Project: {}", project);
        }
    }
    if report.ok {
        Ok(())
    } else if json_output {
        Err(Error::Reported)
    } else {
        Err(Error::Message(
            "doctor found a blocking environment problem".to_string(),
        ))
    }
}

fn output_writable(project: &Project) -> bool {
    let root = project.output_root();
    let probe = root.join(".storegen-write-test");
    let result = std::fs::create_dir_all(&root).and_then(|_| std::fs::write(&probe, b"ok"));
    let _ = std::fs::remove_file(&probe);
    result.is_ok()
}

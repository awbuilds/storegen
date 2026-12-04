// SPDX-License-Identifier: MIT
//! Capture screenshots from a connected Android device or an image file.
//!
//! The capture path never decodes or resizes the image. It verifies the header,
//! writes the bytes atomically into the project, and records the screenshot path
//! in `project.toml` so the normal render pipeline picks it up.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::fsutil;
use crate::imageinfo::{self, HeaderFormat};
use crate::locale::Locale;
use crate::model::{AssetKind, Platform};
use crate::project::Project;

/// Refuse larger captures before touching the project. A full-resolution PNG
/// screenshot is normally well below this.
pub const MAX_CAPTURE_BYTES: usize = 64 * 1024 * 1024;

const DEVICES_TIMEOUT: Duration = Duration::from_secs(15);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(60);

/// One screenshot capture request, resolved against a project deck.
#[derive(Clone, Debug)]
pub struct CaptureRequest {
    pub platform: Platform,
    pub device: String,
    pub locale: Locale,
    /// Slide id; when omitted the first matching screenshot slide is used.
    pub slide: Option<String>,
    /// Copy the same image to every locale enabled for the platform.
    pub all_locales: bool,
}

/// What a successful capture wrote.
#[derive(Clone, Debug, Serialize)]
pub struct CaptureReport {
    pub slide: String,
    pub platform: String,
    pub device: String,
    /// Locales that received the image, even when a fixed path holds one file.
    pub locales: Vec<String>,
    /// Project-relative screenshot path for the requested locale.
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub updated_project: bool,
    pub source: String,
    pub warnings: Vec<String>,
}

/// A device reported by `adb devices -l`.
#[derive(Clone, Debug, Serialize)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
}

#[derive(Clone, Copy)]
enum SpecSlot {
    Primary,
    List,
}

/// Validate captured bytes, write them into the project, and update the slide's
/// screenshot path when needed.
pub fn capture_bytes(
    project: &mut Project,
    bytes: &[u8],
    request: &CaptureRequest,
    source: &str,
) -> Result<CaptureReport> {
    if bytes.is_empty() {
        return Err(Error::Capture("the capture is empty".to_string()));
    }
    if bytes.len() > MAX_CAPTURE_BYTES {
        return Err(Error::Capture(format!(
            "the capture is {} MB; the limit is {} MB",
            bytes.len() / (1024 * 1024),
            MAX_CAPTURE_BYTES / (1024 * 1024)
        )));
    }
    let info = imageinfo::inspect_bytes(bytes).map_err(|message| {
        Error::Capture(format!("the capture is not a usable image: {message}"))
    })?;

    let (devices, locale_tags, preset_override, enabled) =
        match project.config.platform.get(request.platform) {
            Some(config) => (
                config.devices.clone(),
                config.locales.clone(),
                config.presets.get(&request.device).cloned(),
                config.enabled,
            ),
            None => {
                return Err(Error::Capture(format!(
                    "{} is not configured in this project",
                    request.platform.as_str()
                )));
            }
        };
    if !enabled {
        return Err(Error::Capture(format!(
            "{} is disabled in this project; enable it in project.toml first",
            request.platform.as_str()
        )));
    }
    let devices = if devices.is_empty() {
        vec!["phone".to_string()]
    } else {
        devices
    };
    if !devices
        .iter()
        .any(|device| device.eq_ignore_ascii_case(&request.device))
    {
        return Err(Error::Capture(format!(
            "{} has no device {:?}; enabled devices: {}",
            request.platform.as_str(),
            request.device,
            devices.join(", ")
        )));
    }
    let preset = project.presets.resolved_for_device(
        request.platform,
        &request.device,
        preset_override.as_deref(),
    )?;
    if preset.kind != AssetKind::Screenshot {
        return Err(Error::Capture(format!(
            "device {:?} resolves to the {} preset {:?}; capture screenshots with a screenshot device",
            request.device,
            preset.kind.as_str(),
            preset.id
        )));
    }

    if !locale_tags.is_empty()
        && !locale_tags
            .iter()
            .any(|tag| tag.eq_ignore_ascii_case(request.locale.as_str()))
    {
        return Err(Error::Capture(format!(
            "{} is not enabled for {}; enabled locales: {}",
            request.locale.as_str(),
            request.platform.as_str(),
            locale_tags.join(", ")
        )));
    }
    let mut warnings = Vec::new();
    let target_locales: Vec<String> = if request.all_locales && !locale_tags.is_empty() {
        let mut out = Vec::with_capacity(locale_tags.len());
        for tag in &locale_tags {
            Locale::new(tag)?;
            out.push(tag.clone());
        }
        out
    } else {
        vec![request.locale.as_str().to_string()]
    };

    let mut chosen = None;
    for (index, slide) in project.config.slides.iter().enumerate() {
        let Ok(template) = slide.template_kind() else {
            continue;
        };
        if template.asset_kind() != AssetKind::Screenshot
            || !slide.matches(request.platform, &request.device, request.locale.as_str())
        {
            continue;
        }
        if let Some(wanted) = request.slide.as_deref()
            && slide.id != wanted
        {
            continue;
        }
        chosen = Some(index);
        if request.slide.is_none() {
            break;
        }
    }
    let Some(index) = chosen else {
        let available: Vec<String> = project
            .config
            .slides
            .iter()
            .filter(|slide| {
                slide
                    .template_kind()
                    .map(|template| template.asset_kind() == AssetKind::Screenshot)
                    .unwrap_or(false)
                    && slide.matches(request.platform, &request.device, request.locale.as_str())
            })
            .map(|slide| slide.id.clone())
            .collect();
        return Err(Error::Capture(if available.is_empty() {
            format!(
                "no screenshot slide matches {} {} {}",
                request.platform.as_str(),
                request.device,
                request.locale.as_str()
            )
        } else {
            format!(
                "slide {:?} does not match {} {} {}; available: {}",
                request.slide.as_deref().unwrap_or(""),
                request.platform.as_str(),
                request.device,
                request.locale.as_str(),
                available.join(", ")
            )
        }));
    };

    let (slot, original_spec) = {
        let slide = &project.config.slides[index];
        if let Some(spec) = &slide.screenshot {
            (SpecSlot::Primary, Some(spec.clone()))
        } else if let Some(spec) = slide.screenshots.first() {
            (SpecSlot::List, Some(spec.clone()))
        } else {
            (SpecSlot::Primary, None)
        }
    };
    let slide_id = project.config.slides[index].id.clone();
    let extension = match info.format {
        HeaderFormat::Png => "png",
        HeaderFormat::Jpeg => "jpg",
    };
    let generated = format!(
        "screenshots/{}/{}/{{locale}}/{}.{}",
        request.platform.as_str(),
        request.device,
        fsutil::slug(&slide_id),
        extension
    );
    let spec = original_spec.clone().unwrap_or(generated);
    let fixed = !spec.contains("{locale}");
    let target_locales = if fixed && request.all_locales {
        warnings.push(
            "the slide uses one fixed screenshot path; the image is shared by every locale"
                .to_string(),
        );
        vec![request.locale.as_str().to_string()]
    } else {
        target_locales
    };
    let slide_locale_filter = project.config.slides[index].locales.clone();
    let target_locales: Vec<String> = target_locales
        .into_iter()
        .filter(|tag| {
            slide_locale_filter.is_empty()
                || slide_locale_filter
                    .iter()
                    .any(|value| value.eq_ignore_ascii_case(tag))
        })
        .collect();
    if target_locales.is_empty() {
        return Err(Error::Capture(format!(
            "slide {slide_id:?} is limited to locales that are not enabled for {}",
            request.platform.as_str()
        )));
    }

    let mut written: Vec<(String, String)> = Vec::with_capacity(target_locales.len());
    for tag in &target_locales {
        let rendered = render_spec(&spec, request.platform, &request.device, tag, &slide_id);
        let destination = project.asset_path(&rendered)?;
        fsutil::atomic_write(&destination, bytes)?;
        written.push((tag.clone(), rendered));
    }
    let primary_path = written
        .iter()
        .find(|(tag, _)| tag == request.locale.as_str())
        .or_else(|| written.first())
        .map(|(_, path)| path.clone())
        .unwrap_or_default();

    let changed = original_spec.as_deref() != Some(spec.as_str());
    if changed {
        if let Some(slide) = project.config.slides.get_mut(index) {
            match slot {
                SpecSlot::Primary => slide.screenshot = Some(spec),
                SpecSlot::List => {
                    if slide.screenshots.is_empty() {
                        slide.screenshots.push(spec);
                    } else {
                        slide.screenshots[0] = spec;
                    }
                }
            }
        }
        project.config.save(&project.config_path)?;
    }

    Ok(CaptureReport {
        slide: slide_id,
        platform: request.platform.as_str().to_string(),
        device: request.device.clone(),
        locales: written.into_iter().map(|(tag, _)| tag).collect(),
        path: primary_path,
        width: info.width,
        height: info.height,
        bytes: bytes.len(),
        updated_project: changed,
        source: source.to_string(),
        warnings,
    })
}

/// List the devices `adb` currently reports.
pub fn adb_devices(adb: &Path) -> Result<Vec<AdbDevice>> {
    let output = run_command(adb, &["devices", "-l"], DEVICES_TIMEOUT)?;
    if !output.status.success() {
        return Err(Error::Capture(format!(
            "`{} devices -l` failed: {}",
            adb.display(),
            stderr_text(&output.stderr)
        )));
    }
    Ok(parse_adb_devices(&String::from_utf8_lossy(&output.stdout)))
}

/// Take one screenshot from a connected device.
pub fn adb_capture(adb: &Path, serial: Option<&str>) -> Result<(Vec<u8>, String)> {
    let serial = match serial {
        Some(serial) if !serial.trim().is_empty() => serial.trim().to_string(),
        _ => {
            let devices = adb_devices(adb)?;
            let ready: Vec<&AdbDevice> = devices
                .iter()
                .filter(|device| device.state == "device")
                .collect();
            match ready.len() {
                0 => {
                    return Err(Error::Capture(if devices.is_empty() {
                        "no Android device is connected; start an emulator or run `adb connect <host:port>`"
                            .to_string()
                    } else {
                        "no authorized Android device; accept the USB debugging prompt or check `adb devices`"
                            .to_string()
                    }));
                }
                1 => ready[0].serial.clone(),
                _ => {
                    let list = ready
                        .iter()
                        .map(|device| device.serial.clone())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(Error::Capture(format!(
                        "multiple Android devices are connected ({list}); pass --serial to choose one"
                    )));
                }
            }
        }
    };

    let output = run_command(
        adb,
        &["-s", &serial, "exec-out", "screencap", "-p"],
        CAPTURE_TIMEOUT,
    )?;
    if !output.status.success() {
        return Err(Error::Capture(format!(
            "screencap failed on {serial}: {}",
            stderr_text(&output.stderr)
        )));
    }
    if output.stdout.is_empty() {
        return Err(Error::Capture(format!(
            "{serial} returned an empty screenshot"
        )));
    }
    if output.stdout.len() > MAX_CAPTURE_BYTES {
        return Err(Error::Capture(format!(
            "the screenshot is {} MB; the limit is {} MB",
            output.stdout.len() / (1024 * 1024),
            MAX_CAPTURE_BYTES / (1024 * 1024)
        )));
    }
    let mut bytes = output.stdout;
    if imageinfo::inspect_bytes(&bytes).is_err() {
        // Older adb builds can translate bare newlines in `screencap -p` output.
        let repaired = repair_crlf(&bytes);
        if imageinfo::inspect_bytes(&repaired).is_ok() {
            bytes = repaired;
        }
    }
    Ok((bytes, format!("adb:{serial}")))
}

/// Take one screenshot and write it into the project.
pub fn capture_from_adb(
    project: &mut Project,
    request: &CaptureRequest,
    adb: &Path,
    serial: Option<&str>,
) -> Result<CaptureReport> {
    let (bytes, source) = adb_capture(adb, serial)?;
    capture_bytes(project, &bytes, request, &source)
}

fn render_spec(
    spec: &str,
    platform: Platform,
    device: &str,
    locale: &str,
    slide_id: &str,
) -> String {
    spec.replace("{platform}", platform.as_str())
        .replace("{device}", device)
        .replace("{locale}", locale)
        .replace("{slide}", slide_id)
        .replace("{id}", slide_id)
}

fn parse_adb_devices(text: &str) -> Vec<AdbDevice> {
    let mut devices = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("List of devices")
            || line.starts_with('*')
            || line.starts_with("adb server")
        {
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(serial) = fields.next() else {
            continue;
        };
        let Some(state) = fields.next() else {
            continue;
        };
        let mut model = None;
        for field in fields {
            if let Some(value) = field.strip_prefix("model:") {
                model = Some(value.replace('_', " "));
            }
        }
        devices.push(AdbDevice {
            serial: serial.to_string(),
            state: state.to_string(),
            model,
        });
    }
    devices
}

fn repair_crlf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            index += 1;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

fn stderr_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "no error output".to_string()
    } else {
        trimmed.chars().take(400).collect()
    }
}

struct CommandOutput {
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn run_command(program: &Path, args: &[&str], timeout: Duration) -> Result<CommandOutput> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|source| {
        Error::Capture(format!(
            "could not run `{}`: {source}; install Android platform-tools or pass --adb",
            program.display()
        ))
    })?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_reader = std::thread::spawn(move || read_all(stdout));
    let err_reader = std::thread::spawn(move || read_all(stderr));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::Capture(format!(
                        "`{}` timed out after {}s; check the device connection",
                        program.display(),
                        timeout.as_secs()
                    )));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(source) => {
                let _ = child.kill();
                return Err(Error::Capture(format!(
                    "could not wait for `{}`: {source}",
                    program.display()
                )));
            }
        }
    };
    let stdout = out_reader
        .join()
        .map_err(|_| Error::Capture("a capture reader thread panicked".to_string()))?
        .map_err(|source| Error::Capture(format!("could not read capture output: {source}")))?;
    let stderr = err_reader
        .join()
        .map_err(|_| Error::Capture("a capture reader thread panicked".to_string()))?
        .map_err(|source| {
            Error::Capture(format!("could not read capture error output: {source}"))
        })?;
    Ok(CommandOutput {
        status,
        stdout,
        stderr,
    })
}

fn read_all<R: Read>(reader: Option<R>) -> std::io::Result<Vec<u8>> {
    let Some(mut reader) = reader else {
        return Ok(Vec::new());
    };
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::project::init;

    fn project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let project = init(
            &dir.path().join("store-assets"),
            "Capture Test",
            "dev.storegen.capture",
            false,
        )
        .unwrap();
        (dir, project)
    }

    fn request(locale: &str) -> CaptureRequest {
        CaptureRequest {
            platform: Platform::Android,
            device: "phone".to_string(),
            locale: Locale::new(locale).unwrap(),
            slide: Some("home".to_string()),
            all_locales: false,
        }
    }

    #[test]
    fn capture_writes_one_locale_and_keeps_other_assets() {
        let (_dir, mut project) = project();
        let existing = project
            .root
            .join("screenshots/android/phone/en-US/home.png");
        let before = std::fs::read(&existing).unwrap();
        project.config.platform.android.as_mut().unwrap().locales =
            vec!["en-US".to_string(), "fr-FR".to_string()];
        project.config.save(&project.config_path).unwrap();

        let report = capture_bytes(
            &mut project,
            &imageinfo::tiny_png(32, 64, false),
            &request("fr-FR"),
            "test",
        )
        .unwrap();
        assert_eq!(report.locales, vec!["fr-FR".to_string()]);
        assert!(!report.updated_project);
        assert!(
            project
                .root
                .join("screenshots/android/phone/fr-FR/home.png")
                .is_file()
        );
        assert_eq!(std::fs::read(&existing).unwrap(), before);
    }

    #[test]
    fn capture_all_locales_uses_the_platform_locale_list() {
        let (_dir, mut project) = project();
        project.config.platform.android.as_mut().unwrap().locales =
            vec!["en-US".to_string(), "de-DE".to_string()];
        project.config.save(&project.config_path).unwrap();
        let mut request = request("de-DE");
        request.all_locales = true;

        let report = capture_bytes(
            &mut project,
            &imageinfo::tiny_png(32, 64, true),
            &request,
            "test",
        )
        .unwrap();
        assert_eq!(
            report.locales,
            vec!["en-US".to_string(), "de-DE".to_string()]
        );
        assert!(
            project
                .root
                .join("screenshots/android/phone/en-US/home.png")
                .is_file()
        );
        assert!(
            project
                .root
                .join("screenshots/android/phone/de-DE/home.png")
                .is_file()
        );
    }

    #[test]
    fn capture_creates_a_locale_template_for_a_new_screenshot() {
        let (_dir, mut project) = project();
        project.config.slides[0].screenshot = None;
        project.config.save(&project.config_path).unwrap();
        let mut request = request("en-US");
        request.all_locales = true;

        let report = capture_bytes(
            &mut project,
            &imageinfo::tiny_png(20, 40, false),
            &request,
            "test",
        )
        .unwrap();
        assert!(report.updated_project);
        assert_eq!(
            project.config.slides[0].screenshot.as_deref(),
            Some("screenshots/android/phone/{locale}/home.png")
        );
        assert_eq!(report.width, 20);
        assert_eq!(report.height, 40);
    }

    #[test]
    fn capture_rejects_bad_bytes_and_unknown_slides() {
        let (_dir, mut project) = project();
        let error =
            capture_bytes(&mut project, b"not an image", &request("en-US"), "test").unwrap_err();
        assert!(error.to_string().contains("usable image"));

        let mut unknown = request("en-US");
        unknown.slide = Some("missing".to_string());
        let error = capture_bytes(
            &mut project,
            &imageinfo::tiny_png(8, 8, false),
            &unknown,
            "test",
        )
        .unwrap_err();
        assert!(error.to_string().contains("missing"));
    }

    #[test]
    fn adb_device_lines_are_parsed() {
        let text = "List of devices attached\nemulator-5554\tdevice product:sdk_gphone64_arm64 model:Pixel_7 device:emu64a transport_id:1\n192.168.1.4:5555\toffline\n";
        let devices = parse_adb_devices(text);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].serial, "emulator-5554");
        assert_eq!(devices[0].state, "device");
        assert_eq!(devices[0].model.as_deref(), Some("Pixel 7"));
        assert_eq!(devices[1].state, "offline");
    }

    #[test]
    fn crlf_repair_only_touches_newline_pairs() {
        assert_eq!(repair_crlf(b"a\r\nb\rc\n"), b"a\nb\rc\n".to_vec());
    }
    #[test]
    fn capture_respects_a_slide_locale_filter() {
        let (_dir, mut project) = project();
        project.config.platform.android.as_mut().unwrap().locales =
            vec!["en-US".to_string(), "fr-FR".to_string()];
        project.config.slides[0].locales = vec!["fr-FR".to_string()];
        project.config.save(&project.config_path).unwrap();
        let mut request = request("fr-FR");
        request.all_locales = true;
        let report = capture_bytes(
            &mut project,
            &imageinfo::tiny_png(16, 32, false),
            &request,
            "test",
        )
        .unwrap();
        assert_eq!(report.locales, vec!["fr-FR".to_string()]);
        assert!(
            !project
                .root
                .join("screenshots/android/phone/en-US/home.png")
                .metadata()
                .map(|meta| meta.len() == 16)
                .unwrap_or(false)
        );
    }
}

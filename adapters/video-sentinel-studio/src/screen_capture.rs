use opencv::core::{Mat, MatTraitConst};
use vs_imaging::slices::cvt_color;
use xcap::{Monitor, Window};

use crate::camera;
use crate::model::{CaptureKind, CaptureSourceStatus};

const MAX_LABEL_CHARS: usize = 180;

#[derive(Clone, Debug)]
pub struct ScreenSource {
    pub key: String,
    pub provider_id: String,
    pub kind: CaptureKind,
    pub label: String,
}

pub struct ScreenDiscovery {
    pub sources: Vec<ScreenSource>,
    pub statuses: Vec<CaptureSourceStatus>,
}

pub enum ScreenTarget {
    App(Window),
    Desktop(Monitor),
}

pub fn discover_screen_sources() -> ScreenDiscovery {
    let mut sources = Vec::new();
    let mut statuses = Vec::with_capacity(2);
    let mut app_warnings = Vec::new();
    let mut desktop_warnings = Vec::new();
    let wayland_session = std::env::var("XDG_SESSION_TYPE")
        .is_ok_and(|session_type| session_type.eq_ignore_ascii_case("wayland"))
        || std::env::var_os("WAYLAND_DISPLAY").is_some();

    match Window::all() {
        Ok(windows) => {
            for window in windows {
                let id = match window.id() {
                    Ok(id) => id,
                    Err(error) => {
                        app_warnings.push(format!("could not read a window ID: {error}"));
                        continue;
                    }
                };
                let pid = match window.pid() {
                    Ok(pid) => pid,
                    Err(error) => {
                        app_warnings.push(format!(
                            "could not read process ID for window {id}: {error}"
                        ));
                        continue;
                    }
                };
                let app_name = match window.app_name() {
                    Ok(name) if !name.trim().is_empty() => name,
                    Ok(_) => format!("Application {pid}"),
                    Err(error) => {
                        app_warnings
                            .push(format!("could not read app name for window {id}: {error}"));
                        format!("Application {pid}")
                    }
                };
                let title = match window.title() {
                    Ok(title) => title,
                    Err(error) => {
                        app_warnings.push(format!("could not read title for window {id}: {error}"));
                        String::new()
                    }
                };
                let label = app_label(&app_name, &title);
                let provider_id = format!("xcap/window/{pid}/{id}");
                sources.push(ScreenSource {
                    key: provider_id.clone(),
                    provider_id,
                    kind: CaptureKind::App,
                    label,
                });
            }
            if wayland_session {
                app_warnings.push(
                    "XCap window enumeration does not guarantee visibility of native Wayland windows"
                        .to_owned(),
                );
            }
            statuses.push(CaptureSourceStatus {
                kind: CaptureKind::App,
                supported: !wayland_session,
                error: join_warnings(&app_warnings),
            });
        }
        Err(error) => statuses.push(CaptureSourceStatus {
            kind: CaptureKind::App,
            supported: false,
            error: Some(format!("XCap could not enumerate app windows: {error}")),
        }),
    }

    match Monitor::all() {
        Ok(monitors) => {
            for monitor in monitors {
                let id = match monitor.id() {
                    Ok(id) => id,
                    Err(error) => {
                        desktop_warnings.push(format!("could not read a display ID: {error}"));
                        continue;
                    }
                };
                let name = match monitor.friendly_name() {
                    Ok(name) if !name.trim().is_empty() => name,
                    Ok(_) => format!("Display {id}"),
                    Err(error) => {
                        desktop_warnings
                            .push(format!("could not read display name for {id}: {error}"));
                        format!("Display {id}")
                    }
                };
                let provider_id = format!("xcap/monitor/{id}");
                sources.push(ScreenSource {
                    key: provider_id.clone(),
                    provider_id,
                    kind: CaptureKind::Desktop,
                    label: compact_label(&format!("Desktop: {name}")),
                });
            }
            if wayland_session {
                desktop_warnings.push(
                    "XCap display enumeration does not guarantee complete Wayland monitor coverage"
                        .to_owned(),
                );
            }
            statuses.push(CaptureSourceStatus {
                kind: CaptureKind::Desktop,
                supported: !wayland_session,
                error: join_warnings(&desktop_warnings),
            });
        }
        Err(error) => statuses.push(CaptureSourceStatus {
            kind: CaptureKind::Desktop,
            supported: false,
            error: Some(format!("XCap could not enumerate displays: {error}")),
        }),
    }

    ScreenDiscovery { sources, statuses }
}

pub fn open_screen_source(kind: CaptureKind, provider_id: &str) -> Result<ScreenTarget, String> {
    match kind {
        CaptureKind::App => {
            let (pid, id) = parse_window_id(provider_id)?;
            let windows = Window::all()
                .map_err(|error| format!("failed to enumerate app windows: {error}"))?;
            windows
                .into_iter()
                .find(|window| window.id().ok() == Some(id) && window.pid().ok() == Some(pid))
                .map(ScreenTarget::App)
                .ok_or_else(|| format!("app window {provider_id} is no longer available"))
        }
        CaptureKind::Desktop => {
            let id = parse_monitor_id(provider_id)?;
            let monitors =
                Monitor::all().map_err(|error| format!("failed to enumerate displays: {error}"))?;
            monitors
                .into_iter()
                .find(|monitor| monitor.id().ok() == Some(id))
                .map(ScreenTarget::Desktop)
                .ok_or_else(|| format!("desktop {provider_id} is no longer available"))
        }
        CaptureKind::Webcam => Err("webcam sources are not screen-capture targets".to_owned()),
    }
}

impl ScreenTarget {
    pub fn read_preview_frame(
        &self,
        target_width: u32,
        even_dimensions: bool,
    ) -> Result<Mat, String> {
        let image = match self {
            Self::App(window) => window
                .capture_image()
                .map_err(|error| format!("failed to capture app window: {error}"))?,
            Self::Desktop(monitor) => monitor
                .capture_image()
                .map_err(|error| format!("failed to capture desktop: {error}"))?,
        };
        let height = i32::try_from(image.height())
            .map_err(|error| format!("captured image height is invalid: {error}"))?;
        let pixels = Mat::from_slice(image.as_raw())
            .map_err(|error| format!("failed to read captured pixels: {error}"))?;
        let rgba = pixels
            .reshape(4, height)
            .map_err(|error| format!("captured image has invalid RGBA pixels: {error}"))?;
        let rgba = rgba.try_clone().map_err(|error| {
            format!("failed to prepare captured pixels for conversion: {error}")
        })?;
        let mut bgr = Mat::default();
        cvt_color(&rgba, &mut bgr, opencv::imgproc::COLOR_RGBA2BGR)
            .map_err(|error| format!("failed to convert captured pixels: {error}"))?;
        camera::resize_preview_frame(&bgr, target_width, even_dimensions)
    }
}

fn parse_window_id(provider_id: &str) -> Result<(u32, u32), String> {
    let mut segments = provider_id.split('/');
    match (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) {
        (Some("xcap"), Some("window"), Some(pid), Some(id), None) => {
            let pid = pid
                .parse()
                .map_err(|error| format!("invalid window process ID: {error}"))?;
            let id = id
                .parse()
                .map_err(|error| format!("invalid window ID: {error}"))?;
            Ok((pid, id))
        }
        _ => Err(format!("invalid app-window source ID {provider_id}")),
    }
}

fn parse_monitor_id(provider_id: &str) -> Result<u32, String> {
    let id = provider_id
        .strip_prefix("xcap/monitor/")
        .ok_or_else(|| format!("invalid desktop source ID {provider_id}"))?;
    id.parse()
        .map_err(|error| format!("invalid monitor ID: {error}"))
}

fn app_label(app_name: &str, title: &str) -> String {
    let label = if title.trim().is_empty() {
        app_name.to_owned()
    } else {
        format!("{app_name}: {}", title.trim())
    };
    compact_label(&label)
}

fn compact_label(label: &str) -> String {
    let mut chars = label.chars();
    let prefix: String = chars
        .by_ref()
        .take(MAX_LABEL_CHARS.saturating_sub(3))
        .collect();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        let mut complete = prefix;
        complete.extend(chars);
        complete
    }
}

fn join_warnings(warnings: &[String]) -> Option<String> {
    (!warnings.is_empty()).then(|| warnings.join("; "))
}

#[cfg(test)]
mod tests {
    use super::{app_label, compact_label, parse_monitor_id, parse_window_id};

    #[test]
    fn app_labels_include_title_and_are_bounded() {
        assert_eq!(app_label("Browser", "Inbox"), "Browser: Inbox");
        assert_eq!(compact_label(&"x".repeat(200)).chars().count(), 180);
    }

    #[test]
    fn provider_ids_are_validated_before_opening_sources() {
        assert_eq!(parse_window_id("xcap/window/42/7").unwrap(), (42, 7));
        assert!(parse_window_id("xcap/window/not-a-pid/7").is_err());
        assert_eq!(parse_monitor_id("xcap/monitor/3").unwrap(), 3);
        assert!(parse_monitor_id("xcap/monitor/3/extra").is_err());
    }
}

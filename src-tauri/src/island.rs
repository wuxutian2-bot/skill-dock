use crate::store::now_epoch_secs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow};

pub const PILL_WIDTH: f64 = 276.0;
pub const PILL_HEIGHT: f64 = 44.0;
pub const PANEL_WIDTH: f64 = 920.0;
pub const PANEL_HEIGHT: f64 = 590.0;
pub const TOP_MARGIN: f64 = 10.0;
pub const EDGE_MARGIN: f64 = 12.0;

pub struct IslandRuntime {
    pub expanded: AtomicBool,
    pub last_transition_ms: AtomicU64,
}

impl Default for IslandRuntime {
    fn default() -> Self {
        Self {
            expanded: AtomicBool::new(false),
            last_transition_ms: AtomicU64::new(0),
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_else(|_| now_epoch_secs() * 1000)
}

fn monitor_bounds_logical(window: &WebviewWindow) -> (f64, f64, f64, f64) {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());

    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let pos = m.work_area().position;
        let size = m.work_area().size;
        (
            pos.x as f64 / scale,
            pos.y as f64 / scale,
            size.width as f64 / scale,
            size.height as f64 / scale,
        )
    } else {
        (0.0, 0.0, 1920.0, 1080.0)
    }
}

fn resize_island(window: &WebviewWindow, width: f64, height: f64) {
    // GTK gives a non-resizable WebKit view a natural minimum height of 200.
    // Fixed geometry hints allow the 44px pill without enabling manual resizing.
    #[cfg(target_os = "linux")]
    {
        let w = Some(tauri::LogicalUnit::new(width).into());
        let h = Some(tauri::LogicalUnit::new(height).into());
        let _ = window.set_size_constraints(tauri::WindowSizeConstraints {
            min_width: w,
            min_height: h,
            max_width: w,
            max_height: h,
        });
    }
    let _ = window.set_size(LogicalSize::new(width, height));
}

pub fn position_pill(window: &WebviewWindow, saved_pill_x: Option<f64>) {
    let (mx, my, mw, _mh) = monitor_bounds_logical(window);
    let default_x = mx + (mw - PILL_WIDTH) / 2.0;
    let x = horizontal_position(saved_pill_x.unwrap_or(default_x), mx, mw, PILL_WIDTH);
    let y = my + TOP_MARGIN;

    resize_island(window, PILL_WIDTH, PILL_HEIGHT);
    let _ = window.set_position(LogicalPosition::new(x, y));
}

fn horizontal_position(x: f64, left: f64, available: f64, width: f64) -> f64 {
    let inset = EDGE_MARGIN.min(((available - width) / 2.0).max(0.0));
    x.clamp(left + inset, (left + available - width - inset).max(left + inset))
}

pub fn set_expanded_state(
    window: &WebviewWindow,
    runtime: &IslandRuntime,
    expand: bool,
    saved_pill_x: Option<f64>,
) {
    runtime.expanded.store(expand, Ordering::SeqCst);
    runtime
        .last_transition_ms
        .store(now_ms(), Ordering::SeqCst);

    let (mx, my, mw, mh) = monitor_bounds_logical(window);

    if expand {
        let width = PANEL_WIDTH.min((mw - EDGE_MARGIN * 2.0).max(520.0));
        let height = PANEL_HEIGHT.min((mh - 60.0).max(400.0));

        // Anchor expanded panel horizontally around the pill's current center
        let pill_center_x = saved_pill_x
            .map(|px| px + PILL_WIDTH / 2.0)
            .unwrap_or(mx + mw / 2.0);
        let x = horizontal_position(pill_center_x - width / 2.0, mx, mw, width);
        let y = my + TOP_MARGIN;

        resize_island(window, width, height);
        let _ = window.set_position(LogicalPosition::new(x, y));
        let _ = window.show();
        let _ = window.set_focus();
    } else {
        position_pill(window, saved_pill_x);
        let _ = window.show();
    }

    let _ = window.emit("island:state", expand);
}

pub fn should_ignore_blur(runtime: &IslandRuntime) -> bool {
    let prev = runtime.last_transition_ms.load(Ordering::SeqCst);
    now_ms().saturating_sub(prev) < 350
}

pub fn toggle_island(app: &tauri::AppHandle, saved_pill_x: Option<f64>) {
    if let Some(window) = app.get_webview_window("main") {
        let runtime = app.state::<IslandRuntime>();
        let currently_expanded = runtime.expanded.load(Ordering::SeqCst);
        let visible = window.is_visible().unwrap_or(false);
        if !visible {
            set_expanded_state(&window, &runtime, true, saved_pill_x);
        } else {
            set_expanded_state(&window, &runtime, !currently_expanded, saved_pill_x);
        }
    }
}

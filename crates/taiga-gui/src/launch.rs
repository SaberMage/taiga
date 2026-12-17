//! Opens files on the monitor of the application window.

/// The center of the window in physical pixels of the desktop, or `None` when the window is
/// minimized or has no position.
fn window_center(ctx: &egui::Context) -> Option<(i32, i32)> {
    let (rect, minimized) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().minimized));
    if minimized == Some(true) {
        return None;
    }
    let center = rect?.center() * ctx.pixels_per_point();
    Some((center.x.round() as i32, center.y.round() as i32))
}

/// A rectangle of the desktop: left, top, right, bottom.
pub type Bounds = [i32; 4];

#[cfg(windows)]
pub fn bounds(rect: windows_sys::Win32::Foundation::RECT) -> Bounds {
    [rect.left, rect.top, rect.right, rect.bottom]
}

/// The rectangle of a monitor.
#[cfg(windows)]
pub fn monitor(handle: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<Bounds> {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    // SAFETY: the structure is plain data with its size set. A bad handle makes the call fail.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    (unsafe { GetMonitorInfoW(handle, &mut info) } != 0).then(|| bounds(info.rcMonitor))
}

/// The new position of a window that moves from the monitor `from` to the monitor `to`. The
/// window keeps its position relative to the monitor, and stays fully on the monitor if it can.
/// A full-screen window fills the new monitor.
fn placement(window: Bounds, from: Bounds, to: Bounds) -> Bounds {
    if window == from {
        return to;
    }
    let (width, height) = (window[2] - window[0], window[3] - window[1]);
    let fit = |start: i32, size: i32, low: i32, high: i32| {
        (start - low).min(high - low - size).max(0) + low
    };
    let x = fit(window[0] - from[0] + to[0], width, to[0], to[2]);
    let y = fit(window[1] - from[1] + to[1], height, to[1], to[3]);
    [x, y, x + width, y + height]
}

/// Opens the file in its default application, on the monitor of the window. Windows gives the
/// monitor to the new program, but some players, such as mpv, ignore it. So a thread also waits
/// for a new player window and moves it to the monitor.
// [impl->REQ-PLAY-MONITOR]
#[cfg(windows)]
pub fn open_on_monitor(path: &std::path::Path, ctx: &egui::Context) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_HMONITOR, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let Some((x, y)) = window_center(ctx) else {
        return open::that_detached(path);
    };
    let players = taiga_core::playing::players();
    let before = player_windows(&players);
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the structure is plain data, and `file` lives until the call returns.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_HMONITOR;
        info.lpFile = file.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        info.Anonymous.hMonitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if ShellExecuteExW(&mut info) == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    if path.is_file() {
        std::thread::spawn(move || move_new_player(&players, &before, (x, y)));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_on_monitor(path: &std::path::Path, _ctx: &egui::Context) -> std::io::Result<()> {
    open::that_detached(path)
}

#[cfg(windows)]
fn player_windows(players: &[taiga_core::playing::Player]) -> Vec<usize> {
    taiga_core::playing::windows()
        .into_iter()
        .filter(|w| players.iter().any(|p| p.owns(w)))
        .map(|w| w.handle)
        .collect()
}

/// Waits up to 15 seconds for a player window that is not in `before`, and moves it to the
/// monitor that has the point. A player that reuses its open window is not moved.
#[cfg(windows)]
fn move_new_player(players: &[taiga_core::playing::Player], before: &[usize], point: (i32, i32)) {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        MONITOR_DEFAULTTONEAREST, MonitorFromPoint, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    };

    let deadline = Instant::now() + Duration::from_secs(15);
    let window = loop {
        if Instant::now() > deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
        if let Some(&w) = player_windows(players).iter().find(|w| !before.contains(w)) {
            break w as HWND;
        }
    };
    // SAFETY: the calls get a window handle that the system gave, and valid structures. A
    // window that closed makes the calls fail, and nothing moves.
    unsafe {
        let to = MonitorFromPoint(
            POINT {
                x: point.0,
                y: point.1,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let from = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut rect: RECT = std::mem::zeroed();
        if from == to || GetWindowRect(window, &mut rect) == 0 {
            return;
        }
        let (Some(from), Some(to)) = (monitor(from), monitor(to)) else {
            return;
        };
        let [left, top, right, bottom] = placement(bounds(rect), from, to);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            left,
            top,
            right - left,
            bottom - top,
            flags,
        );
    }
}

#[cfg(test)]
mod tests {
    // [unit->REQ-PLAY-MONITOR]
    #[test]
    fn the_window_center_is_in_physical_pixels() {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        viewport.native_pixels_per_point = Some(1.5);
        viewport.outer_rect = Some(egui::Rect::from_min_size(
            egui::pos2(2000.0, 100.0),
            egui::vec2(800.0, 600.0),
        ));
        ctx.run_ui(input.clone(), |_| {}).textures_delta.clear();
        assert_eq!(super::window_center(&ctx), Some((3600, 600)));
        let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        viewport.minimized = Some(true);
        ctx.run_ui(input, |_| {}).textures_delta.clear();
        assert_eq!(super::window_center(&ctx), None);
    }

    // [unit->REQ-PLAY-MONITOR]
    #[test]
    fn a_window_keeps_its_place_on_the_other_monitor() {
        let primary = [0, 0, 2560, 1440];
        let right = [2560, 0, 5120, 1440];
        // The same place relative to the monitor.
        let moved = super::placement([500, 300, 1780, 1020], primary, right);
        assert_eq!(moved, [3060, 300, 4340, 1020]);
        // A window over the edge moves fully onto the monitor.
        let moved = super::placement([2000, 300, 3000, 1020], primary, right);
        assert_eq!(moved, [4120, 300, 5120, 1020]);
        // A full-screen window fills the other monitor.
        assert_eq!(super::placement(primary, primary, right), right);
        // To the left, onto a smaller monitor.
        let small = [-1920, 0, 0, 1080];
        let moved = super::placement([500, 300, 1780, 1020], primary, small);
        assert_eq!(moved, [-1420, 300, -140, 1020]);
    }
}

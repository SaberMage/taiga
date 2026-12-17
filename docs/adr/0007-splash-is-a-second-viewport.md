# The splash screen is a second viewport that Win32 calls put behind the player

## Status

accepted (2026-12-17)

## Context

The follow-up splash screen of M7 (`docs/plans/M7-FOLLOW-UP-SPLASH-PLAN.md`) has these
requirements:

1. It fills the monitor of the media player, and it is directly behind the player window.
2. It does not take the focus while the player is open.
3. It works also when the main window is hidden in the system tray.
4. When the player closes, the splash comes to the front and gets the keyboard focus.

There are two possible windows: a second egui viewport, or the main window in full screen. The
main window in full screen moves and resizes the main window. Then the application must restore
the position, the size, the maximized state, and the tray state of the main window.

These are the facts of eframe 0.38 on Windows:

- eframe makes a new viewport only at the end of a full pass of the root viewport.
- When the root window is hidden, eframe runs only `App::logic` for it. No full pass runs. Thus a
  hidden main window cannot make a new viewport.
- When a child viewport is visible, the root viewport gets full passes again, and the child
  viewport paints.
- `ViewportCommand::Visible(true)` can activate the window (winit uses `SW_SHOW` after the first
  show). Thus it can take the focus from the player.
- A program that is not in the foreground cannot always call `SetForegroundWindow`. Windows
  refuses the call (the foreground lock).

## Decision

- The splash is a second, deferred egui viewport. It has no decorations and no taskbar button. The
  root viewport declares it in each full pass, with `with_visible(false)`. Thus it exists, hidden,
  before the main window goes to the tray.
- Win32 calls control the splash window, not viewport commands. The application finds the window
  handle by the window title with `FindWindowW`.
  - Arm: `ShowWindow(SW_SHOWNOACTIVATE)`, then `SetWindowPos` with the player window as the
    `hWndInsertAfter` argument, the rectangle of the monitor of the player, and `SWP_NOACTIVATE`.
  - Show: when the player window is gone, `AttachThreadInput` to the thread of the foreground
    window, `SetForegroundWindow` on the splash, and then detach.
  - Hide: `ShowWindow(SW_HIDE)`.
- We do not use the main window in full screen.

A spike (M7 T1) examined this with the Microsoft Store app "mpv Unofficial", on two monitors of
2560x1440. With the main window hidden, the results were:

- The splash painted (about 20 frames each second).
- The splash had the rectangle of the monitor of the player, and it was the next window below the
  player in the z-order.
- The player kept the focus.
- When the player closed, a plain `SetForegroundWindow` failed. With `AttachThreadInput`, the call
  succeeded, and the splash was the foreground window and the top window on its monitor.

## Consequences

- The splash needs `windows-sys` with the `Win32_System_Threading` feature in `taiga-gui`.
- The splash UI is a `Fn + Send + Sync` callback. It cannot borrow `App`. The splash reads a shared
  state (for example `Arc<Mutex<..>>`), and `App::logic` writes it.
- One more native window exists for the whole session, hidden.
- The splash works only on Windows. Other systems need their own z-order and focus calls.
- The window title of the splash must be unique, because `FindWindowW` finds the window by it.

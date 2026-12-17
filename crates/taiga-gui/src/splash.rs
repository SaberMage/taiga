//! The follow-up splash screen: it follows the player window. See
//! `docs/plans/M7-FOLLOW-UP-SPLASH-PLAN.md` and ADR 0007.

use std::time::Duration;

use taiga_core::playing::Playing;
use taiga_core::splash::{self, Mode, Stage};

use crate::app::App;

/// While the splash is armed, the application examines the player window this frequently. Thus
/// the user does not see a black screen for a long time after the player closes.
const ARMED_CHECK: Duration = Duration::from_millis(100);
/// While a player is open but not in full screen.
const PLAYING_CHECK: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Splash {
    pub stage: Stage,
    /// The last media that played. The mode comes from it after the player closes.
    pub played: Option<Playing>,
    pub mode: Mode,
}

// [impl->REQ-SPLASH-STAGE]
/// `None` when the window is closed or hidden, else whether the window fills its monitor.
#[cfg(windows)]
pub fn player_state(window: usize) -> Option<bool> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};

    let window = window as HWND;
    // SAFETY: a closed or a null window makes the calls fail. The structure is plain data.
    unsafe {
        if IsWindowVisible(window) == 0 {
            return None;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(window, &mut rect) == 0 {
            return None;
        }
        let monitor = crate::launch::monitor(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST));
        Some(monitor == Some(crate::launch::bounds(rect)))
    }
}

/// Other systems have no player detection.
#[cfg(not(windows))]
pub fn player_state(_window: usize) -> Option<bool> {
    None
}

impl App {
    /// Examines the player window, and requests the next check.
    pub fn follow_splash(&mut self, ctx: &egui::Context, now: i64) {
        let window = self.playing.as_ref().map_or(0, |p| p.media.window);
        self.splash_step(player_state(window), now);
        match self.splash.stage {
            Stage::Armed => ctx.request_repaint_after(ARMED_CHECK),
            Stage::Playing => ctx.request_repaint_after(PLAYING_CHECK),
            Stage::Idle | Stage::Shown => {}
        }
    }

    // [impl->REQ-SPLASH-STAGE] [impl->REQ-SPLASH-MODE]
    /// Moves the splash to its next stage. `player` is the state of the player window, as
    /// `player_state` gives it. When the splash comes to the front, its mode is set. Without a
    /// mode, the splash goes back to idle.
    pub fn splash_step(&mut self, player: Option<bool>, now: i64) {
        if let Some(playing) = &self.playing {
            self.splash.played = Some(playing.clone());
        }
        let before = self.splash.stage;
        self.splash.stage = splash::advance(before, player);
        if before == Stage::Shown || self.splash.stage != Stage::Shown {
            return;
        }
        let mode = self.splash.played.as_ref().map_or(Mode::None, |played| {
            let id = played.found.anime_id;
            let next = taiga_core::folders::next_file(&self.data, &self.roots, id).is_some();
            splash::mode(played, &self.data, now, next)
        });
        self.splash.mode = mode;
        if mode == Mode::None {
            self.splash.stage = Stage::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use taiga_core::playing::Media;
    use taiga_core::splash::{MIN_SECONDS, Mode, Stage};

    use crate::app::Page;
    use crate::views::tests::editable;

    fn alpha(episode: i32) -> Media {
        Media {
            player: "mpv".into(),
            title: format!("Alpha - {episode:02}.mkv"),
            window: 0,
        }
    }

    // [unit->REQ-SPLASH-STAGE] [unit->REQ-SPLASH-MODE]
    #[test]
    fn the_splash_follows_the_player_and_chooses_its_mode() {
        let (_dir, _, mut harness) = editable(Page::List);
        let app = harness.state_mut();
        let now = 1_000_000;
        let end = now + MIN_SECONDS;

        // Episode 2 is watched, and the library has episode 3.
        app.media_changed(&[alpha(2)], now);
        app.splash_step(Some(false), now);
        assert_eq!(app.splash.stage, Stage::Playing);
        app.splash_step(Some(true), now);
        assert_eq!(app.splash.stage, Stage::Armed);
        // The detection did not yet see that the player closed.
        app.splash_step(None, end);
        assert_eq!(app.splash.stage, Stage::Shown);
        assert_eq!(app.splash.mode, Mode::UpNext(2));

        // Episode 3 is not watched.
        app.splash.stage = Stage::Idle;
        app.media_changed(&[alpha(3)], now);
        app.splash_step(Some(true), now);
        app.media_changed(&[], end);
        app.splash_step(None, end);
        assert_eq!(app.splash.mode, Mode::Resume(3));

        // Less than 3 minutes: no splash.
        app.splash.stage = Stage::Idle;
        app.media_changed(&[alpha(4)], now);
        app.splash_step(Some(true), now);
        app.splash_step(None, end - 1);
        assert_eq!(app.splash.stage, Stage::Idle);
        assert_eq!(app.splash.mode, Mode::None);

        // A windowed player that closes gives no splash.
        app.media_changed(&[alpha(2)], now);
        app.splash_step(Some(false), now);
        app.splash_step(None, end);
        assert_eq!(app.splash.stage, Stage::Idle);
    }
}

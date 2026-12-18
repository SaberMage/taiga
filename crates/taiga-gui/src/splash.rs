//! The follow-up splash screen: it follows the player window. See
//! `docs/plans/M7-FOLLOW-UP-SPLASH-PLAN.md` and ADR 0007.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, FontId, Key, Rect, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};
use taiga_core::feed;
use taiga_core::folders::{self, Item};
use taiga_core::playing::Playing;
use taiga_core::splash::{self, Mode, Stage};
use taiga_core::{Data, ListStatus, Rating};

use crate::app::App;
use crate::{dialogs, views};

/// The title of the splash window. It is unique: the application finds the window by it.
pub const TITLE: &str = "Taiga follow-up splash";
/// The splash is black for this time before its parts come.
const BLACK: f32 = 0.3;
/// The time of the motion of one part, and the delay between two parts.
const MOTION: f32 = 0.6;
const STAGGER: f32 = 0.08;
/// The parts move up this distance.
const RISE: f32 = 40.0;
/// The speed of the cascade. Reavo asked for half the speed of M7.
const SPEED: f32 = 0.5;
/// "Now playing" fades out in this time. Then the cascade starts.
const FADE_OUT: f32 = 0.6;
/// The "Ready to watch" mode shows this number of posters, at most.
const READY_COUNT: usize = 5;
/// "Finished" saves the score and the notes after this time. Until then, "Undo" stops it.
const CONFIRM: f32 = 5.0;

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
    /// The splash window reads it. `App::logic` writes it.
    pub view: Arc<Mutex<View>>,
    /// In "Next missing": the anime and the episode that the search feed must have.
    pub nyaa_wanted: Option<(i32, i32)>,
    /// The item of the next episode that the search feed has.
    pub nyaa: Option<feed::Item>,
}

/// What a part of the splash does.
#[derive(Clone, Debug)]
pub enum Choice {
    Play(Item),
    /// "All unwatched anime": the splash changes to "Ready to watch".
    Unwatched,
    Desktop,
    /// Sends the item of the next episode to qBittorrent, and closes the splash.
    Download(Box<feed::Item>),
    /// Saves the score and the notes of "Finished". Then the splash changes to "Ready to watch",
    /// or it closes when `desktop` is true.
    Save {
        anime_id: i32,
        score: i32,
        notes: String,
        desktop: bool,
    },
}

/// The form of "Finished".
#[derive(Clone, Debug)]
pub struct Finished {
    pub anime_id: i32,
    pub score: i32,
    pub notes: String,
    pub rating: Rating,
    /// When the user clicked "Save". The application saves `CONFIRM` seconds after it.
    pub saving: Option<Instant>,
}

impl Finished {
    fn save(&self, desktop: bool) -> Choice {
        Choice::Save {
            anime_id: self.anime_id,
            score: self.score,
            notes: self.notes.clone(),
            desktop,
        }
    }
}

/// A large part in the centre of the splash.
#[derive(Clone, Debug)]
pub struct Tile {
    pub label: String,
    /// The poster. A part without a poster shows its label large.
    pub poster: Option<String>,
    /// The title and the episode number on the poster, as on the Now Playing page.
    pub caption: (String, Option<i32>),
    pub choice: Choice,
}

/// The content of the splash window.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub heading: String,
    pub tiles: Vec<Tile>,
    /// The part with the focus. `tiles.len()` is "Return to desktop".
    pub focus: usize,
    /// When the splash came to the front. Until then, it is black.
    pub shown: Option<Instant>,
    pub reduce_motion: bool,
    /// The form of "Finished", in place of the parts.
    pub finished: Option<Finished>,
    /// The choice of the user. `App::logic` takes it.
    pub choice: Option<Choice>,
    /// "<title> #<episode>" of the media that plays. The splash shows it behind the player, and
    /// it fades out before the cascade.
    pub now_playing: Option<String>,
}

/// The position of a part in its motion: the rise still to go, and the opacity. The motion is
/// damped, without an overshoot. `t` is the time since the start of the part, in seconds.
fn motion(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, MOTION);
    let w = 12.0;
    let rest = (1.0 + w * t) * (-w * t).exp();
    (RISE * rest, (t / (MOTION * 0.6)).min(1.0))
}

// [impl->REQ-SPLASH-UI]
/// Paints the splash and takes the input. Without `shown`, the splash is black.
pub fn show(ui: &mut Ui, view: &mut View) {
    let screen = ui.max_rect();
    // The whole window is black, also outside the area of `ui`. Else its edges show light.
    let window = ui.ctx().content_rect();
    let painter = ui.painter().clone().with_clip_rect(window);
    painter.rect_filled(window, 0.0, Color32::BLACK);
    let Some(shown) = view.shown else {
        if let Some(text) = &view.now_playing {
            paint_now_playing(ui, screen, text, 1.0);
        }
        return;
    };
    let mut t = shown.elapsed().as_secs_f32();
    if let Some(text) = view.now_playing.as_ref().filter(|_| !view.reduce_motion) {
        paint_now_playing(ui, screen, text, 1.0 - t / FADE_OUT);
        t -= FADE_OUT;
    }
    let t = (t - BLACK) * SPEED;
    if !view.reduce_motion && t < 2.0 * MOTION {
        ui.ctx().request_repaint();
    }
    // The clock.
    ui.ctx().request_repaint_after(Duration::from_secs(1));
    let count = view.tiles.len();
    let input = |key| ui.input(|i| i.key_pressed(key));
    // The form of "Finished" uses the arrow keys and Enter for its own inputs.
    let form = view.finished.is_some();
    if !form && input(Key::ArrowRight) {
        view.focus = (view.focus + 1).min(count);
    }
    if !form && input(Key::ArrowLeft) {
        view.focus = view.focus.saturating_sub(1);
    }
    // "Return to desktop" is above the parts.
    if !form && input(Key::ArrowUp) {
        view.focus = count;
    }
    if !form && input(Key::ArrowDown) && view.focus == count {
        view.focus = 0;
    }
    let mut chosen = None;
    if input(Key::Escape) {
        // After "Save", Esc saves at once and closes the splash.
        chosen = Some(match &view.finished {
            Some(f) if f.saving.is_some() => f.save(true),
            _ => Choice::Desktop,
        });
    } else if !form && input(Key::Enter) {
        chosen = Some(
            view.tiles
                .get(view.focus)
                .map_or(Choice::Desktop, |t| t.choice.clone()),
        );
    }

    // The posters fill 45% of the height of the screen, and at most 90% of its width.
    let height = (screen.height() * 0.45).max(120.0);
    let size = vec2(height * views::POSTER_WIDTH / views::CARD_HEIGHT, height);
    let widths = count as f32 + count.saturating_sub(1) as f32 * 0.25;
    let size = size * (screen.width() * 0.9 / (widths * size.x)).min(1.0);
    let gap = size.x * 0.25;
    let width = widths * size.x;
    let top = screen.center().y - size.y * 0.5;
    let left = screen.center().x - width * 0.5;
    let reduce = view.reduce_motion;
    let state = |index: usize| {
        let start = (index as f32 * STAGGER).min(0.35);
        if reduce {
            (0.0, 1.0, 1.0)
        } else {
            let (rise, opacity) = motion(t - start);
            // The reflection comes near the end of the motion.
            let reflection = ((t - start) / MOTION - 0.6).clamp(0.0, 0.4) / 0.4;
            (rise, opacity, reflection)
        }
    };

    let (rise, opacity, _) = state(0);
    let heading_pos = pos2(screen.center().x, top - 40.0 + rise);
    ui.painter().text(
        heading_pos,
        Align2::CENTER_BOTTOM,
        &view.heading,
        FontId::proportional(56.0),
        Color32::WHITE.gamma_multiply(opacity),
    );
    // [impl->REQ-SPLASH-UI] The clock.
    ui.painter().text(
        screen.right_top() + vec2(-48.0, 40.0),
        Align2::RIGHT_TOP,
        chrono::Local::now().format("%-I:%M %p").to_string(),
        FontId::proportional(32.0),
        Color32::from_gray(200).gamma_multiply(opacity),
    );

    if let Some(finished) = &mut view.finished {
        let (rise, opacity, _) = state(1);
        let rect = Rect::from_center_size(screen.center() + vec2(0.0, rise), vec2(420.0, 260.0));
        if let Some(choice) = finished_form(ui, finished, rect, opacity) {
            chosen.get_or_insert(choice);
        }
    }

    for (index, tile) in view.tiles.iter().enumerate() {
        let (rise, opacity, reflection) = state(index + 1);
        let rect =
            Rect::from_min_size(pos2(left + index as f32 * (size.x + gap), top + rise), size);
        let response = ui.interact(
            rect,
            ui.scope_id().with(("splash tile", index)),
            Sense::click(),
        );
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &tile.label));
        if response.hovered() {
            view.focus = index;
        }
        if response.clicked() {
            chosen = Some(tile.choice.clone());
        }
        paint_tile(ui, tile, rect, opacity, reflection);
        if view.focus == index {
            let stroke = egui::Stroke::new(4.0, Color32::WHITE.gamma_multiply(opacity));
            ui.painter()
                .rect_stroke(rect.expand(6.0), 10.0, stroke, egui::StrokeKind::Outside);
        }
    }

    // "Return to desktop" at the top left: a large gray icon with dimmed text below it.
    let (_, opacity, _) = state(count + 1);
    let label = "Return to desktop";
    let focused = view.focus == count;
    let gray = |value| Color32::from_gray(value).gamma_multiply(opacity);
    let text_color = gray(if focused { 170 } else { 110 });
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), FontId::proportional(18.0), text_color);
    let icon = 72.0;
    let size = vec2(galley.size().x.max(icon), icon + 8.0 + galley.size().y);
    let rect = Rect::from_min_size(screen.min + vec2(48.0, 40.0), size).expand(12.0);
    let response = ui.interact(rect, ui.scope_id().with("splash desktop"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.hovered() {
        view.focus = count;
    }
    if response.clicked() {
        chosen = Some(Choice::Desktop);
    }
    if focused {
        ui.painter().rect_filled(rect, 8.0, gray(30));
    }
    let icon_rect = Rect::from_min_size(
        pos2(rect.center().x - icon * 0.5, rect.top() + 12.0),
        Vec2::splat(icon),
    );
    egui::Image::new(egui::include_image!("../assets/desktop.svg"))
        .tint(gray(if focused { 200 } else { 140 }))
        .paint_at(ui, icon_rect);
    let at = pos2(
        rect.center().x - galley.size().x * 0.5,
        icon_rect.bottom() + 8.0,
    );
    ui.painter().galley(at, galley, text_color);

    if let Some(choice) = chosen {
        view.choice = Some(choice);
        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
    }
}

// [impl->REQ-SPLASH-FINISHED]
/// The score, the notes, "Save", and then a count of `CONFIRM` seconds with "Undo".
fn finished_form(ui: &mut Ui, form: &mut Finished, rect: Rect, opacity: f32) -> Option<Choice> {
    let layout = egui::Layout::top_down(egui::Align::Center);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    ui.set_visuals(egui::Visuals::dark());
    ui.multiply_opacity(opacity);
    ui.horizontal(|ui| {
        let label = ui.label("Score").id;
        dialogs::score(ui, &mut form.score, form.rating).labelled_by(label);
    });
    let notes = egui::TextEdit::multiline(&mut form.notes)
        .hint_text("Notes")
        .desired_rows(4)
        .desired_width(rect.width());
    ui.add(notes);
    let Some(start) = form.saving else {
        if ui.button("Save").clicked() {
            form.saving = Some(Instant::now());
        }
        return None;
    };
    let left = CONFIRM - start.elapsed().as_secs_f32();
    if left <= 0.0 {
        form.saving = None;
        return Some(form.save(false));
    }
    ui.label(format!("Saving in {} s", left.ceil()));
    if ui.button("Undo").clicked() {
        form.saving = None;
    }
    ui.ctx().request_repaint();
    None
}

// [impl->REQ-SPLASH-NOW-PLAYING]
/// "Now playing" and the title of the media, large, in dark gray.
fn paint_now_playing(ui: &Ui, screen: Rect, text: &str, opacity: f32) {
    if opacity <= 0.0 {
        return;
    }
    ui.ctx().request_repaint();
    let painter = ui.painter();
    let color = Color32::from_gray(90).gamma_multiply(opacity.min(1.0));
    let title = painter.layout(
        text.to_owned(),
        FontId::proportional(64.0),
        color,
        screen.width() * 0.8,
    );
    let heading = painter.layout_no_wrap("Now playing".into(), FontId::proportional(32.0), color);
    let height = heading.size().y + 16.0 + title.size().y;
    let top = screen.center().y - height * 0.5;
    let x = |width: f32| screen.center().x - width * 0.5;
    let title_top = top + heading.size().y + 16.0;
    painter.galley(pos2(x(heading.size().x), top), heading, color);
    painter.galley(pos2(x(title.size().x), title_top), title, color);
}

/// A poster, or a large label, with its reflection below it.
fn paint_tile(ui: &Ui, tile: &Tile, rect: Rect, opacity: f32, reflection: f32) {
    let painter = ui.painter();
    let image = tile
        .poster
        .clone()
        .and_then(|uri| views::cover(ui, uri, rect.size()));
    let Some(Ok((texture, uv))) = image else {
        painter.rect_filled(rect, 8.0, Color32::from_gray(30).gamma_multiply(opacity));
        let font = FontId::proportional(rect.width() * 0.11);
        let galley = painter.layout(
            tile.label.clone(),
            font,
            Color32::WHITE.gamma_multiply(opacity),
            rect.width() - 24.0,
        );
        painter.galley(rect.center() - galley.size() * 0.5, galley, Color32::WHITE);
        return;
    };
    painter.rect_filled(rect, 4.0, Color32::from_gray(40).gamma_multiply(opacity));
    painter.image(texture, rect, uv, Color32::WHITE.gamma_multiply(opacity));
    // [impl->REQ-SPLASH-UI]
    let (title, number) = &tile.caption;
    crate::now_playing::caption(ui, rect, title, *number, opacity);
    if reflection <= 0.0 {
        return;
    }
    // The upside-down poster below the poster, from 30% opacity at the top to 0 at the bottom.
    let below = Rect::from_min_size(
        rect.left_bottom() + vec2(0.0, 8.0),
        vec2(rect.width(), rect.height() * 0.35),
    );
    let top = Color32::WHITE.gamma_multiply(0.3 * reflection * opacity);
    let (uv_top, uv_bottom) = (uv.max.y, uv.max.y - (uv.height() * 0.35));
    let mut mesh = egui::Mesh::with_texture(texture);
    let vertex = |pos, u, v, color| egui::epaint::Vertex {
        pos,
        uv: pos2(u, v),
        color,
    };
    mesh.vertices.extend([
        vertex(below.left_top(), uv.min.x, uv_top, top),
        vertex(below.right_top(), uv.max.x, uv_top, top),
        vertex(
            below.right_bottom(),
            uv.max.x,
            uv_bottom,
            Color32::TRANSPARENT,
        ),
        vertex(
            below.left_bottom(),
            uv.min.x,
            uv_bottom,
            Color32::TRANSPARENT,
        ),
    ]);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// The parts of the splash for a mode. The anime of `played` gives the episodes.
pub fn view(app: &App, mode: Mode, played: Option<&Playing>) -> View {
    let data: &Data = &app.data;
    let id = played.map_or(0, |p| p.found.anime_id);
    let file = |number| {
        app.roots
            .iter()
            .find_map(|root| root.episode(id, number))
            .cloned()
    };
    let poster = data
        .anime
        .get(&id)
        .and_then(|anime| views::poster_uri(app, anime));
    let title = data.anime.get(&id).map_or("", |a| data.title(a)).to_owned();
    let unwatched = Tile {
        label: "➡ All unwatched anime".into(),
        poster: None,
        choice: Choice::Unwatched,
        caption: Default::default(),
    };
    let mut view = View {
        reduce_motion: app.reduce_motion,
        ..Default::default()
    };
    let nyaa = match mode {
        Mode::NextMissing(_) => app.splash.nyaa.clone(),
        _ => None,
    };
    match mode {
        Mode::UpNext(number) | Mode::NextMissing(number)
            if matches!(mode, Mode::UpNext(_)) || nyaa.is_some() =>
        {
            view.heading = "Up next".into();
            if let Some(item) = file(number) {
                view.tiles.push(Tile {
                    label: format!("⏪ Replay episode {number}"),
                    poster: None,
                    choice: Choice::Play(item),
                    caption: Default::default(),
                });
            }
            view.focus = view.tiles.len();
            if let Some(item) = folders::next_file(data, &app.roots, id).cloned() {
                view.tiles.push(Tile {
                    label: format!("Episode {}", number + 1),
                    poster,
                    choice: Choice::Play(item),
                    caption: (title, Some(number + 1)),
                });
            } else if let Some(item) = nyaa {
                // [impl->REQ-SPLASH-NYAA]
                view.tiles.push(Tile {
                    label: format!("Episode {} is on Nyaa: Download", number + 1),
                    poster,
                    choice: Choice::Download(Box::new(item)),
                    caption: (format!("{title}\nOn Nyaa: Download"), Some(number + 1)),
                });
            }
            view.tiles.push(unwatched);
        }
        Mode::Resume(number) => {
            view.heading = "Up next".into();
            if let Some(item) = file(number) {
                view.tiles.push(Tile {
                    label: format!("Resume episode {number}"),
                    poster,
                    choice: Choice::Play(item),
                    caption: (format!("Resume: {title}"), Some(number)),
                });
            }
            view.tiles.push(unwatched);
        }
        Mode::Finished if data.entries.contains_key(&id) => {
            let title = data.anime.get(&id).map_or("", |a| data.title(a));
            view.heading = format!("Finished: {title}");
            let entry = &data.entries[&id];
            view.finished = Some(Finished {
                anime_id: id,
                score: entry.score,
                notes: entry.notes.clone(),
                rating: data.rating,
                saving: None,
            });
        }
        Mode::Finished
        | Mode::ReadyToWatch
        | Mode::NextMissing(_)
        | Mode::UpNext(_)
        | Mode::None => {
            let title = data.anime.get(&id).map(|a| data.title(a));
            view.heading = match (mode, title) {
                (Mode::Finished, Some(title)) => format!("Finished: {title}"),
                _ => "Ready to watch".into(),
            };
            let watching = |file: &&Item| {
                let entry = file
                    .video
                    .as_ref()
                    .and_then(|v| data.entries.get(&v.anime_id));
                entry.is_some_and(|e| e.status == ListStatus::Watching)
            };
            for file in folders::playable(data, &app.roots)
                .into_iter()
                .filter(watching)
                .take(READY_COUNT)
            {
                let Some(anime) = file
                    .video
                    .as_ref()
                    .and_then(|v| data.anime.get(&v.anime_id))
                else {
                    continue;
                };
                let number = folders::next_episode(data, anime.id).unwrap_or(1);
                let title = data.title(anime).to_owned();
                view.tiles.push(Tile {
                    label: format!("{title} #{number}"),
                    poster: views::poster_uri(app, anime),
                    choice: Choice::Play(file.clone()),
                    caption: (title, (anime.episode_count != 1).then_some(number)),
                });
            }
        }
    }
    view
}

/// The splash window, or null.
#[cfg(windows)]
fn splash_window() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    // SAFETY: the title is a null-terminated string that lives during the call.
    unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) }
}

/// Shows the splash without the focus, on the monitor of the player, directly behind it.
#[cfg(windows)]
fn arm(player: usize) {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetWindowPos, ShowWindow,
    };
    let (splash, player) = (
        splash_window(),
        player as windows_sys::Win32::Foundation::HWND,
    );
    // SAFETY: a closed or a null window makes the calls fail, and nothing changes.
    unsafe {
        let Some([left, top, right, bottom]) =
            crate::launch::monitor(MonitorFromWindow(player, MONITOR_DEFAULTTONEAREST))
        else {
            return;
        };
        if splash.is_null() {
            return;
        }
        // Windows 11 rounds the corners and draws a border of 1 pixel. Through these, the
        // desktop shows at the edges of the splash.
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_DONOTROUND, DwmSetWindowAttribute,
        };
        for (attribute, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32),
            (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
        ] {
            let size = std::mem::size_of::<u32>() as u32;
            DwmSetWindowAttribute(splash, attribute as u32, (&raw const value).cast(), size);
        }
        ShowWindow(splash, SW_SHOWNOACTIVATE);
        SetWindowPos(
            splash,
            player,
            left,
            top,
            right - left,
            bottom - top,
            SWP_NOACTIVATE,
        );
    }
}

/// Brings the splash to the front with the keyboard focus. A program that is not in the
/// foreground can do this only while its input is attached to the foreground thread.
#[cfg(windows)]
fn bring_to_front() {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
        SetForegroundWindow, SetWindowPos,
    };
    let splash = splash_window();
    if splash.is_null() {
        return;
    }
    // SAFETY: the calls get the handles that the system gave. The input is detached again.
    unsafe {
        let ours = GetCurrentThreadId();
        let theirs = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let attached = theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, 1) != 0;
        SetForegroundWindow(splash);
        // The splash covers the taskbar. The next `arm` puts it below the player again, and
        // that removes the topmost state.
        SetWindowPos(splash, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        if attached {
            AttachThreadInput(ours, theirs, 0);
        }
    }
}

#[cfg(windows)]
fn hide() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    let splash = splash_window();
    if !splash.is_null() {
        // SAFETY: the handle is the splash window.
        unsafe { ShowWindow(splash, SW_HIDE) };
    }
}

#[cfg(not(windows))]
fn arm(_player: usize) {}
#[cfg(not(windows))]
fn bring_to_front() {}
#[cfg(not(windows))]
fn hide() {}

/// Declares the splash window. It stays hidden until the Win32 calls show it. See ADR 0007.
pub fn declare(ctx: &egui::Context, view: &Arc<Mutex<View>>) {
    if ctx.embed_viewports() {
        return; // the tests, and systems with one window
    }
    let builder = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_visible(false)
        .with_decorations(false)
        .with_resizable(false)
        .with_taskbar(false);
    let view = view.clone();
    ctx.show_viewport_deferred(
        egui::ViewportId::from_hash_of(TITLE),
        builder,
        move |ui, _| {
            show(ui, &mut view.lock().unwrap());
        },
    );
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
        let before = self.splash.stage;
        self.splash_step(player_state(window), now);
        match (before, self.splash.stage) {
            (Stage::Armed, Stage::Armed) | (Stage::Shown, Stage::Shown) => {}
            (_, Stage::Armed) => arm(window),
            (_, Stage::Shown) => {
                bring_to_front();
                ctx.request_repaint_of(egui::ViewportId::from_hash_of(TITLE));
            }
            (Stage::Armed | Stage::Shown, _) => hide(),
            _ => {}
        }
        let choice = self.splash.view.lock().unwrap().choice.take();
        if let Some(choice) = choice {
            self.splash_choice(choice);
            if self.splash.stage == Stage::Idle {
                hide();
            }
        }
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
        if before != Stage::Armed && self.splash.stage == Stage::Armed {
            // [impl->REQ-SPLASH-NOW-PLAYING]
            let text = self.playing.as_ref().map(|playing| {
                let id = playing.found.anime_id;
                let title = match self.data.anime.get(&id) {
                    Some(anime) => self.data.title(anime).to_owned(),
                    None => playing.media.title.clone(),
                };
                format!("{title}{}", crate::now_playing::episode(playing))
            });
            *self.splash.view.lock().unwrap() = View {
                now_playing: text,
                ..Default::default()
            };
        }
        if before == Stage::Shown || self.splash.stage != Stage::Shown {
            return;
        }
        let mode = self.splash.played.as_ref().map_or(Mode::None, |played| {
            let id = played.found.anime_id;
            let next = taiga_core::folders::next_file(&self.data, &self.roots, id).is_some();
            splash::mode(played, &self.data, now, next)
        });
        self.splash.mode = mode;
        self.splash.nyaa = None;
        self.splash.nyaa_wanted = None;
        if mode == Mode::None {
            self.splash.stage = Stage::Idle;
            return;
        }
        self.set_splash_view(mode);
        self.search_next_episode();
    }

    // [impl->REQ-SPLASH-NYAA]
    /// In "Next missing", reads the search feed for the anime. The Torrents page reads it.
    fn search_next_episode(&mut self) {
        let (Mode::NextMissing(number), Some(page), Some(played)) =
            (self.splash.mode, &mut self.torrents, &self.splash.played)
        else {
            return;
        };
        let id = played.found.anime_id;
        let Some(anime) = self.data.anime.get(&id) else {
            return;
        };
        page.search(self.data.title(anime));
        self.splash.nyaa_wanted = Some((id, number + 1));
    }

    // [impl->REQ-SPLASH-NYAA]
    /// The Torrents page read a feed. When it has the next episode, the splash shows it.
    pub fn splash_feed_read(&mut self, ctx: &egui::Context) {
        let (Some((id, episode)), Some(page)) = (self.splash.nyaa_wanted.take(), &self.torrents)
        else {
            return;
        };
        if self.splash.stage != Stage::Shown || self.splash.mode != Mode::NextMissing(episode - 1) {
            return;
        }
        let Some(i) = feed::find_episode(&page.items, &page.states, id, episode) else {
            return;
        };
        self.splash.nyaa = Some(page.items[i].clone());
        self.set_splash_view(self.splash.mode);
        // The splash is already on the screen: no black time.
        let mut view = self.splash.view.lock().unwrap();
        view.shown = Instant::now().checked_sub(Duration::from_secs_f32(BLACK));
        view.now_playing = None;
        ctx.request_repaint_of(egui::ViewportId::from_hash_of(TITLE));
    }

    fn set_splash_view(&mut self, mode: Mode) {
        let mut view = view(self, mode, self.splash.played.as_ref());
        view.shown = Some(Instant::now());
        let mut old = self.splash.view.lock().unwrap();
        view.now_playing = old.now_playing.take();
        *old = view;
    }

    // [impl->REQ-SPLASH-UI]
    /// Does the choice of the user in the splash.
    pub fn splash_choice(&mut self, choice: Choice) {
        match choice {
            Choice::Play(item) => {
                self.splash.stage = Stage::Idle;
                self.play(&item);
            }
            Choice::Save {
                anime_id,
                score,
                notes,
                desktop,
            } => {
                if let Some(entry) = self.data.entries.get(&anime_id) {
                    let mut entry = entry.clone();
                    entry.score = score;
                    entry.notes = notes;
                    self.save_entry(entry);
                }
                if desktop {
                    self.splash.stage = Stage::Idle;
                } else {
                    self.splash_choice(Choice::Unwatched);
                }
            }
            Choice::Unwatched => {
                self.splash.mode = Mode::ReadyToWatch;
                self.set_splash_view(Mode::ReadyToWatch);
                // The black time is only for the first cascade.
                let mut view = self.splash.view.lock().unwrap();
                view.shown = Instant::now().checked_sub(Duration::from_secs_f32(BLACK));
                view.now_playing = None;
            }
            Choice::Desktop => self.splash.stage = Stage::Idle,
            // [impl->REQ-SPLASH-NYAA]
            Choice::Download(item) => {
                self.splash.stage = Stage::Idle;
                if let Some(page) = &mut self.torrents {
                    page.send(*item);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use taiga_core::playing::Media;
    use taiga_core::splash::MIN_SECONDS;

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
        // [unit->REQ-SPLASH-NOW-PLAYING]
        let now_playing = app.splash.view.lock().unwrap().now_playing.clone();
        assert_eq!(now_playing.as_deref(), Some("Alpha #2"));
        // The detection did not yet see that the player closed.
        app.splash_step(None, end);
        assert_eq!(app.splash.stage, Stage::Shown);
        assert_eq!(app.splash.mode, Mode::UpNext(2));
        // "Now playing" stays, to fade out before the cascade.
        let view = app.splash.view.lock().unwrap().clone();
        assert_eq!(view.now_playing.as_deref(), Some("Alpha #2"));
        assert_eq!(view.tiles[0].caption, ("Alpha".to_owned(), Some(3)));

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

        // [unit->REQ-SPLASH-UI]
        // The view of "Up next": the library has no episode 2 to replay.
        let labels = |app: &crate::app::App| {
            let view = app.splash.view.lock().unwrap();
            let labels: Vec<String> = view.tiles.iter().map(|t| t.label.clone()).collect();
            (labels, view.focus, view.heading.clone())
        };
        app.splash.stage = Stage::Idle;
        app.media_changed(&[alpha(2)], now);
        app.splash_step(Some(true), now);
        app.splash_step(None, end);
        assert_eq!(
            labels(app),
            (
                vec!["Episode 3".into(), "➡ All unwatched anime".into()],
                0,
                "Up next".into()
            )
        );
        // "All unwatched anime" changes the splash in place.
        app.splash_choice(Choice::Unwatched);
        assert_eq!(app.splash.stage, Stage::Shown);
        assert_eq!(app.splash.mode, Mode::ReadyToWatch);
        let (tiles, _, heading) = labels(app);
        assert_eq!(heading, "Ready to watch");
        assert!(tiles.contains(&"Alpha #3".to_owned()), "{tiles:?}");
        app.splash_choice(Choice::Desktop);
        assert_eq!(app.splash.stage, Stage::Idle);

        // A windowed player that closes gives no splash.
        app.media_changed(&[alpha(2)], now);
        app.splash_step(Some(false), now);
        app.splash_step(None, end);
        assert_eq!(app.splash.stage, Stage::Idle);
    }

    // [unit->REQ-SPLASH-NYAA]
    #[test]
    fn the_splash_offers_the_next_episode_from_nyaa() {
        use std::ffi::OsString;
        use std::path::Path;
        type Launched = Arc<Mutex<Vec<Vec<OsString>>>>;

        let (dir, _, mut harness) = editable(Page::List);
        let app = harness.state_mut();
        // Episode 3 is watched, and the library has no episode 4.
        Arc::make_mut(&mut app.data)
            .entries
            .get_mut(&1)
            .unwrap()
            .watched_episodes = 3;
        let rss = r#"<rss><channel>
            <item><title>[SubsPlease] Alpha - 01-03 (1080p) [Batch]</title><link>https://nyaa.si/download/1.torrent</link></item>
            <item><title>[SubsPlease] Alpha - 04 (1080p) [ABCD1234].mkv</title><link>https://nyaa.si/download/2.torrent</link></item>
        </channel></rss>"#;
        let fetch = move |url: &str| match url.ends_with(".torrent") {
            true => Ok(b"d4:infoe".to_vec()),
            false => Ok(rss.as_bytes().to_vec()),
        };
        let launched = Launched::default();
        let log = launched.clone();
        let launch = move |_: &Path, arguments: &[OsString]| {
            log.lock().unwrap().push(arguments.to_vec());
            Ok(())
        };
        let settings = taiga_core::feed::Settings {
            application: "qbittorrent.exe".into(),
            ..Default::default()
        };
        app.torrents = Some(crate::torrents::TorrentsPage::new(
            settings,
            Default::default(),
            &dir.path().join("feed"),
            Arc::new(fetch),
            Arc::new(launch),
        ));
        let now = 1_000_000;
        app.media_changed(&[alpha(3)], now);
        app.splash_step(Some(true), now);
        app.media_changed(&[], now + MIN_SECONDS);
        app.splash_step(None, now + MIN_SECONDS);
        assert_eq!(app.splash.mode, Mode::NextMissing(3));

        let wait = |harness: &mut egui_kittest::Harness<'static, crate::app::App>| {
            for _ in 0..200 {
                harness.run_steps(2);
                if !harness.state().torrents.as_ref().unwrap().busy() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("the Torrents page stays busy");
        };
        wait(&mut harness);
        let choice = {
            let view = harness.state().splash.view.lock().unwrap();
            let labels: Vec<&str> = view.tiles.iter().map(|t| t.label.as_str()).collect();
            assert_eq!(
                labels,
                [
                    "⏪ Replay episode 3",
                    "Episode 4 is on Nyaa: Download",
                    "➡ All unwatched anime"
                ]
            );
            assert_eq!(view.focus, 1);
            view.tiles[1].choice.clone()
        };
        harness.state_mut().splash_choice(choice);
        assert_eq!(harness.state().splash.stage, Stage::Idle);
        wait(&mut harness);
        let launched = launched.lock().unwrap();
        assert_eq!(launched.len(), 1);
        assert!(launched[0][1].to_string_lossy().ends_with(".torrent"));
    }

    fn tile(label: &str, choice: Choice) -> Tile {
        Tile {
            label: label.into(),
            poster: None,
            choice,
            caption: Default::default(),
        }
    }

    // [unit->REQ-SPLASH-UI]
    #[test]
    fn the_keyboard_and_the_mouse_choose_a_part() {
        let view = View {
            heading: "Up next".into(),
            tiles: vec![
                tile("⏪ Replay episode 2", Choice::Desktop),
                tile("Episode 3", Choice::Unwatched),
            ],
            focus: 1,
            shown: Some(Instant::now()),
            reduce_motion: true,
            ..Default::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 720.0))
            // The system fonts, as eframe has them in the application. They have the icons.
            .with_context_setup(|ctx| {
                let fonts = egui_system_font_provider::SystemFontProvider::new();
                ctx.add_font_provider(Arc::new(fonts));
            })
            .build_ui_state(|ui, view: &mut View| show(ui, view), view);
        harness.run();
        // Input works during the cascade. Enter starts the part with the focus.
        harness.key_press(Key::Enter);
        harness.run();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Unwatched)
        ));
        harness.key_press(Key::ArrowLeft);
        harness.key_press(Key::Enter);
        harness.run();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Desktop)
        ));
        // Up goes to "Return to desktop", and Down goes back; Esc is "Return to desktop".
        harness.key_press(Key::ArrowUp);
        harness.run();
        assert_eq!(harness.state().focus, 2);
        harness.key_press(Key::ArrowDown);
        harness.run();
        assert_eq!(harness.state().focus, 0);
        harness.key_press(Key::Escape);
        harness.run();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Desktop)
        ));
        // The mouse.
        harness.get_by_label("Episode 3").click();
        harness.run();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Unwatched)
        ));
        harness.get_by_label("Return to desktop").click();
        harness.run();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Desktop)
        ));
    }

    /// Draws the splash with the real data into the folder `TAIGA_SHOTS`, at the end of the
    /// cascade. Run it by hand: `cargo test -p taiga-gui splash_screenshots -- --ignored`
    #[test]
    #[ignore = "needs the data of an installed Taiga v1"]
    fn splash_screenshots() {
        let out = std::path::PathBuf::from(std::env::var_os("TAIGA_SHOTS").expect("TAIGA_SHOTS"));
        let data = taiga_core::v1::load(&taiga_core::v1::default_dir().unwrap()).unwrap();
        let recognizer = taiga_core::recognition::Recognizer::new(&data);
        let root = folders::scan(&data.library_folders[0], &recognizer).unwrap();
        let mut app = App::new(Ok(data), Box::new(|_| Ok(())));
        app.roots = vec![root];
        let ready = view(&app, Mode::ReadyToWatch, None);
        let mut up_next = ready.clone();
        up_next.heading = "Up next".into();
        up_next.focus = 1;
        up_next.tiles = vec![
            tile("⏪ Replay episode 2", Choice::Desktop),
            Tile {
                label: "Episode 3".into(),
                ..ready.tiles[0].clone()
            },
            tile("➡ All unwatched anime", Choice::Unwatched),
        ];
        let playing = View {
            now_playing: Some("Frieren: Beyond Journey's End #12".into()),
            ..Default::default()
        };
        let shots = [
            ("splash-ready", ready),
            ("splash-up-next", up_next),
            ("splash-now-playing", playing),
        ];
        for (name, mut view) in shots {
            if view.now_playing.is_none() {
                view.shown = Instant::now().checked_sub(Duration::from_secs(5));
            }
            let mut harness = egui_kittest::Harness::builder()
                .with_size(vec2(1600.0, 900.0))
                .wgpu()
                .with_context_setup(|ctx| {
                    let fonts = egui_system_font_provider::SystemFontProvider::new();
                    ctx.add_font_provider(Arc::new(fonts));
                    egui_extras::install_image_loaders(ctx);
                })
                .build_ui_state(|ui, view: &mut View| show(ui, view), view);
            for _ in 0..40 {
                harness.step();
                std::thread::sleep(Duration::from_millis(50));
            }
            let image = harness.render().unwrap();
            image.save(out.join(format!("{name}.png"))).unwrap();
        }
    }

    // [unit->REQ-SPLASH-FINISHED]
    #[test]
    fn finished_saves_the_score_and_the_notes_after_5_seconds() {
        let view = View {
            heading: "Finished: Alpha".into(),
            finished: Some(Finished {
                anime_id: 1,
                score: 70,
                notes: String::new(),
                rating: Rating::AniList100,
                saving: None,
            }),
            shown: Some(Instant::now()),
            reduce_motion: true,
            ..Default::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 720.0))
            .with_context_setup(|ctx| {
                let fonts = egui_system_font_provider::SystemFontProvider::new();
                ctx.add_font_provider(Arc::new(fonts));
            })
            .build_ui_state(|ui, view: &mut View| show(ui, view), view);
        harness.run();
        let saving = |h: &egui_kittest::Harness<View>| h.state().finished.as_ref().unwrap().saving;
        // "Save" starts the count, and "Undo" stops it. Nothing is saved.
        harness.get_by_label("Save").click();
        // The count repaints all the time.
        harness.run_steps(2);
        assert!(saving(&harness).is_some());
        harness.get_by_label("Undo").click();
        harness.run_steps(2);
        assert!(saving(&harness).is_none());
        assert!(harness.state().choice.is_none());
        // At the end of the count, the splash saves.
        let form = harness.state_mut().finished.as_mut().unwrap();
        form.notes = "Good".into();
        form.saving = Instant::now().checked_sub(Duration::from_secs_f32(CONFIRM));
        harness.step();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Save { anime_id: 1, score: 70, ref notes, desktop: false }) if notes == "Good"
        ));
        // Esc during the count saves at once and closes the splash.
        harness.state_mut().finished.as_mut().unwrap().saving = Some(Instant::now());
        harness.key_press(Key::Escape);
        harness.step();
        assert!(matches!(
            harness.state_mut().choice.take(),
            Some(Choice::Save { desktop: true, .. })
        ));

        // The application saves the entry, and the splash changes to "Ready to watch".
        let (_dir, _, mut harness) = editable(Page::List);
        let app = harness.state_mut();
        app.splash.stage = Stage::Shown;
        app.splash.mode = Mode::Finished;
        app.splash_choice(Choice::Save {
            anime_id: 1,
            score: 85,
            notes: "Good".into(),
            desktop: false,
        });
        let entry = &app.data.entries[&1];
        assert_eq!((entry.score, entry.notes.as_str()), (85, "Good"));
        assert_eq!(
            (app.splash.stage, app.splash.mode),
            (Stage::Shown, Mode::ReadyToWatch)
        );
    }

    // [unit->REQ-SPLASH-UI]
    #[test]
    fn the_motion_is_damped_and_short() {
        let (rise, opacity) = motion(0.0);
        assert_eq!((rise, opacity), (RISE, 0.0));
        let (rise, opacity) = motion(MOTION);
        assert!(rise < 0.5 && opacity == 1.0);
        // No overshoot: the part only moves up.
        let mut last = RISE;
        for step in 1..=60 {
            let (rise, _) = motion(step as f32 / 100.0);
            assert!((0.0..=last).contains(&rise));
            last = rise;
        }
        // The full cascade takes less than about 2.5 seconds at half the speed.
        const { assert!(FADE_OUT + BLACK + (0.35 + MOTION) / SPEED < 2.9) };
    }
}

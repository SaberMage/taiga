//! The icon in the system tray. Source: upstream v1 `ui/dlg/dlg_main.cpp` and the "Tray" menu of
//! `res/menu.xml`.

use std::sync::mpsc::{Receiver, channel};

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// What the user asks with the icon.
pub enum Command {
    Show,
    Exit,
}

pub struct Tray {
    icon: TrayIcon,
    commands: Receiver<Command>,
    tooltip: String,
}

/// The pixels of the application icon: RGBA, width, height.
pub fn pixels() -> Result<(Vec<u8>, u32, u32), String> {
    let image = image::load_from_memory(include_bytes!("../assets/taiga.ico"))
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Ok((image.into_raw(), width, height))
}

impl Tray {
    // [impl->REQ-TRAY]
    /// Shows the icon. The thread of the event loop must call this.
    pub fn new(ctx: &egui::Context) -> Result<Self, String> {
        let error = |e: &dyn std::fmt::Display| format!("Cannot show the tray icon: {e}");
        let open = MenuItem::new("Open Taiga", true, None);
        let exit = MenuItem::new("Exit", true, None);
        let menu = Menu::with_items(&[&open, &PredefinedMenuItem::separator(), &exit])
            .map_err(|e| error(&e))?;

        let (sender, commands) = channel();
        let (menu_sender, menu_ctx) = (sender.clone(), ctx.clone());
        let exit_id = exit.id().clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            let command = if event.id == exit_id {
                Command::Exit
            } else {
                Command::Show
            };
            let _ = menu_sender.send(command);
            menu_ctx.request_repaint();
        })));
        let ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = sender.send(Command::Show);
                ctx.request_repaint();
            }
        }));

        let (rgba, width, height) = pixels()?;
        let icon = TrayIconBuilder::new()
            .with_icon(Icon::from_rgba(rgba, width, height).map_err(|e| error(&e))?)
            .with_tooltip("Taiga")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| error(&e))?;
        Ok(Self {
            icon,
            commands,
            tooltip: "Taiga".into(),
        })
    }

    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }

    pub fn set_tooltip(&mut self, text: String) {
        if text != self.tooltip {
            let _ = self.icon.set_tooltip(Some(&text));
            self.tooltip = text;
        }
    }
}

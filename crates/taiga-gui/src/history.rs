//! The History page: the watched episodes, the newest first, and the queue of changes.
//! Source: upstream v1 `ui/dlg/dlg_history.cpp`.

use chrono::{Local, TimeZone};
use egui::{Sense, Ui};
use egui_extras::{Column as Width, TableBuilder};

use crate::app::App;
use crate::views;

/// A history item on the page. `own` is the index in `Data::history`. A v1 item has none.
struct Row {
    anime_id: i32,
    episode: i32,
    time: i64,
    own: Option<usize>,
}

// [impl->REQ-HISTORY-PAGE]
pub fn page(app: &mut App, ui: &mut Ui) {
    let data = app.data.clone();
    let v1 = data.v1_history.iter().map(|w| (w, None));
    let own = data.history.iter().enumerate().map(|(i, w)| (w, Some(i)));
    let mut rows: Vec<Row> = v1
        .chain(own)
        .map(|(w, own)| Row {
            anime_id: w.anime_id,
            episode: w.episode,
            time: w.time,
            own,
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.time));

    if !data.changes.is_empty() {
        ui.strong(format!("Queue ({})", data.changes.len()));
        for (id, change) in &data.changes {
            let what = crate::dialogs::describe(change, data.entries.get(id));
            ui.label(format!("{}: {what}", app.title_of(*id)));
        }
        ui.separator();
    }
    if rows.is_empty() {
        return views::empty(ui, "The episodes that you watch show here.");
    }
    ui.strong("Watched episodes");
    let mut remove = None;
    TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Width::initial(150.0))
        .column(Width::remainder().at_least(200.0).clip(true))
        .column(Width::initial(80.0))
        .column(Width::initial(80.0))
        .header(24.0, |mut header| {
            for name in ["Time", "Anime", "Episode", ""] {
                header.col(|ui| {
                    ui.strong(name);
                });
            }
        })
        .body(|body| {
            body.rows(24.0, rows.len(), |mut row| {
                let item = &rows[row.index()];
                let time = Local.timestamp_opt(item.time, 0).single();
                row.col(|ui| {
                    let text = time.map(|t| t.format("%Y-%m-%d %H:%M").to_string());
                    ui.label(text.unwrap_or_default());
                });
                row.col(|ui| {
                    ui.label(app.title_of(item.anime_id));
                });
                row.col(|ui| {
                    ui.label(item.episode.to_string());
                });
                row.col(|ui| {
                    // A v1 item cannot change: the application never writes the v1 folder.
                    if let Some(i) = item.own
                        && ui.small_button("Remove").clicked()
                    {
                        remove = Some(i);
                    }
                });
            });
        });
    if let Some(i) = remove {
        app.commit(|data| data.history.remove(i));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::kittest::Queryable;
    use taiga_core::{ListEntry, Watched};

    use crate::app::Page;
    use crate::views::tests::editable;

    // [unit->REQ-HISTORY-PAGE] [unit->REQ-HISTORY-OWN]
    #[test]
    fn shows_the_history_newest_first_and_removes_an_own_item() {
        let (_dir, _, mut harness) = editable(Page::History);
        harness.get_by_label("The episodes that you watch show here.");
        let app = harness.state_mut();
        let data = Arc::make_mut(&mut app.data);
        data.v1_history = vec![Watched {
            anime_id: 2,
            episode: 1,
            time: 100,
        }];
        let entry = ListEntry {
            watched_episodes: 3,
            ..data.entries[&1].clone()
        };
        assert!(app.save_entry(entry));
        harness.run();
        assert_eq!(harness.state().data.history.len(), 1);
        harness.get_by_label("Queue (1)");
        // The own item is newer, so its "Remove" is the only one.
        assert_eq!(harness.get_all_by_label("Remove").count(), 1);
        harness.get_by_label("Beta");
        harness.get_by_label("Remove").click();
        harness.run();
        assert!(harness.state().data.history.is_empty());
        assert!(harness.query_by_label("Remove").is_none());
    }
}

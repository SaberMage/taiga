//! The Statistics page. Source: upstream v1 `ui/dlg/dlg_stats.cpp`.

use egui::{Grid, ProgressBar, Ui};
use taiga_core::stats::{self, duration_text};

use crate::app::App;

// [impl->REQ-STATS]
pub fn page(app: &App, ui: &mut Ui) {
    let stats = stats::calculate(&app.data, app.today);
    ui.heading("Anime list");
    Grid::new("stats").num_columns(2).show(ui, |ui| {
        let rows = [
            ("Anime", stats.anime.to_string()),
            ("Episodes", stats.episodes.to_string()),
            ("Time spent watching", duration_text(stats.spent_watching)),
            ("Time to complete", duration_text(stats.planned)),
            ("Mean score", format!("{:.2}", stats.mean_score / 10.0)),
            (
                "Score deviation",
                format!("{:.2}", stats.score_deviation / 10.0),
            ),
        ];
        for (name, value) in rows {
            ui.label(name);
            ui.label(value);
            ui.end_row();
        }
    });
    ui.add_space(12.0);
    ui.heading("Score distribution");
    let most = stats.scores.iter().copied().max().unwrap_or(0).max(1);
    Grid::new("scores").num_columns(2).show(ui, |ui| {
        for (i, &count) in stats
            .scores
            .iter()
            .enumerate()
            .rev()
            .filter(|(i, _)| *i > 0)
        {
            ui.label(format!("{i}"));
            let bar = ProgressBar::new(count as f32 / most as f32)
                .desired_width(300.0)
                .text(count.to_string());
            ui.add(bar);
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;

    use crate::app::Page;
    use crate::views::tests::harness;

    // [unit->REQ-STATS]
    #[test]
    fn shows_the_statistics() {
        let (_dir, _, harness) = harness(Page::Stats);
        // Alpha: 2 episodes, score 70. Beta: 0 episodes, score 90.
        harness.get_by_label("Time spent watching");
        harness.get_by_label("48 minutes");
        harness.get_by_label("8.00");
    }
}

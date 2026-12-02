use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use smoke_sim::Diagnostics;

use crate::pacing::{HISTORY_LEN, Pacing};
use crate::theme::{ACCENT, BORDER, VALUE};

pub(crate) fn show(
    ui: &mut Ui,
    pacing: &Pacing,
    diagnostics: Option<Diagnostics>,
    present_label: &str,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 62.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5, Color32::from_rgba_unmultiplied(255, 255, 255, 10));
    painter.rect_stroke(rect, 5, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);

    let plot = Rect::from_min_max(rect.min + vec2(8.0, 6.0), rect.max - vec2(8.0, 20.0));
    let ref_y = plot.bottom() - (16.67 / 33.33) * plot.height();
    painter.hline(
        plot.x_range(),
        ref_y,
        Stroke::new(1.0, Color32::from_white_alpha(20)),
    );

    let mut prev_raw = None;
    let mut prev_shown = None;
    let denom = (HISTORY_LEN.saturating_sub(1)).max(1) as f32;
    for (index, sample) in pacing.samples().enumerate() {
        let x = plot.left() + (index as f32 / denom) * plot.width();
        let map_y = |ms: f32| plot.bottom() - (ms.clamp(0.0, 33.33) / 33.33) * plot.height();
        let raw_pt = pos2(x, map_y(sample.raw_ms));
        let shown_pt = pos2(x, map_y(sample.shown_ms));
        if let Some(prev) = prev_raw {
            painter.line_segment([prev, raw_pt], Stroke::new(1.0, Color32::from_white_alpha(58)));
        }
        if let Some(prev) = prev_shown {
            painter.line_segment([prev, shown_pt], Stroke::new(1.3, ACCENT));
        }
        prev_raw = Some(raw_pt);
        prev_shown = Some(shown_pt);
    }

    painter.text(
        pos2(rect.left() + 8.0, rect.bottom() - 9.0),
        Align2::LEFT_CENTER,
        summary_line(pacing, diagnostics, present_label),
        FontId::proportional(10.5),
        VALUE,
    );
    ui.add_space(8.0);
}

fn summary_line(pacing: &Pacing, diagnostics: Option<Diagnostics>, present_label: &str) -> String {
    let Some(diag) = diagnostics else {
        return format!("{present_label}  {} steps/s", pacing.steps_per_second());
    };
    if diag.depth[0] > 0 {
        format!(
            "{present_label}  {} steps/s  {}×{}×{}  dye {}×{}×{}",
            pacing.steps_per_second(),
            diag.flow[0],
            diag.flow[1],
            diag.depth[0],
            diag.dye[0],
            diag.dye[1],
            diag.depth[1],
        )
    } else {
        format!(
            "{present_label}  {} steps/s  flow {}×{}  dye {}×{}",
            pacing.steps_per_second(),
            diag.flow[0],
            diag.flow[1],
            diag.dye[0],
            diag.dye[1],
        )
    }
}

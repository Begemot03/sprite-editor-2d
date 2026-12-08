use super::*;
use egui::{vec2, Rect, Sense, Stroke, StrokeKind, Ui};

pub fn tool_button(
    ui: &mut Ui,
    tool: Tool,
    selected: bool,
    label: &str,
    tip: &str,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(38., 31.), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    let v = ui.style().interact_selectable(&response, selected);
    let p = ui.painter();
    p.rect_filled(r, 4., v.weak_bg_fill);
    if selected {
        p.rect_stroke(r, 4., Stroke::new(1.0_f32, ACCENT), StrokeKind::Inside);
    }
    let color = if selected {
        Color32::WHITE
    } else {
        v.fg_stroke.color
    };
    let pen = Stroke::new(1.45_f32, color);
    let at = |x: f32, y: f32| r.center() + vec2(x, y);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            pen,
        ))
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w, h));
    match tool {
        Tool::Pencil => {
            line(&[
                (-7., 7.),
                (-5., 1.),
                (3., -7.),
                (7., -3.),
                (-1., 5.),
                (-7., 7.),
            ]);
            line(&[(1., -5.), (5., -1.)]);
        }
        Tool::Eraser => {
            line(&[
                (-7., 2.),
                (2., -7.),
                (8., -1.),
                (0., 7.),
                (-2., 7.),
                (-7., 2.),
            ]);
            line(&[(-4., -1.), (2., 5.)]);
        }
        Tool::Fill => {
            line(&[(-7., 0.), (-1., -6.), (6., 1.), (0., 7.), (-7., 0.)]);
            line(&[(-3., -8.), (1., -4.)]);
            p.circle_filled(at(7., 5.), 1.7, color);
        }
        Tool::Pick => {
            line(&[
                (-7., 7.),
                (-6., 3.),
                (3., -6.),
                (6., -3.),
                (-3., 6.),
                (-7., 7.),
            ]);
            line(&[(1., -6.), (6., -1.)]);
        }
        Tool::Line => {
            line(&[(-6., 6.), (6., -6.)]);
            for n in [-6., 6.] {
                p.rect_filled(rect(n - 1.5, -n - 1.5, 3., 3.), 0., color);
            }
        }
        Tool::Rectangle => {
            p.rect_stroke(rect(-8., -6., 16., 12.), 1., pen, StrokeKind::Inside);
        }
        Tool::Ellipse => {
            p.add(egui::epaint::EllipseShape::stroke(
                r.center(),
                vec2(8., 6.),
                pen,
            ));
        }
        Tool::Gradient => {
            for i in 0..6 {
                p.rect_filled(
                    rect(-8. + 3. * i as f32, -6., 3., 12.),
                    0.,
                    color.gamma_multiply((i + 1) as f32 / 6.),
                );
            }
        }
        Tool::Select => {
            for x in [-7., 7.] {
                for y in [-6., 6.] {
                    line(&[(x * 0.45, y), (x, y), (x, y * 0.35)]);
                }
            }
        }
        Tool::Wand => {
            line(&[(-7., 7.), (3., -3.)]);
            line(&[(-3., 3.), (-1., 5.)]);
            line(&[(4., -8.), (4., -5.)]);
            line(&[(6., -3.), (9., -3.)]);
            line(&[(-1., -7.), (1., -5.)]);
        }
        Tool::Move => {
            for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                line(&[(0., 0.), (8. * x, 8. * y)]);
                line(&[
                    (5. * x - 3. * y, 5. * y + 3. * x),
                    (8. * x, 8. * y),
                    (5. * x + 3. * y, 5. * y - 3. * x),
                ]);
            }
        }
        Tool::Replace => {
            line(&[(-7., -4.), (6., -4.), (3., -7.)]);
            line(&[(7., 4.), (-6., 4.), (-3., 7.)]);
        }
        Tool::Dither => {
            for y in 0..4 {
                for x in 0..4 {
                    if (x + y) % 2 == 0 {
                        p.rect_filled(
                            rect(-8. + x as f32 * 4., -8. + y as f32 * 4., 4., 4.),
                            0.,
                            color,
                        );
                    }
                }
            }
        }
        Tool::Shade => {
            p.circle_stroke(r.center(), 7., pen);
            for x in 0..6 {
                let h = (36. - (x * x) as f32).sqrt();
                p.vline(at(x as f32, 0.).x, at(0., -h).y..=at(0., h).y, pen);
            }
        }
    }
    response.on_hover_text(format!("{label}\n{tip}"))
}

//! Toolbar outlines on a 20-unit grid. Buttons own colour and hit testing.
use super::{IconName, ui};
use gpui::{
    AnyElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, StrokeOptions, canvas,
    point, prelude::*, px,
};

fn p(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn line(path: &mut PathBuilder, points: &[(f32, f32)]) {
    path.move_to(p(points[0].0, points[0].1));
    for &(x, y) in &points[1..] {
        path.line_to(p(x, y));
    }
}

fn circle(path: &mut PathBuilder, x: f32, y: f32, r: f32) {
    path.move_to(p(x + r, y));
    path.arc_to(p(r, r), px(0.), false, true, p(x - r, y));
    path.arc_to(p(r, r), px(0.), false, true, p(x + r, y));
    path.close();
}

fn frame(path: &mut PathBuilder, top: f32, bottom: f32) {
    path.move_to(p(4., top));
    path.line_to(p(16., top));
    path.curve_to(p(18., top + 2.), p(18., top));
    path.line_to(p(18., bottom - 2.));
    path.curve_to(p(16., bottom), p(18., bottom));
    path.line_to(p(4., bottom));
    path.curve_to(p(2., bottom - 2.), p(2., bottom));
    path.line_to(p(2., top + 2.));
    path.curve_to(p(4., top), p(2., top));
    path.close();
}

pub(super) fn thin(name: IconName) -> AnyElement {
    use IconName::*;
    let mut path = PathBuilder::stroke(px(1.));
    match name {
        Pencil => {
            line(
                &mut path,
                &[
                    (3., 17.),
                    (4., 13.),
                    (14., 3.),
                    (17., 6.),
                    (7., 16.),
                    (3., 17.),
                ],
            );
            line(&mut path, &[(12., 5.), (15., 8.)]);
        }
        Trash => {
            line(&mut path, &[(3., 5.), (17., 5.)]);
            line(&mut path, &[(7., 5.), (7., 2.5), (13., 2.5), (13., 5.)]);
            line(&mut path, &[(5., 5.), (6., 17.), (14., 17.), (15., 5.)]);
            for x in [8.5, 11.5] {
                line(&mut path, &[(x, 8.), (x, 14.)]);
            }
        }
        CircleCheck => {
            circle(&mut path, 10., 10., 7.5);
            line(&mut path, &[(6.5, 10.), (9., 12.5), (13.5, 8.)]);
        }
        CalendarMinus => {
            frame(&mut path, 4., 17.);
            for x in [6., 14.] {
                line(&mut path, &[(x, 2.), (x, 6.)]);
            }
            line(&mut path, &[(7., 11.), (13., 11.)]);
        }
        Search => {
            circle(&mut path, 8.5, 8.5, 6.);
            line(&mut path, &[(13., 13.), (18., 18.)]);
        }
        ChevronLeft => line(&mut path, &[(12.5, 4.), (6.5, 10.), (12.5, 16.)]),
        ChevronRight => line(&mut path, &[(7.5, 4.), (13.5, 10.), (7.5, 16.)]),
        ChevronDown => line(&mut path, &[(4., 7.5), (10., 13.5), (16., 7.5)]),
        ChevronUp => line(&mut path, &[(4., 12.5), (10., 6.5), (16., 12.5)]),
        ArrowLeft | ArrowRight => {
            line(&mut path, &[(2., 10.), (18., 10.)]);
            line(&mut path, &[(12., 4.), (18., 10.), (12., 16.)]);
            if name == ArrowLeft {
                path.rotate(180.);
                path.translate(p(20., 20.));
            }
        }
        Plus | Minus => {
            line(&mut path, &[(3., 10.), (17., 10.)]);
            if name == Plus {
                line(&mut path, &[(10., 3.), (10., 17.)]);
            }
        }
        X => {
            line(&mut path, &[(4., 4.), (16., 16.)]);
            line(&mut path, &[(4., 16.), (16., 4.)]);
        }
        PanelLeft | PanelRight | Columns3 | Rows3 => {
            frame(&mut path, 3., 17.);
            if name == Rows3 {
                for y in [7.7, 12.3] {
                    line(&mut path, &[(2., y), (18., y)]);
                }
            } else {
                if name != PanelRight {
                    line(&mut path, &[(7.3, 3.), (7.3, 17.)]);
                }
                if name != PanelLeft {
                    line(&mut path, &[(12.7, 3.), (12.7, 17.)]);
                }
            }
        }
        CalendarDays => {
            frame(&mut path, 4., 18.);
            line(&mut path, &[(2., 8.), (18., 8.)]);
            for x in [6., 14.] {
                line(&mut path, &[(x, 2.), (x, 5.5)]);
            }
        }
        Tag | Tags => {
            line(
                &mut path,
                &[
                    (3., 2.),
                    (10., 2.),
                    (18., 10.),
                    (10., 18.),
                    (2., 10.),
                    (2., 3.),
                ],
            );
            path.curve_to(p(3., 2.), p(2., 2.));
            path.close();
            circle(&mut path, 6.5, 6.5, 1.25);
        }
        Settings => {
            // Eight teeth, with a short flat tip and a recessed valley.
            for tooth in 0..8 {
                for (offset, radius) in [(-14., 7.), (-8., 9.), (8., 9.), (14., 7.)] {
                    let angle = (tooth as f32 * 45. + offset).to_radians();
                    let vertex = p(10. + radius * angle.cos(), 10. + radius * angle.sin());
                    if tooth == 0 && offset == -14. {
                        path.move_to(vertex);
                    } else {
                        path.line_to(vertex);
                    }
                }
            }
            path.close();
            circle(&mut path, 10., 10., 3.);
        }
        Undo2 => {
            line(&mut path, &[(7., 2.5), (2., 7.5), (7., 12.5)]);
            line(&mut path, &[(2., 7.5), (13., 7.5)]);
            path.cubic_bezier_to(p(13., 17.), p(19.5, 7.5), p(19.5, 17.));
            path.line_to(p(8., 17.));
        }
        _ => return super::icon(name).into_any_element(),
    }
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let scale = f32::from(bounds.size.width) / 20.;
            path.scale(scale);
            path.translate(bounds.origin);
            path.style = PathStyle::Stroke(StrokeOptions {
                line_width: (1.4 * scale).max(1.),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            });
            if let Ok(outline) = path.build() {
                window.paint_path(outline, window.text_style().color);
            }
        },
    )
    .size(ui(17.))
    .flex_shrink_0()
    .into_any_element()
}

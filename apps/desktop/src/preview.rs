use super::*;

const HEADER: f32 = 32.;
const AXIS: f32 = 54.;
const ROW: f32 = 64.;
const HEIGHT: f32 = ROW * 7.;
const START: i32 = 9 * 60;

impl Planner {
    pub(super) fn week_sample(&self, width: f32) -> Div {
        let tracks = self.prefs.tracks;
        let hour = self.time_scale() * if tracks { 116. } else { 72. };
        let gap = if tracks { 8. } else { 7. };
        let body = (width - AXIS).max(0.);
        let days = if tracks {
            WD.len()
        } else {
            ((body / 132.) as usize).clamp(1, WD.len())
        };
        let lane = if tracks { ROW } else { body / days as f32 };
        let extent = if tracks { body } else { HEIGHT };
        let point = |day: f32, elapsed: f32| {
            let (x, y) = if tracks {
                (elapsed, day)
            } else {
                (day, elapsed)
            };
            div().absolute().left(ui(AXIS + x)).top(ui(HEADER + y))
        };

        let mut grid = div()
            .relative()
            .w_full()
            .h(ui(HEADER + HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(ui(theme::CONTROL))
            .bg(rgb(PANEL))
            .text_size(ui(12.))
            .text_color(rgb(MUTED));

        for (i, weekday) in WD.iter().take(days).enumerate() {
            let day = i as f32 * lane;
            let band = point(day, if tracks { -AXIS } else { -HEADER })
                .when(tracks, |v| v.w_full().h(ui(lane)).border_t_1())
                .when(!tracks, |v| v.h_full().w(ui(lane)).border_l_1())
                .border_color(rgb(LINE))
                .when(i == 0, |v| v.text_color(self.accent()))
                .child(
                    row()
                        .justify_center()
                        .when(tracks, |v| v.w(ui(AXIS)).h_full().flex_col().items_center())
                        .when(!tracks, |v| v.h(ui(HEADER)).gap(ui(6.)))
                        .relative()
                        .when(i == 0, |v| {
                            v.child(
                                div()
                                    .absolute()
                                    .inset(ui(3.))
                                    .rounded(ui(theme::CONTROL))
                                    .border_1()
                                    .border_color(self.accent().opacity(0.76)),
                            )
                        })
                        .child(*weekday)
                        .child(
                            div()
                                .text_size(ui(15.))
                                .font_weight(FontWeight::MEDIUM)
                                .child((8 + i).to_string()),
                        ),
                );
            grid = grid.child(band);
        }
        for i in 0..15 {
            let offset = i as f32 * hour;
            if offset >= extent {
                break;
            }
            grid = grid.child(
                point(0., offset)
                    .when(tracks, |v| v.h(ui(HEIGHT)).border_l_1())
                    .when(!tracks, |v| v.w(ui(body)).border_t_1())
                    .border_color(rgb(LINE)),
            );
            if extent - offset >= (if tracks { 46. } else { 20. }) {
                grid = grid.child(
                    point(if tracks { -24. } else { -47. }, offset + 4.)
                        .line_height(ui(16.))
                        .child(time(START + i * 60)),
                );
            }
        }

        let work = (tr("Work", "Работа"), 0x86baff);
        let home = (tr("Personal", "Личное"), 0xf6bc74);
        let study = (tr("Study", "Учёба"), 0xc49af5);
        let sport = (tr("Health", "Здоровье"), 0x65dcb0);
        let examples = [
            (0, 0, 120, tr("Project", "Проект"), work),
            (0, 120, 120, tr("Course", "Курс"), study),
            (1, 30, 120, tr("Meeting", "Встреча"), work),
            (1, 210, 120, tr("Walk", "Прогулка"), sport),
            (2, 0, 150, tr("Design", "Дизайн"), work),
            (2, 150, 120, tr("Lunch", "Обед"), home),
            (3, 60, 120, tr("English", "Языки"), study),
            (4, 0, 120, tr("Review", "Итоги"), work),
            (4, 180, 120, tr("Gym", "Спорт"), sport),
            (5, 30, 150, tr("Museum", "Музей"), home),
            (6, 0, 120, tr("Yoga", "Йога"), sport),
            (6, 120, 120, tr("Reading", "Чтение"), study),
        ];
        for (day, start, minutes, title, (tag, tint)) in examples {
            let offset = start as f32 * hour / 60.;
            if day >= days || extent - offset < 36. {
                continue;
            }
            let length = minutes as f32 * hour / 60.;
            let (w, h) = if tracks {
                (length, lane)
            } else {
                (lane, length)
            };
            let ink = Ink::new(Some(rgb(tint)));
            let interval = format!("{}–{}", time(START + start), time(START + start + minutes));
            let card = point(day as f32 * lane + gap / 2., offset + gap / 2.)
                .w(ui((w - gap).max(0.)))
                .h(ui(h - gap))
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(ui(theme::CONTROL))
                .when(self.prefs.tiles, |v| {
                    v.border_1().border_color(ink.edge).bg(ink.surface)
                })
                .when(tracks, |v| v.justify_center().px(ui(9.)))
                .when(!tracks, |v| v.pt(ui(7.)).pl(ui(17.)).pr(ui(5.)))
                .child(
                    div()
                        .absolute()
                        .bg(ink.mark)
                        .when(tracks, |v| v.top_0().left(ui(5.)).right(ui(5.)).h(px(1.)))
                        .when(!tracks, |v| {
                            v.left(ui(8.)).top(ui(6.)).bottom(ui(6.)).w(px(1.))
                        }),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(ui(14.))
                        .line_height(ui(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT))
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .line_height(ui(16.))
                        .text_color(ink.secondary)
                        .child(if tracks && w > 182. {
                            format!("{interval} · {tag}")
                        } else {
                            interval
                        }),
                )
                .when(!tracks && h > 82., |v| {
                    v.child(
                        div()
                            .truncate()
                            .line_height(ui(16.))
                            .text_color(ink.mark)
                            .child(tag),
                    )
                });
            grid = grid.child(card);
        }
        grid
    }
}

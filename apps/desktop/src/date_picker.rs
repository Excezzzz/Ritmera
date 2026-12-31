//! Shared date picker. Browsing changes only the visible month until a day is chosen.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Menu {
    Month,
    Year,
}

fn shift_years(start: i32, step: i32) -> i32 {
    (start + 12 * step).clamp(NaiveDate::MIN.year() + 1, NaiveDate::MAX.year() - 12)
}
fn valid_month(d: NaiveDate) -> bool {
    d > NaiveDate::MIN && d.checked_add_months(chrono::Months::new(1)).is_some()
}
fn month_step(d: NaiveDate, forward: bool) -> Option<NaiveDate> {
    let delta = chrono::Months::new(1);
    if forward {
        d.checked_add_months(delta)
    } else {
        d.checked_sub_months(delta)
    }
    .filter(|d| valid_month(*d))
}

impl Planner {
    pub(crate) fn date_picker(
        &self,
        first: i32,
        selected: i32,
        w: &mut Window,
        cx: &mut Context<Self>,
        browse: impl Fn(&mut Self, i32) + Copy + 'static,
        choose: impl Fn(&mut Self, i32, &mut Window, &mut Context<Self>) + Copy + 'static,
    ) -> Div {
        let month = date(first).with_day(1).unwrap();
        let year = month.year();
        let current = today();
        let accent = self.accent();
        let open = self.date_menu;
        let page = w.use_keyed_state("year-start", cx, |_, _| year - 5);
        let base = *page.read(cx);
        let last_wheel = w.use_keyed_state("year-wheel", cx, |_, _| None::<std::time::Instant>);
        let header = |id: &'static str, menu: Menu, label: String| {
            let active = open == Some(menu);
            let page = page.clone();
            button(id, label, false)
                .h(ui(32.))
                .px(ui(6.))
                .gap(ui(4.))
                .role(Role::Button)
                .tab_index(0)
                .aria_expanded(active)
                .text_size(ui(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { accent } else { rgb(TEXT) })
                .child(
                    icon(if active {
                        IconName::ChevronUp
                    } else {
                        IconName::ChevronDown
                    })
                    .size(ui(13.)),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.date_menu = (!active).then_some(menu);
                    page.update(cx, |start, _| *start = year - 5);
                    cx.notify()
                }))
        };
        let arrow = |forward: bool| {
            let (id, icon, label) = if forward {
                (
                    "next-month",
                    IconName::ChevronRight,
                    tr("Next month", "Следующий месяц"),
                )
            } else {
                (
                    "prev-month",
                    IconName::ChevronLeft,
                    tr("Previous month", "Предыдущий месяц"),
                )
            };
            let page = page.clone();
            let label = match open {
                Some(Menu::Year) if forward => tr("Later years", "Следующие годы"),
                Some(Menu::Year) => tr("Earlier years", "Предыдущие годы"),
                Some(Menu::Month) if forward => tr("Next year", "Следующий год"),
                Some(Menu::Month) => tr("Previous year", "Предыдущий год"),
                None => label,
            };
            icon_button(id, icon, false)
                .size(ui(31.))
                .aria_label(label)
                .on_click(cx.listener(move |s, _, _, cx| {
                    let step = if forward { 1 } else { -1 };
                    match open {
                        Some(Menu::Year) => {
                            page.update(cx, |start, _| *start = shift_years(*start, step))
                        }
                        Some(Menu::Month) => {
                            if let Some(target) =
                                month.with_year(year + step).filter(|d| valid_month(*d))
                            {
                                browse(s, day_id(target));
                            }
                        }
                        None => {
                            if let Some(target) = month_step(month, forward) {
                                browse(s, day_id(target));
                            }
                        }
                    }
                    cx.notify()
                }))
        };
        let compact = self.editor.is_some();
        let today_button = || {
            button("pick-today", tr("Today", "Сегодня"), false)
                .tab_index(0)
                .role(Role::Button)
                .px(ui(6.))
                .h(ui(29.))
                .text_color(accent)
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.date_menu = None;
                    choose(s, current, w, cx);
                    cx.notify()
                }))
        };
        let top = row()
            .h(ui(36.))
            .flex_shrink_0()
            .child(header(
                "pick-month",
                Menu::Month,
                MONTHS[month.month0() as usize].into(),
            ))
            .child(header("pick-year", Menu::Year, year.to_string()))
            .child(space())
            .when(compact, |v| v.child(today_button()))
            .child(arrow(false))
            .child(arrow(true));
        let h = if compact { 30. } else { 36. };
        let days = col()
            .relative()
            .flex_shrink_0()
            .child(
                row()
                    .h(ui(30.))
                    .text_size(ui(12.))
                    .text_color(rgb(MUTED))
                    .children(
                        WD.iter()
                            .map(|name| div().flex_1().text_center().child(*name)),
                    ),
            )
            .children((0..6).map(|week| {
                row().h(ui(h)).children((0..7).map(|i| {
                    let day = monday(day_id(month)) + week * 7 + i;
                    let Some(d) = NaiveDate::from_epoch_days(day) else {
                        return div().flex_1().into_any_element();
                    };
                    let active = day == selected;
                    let now = day == current;
                    let tone = if now {
                        accent
                    } else if active {
                        rgb(TEXT)
                    } else if d.month() != month.month() {
                        rgb(0x757575)
                    } else {
                        rgb(0xdadada)
                    };
                    row()
                        .id(("pick-day", day as usize))
                        .flex_1()
                        .h_full()
                        .justify_center()
                        .role(Role::Button)
                        .tab_index(0)
                        .aria_label(format!("{} {}", short(day), d.year()))
                        .aria_selected(active)
                        .cursor_pointer()
                        .text_size(ui(14.))
                        .text_color(tone)
                        .rounded(ui(8.))
                        .hover(|v| v.bg(rgb(HOVER)))
                        .focus_visible(|v| v.bg(rgb(HOVER)))
                        .child(
                            row()
                                .relative()
                                .size(ui(h - 2.))
                                .justify_center()
                                .rounded(ui(8.))
                                .when(active, |v| {
                                    v.border_1().border_color(accent).bg(self.selection())
                                })
                                .when(active || now, |v| v.font_weight(FontWeight::SEMIBOLD))
                                .child(d.day().to_string())
                                .when(now, |v| {
                                    v.child(
                                        div()
                                            .absolute()
                                            .bottom(ui(2.))
                                            .size(ui(3.))
                                            .rounded_full()
                                            .bg(accent),
                                    )
                                }),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.date_menu = None;
                            choose(s, day, w, cx);
                            cx.notify()
                        }))
                        .into_any_element()
                }))
            }));
        let (body, key) = if let Some(menu) = open {
            let months = menu == Menu::Month;
            let grid = col()
                .h(ui(30. + 6. * h))
                .border_t_1()
                .border_color(rgb(LINE))
                .py(ui(5.))
                .children((0..6).map(|r| {
                    row().flex_1().gap(ui(6.)).children((0..2).map(|c| {
                        let index = r + c * 6;
                        let target = if months {
                            month.with_month0(index as u32)
                        } else {
                            month.with_year(base + index)
                        };
                        let active = target == Some(month);
                        let text = if months {
                            MONTHS[index as usize].to_owned()
                        } else {
                            (base + index).to_string()
                        };
                        row()
                            .id(("date-option", index as usize))
                            .flex_1()
                            .h(ui(h))
                            .px(ui(12.))
                            .role(Role::Button)
                            .tab_index(0)
                            .aria_selected(active)
                            .rounded(ui(8.))
                            .border_1()
                            .border_color(if active { accent } else { rgba(0) })
                            .text_color(if active { accent } else { rgb(TEXT) })
                            .text_size(ui(14.))
                            .cursor_pointer()
                            .hover(|v| v.bg(rgb(HOVER)))
                            .focus_visible(|v| v.border_color(rgb(TEXT)))
                            .child(text)
                            .when(active, |v| {
                                v.child(space()).child(icon(IconName::Check).size(ui(14.)))
                            })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if let Some(target) = target.filter(|d| valid_month(*d)) {
                                    browse(s, day_id(target));
                                    s.date_menu = None;
                                    cx.notify()
                                }
                            }))
                    }))
                }));
            let grid = grid.when(!months, |v| {
                v.on_scroll(cx.listener(move |_, e: &ScrollEvent, _, cx| {
                    let delta = e.delta.pixel_delta(px(32.)).y;
                    let now = std::time::Instant::now();
                    let ready = last_wheel
                        .read(cx)
                        .is_none_or(|last| now.duration_since(last) > Duration::from_millis(180));
                    if e.delta.precise() {
                        last_wheel.update(cx, |v, _| *v = Some(now));
                    }
                    if delta.abs() >= px(1.) && (!e.delta.precise() || ready) {
                        page.update(cx, |start, _| {
                            *start = shift_years(*start, if delta < px(0.) { 1 } else { -1 })
                        });
                        cx.notify()
                    }
                    cx.stop_propagation();
                }))
            });
            (
                grid,
                if months {
                    format!("pick-months-{year}")
                } else {
                    format!("pick-years-{base}")
                },
            )
        } else {
            (days, format!("pick-days-{month}"))
        };
        let body = if self.prefs.motion && !cx.reduce_motion() {
            body.with_animation(
                SharedString::from(key),
                Animation::new(Duration::from_millis(145)).with_easing(|t| 1. - (1. - t).powi(3)),
                |v, t| {
                    v.opacity(0.08 + 0.92 * t)
                        .relative()
                        .top(ui(-4. * (1. - t)))
                },
            )
            .into_any_element()
        } else {
            body.into_any_element()
        };
        col()
            .flex_shrink_0()
            .gap(ui(4.))
            .child(top)
            .child(body)
            .when(!compact, |v| {
                v.child(
                    row()
                        .mt(ui(4.))
                        .pt(ui(5.))
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .justify_between()
                        .child(today_button())
                        .child(
                            div()
                                .pr(ui(6.))
                                .text_color(rgb(MUTED))
                                .text_size(ui(12.))
                                .child(format!("{} {}", short(current), date(current).year())),
                        ),
                )
            })
    }
}

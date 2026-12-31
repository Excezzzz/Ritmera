//! Day view. Find time across all groups, then match the visible queue.
use super::*;
use gpui_component::tooltip::Tooltip;

fn windows(items: &[Task], day: i32, prefs: &Prefs) -> Vec<(i32, i32)> {
    let mut occupied: Vec<_> = items
        .iter()
        .filter_map(|t| t.segment(day))
        .map(|t| (t.t, t.t + t.l))
        .collect();
    if prefs.lunch {
        occupied.push((prefs.lunch_start * 60, prefs.lunch_end * 60));
    }
    occupied.sort_unstable();
    let mut start = prefs.work_start * 60;
    let end = prefs.work_end * 60;
    let mut result = Vec::new();
    for (a, b) in occupied.into_iter().chain([(end, end)]) {
        let until = a.min(end) / 15 * 15;
        if start < until {
            result.push((start, until));
        }
        start = start.max((b + 14) / 15 * 15);
        if start >= end {
            break;
        }
    }
    result
}

// Fill the tightest windows first. Each suggestion is unique and no data
// is changed until the user accepts a time.
fn suggest<'a>(slots: &[(i32, i32)], mut queue: Vec<&'a Task>) -> Vec<Option<&'a Task>> {
    let mut order: Vec<_> = (0..slots.len()).collect();
    order.sort_by_key(|&i| slots[i].1 - slots[i].0);
    queue.sort_by_key(|t| std::cmp::Reverse(t.l));
    let mut result = vec![None; slots.len()];
    for i in order {
        if let Some(k) = queue.iter().position(|t| t.l <= slots[i].1 - slots[i].0) {
            result[i] = Some(queue.remove(k));
        }
    }
    result
}

impl Planner {
    pub(super) fn day_windows(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let slots = windows(&self.visible().items, self.day, &self.prefs);
        let queue: Vec<_> = self
            .visible()
            .items
            .iter()
            .filter(|t| t.d.is_none() && !t.done && self.matches(t))
            .collect();
        let earliest = if self.day == today() {
            now()
        } else if self.day < today() {
            1440
        } else {
            0
        };
        let upcoming: Vec<_> = slots
            .iter()
            .map(|&(a, b)| (a.max((earliest + 14) / 15 * 15), b))
            .collect();
        let suggested = suggest(&upcoming, queue);
        let picked = self.data.items.iter().find(|t| Some(t.id) == self.picked);
        let mut list = col().id("free-list").min_h_0().flex_1().overflow_y_scroll();
        if slots.is_empty() {
            list = list.child(div().text_color(rgb(MUTED)).child(tr(
                "No openings during working hours",
                "В рабочие часы нет свободного времени",
            )));
        }
        for (i, &(from, until)) in slots.iter().enumerate() {
            let len = until - from;

            let region = (self.day, from, until);
            let aligned = self
                .hover
                .is_some_and(|(day, t)| day == self.day && (from..until).contains(&t));
            let available = picked.is_none_or(|t| t.l <= len) && self.draft.is_none();
            let slot = row()
                .id(("free", i))
                .gap(ui(8.))
                .h(ui(38.))
                .text_size(ui(14.))
                .child(format!("{} – {}", time(from), time(until)))
                .child(space())
                .child(
                    div()
                        .text_size(ui(13.))
                        .text_color(rgb(MUTED))
                        .child(duration(len)),
                )
                .when(available, |b| {
                    b.cursor_pointer()
                        .hover(|v| v.text_color(self.accent()))
                        .child(icon(IconName::Plus))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            if let Some(mut t) = s
                                .data
                                .items
                                .iter()
                                .find(|t| Some(t.id) == s.picked)
                                .cloned()
                            {
                                t.d = Some(s.day);
                                t.t = from;
                                s.put(t, cx)
                            } else {
                                let mut t = s.new_task(Some(s.day), Some(from));
                                t.l = len.min(s.prefs.event_minutes);
                                s.edit(t, w, cx)
                            }
                            s.scroll_to(from - 90);
                        }))
                });
            let mut section = col()
                .id(("slot-section", i))
                .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                    if *over || s.free_highlight == Some(region) {
                        s.free_highlight = over.then_some(region);
                        cx.notify()
                    }
                }))
                .when(aligned || self.free_highlight == Some(region), |v| {
                    v.bg(self.selection())
                })
                .px_2()
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(LINE))
                .py_1()
                .child(slot);
            if let Some(task) = suggested[i].filter(|_| picked.is_none() && self.draft.is_none()) {
                let ink = self.ink(task);
                let mut next = task.clone();
                next.d = Some(self.day);
                next.t = upcoming[i].0;
                let tip = if russian() {
                    format!("Назначить на {} · {}", time(next.t), task.n)
                } else {
                    format!("Schedule at {} · {}", time(next.t), task.n)
                };
                section = section.child(
                    row()
                        .id(("suggest", task.id))
                        .rounded(ui(5.))
                        .px_2()
                        .mb_1()
                        .gap_2()
                        .h(ui(36.))
                        .cursor_pointer()
                        .bg(ink.surface)
                        .border_1()
                        .border_color(ink.edge)
                        .text_color(ink.secondary)
                        .hover(move |b| b.bg(ink.hover))
                        .text_size(ui(13.))
                        .child(div().w(px(1.)).h(ui(16.)).flex_shrink_0().bg(ink.mark))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .text_color(rgb(TEXT))
                                .child(task.n.clone()),
                        )
                        .child(duration(task.l))
                        .child(icon(IconName::ArrowRight).size(ui(14.)))
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                        .on_click(cx.listener(move |s, _, w, cx| s.edit(next.clone(), w, cx))),
                );
            }
            list = list.child(section);
        }
        let total = slots.iter().map(|(a, b)| b - a).sum();
        let note = self.data.days.get(&self.day);
        let mut summary = col()
            .flex_shrink_0()
            .px_2()
            .pb_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                row()
                    .h(ui(52.))
                    .child(div().text_size(ui(17.)).child(tr("My day", "Мой день")))
                    .child(space())
                    .when(self.draft.is_none(), |v| {
                        v.child(
                            button(
                                "edit-journal",
                                if note.is_some() {
                                    tr("Edit", "Изменить")
                                } else {
                                    tr("+ Note", "+ Заметка")
                                },
                                false,
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.open_journal(w, cx))),
                        )
                    }),
            );
        if let Some(n) = note {
            if !n.description.is_empty() {
                summary = summary.child(
                    div()
                        .text_size(ui(16.))
                        .line_height(ui(23.))
                        .line_clamp(3)
                        .child(n.description.clone()),
                );
            }
            if !n.notes.is_empty() {
                summary = summary.child(
                    div()
                        .mt_2()
                        .text_color(rgb(MUTED))
                        .line_height(ui(21.))
                        .line_clamp(6)
                        .child(n.notes.clone()),
                );
            }
        } else {
            summary = summary.pb_0();
        }
        col()
            .h_full()
            .flex_shrink_0()
            .w(ui(width))
            .border_l_1()
            .border_color(rgb(LINE))
            .pl(ui(10.))
            .pb_3()
            .child(summary)
            .child(
                row()
                    .h(ui(62.))
                    .px_2()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .flex_shrink_0()
                    .child(
                        col()
                            .child(div().text_size(ui(17.)).child(tr("Free time", "Свободно")))
                            .child(
                                div()
                                    .text_size(ui(12.))
                                    .text_color(rgb(MUTED))
                                    .child(format!(
                                        "{:02}:00 – {:02}:00",
                                        self.prefs.work_start, self.prefs.work_end
                                    )),
                            ),
                    )
                    .child(space())
                    .child(
                        div()
                            .text_size(ui(15.))
                            .text_color(self.accent())
                            .child(duration(total)),
                    ),
            )
            .child(list)
    }
}

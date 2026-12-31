use super::*;

// End day is exclusive, including when a meeting ends exactly at midnight.
fn span(t: &Task) -> Option<(i32, i32)> {
    let first = t.d?;
    let end = t.end_day()? + i32::from(t.end_minute() != 0);
    (end - first > 1 || t.l == 1440).then_some((first, end))
}
pub(crate) fn banner(t: &Task) -> bool {
    span(t).is_some()
}

fn pack<'a>(
    tasks: impl Iterator<Item = &'a Task>,
    first: i32,
    count: i32,
) -> Vec<(&'a Task, i32, i32, usize)> {
    let mut visible = tasks
        .filter_map(|t| {
            let (a, b) = span(t)?;
            let start = a.max(first);
            let end = b.min(first + count);
            (start < end).then_some((t, start - first, end - first))
        })
        .collect::<Vec<_>>();
    visible.sort_by_key(|(t, a, b)| (*a, std::cmp::Reverse(*b), t.id));
    let mut ends = Vec::new();
    visible
        .into_iter()
        .map(|(t, a, b)| {
            let lane = ends.iter().position(|&end| end <= a).unwrap_or_else(|| {
                ends.push(0);
                ends.len() - 1
            });
            ends[lane] = b;
            (t, a, b, lane)
        })
        .collect()
}

pub(super) fn resized(
    g: &Gesture,
    b: Bounds<Pixels>,
    p: Point<Pixels>,
    first: i32,
    count: i32,
) -> Option<Task> {
    if !b.contains(&p) {
        return None;
    }
    let mut t = g.source.clone();
    let boundary =
        first + (scalar(p.x - b.left()) / scalar(b.size.width) * count as f32).round() as i32;
    let (a, z) = span(&t)?;
    let shift = if g.edge < 0 {
        boundary.min(z - 1) - a
    } else {
        boundary.max(a + 1) - z
    };
    let delta = shift.checked_mul(1440)?;
    if g.edge < 0 {
        t.d = Some(a + shift);
        t.l = t.l.checked_sub(delta)?;
    } else {
        t.l = t.l.checked_add(delta)?;
    }
    (t.l > 0).then_some(t)
}

impl Planner {
    pub(super) fn banners(
        &self,
        first: i32,
        editing: Option<&Task>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let count = self.count();
        let items = pack(
            self.visible()
                .items
                .iter()
                .filter(|t| editing.is_none_or(|p| p.id != t.id))
                .chain(editing),
            first,
            count,
        );
        let rows = items.iter().map(|v| v.3).max()? + 1;
        let mut rail = col().flex_1().min_w_0();
        if self.across() {
            rail = rail.child(
                row()
                    .h(ui(19.))
                    .text_size(ui(11.))
                    .text_color(rgb(MUTED))
                    .children((0..count).map(|i| {
                        let d = first + i;
                        row().flex_1().justify_center().child(format!(
                            "{} {}",
                            WD[weekday(d)],
                            date(d).day()
                        ))
                    })),
            );
        }
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let target = bounds.clone();
        let mut tracks = div()
            .child(
                canvas(move |b, _, _| target.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .relative()
            .flex_shrink_0()
            .h(ui(30. * rows as f32));
        for (t, a, b, lane) in items {
            let busy = !self.matches(t) && editing.is_none_or(|p| p.id != t.id);
            let ink = if busy { Ink::new(None) } else { self.ink(t) };
            let id = t.id;
            let task = t.clone();
            let title = if busy {
                tr("Busy", "Занято").to_string()
            } else {
                t.n.clone()
            };
            let tip = format!("{} · {}", title, range_text(t));
            let edit = self.quick_edit.is_some() && !busy;
            let mut chip = row()
                .id(("span", id))
                .relative()
                .size_full()
                .overflow_hidden()
                .px(ui(8.))
                .rounded(ui(6.))
                .text_size(ui(13.))
                .bg(ink.surface)
                .cursor_pointer()
                .when(!edit, |v| {
                    v.border_1().border_color(if self.pointed == Some(id) {
                        ink.mark
                    } else {
                        ink.edge
                    })
                })
                .when(edit, |v| v.child(quick::edit_outline(self.prefs.motion)))
                .child(self.motion.location(id))
                .when(self.motion.tracks(id, motion::Source::Banner), |v| {
                    v.child(self.motion.card())
                })
                .hover(move |v| v.bg(ink.hover))
                .text_color(ink.mark)
                .child(div().truncate().child(title))
                .when(self.editor.is_none() && self.gesture.is_none(), |v| {
                    v.tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    })
                })
                .on_hover(cx.listener(move |s, over: &bool, _, cx| s.link_hover(id, *over, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                        if !busy {
                            s.item_menu(id, e, cx)
                        }
                    }),
                )
                .on_click(cx.listener(move |s, _, w, cx| {
                    if s.draft.is_none() {
                        if busy {
                            s.set_filter(Filter::All, cx);
                        }
                        if !task.overlaps_day(s.day) {
                            s.day = first + a;
                        }
                        s.edit_from(task.clone(), Some(motion::Source::Banner), w, cx)
                    }
                }));
            let (start, end) = span(t).unwrap();
            for (edge, visible) in [(-1, start >= first), (1, end <= first + count)] {
                if busy || !visible || self.draft.is_some() {
                    continue;
                }
                let bounds = bounds.clone();
                let source = t.clone();
                chip = chip.child(
                    div()
                        .id(if edge < 0 { "span-start" } else { "span-end" })
                        .absolute()
                        .top_0()
                        .h_full()
                        .w(ui(8.))
                        .cursor(CursorStyle::ResizeLeftRight)
                        .when(edge < 0, |v| v.left_0())
                        .when(edge > 0, |v| v.right_0())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                cx.stop_propagation();
                                s.focus.focus(w, cx);
                                s.gesture = Some(Gesture {
                                    source: source.clone(),
                                    rail: Some(bounds.get()),
                                    edge,
                                    origin: e.position,
                                    grab_day: first + a,
                                    scroll: s.scroll.offset(),
                                    preview: None,
                                    fresh: false,
                                    dragging: false,
                                });
                                cx.notify();
                            }),
                        ),
                );
            }
            tracks = tracks.child(
                div()
                    .absolute()
                    .top(ui(30. * lane as f32))
                    .h(ui(24.))
                    .px(ui(3.))
                    .left(relative(a as f32 / count as f32))
                    .w(relative((b - a) as f32 / count as f32))
                    .child(chip),
            );
        }
        Some(
            row()
                .flex_shrink_0()
                .mb(ui(4.))
                .child(div().w(ui(if self.across() { TRACK_DATE } else { AXIS })))
                .child(
                    rail.child(
                        col()
                            .id("span-rows")
                            .overflow_y_scroll()
                            .max_h(ui(90.))
                            .child(tracks),
                    ),
                ),
        )
    }
}

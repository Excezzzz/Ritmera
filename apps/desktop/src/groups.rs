//! Group colours, tag filtering and scheduled time for the visible period.
use super::*;
use gpui_component::tooltip::Tooltip;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    All,
    Untagged,
    Tag(u64),
}
impl Filter {
    pub(super) fn tag(self) -> Option<u64> {
        if let Self::Tag(id) = self {
            Some(id)
        } else {
            None
        }
    }
    pub(super) fn color_id(self, task: &Task) -> Option<u64> {
        self.tag()
            .filter(|id| task.tags.contains(id))
            .or_else(|| task.tags.first().copied())
    }
    pub(super) fn matches(self, task: &Task) -> bool {
        match self {
            Self::All => true,
            Self::Untagged => task.tags.is_empty(),
            Self::Tag(id) => task.tags.contains(&id),
        }
    }
}

/// Mix channels before painting. Overlapping grid lines must never show through.
pub(super) fn mix(base: Rgba, tint: Rgba, amount: f32) -> Rgba {
    let channel = |a: f32, b: f32| a + (b - a) * amount;
    Rgba {
        r: channel(base.r, tint.r),
        g: channel(base.g, tint.g),
        b: channel(base.b, tint.b),
        a: 1.,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub mark: Rgba,
    pub surface: Rgba,
    pub edge: Rgba,
    pub hover: Rgba,
    pub secondary: Rgba,
}
impl Ink {
    pub(super) fn new(tint: Option<Rgba>) -> Self {
        let (mark, surface) = match tint {
            Some(tone) => {
                // Preserve palette hues while keeping custom colours legible on dark cards.
                let tone = Hsla::from(tone);
                let saturation = tone.s.min(0.48);
                let mark = hsla(tone.h, saturation, tone.l.clamp(0.68, 0.78), 1.);
                let surface = hsla(tone.h, saturation * 0.42, 0.12, 1.);
                (mark.to_rgb(), surface.to_rgb())
            }
            None => (rgb(MUTED), rgb(CARD)),
        };
        Self {
            mark,
            surface,
            edge: mix(rgb(LINE), rgb(CARD_BORDER), 0.4),
            hover: mix(surface, rgb(TEXT), 0.045),
            secondary: rgb(0xbcbcbc),
        }
    }
}

#[derive(Default)]
struct Breakdown {
    total: i32,
    rows: HashMap<Option<u64>, Vec<i32>>,
}
impl Breakdown {
    fn build(items: &[Task], first: i32, days: i32) -> Self {
        let mut result = Self::default();
        let mut ordered: Vec<_> = items
            .iter()
            .filter(|t| match t.d {
                Some(day) => day < first + days && (day >= first || t.overlaps_day(first)),
                None => !t.done,
            })
            .collect();
        // Ordered starts stay ordered after clipping to each visible day.
        ordered.sort_unstable_by_key(|t| (t.d, t.t));
        let mut end = vec![0; days as usize];
        let mut group_ends = HashMap::new();
        for t in ordered {
            let groups = || {
                t.tags
                    .iter()
                    .copied()
                    .map(Some)
                    .chain(t.tags.is_empty().then_some(None))
            };
            let Some(start) = t.d else {
                for id in groups() {
                    result
                        .rows
                        .entry(id)
                        .or_insert_with(|| vec![0; days as usize]);
                }
                continue;
            };
            for day in start.max(first)..first + days {
                let Some(part) = t.segment(day) else { break };
                let ix = (day - first) as usize;
                let uncovered = |until: &mut i32| {
                    let stop = part.t + part.l;
                    let minutes = (stop - part.t.max(*until)).max(0);
                    *until = (*until).max(stop);
                    minutes
                };
                result.total += uncovered(&mut end[ix]);
                for id in groups() {
                    let buckets = result
                        .rows
                        .entry(id)
                        .or_insert_with(|| vec![0; days as usize]);
                    buckets[ix] += uncovered(group_ends.entry((id, ix)).or_default());
                }
            }
        }
        result
    }
}
impl Planner {
    pub(super) fn ink(&self, t: &Task) -> Ink {
        let id = self.filter.color_id(t);
        Ink::new(
            self.data
                .tags
                .iter()
                .find(|tag| Some(tag.id) == id)
                .map(color),
        )
    }
    pub(super) fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.pointed = None;
        self.picked = None;
        self.selected = None;
        self.hover = None;
        self.library.reset_list();
        cx.notify();
    }
    pub(super) fn breakdown(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let first = self.first();
        let (heading, days) = match self.mode {
            Mode::Day => (tr("Daily total", "За день"), 1),
            Mode::Month => (
                tr("Monthly total", "За месяц"),
                shift_month(first, 1) - first,
            ),
            _ => (tr("Weekly total", "За неделю"), 7),
        };
        let report = Breakdown::build(&self.visible().items, first, days);
        let collapsed = self.prefs.groups_collapsed;
        let view = col()
            .flex_shrink_0()
            .mt(ui(if narrow { 10. } else { 18. }))
            .pt(ui(6.))
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                row()
                    .id("groups-header")
                    .cursor_pointer()
                    .gap(ui(6.))
                    .h(ui(34.))
                    .aria_label(tr("Time by group", "Время по группам"))
                    .aria_toggled((!collapsed).into())
                    .hover(|v| v.text_color(self.accent()))
                    .child(div().text_size(ui(16.)).child(heading))
                    .child(
                        icon(if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .size(ui(14.)),
                    )
                    .child(space())
                    .child(
                        div()
                            .text_size(ui(13.))
                            .text_color(rgb(MUTED))
                            .child(duration(report.total)),
                    )
                    .tooltip(|w, cx| {
                        Tooltip::new(tr("Each event counts toward all its groups but only once toward the total", "Событие входит во все свои группы, в общее время — один раз"))
                            .build(w, cx)
                    })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.prefs.groups_collapsed = !s.prefs.groups_collapsed;
                        s.write_prefs(cx)
                    })),
            );
        if collapsed {
            return view;
        }
        let mut rows = col()
            .id("groups-list")
            .max_h(ui(if narrow { 128. } else { 204. }))
            .overflow_y_scroll();
        let max = report
            .rows
            .values()
            .flatten()
            .copied()
            .max()
            .unwrap_or(1)
            .max(1);
        for (i, tag) in self
            .data
            .tags
            .iter()
            .map(Some)
            .chain(std::iter::once(None))
            .enumerate()
        {
            let id = tag.map(|tag| tag.id);
            let name = tag.map_or(tr("No tags", "Без тегов"), |t| &t.name);
            let group = id.map_or(Filter::Untagged, Filter::Tag);
            let active = self.filter == group;
            let buckets = report.rows.get(&id);
            if buckets.is_none() && !active {
                continue;
            }
            let minutes = buckets.map_or(0, |v| v.iter().sum::<i32>());
            let ink = Ink::new(tag.map(color));
            let action = if active {
                tr("Clear filter", "Снять фильтр")
            } else {
                tr("Show group", "Показать группу")
            };
            let title = format!("{} · {} · {}", name, duration(minutes), action);
            let mut line = row()
                .id(("summary-group", i))
                .gap(ui(if narrow { 3. } else { 4. }))
                .px(ui(4.))
                .h(ui(if narrow { 32. } else { 34. }))
                .flex_shrink_0()
                .cursor_pointer()
                .aria_label(title.clone())
                .aria_toggled(active.into())
                .rounded(ui(4.))
                .when(active, |b| b.bg(ink.surface))
                .hover(move |b| b.bg(ink.hover))
                .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx))
                .child(
                    div()
                        .size(ui(6.))
                        .rounded(ui(2.))
                        .bg(ink.mark)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(ui(if narrow { 12. } else { 13. }))
                        .child(name.to_string()),
                );
            if days == 7 {
                let mut bars = row().gap(ui(3.)).h(ui(19.)).items_end();
                for n in 0..7 {
                    let value = buckets.map_or(0, |v| v[n]);
                    let height = if value == 0 {
                        2.
                    } else {
                        (value as f32 / max as f32 * 18.).max(5.)
                    };
                    bars = bars.child(
                        div()
                            .w(ui(if narrow { 3. } else { 4. }))
                            .h(ui(height))
                            .rounded(ui(1.5))
                            .bg(if value == 0 { rgb(0x323232) } else { ink.mark }),
                    );
                }
                line = line.child(bars)
            } else {
                let fraction = minutes as f32 / report.total.max(1) as f32;
                line = line.child(
                    div()
                        .w(ui(if narrow { 48. } else { 68. }))
                        .h(ui(2.))
                        .bg(rgb(LINE))
                        .rounded_full()
                        .child(
                            div()
                                .w(relative(fraction))
                                .h_full()
                                .bg(ink.mark)
                                .rounded_full(),
                        ),
                );
            }
            rows = rows.child(
                line.child(
                    div()
                        .w(ui(if narrow { 42. } else { 78. }))
                        .whitespace_nowrap()
                        .text_right()
                        .text_size(ui(12.))
                        .text_color(rgb(0xd0d0d0))
                        .child(if narrow {
                            format!("{}:{:02}", minutes / 60, minutes % 60)
                        } else {
                            duration(minutes)
                        }),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.set_filter(if active { Filter::All } else { group }, cx)
                })),
            );
        }
        view.child(rows)
    }
}

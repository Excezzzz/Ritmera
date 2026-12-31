use super::*;

fn day_stamp(t: &Task, day: i32) -> String {
    if t.d == Some(day) && (t.t != 0 || t.l < 1440) {
        time(t.t)
    } else if t.end_day() == Some(day) {
        format!("→{}", time(t.end_minute()))
    } else {
        tr("All day", "Весь день").into()
    }
}
fn month_capacity(height: f32, weeks: i32) -> usize {
    let available = (height - 64. - 12. - 18. - 40.) / weeks as f32;
    ((available - 33.) / 26.).floor().max(0.) as usize
}
const GAP: f32 = 12.;
const MINI_WIDTH: f32 = 360.;

fn agenda_width(narrow: bool) -> f32 {
    if narrow { 226. } else { 306. }
}
use gpui_component::tooltip::Tooltip;
fn tool(
    id: impl Into<ElementId>,
    name: IconName,
    label: &'static str,
    active: bool,
) -> Stateful<Div> {
    icon_button(id, name, active)
        .aria_label(label)
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
}
pub(super) fn setting_switch(
    id: &'static str,
    label: &'static str,
    on: bool,
    accent: Rgba,
    motion: bool,
) -> Stateful<Div> {
    let track = row().w(ui(36.)).h(ui(20.)).px(ui(3.)).rounded_full();
    let paint = move |v: Div, t: f32| {
        let t = t.clamp(0., 1.);
        v.bg(groups::mix(rgb(0x393939), accent, t)).child(
            div()
                .size(ui(14.))
                .rounded_full()
                .ml(ui(16. * t))
                .bg(groups::mix(rgb(TEXT), rgb(PANEL), t)),
        )
    };
    let target = if on { 1. } else { 0. };
    let switch = if motion {
        track
            .with_spring(
                "knob",
                SpringAnimation::new(SpringConfig::new(950., 58., 1.)).to(target),
                paint,
            )
            .into_any_element()
    } else {
        paint(track, target).into_any_element()
    };
    row()
        .id(id)
        .role(Role::CheckBox)
        .tab_index(0)
        .aria_label(label)
        .aria_toggled(on.into())
        .h(ui(33.))
        .cursor_pointer()
        .focus_visible(|b| b.bg(rgb(ACTIVE)))
        .hover(|b| b.bg(rgb(HOVER)))
        .rounded(ui(theme::CONTROL))
        .child(label)
        .child(space())
        .child(switch)
}
fn panel(width: f32) -> Div {
    col()
        .gap_3()
        .w(ui(width))
        .rounded(ui(theme::SHEET))
        .p_4()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(0x343434))
}
fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(ui(17.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}
fn mark(tone: Rgba) -> Div {
    div().size(ui(8.)).flex_shrink_0().bg(tone).rounded_full()
}
impl Planner {
    pub(super) fn write_prefs(&mut self, cx: &mut Context<Self>) {
        if let Ok(bytes) = serde_json::to_vec(&self.prefs) {
            let path = self.root.join("desktop.json");
            let tmp = self.root.join("desktop.tmp");
            if std::fs::write(&tmp, bytes)
                .and_then(|_| std::fs::rename(tmp, path))
                .is_err()
            {
                eprintln!(
                    "{}",
                    tr(
                        "Could not write interface settings",
                        "Не удалось записать настройки интерфейса"
                    )
                );
                self.notice(
                    tr("Could not save settings. Changes will last until you close the app.", "Не удалось сохранить настройки. Изменения действуют до закрытия приложения.")
                        .into(),
                    cx,
                );
            }
        }
        cx.notify()
    }
    fn set_tracks(&mut self, across: bool, cx: &mut Context<Self>) {
        let off = self.scroll.offset();
        let t = -f32::from(if self.across() { off.x } else { off.y }) * 60. / self.hour();
        self.hover = None;
        self.prefs.tracks = across;
        self.scroll_to(t.round() as i32);
        self.write_prefs(cx)
    }
    fn history_tools(&self, cx: &Context<Self>) -> Div {
        use HistoryAction::*;
        let quick = self.quick_edit.is_some();
        let mut tools = row().flex_shrink_0();
        for action in [Undo, Redo] {
            let (id, label, keys) = match action {
                Undo => (
                    "undo",
                    if self.draft.is_some() {
                        tr("Cancel plan   Ctrl+Z", "Отменить план   Ctrl+Z")
                    } else if quick {
                        tr(
                            "Undo in Edit   Ctrl+Z",
                            "Отменить в быстрой правке   Ctrl+Z",
                        )
                    } else {
                        tr("Undo   Ctrl+Z", "Отменить   Ctrl+Z")
                    },
                    "Control+Z",
                ),
                Redo => (
                    "redo",
                    if quick {
                        tr(
                            "Redo in Edit   Ctrl+Shift+Z / Ctrl+Y",
                            "Повторить в быстрой правке   Ctrl+Shift+Z / Ctrl+Y",
                        )
                    } else {
                        tr(
                            "Redo   Ctrl+Shift+Z / Ctrl+Y",
                            "Повторить   Ctrl+Shift+Z / Ctrl+Y",
                        )
                    },
                    "Control+Shift+Z Control+Y",
                ),
            };
            let enabled = self.gesture.is_none()
                && if self.draft.is_some() {
                    action == Undo
                } else {
                    self.undo.target(action).is_some()
                };
            let glyph = match action {
                Undo => glyphs::thin(IconName::Undo2),
                Redo => Icon::empty().size(ui(17.)).data(
                    br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none"
                        stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M13 2.5l5 5-5 5M18 7.5H7C.5 7.5 .5 17 7 17h5"/></svg>"#,
                ).into_any_element(),
            };
            tools = tools.child(
                row()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_keyshortcuts(keys)
                    .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
                    .w(ui(30.))
                    .h(ui(34.))
                    .justify_center()
                    .rounded(ui(theme::CONTROL))
                    .text_color(rgb(0xc6c6c6))
                    .when(!enabled, |b| {
                        b.opacity(0.35)
                            .aria_description(tr("Unavailable", "Недоступно"))
                    })
                    .when(enabled, |b| {
                        b.tab_index(0)
                            .cursor_pointer()
                            .focus_visible(|b| b.border_1().border_color(rgb(TEXT)))
                            .hover(|b| b.bg(rgb(HOVER)).text_color(rgb(TEXT)))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.focus.focus(w, cx);
                                s.navigate_history(action, cx)
                            }))
                    })
                    .child(glyph),
            );
        }
        tools
    }
    fn header(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(w.viewport_size().width) / self.scale;
        let narrow = width < 1560.;
        let compact = width < 1260.;
        let tight = width < 1060.;
        let tab_size = ui(if tight { 12.5 } else { 14. });
        let tab_padding = ui(if tight {
            6.
        } else if compact {
            8.
        } else if narrow {
            9.
        } else {
            12.
        });
        let editing = self.quick_edit.is_some();
        let first = self.first();
        let start = date(first);
        let end = date(if self.mode == Mode::Week {
            first + 6
        } else {
            first
        });
        let month = MONTHS[start.month0() as usize];
        let period = match self.mode {
            Mode::Day => {
                if russian() {
                    format!("{} {}", short(self.day), start.year())
                } else {
                    format!("{}, {}", short(self.day), start.year())
                }
            }
            Mode::Week if narrow && start.year() != end.year() => {
                let pattern = tr("%m/%d/%y", "%d.%m.%y");
                format!("{} – {}", start.format(pattern), end.format(pattern))
            }
            Mode::Week if start.year() != end.year() => {
                if russian() {
                    format!(
                        "{} {} – {} {}",
                        short(first),
                        start.year(),
                        short(first + 6),
                        end.year()
                    )
                } else {
                    format!(
                        "{}, {} – {}, {}",
                        short(first),
                        start.year(),
                        short(first + 6),
                        end.year()
                    )
                }
            }
            Mode::Week if start.month() != end.month() => {
                if russian() {
                    format!("{} – {} {}", short(first), short(first + 6), end.year())
                } else {
                    format!("{} – {}, {}", short(first), short(first + 6), end.year())
                }
            }
            Mode::Week => {
                if russian() {
                    format!("{}–{} {}", start.day(), short(first + 6), end.year())
                } else {
                    format!("{}–{}, {}", short(first), end.day(), end.year())
                }
            }
            _ => format!("{} {}", month, start.year()),
        };
        let tasks = self.mode == Mode::Tasks;
        let indicator = theme::TabIndicator::default();
        let mut tabs = row()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .whitespace_nowrap()
            .gap(ui(if narrow { 2. } else { 4. }))
            .child(
                row()
                    .id("home")
                    .tooltip(|w, cx| Tooltip::new(tr("Today   T", "Сегодня   T")).build(w, cx))
                    .cursor_pointer()
                    .flex_shrink_0()
                    .when(width < 1400., |v| v.w(ui(32.)).overflow_hidden())
                    .child(theme::brand(narrow))
                    .on_click(cx.listener(|s, _, _, cx| s.jump_today(cx))),
            );
        tabs = tabs.child(
            div()
                .mx(ui(if tight {
                    3.
                } else if narrow {
                    6.
                } else {
                    14.
                }))
                .h(ui(20.))
                .w(px(1.))
                .bg(rgb(LINE)),
        );
        for (i, (m, text)) in [
            (Mode::Day, tr("Day", "День")),
            (Mode::Week, tr("Week", "Неделя")),
            (Mode::Month, tr("Month", "Месяц")),
            (Mode::Tasks, tr("Tasks", "Задачи")),
        ]
        .into_iter()
        .enumerate()
        {
            let active = !self.settings_open && self.mode == m;
            tabs = tabs.child(
                row()
                    .id(("mode", i))
                    .px(tab_padding)
                    .h(ui(34.))
                    .relative()
                    .text_size(tab_size)
                    .text_color(rgb(if active { TEXT } else { MUTED }))
                    .role(Role::Button)
                    .tab_index(0)
                    .focus_visible(|b| b.bg(rgb(ACTIVE)))
                    .aria_label(text)
                    .aria_toggled(active.into())
                    .cursor_pointer()
                    .hover(|v| v.text_color(rgb(TEXT)))
                    .child(text)
                    .when(active, |v| v.child(indicator.measure()))
                    .on_click(cx.listener(move |s, _, _, cx| s.switch(m, cx))),
            );
        }
        let settings = self.settings_open;
        tabs = tabs.child(
            row()
                .id("settings-tab")
                .h(ui(34.))
                .relative()
                .px(tab_padding)
                .text_size(tab_size)
                .role(Role::Button)
                .aria_label(tr("Settings", "Настройки"))
                .aria_toggled(settings.into())
                .text_color(rgb(if settings { TEXT } else { MUTED }))
                .when(editing, |v| v.opacity(0.35))
                .when(!editing, |v| {
                    v.cursor_pointer()
                        .tab_index(0)
                        .focus_visible(|v| v.bg(rgb(ACTIVE)))
                        .hover(|v| v.text_color(rgb(TEXT)))
                        .on_click(cx.listener(|s, _, w, cx| {
                            if s.draft.is_some() {
                                s.notice(
                                    tr(
                                        "Accept or cancel the plan first",
                                        "Сначала примите или отмените план",
                                    )
                                    .into(),
                                    cx,
                                );
                                return;
                            }
                            s.settings_open = !s.settings_open;
                            s.focus.focus(w, cx);
                            s.close(cx)
                        }))
                })
                .child(tr("Settings", "Настройки"))
                .when(settings, |v| v.child(indicator.measure())),
        );
        // Equal side widths keep the period centered as tabs and actions change.
        let mut bar = row()
            .h(ui(64.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(tabs.child(indicator.paint(self.accent(), self.prefs.motion)));
        if settings {
            return bar.child(
                button("return", tr("Back  ·  Esc", "Вернуться  ·  Esc"), false).on_click(
                    cx.listener(|s, _, _, cx| {
                        s.settings_open = false;
                        s.close(cx)
                    }),
                ),
            );
        }
        if !tasks {
            let navigation = row()
                .flex_shrink_0()
                .gap(ui(if narrow { 2. } else { 6. }))
                .child(
                    tool(
                        "prev",
                        IconName::ChevronLeft,
                        tr("Previous   ←", "Назад   ←"),
                        false,
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.step(-1, cx))),
                )
                .child(
                    row()
                        .id("date-picker")
                        .w(ui(if narrow { 166. } else { 236. }))
                        .justify_center()
                        .gap_1()
                        .cursor_pointer()
                        .text_size(ui(if narrow { 14. } else { 17. }))
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|s| s.text_color(self.accent()))
                        .child(period)
                        .child(
                            icon(IconName::ChevronDown)
                                .size(ui(14.))
                                .text_color(rgb(MUTED)),
                        )
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.date_menu = None;
                            s.overlay = Some(Overlay::Date(s.day));
                            cx.notify()
                        })),
                )
                .child(
                    tool(
                        "next",
                        IconName::ChevronRight,
                        tr("Next   →", "Вперёд   →"),
                        false,
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.step(1, cx))),
                )
                .when(!narrow, |v| {
                    v.child(
                        outline(button("today", tr("Today", "Сегодня"), false))
                            .on_click(cx.listener(|s, _, _, cx| s.jump_today(cx))),
                    )
                })
                .when(narrow, |v| {
                    v.child(
                        tool(
                            "today",
                            IconName::CalendarDays,
                            tr("Today   T", "Сегодня   T"),
                            false,
                        )
                        .on_click(cx.listener(|s, _, _, cx| s.jump_today(cx))),
                    )
                });
            bar = bar.child(navigation);
        }
        let mut actions =
            row()
                .flex_1()
                .min_w_0()
                .justify_end()
                .gap(ui(if narrow { 2. } else { 4. }));
        if self.filter != Filter::All {
            let tag = self
                .data
                .tags
                .iter()
                .find(|t| Some(t.id) == self.filter.tag());
            let ink = Ink::new(tag.map(color));
            let label = tag
                .map_or(tr("Untagged", "Без тегов"), |t| &t.name)
                .to_string();
            let tip = if russian() {
                format!("{} · Снять фильтр", label)
            } else {
                format!("{} · Clear filter", label)
            };
            actions = actions.child(
                row()
                    .gap_1()
                    .id("clear-tag")
                    .cursor_pointer()
                    .max_w(ui(if narrow { 42. } else { 114. }))
                    .min_w_0()
                    .overflow_hidden()
                    .flex_shrink_0()
                    .h(ui(32.))
                    .px_1()
                    .rounded(ui(5.))
                    .bg(ink.surface)
                    .text_color(ink.secondary)
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    .child(mark(ink.mark))
                    .when(!narrow, |v| {
                        v.child(div().min_w_0().truncate().child(label))
                    })
                    .child(icon(IconName::X))
                    .on_click(cx.listener(|s, _, _, cx| s.set_filter(Filter::All, cx))),
            )
        }
        if self.mode == Mode::Week {
            let (glyph, label) = if self.across() {
                (
                    IconName::Columns3,
                    tr("Show days in columns", "Дни в колонках"),
                )
            } else {
                (IconName::Rows3, tr("Show days in rows", "Дни на дорожках"))
            };
            actions = actions.child(
                tool("layout", glyph, label, false)
                    .on_click(cx.listener(|s, _, _, cx| s.set_tracks(!s.across(), cx))),
            );
        }
        if !tasks {
            actions = actions.child(
                tool(
                    "side",
                    IconName::PanelRight,
                    tr("Task panel", "Панель задач"),
                    false,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    if s.draft.is_none() {
                        s.prefs.hidden = !s.settings_open && !s.prefs.hidden;
                        s.settings_open = false;
                        s.picked = None;
                        s.write_prefs(cx)
                    }
                })),
            );
        }
        for (i, (name, label)) in [
            (IconName::Search, tr("Search   Ctrl K", "Поиск   Ctrl K")),
            (IconName::Tags, tr("Tags", "Теги")),
        ]
        .into_iter()
        .enumerate()
        {
            actions = actions.child(tool(("nav", i), name, label, false).on_click(cx.listener(
                move |s, _, w, cx| {
                    if s.draft.is_some() {
                        s.notice(
                            tr(
                                "Accept or cancel the plan first",
                                "Сначала примите или отмените план",
                            )
                            .into(),
                            cx,
                        );
                        return;
                    }
                    match i {
                        0 => s.find(w, cx),
                        _ => s.overlay = Some(Overlay::Tags),
                    }
                    cx.notify()
                },
            )));
        }
        let edit = if editing && compact {
            tool("quick-edit", IconName::X, tr("Exit", "Выйти"), true)
        } else if editing {
            button("quick-edit", tr("Exit", "Выйти"), true).tooltip(|w, cx| {
                Tooltip::new(tr(
                    "Drag to reorder · Right-click to delete",
                    "Тяните для перестановки · ПКМ удаляет",
                ))
                .build(w, cx)
            })
        } else if !tasks && width < 1100. {
            row()
                .id("quick-edit")
                .size(ui(34.))
                .flex_shrink_0()
                .justify_center()
                .rounded(ui(theme::CONTROL))
                .cursor_pointer()
                .text_color(rgb(0xc6c6c6))
                .hover(|v| v.bg(rgb(HOVER)).text_color(rgb(TEXT)))
                .tooltip(|w, cx| Tooltip::new(tr("Edit", "Правка")).build(w, cx))
                .child(Icon::empty().size(ui(17.)).data(
                    br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none"
                        stroke="black" stroke-width="1.5" stroke-linejoin="round">
                        <path d="M3 17l1-4L14 3a2.12 2.12 0 0 1 3 3L7 16zM12 5l3 3"/></svg>"#,
                ))
        } else {
            button("quick-edit", tr("Edit", "Правка"), editing)
        };
        let actions = actions
            .child(self.history_tools(cx))
            .child(
                edit.role(Role::Button)
                    .tab_index(0)
                    .focus_visible(|v| v.border_1().border_color(rgb(TEXT)))
                    .aria_label(if editing {
                        tr("Exit", "Выйти")
                    } else {
                        tr("Edit", "Правка")
                    })
                    .aria_toggled(editing.into())
                    .when(editing, |v| v.text_color(self.accent()))
                    .on_click(cx.listener(|s, _, _, cx| s.toggle_quick_edit(cx))),
            )
            .when(editing, |v| {
                v.child(
                    (if compact {
                        tool("save-edit", IconName::Check, tr("Save", "Сохранить"), true)
                    } else {
                        button("save-edit", tr("Save", "Сохранить"), true)
                    })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.end_quick(true, cx);
                    })),
                )
            })
            .when(!tasks && !editing, |v| {
                v.child(
                    (if width < 1280. {
                        tool(
                            "add",
                            IconName::Plus,
                            tr("Create   Ctrl N", "Создать   Ctrl N"),
                            false,
                        )
                        .border_1()
                        .border_color(rgb(0x595959))
                        .text_color(rgb(TEXT))
                    } else {
                        primary("add", tr("Create", "Создать"))
                    })
                    .when(self.draft.is_some(), |b| b.opacity(0.4))
                    .on_click(cx.listener(|s, _, w, cx| s.create(Some(s.day), None, w, cx))),
                )
            });
        bar.child(actions)
    }
    fn plan(&mut self, cx: &mut Context<Self>) {
        let mut data = self.data.clone();
        let mut first: Option<(i32, i32)> = None;
        let end = match self.mode {
            Mode::Day => self.day + 1,
            Mode::Month => shift_month(self.day, 1),
            _ => self.first() + 7,
        };
        for i in 0..data.items.len() {
            let a = &data.items[i];
            if a.d.is_some() || a.done || !self.matches(a) {
                continue;
            }
            for d in self.first().max(today())..end {
                let min = if d == today() { now() } else { 0 };
                if let Some(t) = self.prefs.working_slot(&data.items, a, d, min) {
                    data.items[i].d = Some(d);
                    data.items[i].t = t;
                    first = Some(first.map_or((d, t), |v| v.min((d, t))));
                    break;
                }
            }
        }
        if let Some((d, t)) = first {
            self.picked = None;
            self.day = d;
            self.scroll_to(t - 30);
            self.draft = Some(data);
            cx.notify()
        } else {
            self.notice(
                tr(
                    "No free time during working hours",
                    "Нет свободных окон в рабочее время",
                )
                .into(),
                cx,
            )
        }
    }
    fn agenda(&self, narrow: bool, compact: bool, cx: &mut Context<Self>) -> Div {
        let mut list = col()
            .flex_shrink_0()
            .on_scroll(cx.listener(|s, e, _, cx| s.wheel(motion::Area::Agenda, e, cx)));
        let mut agenda: Vec<_> = self
            .visible()
            .items
            .iter()
            .filter(|a| self.matches(a))
            .filter_map(|a| Some((a, a.segment(self.day)?)))
            .collect();
        agenda.sort_by_key(|(_, a)| a.t);
        let scheduled = crate::occupied(agenda.iter().map(|(_, a)| a));
        if agenda.is_empty() {
            list = list.child(div().pb_2().text_color(rgb(MUTED)).child(
                if self.filter == Filter::All {
                    tr("No events", "Нет записей")
                } else {
                    tr("No matching events", "Нет записей по фильтру")
                },
            ))
        }
        for (i, (original, part)) in agenda.into_iter().enumerate() {
            let a = &part;
            let task = original.clone();
            let id = a.id;
            list = list.child(
                self.block(row().id(("agenda", id)), a, cx)
                    .child(self.motion.location(id))
                    .opacity(self.browse.fade(i))
                    .when(self.motion.tracks(id, motion::Source::Agenda), |v| {
                        v.child(self.motion.card())
                    })
                    .on_hover(cx.listener(move |s, over: &bool, _, cx| s.link_hover(id, *over, cx)))
                    .aria_label(if russian() {
                        format!("Изменить {}", a.n)
                    } else {
                        format!("Edit {}", a.n)
                    })
                    .h(ui(if compact { 32. } else { 42. }))
                    .flex_shrink_0()
                    .gap_2()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .cursor_pointer()
                    .hover(|b| b.bg(rgb(HOVER)))
                    .when(self.selected == Some(id) || self.pointed == Some(id), |v| {
                        v.bg(self.selection())
                    })
                    .child(
                        row()
                            .id(("agenda-time", id))
                            .h_full()
                            .w(ui(if russian() { 74. } else { 56. }))
                            .flex_shrink_0()
                            .role(Role::Button)
                            .tab_index(0)
                            .aria_label(if russian() {
                                format!("Показать в календаре в {}", time(a.t))
                            } else {
                                format!("Show in calendar at {}", time(a.t))
                            })
                            .focus_visible(|b| b.bg(rgb(ACTIVE)))
                            .text_color(self.ink(a).mark)
                            .child(day_stamp(original, self.day))
                            .tooltip({
                                let label = range_text(original);
                                move |w, cx| Tooltip::new(label.clone()).build(w, cx)
                            })
                            .on_click(cx.listener({
                                let minute = a.t;
                                move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    if s.mode == Mode::Month {
                                        s.switch(Mode::Day, cx);
                                    }
                                    s.selected = Some(id);
                                    s.scroll_to(minute - 90);
                                    cx.notify()
                                }
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(a.done, |b| b.line_through().text_color(rgb(MUTED)))
                            .child(a.n.clone()),
                    )
                    .when(!narrow, |v| {
                        v.child(
                            div()
                                .text_size(ui(12.))
                                .text_color(rgb(MUTED))
                                .child(duration(a.l)),
                        )
                    })
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.draft.is_none() {
                            s.edit_from(task.clone(), Some(motion::Source::Agenda), w, cx)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e, _, cx| s.item_menu(id, e, cx)),
                    ),
            )
        }
        let tasks: Vec<_> = self
            .visible()
            .items
            .iter()
            .filter(|a| a.d.is_none() && !a.done && self.matches(a))
            .collect();
        let total = tasks.iter().map(|t| t.l).sum::<i32>();
        list = list.child(
            row()
                .mt(ui(if compact { 12. } else { 26. }))
                .mb_2()
                .child(heading(if self.draft.is_some() {
                    tr("Plan", "План")
                } else {
                    tr("Unscheduled", "Без времени")
                }))
                .child(space())
                .when(total > 0, |b| {
                    b.child(
                        div()
                            .text_size(ui(12.))
                            .text_color(rgb(MUTED))
                            .child(duration(total)),
                    )
                }),
        );
        if self.draft.is_some() {
            for t in self.visible().items.iter().filter(|t| {
                t.d.is_some()
                    && self
                        .data
                        .items
                        .iter()
                        .any(|a| a.id == t.id && a.d.is_none())
            }) {
                list = list.child(
                    col()
                        .py_2()
                        .flex_shrink_0()
                        .child(div().truncate().child(t.n.clone()))
                        .child(div().text_color(rgb(MUTED)).child(format!(
                            "{} · {} – {}",
                            short(t.d.unwrap()),
                            time(t.t),
                            time(t.t + t.l)
                        ))),
                )
            }
        } else {
            list = list.child(
                div().mt_1().mb_1().flex_shrink_0().child(
                    Input::new(&self.quick)
                        .prefix(icon(IconName::Plus))
                        .appearance(false)
                        .bg(rgb(PANEL))
                        .border_1()
                        .rounded(ui(6.))
                        .border_color(rgb(LINE))
                        .text_color(rgb(TEXT)),
                ),
            );
            for a in tasks {
                let task = a.clone();
                let tip = task.n.clone();
                let id = task.id;
                list = list.child(
                    self.block(row().id(("queue", id)), a, cx)
                        .child(self.motion.location(id))
                        .tooltip(move |w, cx| {
                            Tooltip::new(if russian() {
                                format!("{} · Перетащите в календарь", tip)
                            } else {
                                format!("{} · Drag to the calendar", tip)
                            })
                            .build(w, cx)
                        })
                        .gap_2()
                        .h(ui(if compact { 32. } else { 42. }))
                        .flex_shrink_0()
                        .border_b_1()
                        .border_color(rgb(LINE))
                        .cursor_pointer()
                        .when(self.picked == Some(id), |b| b.bg(rgb(ACTIVE)))
                        .hover(|b| b.bg(rgb(HOVER)))
                        .child(
                            row()
                                .id(("queue-check", id))
                                .justify_center()
                                .w(ui(18.))
                                .h(ui(30.))
                                .text_color(rgb(MUTED))
                                .child(
                                    icon(IconName::Circle)
                                        .size(ui(15.))
                                        .text_color(self.tag_color(a)),
                                )
                                .hover(|b| b.text_color(rgb(TEXT)))
                                .tooltip(|w, cx| {
                                    Tooltip::new(tr("Mark complete", "Завершить")).build(w, cx)
                                })
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    let mut next = s.data.clone();
                                    if let Some(t) = next.items.iter_mut().find(|t| t.id == id) {
                                        t.done = true;
                                        s.commit(next, cx)
                                    }
                                })),
                        )
                        .child(div().flex_1().truncate().child(a.n.clone()))
                        .child(
                            div()
                                .text_color(rgb(MUTED))
                                .text_size(ui(12.))
                                .child(duration(a.l)),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e, w, cx| {
                                s.focus.focus(w, cx);
                                if s.mode == Mode::Month {
                                    s.pick_task(&task, cx)
                                } else {
                                    s.start(e, Some(task.clone()), cx)
                                }
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |s, e, _, cx| s.item_menu(id, e, cx)),
                        ),
                )
            }
        }
        let mut footer = col().flex_shrink_0();
        if let Some(draft) = &self.draft {
            let next = draft.clone();
            footer = footer.child(
                row()
                    .mt_3()
                    .gap_2()
                    .child(
                        button("cancel", tr("Cancel", "Отмена"), false)
                            .on_click(cx.listener(|s, _, _, cx| s.undo(cx))),
                    )
                    .child(
                        button("apply", tr("Accept", "Принять"), true)
                            .on_click(cx.listener(move |s, _, _, cx| s.commit(next.clone(), cx))),
                    ),
            )
        } else if let Some(t) = self.data.items.iter().find(|a| Some(a.id) == self.picked) {
            let task = t.clone();
            footer = footer
                .child(
                    div()
                        .mt_3()
                        .text_size(ui(13.))
                        .text_color(rgb(MUTED))
                        .child(tr(
                            "Pick a time in the calendar",
                            "Выберите время в календаре",
                        )),
                )
                .child(
                    row()
                        .mt_2()
                        .child(
                            button("edit-picked", tr("Edit", "Изменить"), false).on_click(
                                cx.listener(move |s, _, w, cx| s.edit(task.clone(), w, cx)),
                            ),
                        )
                        .child(button("deselect", tr("Cancel", "Отмена"), false).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.picked = None;
                                cx.notify()
                            }),
                        )),
                )
        } else if total > 0 && self.quick_edit.is_none() {
            list = list.child(
                outline(button(
                    "plan",
                    tr("Suggest a plan", "Предложить план"),
                    false,
                ))
                .mt_3()
                .child(icon(IconName::ArrowRight).size(ui(14.)))
                .on_click(cx.listener(|s, _, _, cx| s.plan(cx))),
            )
        }
        col()
            .h_full()
            .w(ui(agenda_width(narrow)))
            .flex_shrink_0()
            .border_l_1()
            .border_color(rgb(LINE))
            .pl(ui(if narrow { 14. } else { 22. }))
            .pb(ui(if compact { 8. } else { 16. }))
            .child(
                row()
                    .h(ui(if compact { 48. } else { calendar::HEAD }))
                    .flex_shrink_0()
                    .gap_2()
                    .child(
                        div()
                            .text_size(ui(if narrow { 23. } else { 27. }))
                            .line_height(ui(34.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.accent())
                            .child(format!("{:02}", date(self.day).day())),
                    )
                    .child(
                        col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(ui(if narrow { 14. } else { 16. }))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(WEEK[weekday(self.day)]),
                            )
                            .child(
                                div()
                                    .text_color(rgb(MUTED))
                                    .text_size(ui(12.))
                                    .line_height(ui(16.))
                                    .child(format!(
                                        "{} · {}",
                                        if self.filter == Filter::All {
                                            tr("Busy", "Занято")
                                        } else {
                                            tr("Filtered", "По фильтру")
                                        },
                                        duration(scheduled)
                                    )),
                            ),
                    )
                    .child(space())
                    .child(
                        tool(
                            "add-on-date",
                            IconName::Plus,
                            tr("Add to selected day", "Добавить на выбранный день"),
                            false,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.create(Some(s.day), None, w, cx))),
                    ),
            )
            .child(
                col()
                    .id("agenda-list")
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&self.browse.agenda)
                    .overflow_y_scroll()
                    .child(list),
            )
            .child(footer)
            .when(self.draft.is_none(), |s| {
                s.child(self.breakdown(narrow, cx))
            })
    }

    fn find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Tasks {
            self.focus_library(w, cx);
            return;
        }
        self.query.clear();
        self.hit = 0;
        self.overlay = Some(Overlay::Search);
        self.search.update(cx, |v, cx| {
            v.set_value("", w, cx);
            v.focus(w, cx)
        });
        cx.notify()
    }
    fn results(&self) -> Vec<&Task> {
        let mut rows: Vec<_> = self
            .data
            .items
            .iter()
            .filter(|a| {
                a.n.to_lowercase().contains(&self.query)
                    || self.data.tags.iter().any(|t| {
                        a.tags.contains(&t.id) && t.name.to_lowercase().contains(&self.query)
                    })
            })
            .collect();
        rows.sort_by_key(|a| (a.done, a.d.is_none(), a.d, a.t));
        rows
    }
    pub(super) fn open_result(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(task) = self.results().get(self.hit).copied().cloned() {
            if !self.matches(&task) {
                self.filter = Filter::All
            }
            self.show_task(&task, cx)
        }
    }
    fn search_panel(&self, cx: &mut Context<Self>) -> Div {
        let rows = self.results();
        let mut list = panel(480.).child(
            Input::new(&self.search)
                .appearance(false)
                .prefix(icon(IconName::Search))
                .cleanable(true),
        );
        if rows.is_empty() {
            return list.child(tr("No matches", "Нет совпадений"));
        }
        let total = rows.len();
        let top = self.hit.saturating_sub(6);
        for (ix, t) in rows.into_iter().enumerate().skip(top).take(7) {
            list = list.child(
                row()
                    .gap_2()
                    .id(("result", ix))
                    .h(ui(38.))
                    .px_2()
                    .cursor_pointer()
                    .rounded(ui(5.))
                    .when(ix == self.hit, |b| b.bg(rgb(ACTIVE)))
                    .hover(|b| b.bg(rgb(HOVER)))
                    .child(mark(self.tag_color(t)))
                    .child(div().truncate().flex_1().child(t.n.clone()))
                    .child(
                        div().text_color(rgb(MUTED)).child(
                            t.d.map(|d| format!("{} · {}", short(d), time(t.t)))
                                .unwrap_or_else(|| tr("Unscheduled", "Без времени").into()),
                        ),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.hit = ix;
                        s.open_result(w, cx)
                    })),
            )
        }
        list.child(
            row()
                .text_size(ui(12.))
                .text_color(rgb(MUTED))
                .child(if russian() {
                    format!("{} из {total}", self.hit + 1)
                } else {
                    format!("{} of {total}", self.hit + 1)
                })
                .child(space())
                .child(tr(
                    "↑ ↓   Select      Enter   Open",
                    "↑ ↓   Выбрать      Enter   Открыть",
                )),
        )
    }
    fn settings(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let viewport = w.viewport_size();
        let width = f32::from(viewport.width) / self.scale;

        let inset = if width < 1160. { 18. } else { 30. };
        let nav_width = (width * 0.16).clamp(184., 256.);
        let gap = (width * 0.026).clamp(24., 48.);
        let rhythm = 12.;
        let available = width - nav_width - 2. * inset;
        let controls = (available * 0.36).clamp(326., 480.);
        let labels = [
            tr("General", "Общие"),
            tr("Calendar", "Календарь"),
            tr("Appearance", "Оформление"),
            tr("Data", "Данные"),
            tr("Shortcuts", "Клавиши"),
        ];
        let title = |label| {
            row().h(ui(76.)).flex_shrink_0().child(
                div()
                    .text_size(ui(21.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label),
            )
        };
        let nav = col()
            .w(ui(nav_width))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(rgb(LINE))
            .px(ui(14.))
            .gap(ui(4.))
            .child(title(tr("Settings", "Настройки")).pl(ui(10.)))
            .children(labels.into_iter().enumerate().map(|(i, name)| {
                let active = i == self.settings_tab;
                row()
                    .id(("settings-page", i))
                    .role(Role::Button)
                    .tab_index(0)
                    .aria_label(name)
                    .aria_toggled(active.into())
                    .h(ui(41.))
                    .rounded(ui(theme::CONTROL))
                    .px(ui(11.))
                    .gap(ui(11.))
                    .cursor_pointer()
                    .text_color(rgb(if active { TEXT } else { 0xbcbcbc }))
                    .border_1()
                    .border_color(if active {
                        self.accent().opacity(0.65)
                    } else {
                        rgba(0)
                    })
                    .focus_visible(|v| v.border_color(rgb(TEXT)))
                    .hover(|v| v.bg(rgb(HOVER)))
                    .child(glyphs::thin(
                        [
                            IconName::Settings,
                            IconName::Calendar,
                            IconName::Columns3,
                            IconName::Database,
                            IconName::Keyboard,
                        ][i],
                    ))
                    .child(name)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.settings_tab = i;
                        cx.notify()
                    }))
            }));
        let page = |body: Stateful<Div>| {
            row().flex_1().min_h_0().items_stretch().child(nav).child(
                col()
                    .min_w_0()
                    .flex_1()
                    .px(ui(inset))
                    .child(title(labels[self.settings_tab]))
                    .child(body),
            )
        };
        if self.settings_tab <= 1 || self.settings_tab == 3 {
            if self.settings_tab <= 1 {
                return page(self.general_settings(cx));
            }
            let mut tools = row().gap_2().flex_wrap().child(self.data_button(
                "db-check",
                if self.checking {
                    tr("Checking…", "Проверка…")
                } else {
                    tr("Check database integrity", "Проверить целостность базы")
                },
                self.checking,
                cx,
                |s, cx| {
                    s.confirm_clear = false;
                    s.check_database(cx)
                },
            ));
            if self.data.demo {
                tools = tools.child(self.data_button(
                    "clear",
                    if self.confirm_clear {
                        tr("Cancel", "Отмена")
                    } else {
                        tr("Remove sample data", "Убрать примеры")
                    },
                    false,
                    cx,
                    |s, cx| {
                        s.confirm_clear = !s.confirm_clear;
                        cx.notify();
                    },
                ));
            }
            let mut details = col()
                .gap(ui(8.))
                .child(theme::section(tr("Maintenance", "Обслуживание")))
                .child(tools);
            if self.data.demo && self.confirm_clear {
                details = details.child(
                    row()
                        .gap_2()
                        .flex_wrap()
                        .child(tr("Remove sample data?", "Удалить примеры?"))
                        .child(self.data_button(
                            "confirm-clear",
                            tr("Delete", "Удалить"),
                            false,
                            cx,
                            |s, cx| {
                                if !s.confirm_clear || !s.data.demo {
                                    return;
                                }
                                s.confirm_clear = false;
                                let mut data = s.data.clone();
                                data.demo = false;
                                data.items.retain(|a| a.id >= 19);
                                if s.save(data, cx) {
                                    s.close(cx)
                                }
                            },
                        )),
                );
            }
            return page(self.storage_settings(details, cx));
        }
        let pane = col()
            .gap(ui(rhythm))
            .flex_shrink_0()
            .child(theme::section(tr("Week view", "Вид недели")))
            .child(
                row()
                    .bg(rgb(PANEL))
                    .p_1()
                    .rounded(ui(theme::CONTROL))
                    .gap_1()
                    .children(
                        [
                            (false, tr("Columns", "Колонки")),
                            (true, tr("Rows", "Дорожки")),
                        ]
                        .into_iter()
                        .map(|(across, title)| {
                            button(
                                ("style", across as usize),
                                title,
                                self.prefs.tracks == across,
                            )
                            .flex_1()
                            .px_1()
                            .role(Role::Button)
                            .tab_index(0)
                            .focus_visible(|b| b.border_color(rgb(TEXT)))
                            .aria_toggled((self.prefs.tracks == across).into())
                            .when(self.prefs.tracks == across, |b| b.text_color(self.accent()))
                            .child(icon(if across {
                                IconName::Rows3
                            } else {
                                IconName::Columns3
                            }))
                            .on_click(cx.listener(move |s, _, _, cx| s.set_tracks(across, cx)))
                        }),
                    ),
            )
            .child(
                row()
                    .mt_2()
                    .child(tr("Interface scale", "Масштаб интерфейса"))
                    .child(space())
                    .child(
                        tool(
                            "ui-smaller",
                            IconName::Minus,
                            tr("Decrease interface scale", "Уменьшить интерфейс"),
                            false,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.resize_interface(-1, w, cx))),
                    )
                    .child(
                        button(
                            "ui-reset",
                            format!(
                                "{:.0}%",
                                100. * self.scale / display_scale(w.viewport_size(), 0)
                            ),
                            false,
                        )
                        .tooltip(|w, cx| {
                            Tooltip::new(tr("Reset to 100%   Ctrl 0", "Вернуть 100%   Ctrl 0"))
                                .build(w, cx)
                        })
                        .on_click(cx.listener(|s, _, w, cx| s.resize_interface(0, w, cx))),
                    )
                    .child(
                        tool(
                            "ui-bigger",
                            IconName::Plus,
                            tr("Increase interface scale", "Увеличить интерфейс"),
                            false,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.resize_interface(1, w, cx))),
                    ),
            )
            .child(
                row()
                    .child(tr("Time scale", "Шкала времени"))
                    .child(space())
                    .child(
                        tool(
                            "minus",
                            IconName::Minus,
                            tr("Zoom out", "Уменьшить шкалу"),
                            false,
                        )
                        .on_click(cx.listener(|s, _, _, cx| s.zoom(-1, cx))),
                    )
                    .child(
                        button("reset", format!("{}%", 100 + self.prefs.zoom * 10), false)
                            .on_click(cx.listener(|s, _, _, cx| s.zoom(-s.prefs.zoom, cx))),
                    )
                    .child(
                        tool(
                            "plus",
                            IconName::Plus,
                            tr("Zoom in", "Увеличить шкалу"),
                            false,
                        )
                        .on_click(cx.listener(|s, _, _, cx| s.zoom(1, cx))),
                    ),
            )
            .child(
                setting_switch(
                    "tiles",
                    tr("Event tiles", "Плитки событий"),
                    self.prefs.tiles,
                    self.accent(),
                    self.prefs.motion,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.prefs.tiles = !s.prefs.tiles;
                    s.write_prefs(cx)
                })),
            )
            .child(
                setting_switch(
                    "motion",
                    tr("Animations", "Анимации"),
                    self.prefs.motion,
                    self.accent(),
                    self.prefs.motion,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.prefs.motion = !s.prefs.motion;
                    s.write_prefs(cx)
                })),
            )
            .child(theme::section(tr("Accent color", "Цвет акцента")))
            .child(
                row()
                    .gap_2()
                    .children(theme::ACCENTS.iter().enumerate().map(|(i, &(name, hex))| {
                        let active = i == self.prefs.accent;
                        row()
                            .id(("accent", i))
                            .size(ui(38.))
                            .justify_center()
                            .rounded(ui(6.))
                            .role(Role::Button)
                            .tab_index(0)
                            .aria_label(name)
                            .aria_toggled(active.into())
                            .cursor_pointer()
                            .hover(|b| b.bg(rgb(HOVER)))
                            .focus_visible(|b| b.bg(rgb(ACTIVE)))
                            .tooltip(move |w, cx| Tooltip::new(name).build(w, cx))
                            .child(
                                row()
                                    .size(ui(18.))
                                    .rounded_full()
                                    .bg(rgb(hex))
                                    .justify_center()
                                    .when(active, |b| {
                                        b.child(icon(IconName::Check).text_color(rgb(0)))
                                    }),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.prefs.accent = i;
                                s.write_prefs(cx)
                            }))
                    }))
                    .child(space())
                    .child(
                        div().text_color(self.accent()).child(
                            theme::ACCENTS
                                .get(self.prefs.accent)
                                .unwrap_or(&theme::ACCENTS[0])
                                .0,
                        ),
                    ),
            );
        let shortcuts = [
            (tr("Search", "Найти"), "Ctrl K"),
            (tr("Today", "Сегодня"), "T"),
            (tr("Create", "Создать"), "Ctrl N"),
            (tr("Settings", "Настройки"), "Ctrl ,"),
            (
                tr("Change settings section", "Сменить раздел настроек"),
                "Ctrl Tab",
            ),
            (
                tr("Previous / next period", "Назад / вперёд по календарю"),
                "←  /  →",
            ),
            (tr("Save event", "Сохранить событие"), "Ctrl Enter"),
            (tr("Zoom", "Масштаб"), "Ctrl −  /  +"),
            (tr("Undo", "Отменить действие"), "Ctrl+Z"),
            (tr("Redo", "Повторить действие"), "Ctrl+Shift+Z / Ctrl+Y"),
            (tr("Save edits", "Сохранить правки"), "Ctrl+S"),
            (tr("Auto scale", "Автомасштаб"), "Ctrl 0"),
        ];
        if self.settings_tab == 4 {
            return page(
                col()
                    .id("shortcut-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(shortcuts.into_iter().map(|(label, key)| {
                        row()
                            .h(ui(54.))
                            .flex_shrink_0()
                            .border_b_1()
                            .border_color(rgb(LINE))
                            .child(label)
                            .child(space())
                            .child(
                                div()
                                    .rounded(ui(6.))
                                    .border_1()
                                    .border_color(rgb(CARD_BORDER))
                                    .px(ui(10.))
                                    .py(ui(3.))
                                    .text_size(ui(13.))
                                    .child(key),
                            )
                    })),
            );
        }
        let stacked = available < 860.;
        let sample_width = if stacked {
            available
        } else {
            available - controls - gap
        };
        let left = col()
            .w(ui(if stacked { available } else { controls }))
            .flex_shrink_0()
            .gap(ui(rhythm))
            .child(pane);
        let right = col()
            .when(!stacked, |v| v.flex_1())
            .min_w_0()
            .gap(ui(rhythm))
            .child(theme::section(tr("Week preview", "Предпросмотр недели")))
            .child(theme::reveal(
                self.week_sample(sample_width),
                match (self.prefs.tracks, self.prefs.tiles) {
                    (true, true) => "preview-rows",
                    (false, true) => "preview-columns",
                    (true, false) => "preview-row-lines",
                    (false, false) => "preview-column-lines",
                },
                self.prefs.motion && !cx.reduce_motion(),
            ));
        page(
            col()
                .id("preferences")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .when(stacked, |v| v.flex_col())
                        .w_full()
                        .flex_shrink_0()
                        .pt(ui(8.))
                        .pb(ui(24.))
                        .gap(ui(gap))
                        .child(left)
                        .child(right),
                ),
        )
    }

    fn check_database(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        cx.notify();
        let root = self.root.clone();
        let check = cx
            .background_executor()
            .spawn(async move { model::check(&root) });
        cx.spawn(async move |this, cx| {
            let result = check.await;
            let _ = this.update(cx, |s, cx| {
                s.checking = false;
                let message = match result {
                    Ok(r) if r == s.revision => tr(
                        "Check complete. No errors found",
                        "Проверка завершена. Ошибок нет",
                    ),
                    Ok(_) => tr(
                        "The revision changed. Run the check again",
                        "Ревизия изменилась. Повторите проверку",
                    ),
                    Err(_) => tr(
                        "Could not verify database integrity",
                        "Не удалось подтвердить целостность базы",
                    ),
                };
                s.notice(message.into(), cx);
            });
        })
        .detach();
    }
    pub(super) fn item_menu(&mut self, id: u64, e: &MouseDownEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.draft.is_some() {
            return;
        }
        if self.quick_edit.is_some() {
            self.motion.menu_point = Some(e.position);
            self.quick_delete(id, cx);
            return;
        }
        self.motion.menu_point = Some(e.position);
        self.overlay = Some(Overlay::Menu(
            id,
            f32::from(e.position.x) as i32,
            f32::from(e.position.y) as i32,
        ));
        cx.notify();
    }
    fn context(&self, id: u64, cx: &mut Context<Self>) -> Div {
        let Some(t) = self.data.items.iter().find(|t| t.id == id) else {
            return panel(300.);
        };
        let mut pane = col()
            .w(ui(248.))
            .p(ui(6.))
            .gap(ui(2.))
            .rounded(ui(13.))
            .border_1()
            .border_color(rgb(CARD_BORDER))
            .bg(rgb(PANEL))
            .shadow_lg()
            .child(
                row()
                    .h(ui(32.))
                    .gap(ui(10.))
                    .px(ui(12.))
                    .text_size(ui(13.))
                    .text_color(rgb(MUTED))
                    .child(mark(self.ink(t).mark))
                    .child(div().min_w_0().truncate().child(t.n.clone())),
            );
        for (i, text) in [
            tr("Edit", "Изменить"),
            if t.done {
                tr("Mark incomplete", "Вернуть в работу")
            } else {
                tr("Mark complete", "Завершить")
            },
            if t.d.is_some() {
                tr("Remove from calendar", "Убрать из календаря")
            } else {
                tr("Schedule", "Назначить время")
            },
            tr("Delete", "Удалить"),
        ]
        .into_iter()
        .enumerate()
        {
            let task = t.clone();
            if i == 0 || i == 3 {
                pane = pane.child(div().mx(ui(8.)).my(ui(3.)).h(px(1.)).bg(rgb(LINE)));
            }
            let glyph = [
                IconName::Pencil,
                if t.done {
                    IconName::Undo2
                } else {
                    IconName::CircleCheck
                },
                if t.d.is_some() {
                    IconName::CalendarMinus
                } else {
                    IconName::CalendarDays
                },
                IconName::Trash,
            ][i];
            pane = pane.child(
                row()
                    .id(("action", i))
                    .role(Role::Button)
                    .tab_index(0)
                    .aria_label(text)
                    .cursor_pointer()
                    .h(ui(35.))
                    .px(ui(9.))
                    .gap(ui(11.))
                    .rounded(ui(7.))
                    .text_size(ui(14.))
                    .focus_visible(|v| v.bg(rgb(ACTIVE)))
                    .hover(move |v| v.bg(rgb(if i == 3 { 0x211313 } else { HOVER })))
                    .when(i == 3, |b| b.text_color(rgb(0xe4a29a)))
                    .child(glyphs::thin(glyph))
                    .child(text)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.close(cx);
                        let mut next = task.clone();
                        match i {
                            0 => match s.mode {
                                Mode::Tasks => {
                                    s.edit_from(next, Some(motion::Source::Tasks), w, cx)
                                }
                                Mode::Month => {
                                    s.edit_from(next, Some(motion::Source::Month), w, cx)
                                }
                                _ => s.edit(next, w, cx),
                            },
                            1 => {
                                next.done = !next.done;
                                s.put(next, cx)
                            }
                            2 if next.d.is_some() => {
                                next.d = None;

                                s.put(next, cx)
                            }
                            2 => s.show_task(&next, cx),
                            _ => {
                                s.remove_item(id, cx);
                            }
                        }
                    })),
            )
        }
        pane
    }
    fn weekdays() -> Div {
        row()
            .flex_shrink_0()
            .h(ui(40.))
            .text_color(rgb(MUTED))
            .children(
                WD.iter()
                    .map(|name| row().flex_1().justify_center().child(*name)),
            )
    }
    fn month_view(&self, first: i32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let first = day_id(date(first).with_day(1).unwrap());
        let next = shift_month(first, 1);
        let start = monday(first);
        let weeks = (next - start + 6) / 7;
        let mut view = col().flex_1().h_full().min_w_0().overflow_hidden();
        let narrow = f32::from(w.viewport_size().width) / self.scale < 1160.;
        let side = if self.prefs.hidden {
            0.
        } else {
            agenda_width(narrow) + GAP
        };
        let cell_width = (f32::from(w.viewport_size().width) / self.scale
            - side
            - if narrow { 28. } else { 44. })
            / 7.;
        let capacity = month_capacity(f32::from(w.viewport_size().height) / self.scale, weeks);
        let mut days = vec![Vec::new(); (weeks * 7) as usize];
        for task in &self.visible().items {
            if let Some(first_day) = task.d
                && self.matches(task)
            {
                for d in first_day.max(start)..start + weeks * 7 {
                    let Some(part) = task.segment(d) else { break };
                    days[(d - start) as usize].push((task, part));
                }
            }
        }
        let current = today();
        for r in 0..weeks {
            let mut line = row()
                .items_stretch()
                .flex_1()
                .min_h_0()
                .border_t_1()
                .border_color(rgb(LINE));
            for i in 0..7 {
                let d = start + r * 7 + i;
                let index = (r * 7 + i) as usize;
                let tasks = &mut days[index];
                tasks.sort_unstable_by_key(|(_, a)| a.t);
                let shown = capacity.min(tasks.len());
                let extra = tasks.len() - shown;
                let mut cell = col()
                    .id(("month", index))
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .cursor_pointer()
                    .text_color(rgb(if d < first || d >= next {
                        0x717171
                    } else {
                        TEXT
                    }))
                    .hover(|b| b.bg(rgb(HOVER)))
                    .px(ui(7.))
                    .when(i > 0, |v| v.border_l_1().border_color(rgb(LINE)))
                    .when(self.day == d, |b| {
                        b.relative().child(
                            div()
                                .absolute()
                                .inset(px(2.))
                                .border_1()
                                .border_color(self.accent())
                                .rounded(ui(theme::CONTROL)),
                        )
                    })
                    .child(
                        row()
                            .h(ui(30.))
                            .flex_shrink_0()
                            .px_1()
                            .child(
                                div()
                                    .when(d == current, |b| {
                                        b.text_color(self.accent()).font_weight(FontWeight::BOLD)
                                    })
                                    .text_size(ui(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(date(d).day().to_string()),
                            )
                            .child(space())
                            .when(extra > 0, |v| {
                                v.child(
                                    row()
                                        .id(("more", index))
                                        .px_1()
                                        .h_full()
                                        .text_size(ui(12.))
                                        .text_color(self.accent())
                                        .child(format!("+{extra}"))
                                        .tooltip(move |w, cx| {
                                            Tooltip::new(tr(
                                                "Show all events for this day",
                                                "Открыть все записи дня",
                                            ))
                                            .build(w, cx)
                                        })
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            cx.stop_propagation();
                                            s.day = d;
                                            s.switch(Mode::Day, cx)
                                        })),
                                )
                            })
                            .when(extra == 0 && !tasks.is_empty() && cell_width >= 120., |v| {
                                v.child(
                                    div().text_size(ui(12.)).text_color(rgb(MUTED)).child(
                                        duration(crate::occupied(tasks.iter().map(|(_, a)| a))),
                                    ),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                        s.day = d;
                        s.selected = None;
                        if e.click_count() > 1 {
                            s.switch(Mode::Day, cx)
                        }
                        cx.notify()
                    }));
                for (a, _) in tasks.iter().take(shown) {
                    let t = (*a).clone();
                    let ink = if a.done { Ink::new(None) } else { self.ink(a) };
                    cell = cell.child(
                        row()
                            .id(("month-event", t.id))
                            .child(self.motion.location(t.id))
                            .when(
                                d == self.day && self.motion.tracks(t.id, motion::Source::Month),
                                |v| v.child(self.motion.card()),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |s, e, _, cx| s.item_menu(t.id, e, cx)),
                            )
                            .text_color(rgb(TEXT))
                            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                                s.link_hover(t.id, *over, cx)
                            }))
                            .when(!self.prefs.tiles && self.pointed == Some(t.id), |v| {
                                v.bg(ink.hover)
                            })
                            .tooltip({
                                let tip = format!("{} · {}", range_text(&t), t.n);
                                move |w, cx| Tooltip::new(tip.clone()).build(w, cx)
                            })
                            .h(ui(21.))
                            .mb(ui(5.))
                            .flex_shrink_0()
                            .gap_1()
                            .px_1()
                            .rounded(ui(4.))
                            .text_size(ui(12.))
                            .cursor_pointer()
                            .when(self.prefs.tiles, |b| {
                                b.bg(if self.pointed == Some(t.id) {
                                    ink.hover
                                } else {
                                    ink.surface
                                })
                                .border_1()
                                .border_color(ink.edge)
                            })
                            .when(self.quick_edit.is_some(), |b| {
                                b.relative()
                                    .border_0()
                                    .child(quick::edit_outline(self.prefs.motion))
                            })
                            .hover(move |b| b.bg(ink.hover))
                            .when(cell_width >= 125., |v| {
                                v.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(ink.secondary)
                                        .child(day_stamp(&t, d)),
                                )
                            })
                            .when(cell_width < 125., |v| v.child(mark(ink.mark)))
                            .child(
                                div()
                                    .truncate()
                                    .when(t.done, |b| b.line_through())
                                    .child(t.n.clone()),
                            )
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                if s.draft.is_none() {
                                    s.day = d;
                                    s.edit_from(t.clone(), Some(motion::Source::Month), w, cx)
                                }
                            })),
                    )
                }
                line = line.child(cell)
            }
            view = view.child(line);
        }
        view
    }
    fn resize_interface(&mut self, dir: i32, w: &mut Window, cx: &mut Context<Self>) {
        let adjust = if dir == 0 {
            0
        } else {
            let base = display_scale(w.viewport_size(), 0);
            (((self.scale / base - 1.) * 20.).round() as i32 + dir).clamp(-6, 6)
        };
        if dir != 0 && (display_scale(w.viewport_size(), adjust) - self.scale).abs() < 0.001 {
            self.notice(
                tr(
                    "Scale limit reached for this window size",
                    "Достигнут предел для этого размера окна",
                )
                .into(),
                cx,
            );
            return;
        }
        self.prefs.interface = adjust;
        self.rescale(w, cx);
        self.write_prefs(cx)
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            self.recovery_key(&e.keystroke.key, w, cx);
            cx.stop_propagation();
            return;
        }
        let key = e.keystroke.key.as_str();
        let control = e.keystroke.modifiers.control || e.keystroke.modifiers.platform;
        if control
            && self.quick_edit.is_some()
            && self.overlay.is_none()
            && self.editor.is_none()
            && self.journal.is_none()
            && matches!(key, "s" | "ы")
        {
            self.end_quick(true, cx);
            cx.stop_propagation();
            return;
        }
        if control && key == "enter" && self.editor.is_some() {
            self.submit_editor(w, cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.date_menu.take().is_some() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.editor.as_mut().is_some_and(Editor::dismiss_picker) {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if key == "escape" {
            if self.journal.is_some() || self.editor.is_some() || self.overlay.is_some() {
                self.close(cx)
            } else if self.quick_edit.is_some() && self.gesture.is_none() {
                self.toggle_quick_edit(cx)
            } else if self.settings_open {
                self.settings_open = false;
                self.confirm_clear = false;
            } else if self.gesture.take().is_none() {
                self.picked = None;
                self.draft = None;
                self.selected = None;
            }
            self.focus.focus(w, cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.overlay == Some(Overlay::Search) && matches!(key, "up" | "down") {
            let n = self.results().len().max(1);
            self.hit = (self.hit + if key == "up" { n - 1 } else { 1 }) % n;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if control && matches!(key, "=" | "+" | "-" | "0") && self.editor.is_none() {
            self.resize_interface(
                match key {
                    "-" => -1,
                    "0" => 0,
                    _ => 1,
                },
                w,
                cx,
            );
            cx.stop_propagation();
            return;
        }
        if self.journal.is_some() || self.editor.is_some() || self.overlay.is_some() {
            return;
        }
        if control && matches!(key, "," | "б") && self.draft.is_none() && self.quick_edit.is_none()
        {
            self.settings_open = !self.settings_open;
            self.focus.focus(w, cx);
            self.close(cx);
            cx.stop_propagation();
            return;
        }
        if control
            && !self.settings_open
            && !e.keystroke.modifiers.alt
            && let Some(action) = HistoryAction::shortcut(key, e.keystroke.modifiers.shift)
            && !w
                .context_stack()
                .iter()
                .any(|context| context.contains("Input"))
        {
            self.navigate_history(action, cx);
            cx.stop_propagation();
            return;
        }
        if self.settings_open {
            if control && key == "tab" {
                self.settings_tab =
                    (self.settings_tab + if e.keystroke.modifiers.shift { 4 } else { 1 }) % 5;
                self.focus.focus(w, cx);
                cx.notify();
                cx.stop_propagation();
            }
            return;
        }
        if control && matches!(key, "k" | "л" | "f" | "а") && self.draft.is_none() {
            self.find(w, cx)
        } else if control && matches!(key, "n" | "т") {
            self.create((self.mode != Mode::Tasks).then_some(self.day), None, w, cx)
        } else if matches!(key, "left" | "right")
            && !control
            && !e.keystroke.modifiers.alt
            && self.mode != Mode::Tasks
            && self.gesture.is_none()
            && !self.quick.focus_handle(cx).is_focused(w)
        {
            self.step(if key == "left" { -1 } else { 1 }, cx)
        } else if !self.focus.is_focused(w) || control || e.keystroke.modifiers.alt {
            return;
        } else {
            match key {
                "t" | "е" => self.jump_today(cx),

                "n" | "т" if self.draft.is_none() => {
                    if self.mode == Mode::Tasks {
                        self.create(None, None, w, cx)
                    } else {
                        self.settings_open = false;
                        self.prefs.hidden = false;
                        self.quick.update(cx, |q, cx| q.focus(w, cx));
                        cx.notify()
                    }
                }
                _ => return,
            }
        }
        cx.stop_propagation()
    }
}
impl Render for Planner {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.motion.reset_cards();
        let animate = self.prefs.motion && !cx.reduce_motion();
        self.browse.update(
            self.mode,
            self.day,
            self.filter,
            self.settings_open,
            animate,
            w,
        );
        if self.gesture.is_some() {
            self.browse.hold_position();
        }
        let modal = self.journal.is_some() || self.editor.is_some() || self.overlay.is_some();
        let narrow = w.viewport_size().width < px(1160. * self.scale);
        if w.focused(cx).is_none()
            || (!modal && self.motion.retiring.is_some() && !self.focus.is_focused(w))
        {
            self.focus.focus(w, cx)
        }
        let inset = if narrow { 14. } else { 22. };
        let mut root = col()
            .relative()
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .bg(rgb(0))
            .text_color(rgb(TEXT))
            .font_family("Noto Sans")
            .text_size(ui(14.))
            .line_height(ui(20.))
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s, e, _, cx| s.drag_task(e, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_drag))
            .child(
                div()
                    .px(ui(inset))
                    .flex_shrink_0()
                    .child(self.header(w, cx)),
            );

        if self.settings_open || !matches!(self.mode, Mode::Week | Mode::Month) {
            self.clear_pages();
        }
        if self.settings_open {
            root = root.child(theme::reveal(
                self.settings(w, cx),
                [
                    "settings-general",
                    "settings-calendar",
                    "settings-appearance",
                    "settings-data",
                    "settings-keys",
                ][self.settings_tab],
                animate,
            ));
        } else if self.mode == Mode::Tasks {
            root = root.child(row().flex_1().min_h_0().child(self.render_library(w, cx)))
        } else {
            let width = f32::from(w.viewport_size().width) / self.scale
                - 2. * inset
                - if self.prefs.hidden {
                    0.
                } else {
                    GAP + agenda_width(narrow)
                };
            let mut body = row().flex_1().min_h_0().gap(ui(GAP));
            body = if self.mode == Mode::Month {
                let layers = self.period_layers(w, cx);
                let grids = layers
                    .into_iter()
                    .map(|(day, offset)| (offset, self.month_view(day, w, cx)))
                    .collect();
                body.child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(Self::weekdays())
                        .child(calendar::pages::stack(grids, false)),
                )
            } else if self.mode == Mode::Day {
                let panel = (width * 0.34).clamp(258., 448.);
                body.child(self.timeline(width - panel - GAP, &[(self.day, 0.)], cx))
                    .child(self.day_windows(panel, cx))
            } else {
                let layers = self.period_layers(w, cx);
                body.child(self.timeline(width, &layers, cx))
            };
            if !self.prefs.hidden {
                body = body.child(self.agenda(
                    narrow,
                    w.viewport_size().height < px(780. * self.scale),
                    cx,
                ));
            }
            root = root.child(
                col()
                    .min_h_0()
                    .flex_1()
                    .min_w_0()
                    .pt(ui(12.))
                    .px(ui(inset))
                    .pb(ui(18.))
                    .overflow_hidden()
                    .child(body.relative().left(ui(
                        if self.mode != Mode::Day || self.gesture.is_some() {
                            0.
                        } else {
                            self.browse.offset()
                        },
                    ))),
            );
        }
        let (editor_alpha, layer) = self.motion.frame(w, self.scroll.bounds(), animate);
        if modal {
            let anchor = match self.overlay {
                Some(Overlay::Menu(_, x, y)) => Some((px(x as f32 + 4.), px(y as f32 + 4.))),
                Some(Overlay::Date(_)) => Some((
                    px((f32::from(w.viewport_size().width) - MINI_WIDTH * self.scale) / 2.),
                    px(self.scale * 58.),
                )),
                _ => None,
            };
            let content = match self.overlay {
                Some(Overlay::Recover) => self.recover_view(cx),
                Some(Overlay::Leave) => self.leave_view(cx),
                Some(Overlay::Tags) => self.render_tags(w, cx),

                Some(Overlay::Search) => self.search_panel(cx).into_any_element(),
                Some(Overlay::Date(d)) => panel(MINI_WIDTH)
                    .child(self.date_picker(
                        d,
                        self.day,
                        w,
                        cx,
                        |s, d| s.overlay = Some(Overlay::Date(d)),
                        |s, d, _, cx| {
                            s.day = d;
                            s.selected = None;
                            s.close(cx)
                        },
                    ))
                    .into_any_element(),
                Some(Overlay::Menu(id, ..)) => self.context(id, cx).into_any_element(),
                None if self.journal.is_some() => self.journal_view(cx),
                None if layer.is_some() => div().into_any_element(),
                None => self.render_editor(w, cx),
            };
            root = root.child(
                row()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .occlude()
                    .when(anchor.is_none(), |b| {
                        b.bg(rgba(if self.editor.is_some() {
                            (53. * editor_alpha) as u32
                        } else if matches!(self.overlay, Some(Overlay::Menu(..))) {
                            0
                        } else {
                            0x00000088
                        }))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| {
                            s.close(cx);
                            s.focus.focus(w, cx)
                        }),
                    )
                    .child({
                        let menu = matches!(self.overlay, Some(Overlay::Menu(..)));
                        let dialog = div()
                            .when_some(anchor.filter(|_| !menu), |b, (x, y)| {
                                b.absolute().left(x).top(y)
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(theme::reveal(
                                div().opacity(editor_alpha).child(content),
                                "dialog-enter",
                                animate && self.editor.is_none(),
                            ));
                        if let Some((x, y)) = anchor.filter(|_| menu) {
                            anchored()
                                .position(point(x, y))
                                .snap_to_window_with_margin(ui(9.).to_pixels(w.rem_size()))
                                .child(dialog)
                                .into_any_element()
                        } else {
                            dialog.into_any_element()
                        }
                    }),
            )
        }
        if let Some(layer) = layer {
            let closing = self.motion.retiring.is_some();
            if closing && !modal {
                root = root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(rgba((53. * editor_alpha) as u32)),
                );
            }
            root = root.child(
                layer
                    .draw(self.render_editor(w, cx))
                    .when(closing, |v| v.child(div().absolute().inset_0().occlude())),
            );
        }
        root = root.children(self.removal_layers(w, animate));
        if let Some(msg) = &self.message {
            let toast = row()
                .id(("toast", self.notice_id as usize))
                .absolute()
                .bottom(ui(20.))
                .right(ui(20.))
                .max_w(ui(380.))
                .gap_3()
                .py_2()
                .pl_4()
                .pr_2()
                .rounded(ui(12.))
                .border_1()
                .border_color(rgb(CARD_BORDER))
                .bg(rgb(PANEL))
                .shadow_lg()
                .text_size(ui(14.))
                .occlude()
                .child(div().min_w_0().child(msg.clone()))
                .child(
                    tool(
                        "close-toast",
                        IconName::X,
                        tr("Dismiss notification", "Закрыть уведомление"),
                        false,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.message = None;
                        cx.notify()
                    })),
                );
            root = if animate {
                root.child(toast.with_animation(
                    ("toast-enter", self.notice_id as usize),
                    Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                    |v, t| v.opacity(t),
                ))
            } else {
                root.child(toast)
            };
        }
        root
    }
}

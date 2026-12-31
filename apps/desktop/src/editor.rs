use super::*;
use gpui_component::input::InputEvent;

#[derive(Clone, Copy, PartialEq)]
enum Endpoint {
    Start,
    End,
}

#[derive(Clone, Copy, PartialEq)]
enum Picker {
    Closed,
    Calendar(Endpoint, i32), // Первый день показанного месяца.
}

pub(super) struct Editor {
    pub(super) task: Task,
    description: Entity<TextareaState>,
    name: Entity<InputState>,
    start: Entity<InputState>,
    end: Entity<InputState>,
    minutes: Entity<InputState>,
    _events: Vec<Subscription>,
    scroll: ScrollHandle,
    missing_name: bool,
    existing: bool,
    last_day: i32,
    end_day: i32,
    picker: Picker,
}

impl Planner {
    pub(super) fn create(
        &mut self,
        d: Option<i32>,
        t: Option<i32>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.draft.is_some() {
            return;
        }
        let mut task = self.new_task(d, t);
        if let Some(day) = d
            && t.is_none()
        {
            let from = if day == today() { now() } else { 0 };
            let slot = self
                .prefs
                .working_slot(&self.data.items, &task, day, from)
                .map(|a| (day, a))
                .or_else(|| {
                    if day == today() {
                        self.prefs
                            .working_slot(&self.data.items, &task, day + 1, 0)
                            .map(|a| (day + 1, a))
                    } else {
                        None
                    }
                });
            if let Some((date, start)) = slot {
                task.d = Some(date);
                task.t = start;
            } else {
                self.edit_from(task, None, w, cx);
                if let Some(editor) = &self.editor {
                    for time in [&editor.start, &editor.end] {
                        time.update(cx, |field, cx| field.set_value("", w, cx));
                    }
                }
                return;
            }
        }
        self.edit(task, w, cx)
    }
    pub(super) fn edit(&mut self, task: Task, w: &mut Window, cx: &mut Context<Self>) {
        let source = (task.d.is_some() && matches!(self.mode, Mode::Week | Mode::Day)).then_some(
            if calendar::spans::banner(&task) {
                motion::Source::Banner
            } else {
                motion::Source::Timeline
            },
        );
        self.edit_from(task, source, w, cx)
    }
    pub(super) fn edit_from(
        &mut self,
        task: Task,
        source: Option<motion::Source>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("What needs to be done?", "Что нужно сделать?"))
                .default_value(task.n.clone())
        });
        let events =
            cx.subscribe_in(
                &name,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit_editor(window, cx),
                    InputEvent::Change => {
                        if let Some(editor) = &mut this.editor {
                            editor.missing_name = false;
                            cx.notify();
                        }
                    }
                    _ => {}
                },
            );
        let mut events = vec![events];
        let mut field = |value: String, hint: &'static str| {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(value)
            });
            events.push(cx.subscribe_in(
                &input,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit_editor(window, cx),
                    InputEvent::Change => {
                        // Retain the last complete interval during partial time entry.
                        if let Some(editor) = &mut this.editor {
                            editor.timing_changed(input.entity_id(), window, cx);
                        }
                        cx.notify()
                    }
                    _ => {}
                },
            ));
            input
        };
        let start = field(time(task.t), tr("HH:MM", "ЧЧ:ММ"));
        let end = field(time(task.end_minute()), tr("HH:MM", "ЧЧ:ММ"));
        let minutes = field(task.l.to_string(), tr("Minutes", "Минуты"));
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 5)
                .placeholder(tr(
                    "Description, links, details",
                    "Описание, ссылки, детали",
                ))
                .default_value(task.description.clone())
        });
        self.overlay = None;
        self.date_menu = None;
        self.motion.begin(&task, self.ink(&task), source);
        self.editor = Some(Editor {
            existing: self.data.items.iter().any(|a| a.id == task.id),
            description,
            last_day: task.d.unwrap_or(self.day),
            end_day: interval_end_day(&task).unwrap_or(self.day),
            task,
            name: name.clone(),
            start,
            end,
            minutes,
            _events: events,
            scroll: ScrollHandle::new(),
            missing_name: false,
            picker: Picker::Closed,
        });
        name.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn submit_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let name = editor.name.read(cx).value();
        if name.trim().is_empty() {
            editor.missing_name = true;
            editor.scroll.set_offset(Default::default());
            editor.name.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        }
        let draft = editor.draft(cx);
        let description = editor.description.read(cx).value();
        let Some(mut task) = draft.ok().filter(|t| self.fits(t)) else {
            if let Some(editor) = &mut self.editor {
                editor.picker = Picker::Closed;
                editor.scroll.set_offset(Default::default());
            }
            cx.notify();
            return;
        };
        task.n = name.trim().to_owned();
        task.description = description.trim().to_owned();
        let mut data = self.data.clone();
        if let Some(saved) = data.items.iter_mut().find(|item| item.id == task.id) {
            *saved = task.clone();
        } else {
            data.items.push(task.clone());
        }
        let existing = self.data.items.iter().any(|a| a.id == task.id);
        self.commit(data, cx);
        // При ошибке записи commit оставляет прежние данные. Сохраняем черновик.
        if self.data.items.contains(&task) {
            if !self.matches(&task) {
                self.filter = Filter::All
            }
            if let Some(d) = task.d
                && self.mode != Mode::Tasks
            {
                let moved = !task.overlaps_day(self.day);
                if moved {
                    self.day = d;
                }
                self.selected = Some(task.id);
                let b = self.scroll.bounds();
                let (off, size) = if self.across() {
                    (self.scroll.offset().x, b.size.width)
                } else {
                    (self.scroll.offset().y, b.size.height)
                };
                let at = f32::from(off) + task.t as f32 * self.hour() / 60.;
                if !calendar::spans::banner(&task)
                    && (moved
                        || (self.day == d
                            && (at + task.l as f32 * self.hour() / 60. <= 0.
                                || at >= f32::from(size))))
                {
                    self.scroll_to(task.t - 100)
                }
            }
            if let Some(editor) = self.editor.take() {
                self.motion.finish(editor, Some(self.ink(&task)));
            }
            self.close(cx);
            if self.quick_edit.is_none() {
                self.notice(
                    match (task.d.is_some(), existing) {
                        (true, false) => tr("Event created", "Событие создано"),
                        (true, true) => tr("Event saved", "Событие сохранено"),
                        (false, false) => tr("Task created", "Задача создана"),
                        (false, true) => tr("Task saved", "Задача сохранена"),
                    }
                    .into(),
                    cx,
                );
            }
        }
    }

    pub(super) fn render_editor(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.editor.as_ref().or(self.motion.retiring.as_ref()) else {
            return div().into_any_element();
        };
        let id = editor.task.id;
        let existing = editor.existing;
        let title = if editor.task.d.is_some() {
            if existing {
                tr("Event", "Событие")
            } else {
                tr("New event", "Новое событие")
            }
        } else if existing {
            tr("Task", "Задача")
        } else {
            tr("New task", "Новая задача")
        };
        let header = row()
            .justify_between()
            .child(
                div()
                    .text_size(ui(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                control(icon_button("editor-close", IconName::Close, false))
                    .aria_label(tr("Close", "Закрыть"))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );

        let draft = editor.draft(cx);
        let blocked = !draft.as_ref().is_ok_and(|t| self.fits(t));
        let body = column()
            .id(("editor-body", editor.name.entity_id()))
            .flex_initial()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&editor.scroll)
            .gap(ui(10.))
            .py(ui(2.))
            .child(
                column()
                    .gap(ui(4.))
                    .child(
                        Input::new(&editor.name)
                            .aria_label(tr("Task name", "Название задачи"))
                            .appearance(false)
                            .h(ui(42.))
                            .text_size(ui(16.))
                            .bg(rgb(PANEL))
                            .text_color(rgb(TEXT))
                            .border_1()
                            .rounded(ui(theme::CONTROL))
                            .border_color(rgb(
                                if editor.name.focus_handle(cx).is_focused(window) {
                                    MUTED
                                } else {
                                    LINE
                                },
                            )),
                    )
                    .when(editor.missing_name, |view| {
                        view.child(tr("Enter a task name", "Введите название задачи"))
                    }),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        control(toggle(
                            "editor-schedule",
                            tr("Schedule", "Назначить время"),
                            editor.task.d.is_some(),
                        ))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(e) = &mut this.editor {
                                e.toggle_schedule(window, cx);
                                cx.notify();
                            }
                        })),
                    )
                    .child(change(
                        toggle(
                            "editor-done",
                            tr("Completed", "Выполнено"),
                            editor.task.done,
                        ),
                        cx,
                        |e| {
                            e.task.done = !e.task.done;
                        },
                    )),
            )
            .child(editor.timing(self, draft, blocked, window, cx))
            .when(!self.data.tags.is_empty(), |view| {
                view.child(editor.tags(&self.data.tags, cx))
            })
            .child(text_area(
                &editor.description,
                tr("Event description", "Описание события"),
            ));

        let footer = row()
            .border_t_1()
            .border_color(rgb(LINE))
            .pt(ui(12.))
            .when(existing, |view| {
                view.child(
                    control(button("editor-delete", tr("Delete", "Удалить"), false)).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if this.remove_item(id, cx) {
                                this.motion.clear();
                                this.close(cx);
                            }
                        }),
                    ),
                )
            })
            .child(div().flex_1())
            .child(
                control(button("editor-cancel", tr("Cancel", "Отмена"), false))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
            .child(
                save_button(
                    "editor-save",
                    if existing {
                        tr("Save", "Сохранить")
                    } else {
                        tr("Create", "Создать")
                    },
                    blocked,
                    self.accent(),
                )
                .on_click(cx.listener(|this, _, window, cx| this.submit_editor(window, cx))),
            );

        column()
            .id("task-editor")
            .relative()
            .tab_group()
            .role(Role::Dialog)
            .aria_label(title)
            .w(ui(theme::EDITOR_WIDTH))
            .max_h(
                (window.viewport_size().height - window.rem_size() * 2.5)
                    .min(ui(660.).to_pixels(window.rem_size())),
            )
            .p(ui(20.))
            .gap(ui(12.))
            .rounded(ui(theme::SHEET))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PANEL))
            .text_color(rgb(TEXT))
            .text_size(ui(13.))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(footer)
            .into_any_element()
    }
}

impl Editor {
    pub(super) fn dismiss_picker(&mut self) -> bool {
        std::mem::replace(&mut self.picker, Picker::Closed) != Picker::Closed
    }
    fn draft(&self, cx: &App) -> Result<Task, &'static str> {
        if self.task.d.is_some() {
            parse_minutes(&self.minutes.read(cx).value())?;
        }
        with_timing(
            &self.task,
            self.end_day,
            &self.start.read(cx).value(),
            &self.end.read(cx).value(),
            &self.minutes.read(cx).value(),
        )
    }

    fn timing_changed(&mut self, input: EntityId, window: &mut Window, cx: &mut Context<Planner>) {
        if self.task.d.is_some() {
            if input == self.start.entity_id() {
                let Some(t) = parse_time(&self.start.read(cx).value()).filter(|&t| t < 1440) else {
                    return;
                };
                if t != self.task.t || self.end.read(cx).value().is_empty() {
                    self.task.t = t;
                    self.sync_end(window, cx);
                }
            } else if input == self.minutes.entity_id() {
                let Ok(length) = parse_minutes(&self.minutes.read(cx).value()) else {
                    return;
                };
                if length != self.task.l {
                    self.task.l = length;
                    self.sync_end(window, cx);
                }
            }
        }
        if let Ok(next) = self.draft(cx) {
            self.task = next;
            if input != self.minutes.entity_id() {
                self.sync_minutes(window, cx);
            }
        }
    }

    fn sync_minutes(&self, window: &mut Window, cx: &mut Context<Planner>) {
        let value = self.task.l.to_string();
        if self.minutes.read(cx).value().as_ref() != value.as_str() {
            self.minutes
                .update(cx, |v, cx| v.set_value(value, window, cx));
        }
    }

    fn sync_end(&mut self, window: &mut Window, cx: &mut Context<Planner>) {
        self.end_day = interval_end_day(&self.task).unwrap_or(self.last_day);
        let value = time(self.task.end_minute());
        if self.end.read(cx).value().as_ref() != value.as_str() {
            self.end.update(cx, |v, cx| v.set_value(value, window, cx));
        }
    }

    fn set_interval(
        &mut self,
        day: i32,
        start: i32,
        length: i32,
        window: &mut Window,
        cx: &mut Context<Planner>,
    ) {
        self.picker = Picker::Closed;
        self.task.d = Some(day);
        self.task.t = start;
        self.task.l = length;
        self.start
            .update(cx, |v, cx| v.set_value(time(start), window, cx));
        self.sync_end(window, cx);
        self.sync_minutes(window, cx);
    }

    fn toggle_schedule(&mut self, window: &mut Window, cx: &mut Context<Planner>) {
        if let Ok(task) = self.draft(cx) {
            self.task = task;
        }
        if let Some(day) = self.task.d.take() {
            self.last_day = day;
            self.picker = Picker::Closed;
            self.minutes
                .update(cx, |v, cx| v.set_value(self.task.l.to_string(), window, cx));
        } else {
            self.set_interval(self.last_day, self.task.t, self.task.l, window, cx);
        }
    }

    fn timing(
        &self,
        planner: &Planner,
        draft: Result<Task, &'static str>,
        blocked: bool,
        window: &mut Window,
        cx: &mut Context<Planner>,
    ) -> Div {
        let input = |state: &Entity<InputState>, label: &'static str| {
            column()
                .flex_1()
                .min_w_0()
                .gap(ui(4.))
                .child(caption(label))
                .child(
                    Input::new(state)
                        .aria_label(label)
                        .appearance(false)
                        .h(ui(32.))
                        .w_full()
                        .text_size(ui(13.))
                        .bg(rgb(PANEL))
                        .text_color(rgb(TEXT))
                        .border_1()
                        .rounded(ui(theme::CONTROL))
                        .border_color(rgb(if state.focus_handle(cx).is_focused(window) {
                            MUTED
                        } else {
                            LINE
                        })),
                )
        };
        let mut section = column().gap(ui(6.));
        if let Some(day) = self.task.d {
            let end_day = self.end_day.min(day_id(NaiveDate::MAX));
            section = section.child(
                row()
                    .child(self.field(
                        "editor-date",
                        tr("Start date", "Дата начала"),
                        format!("{} {}", short(day), date(day).year()),
                        Picker::Calendar(Endpoint::Start, month_start(day)),
                        cx,
                    ))
                    .child(self.field(
                        "editor-end-date",
                        tr("End date", "Дата окончания"),
                        format!("{} {}", short(end_day), date(end_day).year()),
                        Picker::Calendar(Endpoint::End, month_start(end_day)),
                        cx,
                    )),
            );
            let fields = row()
                .child(input(&self.start, tr("Start", "Начало")))
                .child(input(&self.end, tr("End", "Конец")))
                .child(input(&self.minutes, tr("Minutes", "Минуты")));
            if let Picker::Calendar(endpoint, first) = self.picker {
                section = section.child(theme::reveal(
                    window.with_element_namespace(
                        ("editor-calendar", endpoint as usize),
                        |window| {
                            let selected = if endpoint == Endpoint::Start {
                                self.task.d.unwrap_or(first)
                            } else {
                                self.end_day
                            };
                            planner.date_picker(
                                first,
                                selected,
                                window,
                                cx,
                                move |s, day| {
                                    if let Some(editor) = &mut s.editor {
                                        editor.picker = Picker::Calendar(endpoint, day)
                                    }
                                },
                                move |s, day, w, cx| {
                                    if let Some(editor) = &mut s.editor {
                                        editor.pick_day(endpoint, day, w, cx)
                                    }
                                },
                            )
                        },
                    ),
                    "date-grid",
                    planner.prefs.motion && !cx.reduce_motion(),
                ));
            }
            section = section.child(fields);
            if let Ok(task) = &draft {
                let full = task.t == 0 && task.l % 1440 == 0;
                let length = whole_days(task);
                section = section.child(
                    row()
                        .justify_between()
                        .h(ui(23.))
                        .child(caption(format!(
                            "{}  {}",
                            tr("Duration", "Длительность"),
                            duration(task.l)
                        )))
                        .when_some(length.filter(|_| !full), |v, length| {
                            v.child(
                                control(
                                    row()
                                        .id("whole-days")
                                        .cursor_pointer()
                                        .h(ui(23.))
                                        .px(ui(6.))
                                        .text_size(ui(12.))
                                        .rounded(ui(theme::CONTROL))
                                        .hover(|b| b.bg(rgb(HOVER)))
                                        .child(tr("All day", "Весь день")),
                                )
                                .on_click(cx.listener(
                                    move |s, _, w, cx| {
                                        if let Some(editor) = &mut s.editor {
                                            editor.set_interval(day, 0, length, w, cx);
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                        })
                        .when(full, |v| v.child(caption(tr("All day", "Весь день")))),
                );
            }
        } else {
            section = section.child(row().w(ui(160.)).child(input(
                &self.minutes,
                tr("Duration, min", "Длительность, мин"),
            )));
        }
        match draft {
            Err(_)
                if !self.existing
                    && self.start.read(cx).value().is_empty()
                    && self.end.read(cx).value().is_empty() =>
            {
                section = section.child(caption(tr(
                    "No free work slot. Enter a start time.",
                    "Нет рабочего окна. Укажите начало вручную.",
                )));
            }
            Err(message) => section = section.child(message),
            Ok(task) if blocked => {
                section = section.child(tr("This time is already booked", "Это время занято"));
                if let Some((day, start)) = next_slot(&planner.data.items, &task) {
                    let label = if russian() {
                        format!("Перенести на {} в {}", short(day), time(start))
                    } else {
                        format!("Move to {} at {}", short(day), time(start))
                    };
                    let length = task.l;
                    section = section.child(
                        control(
                            button("editor-free", label, true)
                                .border_1()
                                .border_color(rgb(LINE)),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if let Some(e) = &mut this.editor {
                                    e.set_interval(day, start, length, window, cx);
                                    cx.notify();
                                }
                            },
                        )),
                    );
                }
            }
            Ok(_) => {}
        }
        section
    }

    fn field(
        &self,
        id: &'static str,
        label: &'static str,
        value: String,
        picker: Picker,
        cx: &Context<Planner>,
    ) -> Div {
        let open = matches!(
            (self.picker, picker),
            (Picker::Calendar(a, _), Picker::Calendar(b, _)) if a == b
        );
        let arrow = if open {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        };
        let field = button(id, value.clone(), open)
            .w_full()
            .h(ui(32.))
            .px(ui(8.))
            .text_size(ui(13.))
            .gap(ui(4.))
            .border_1()
            .border_color(rgb(if open { MUTED } else { LINE }))
            .justify_between()
            .aria_label(format!("{label}, {value}"))
            .aria_expanded(open)
            .child(icon(arrow));
        column()
            .flex_1()
            .min_w_0()
            .gap(ui(4.))
            .child(caption(label))
            .child(control(field).on_click(cx.listener(move |s, _, _, cx| {
                s.date_menu = None;
                if let Some(e) = &mut s.editor {
                    e.picker = if open { Picker::Closed } else { picker };
                }
                cx.notify()
            })))
    }

    fn pick_day(
        &mut self,
        endpoint: Endpoint,
        day: i32,
        window: &mut Window,
        cx: &mut Context<Planner>,
    ) {
        self.picker = Picker::Closed;
        match endpoint {
            Endpoint::Start => {
                self.set_interval(day, self.task.t, self.task.l, window, cx);
            }
            Endpoint::End => {
                self.end_day = day;
                if let Ok(task) = self.draft(cx) {
                    self.task = task;
                    self.sync_minutes(window, cx);
                }
            }
        }
    }

    fn tags(&self, tags: &[Tag], cx: &Context<Planner>) -> Div {
        let selected = &self.task.tags;
        let chips = row()
            .flex_wrap()
            .gap(ui(6.))
            .child(change(
                button(
                    "editor-untag",
                    tr("No tags", "Без тегов"),
                    selected.is_empty(),
                ),
                cx,
                |e| e.task.tags.clear(),
            ))
            .children(tags.iter().map(|tag| {
                let id = tag.id;
                let active = selected.contains(&id);
                let ink = Ink::new(Some(color(tag)));
                let chip = row()
                    .id(("editor-tag", id))
                    .max_w_full()
                    .h(ui(28.))
                    .px(ui(8.))
                    .gap(ui(6.))
                    .rounded(ui(theme::CONTROL))
                    .border_1()
                    .border_color(if active { ink.edge } else { rgb(LINE) })
                    .when(active, |v| v.bg(ink.surface).text_color(ink.secondary))
                    .cursor_pointer()
                    .hover(|v| v.bg(rgb(HOVER)))
                    .aria_label(tag.name.clone())
                    .aria_toggled(active.into())
                    .child(
                        row()
                            .flex_shrink_0()
                            .size(ui(14.))
                            .justify_center()
                            .when(active, |v| {
                                v.child(icon(IconName::Check).size(ui(14.)).text_color(ink.mark))
                            })
                            .when(!active, |v| {
                                v.child(div().size(ui(8.)).rounded_full().bg(ink.mark))
                            }),
                    )
                    .child(div().min_w_0().truncate().child(tag.name.clone()));
                change(chip, cx, move |e| {
                    if e.task.tags.contains(&id) {
                        e.task.tags.retain(|&t| t != id);
                    } else {
                        e.task.tags.push(id);
                    }
                })
            }));
        let mut view = column()
            .gap(ui(6.))
            .child(caption(tr("Tags", "Теги")))
            .child(chips);
        if selected.len() > 1 {
            let options = row()
                .flex_wrap()
                .gap(ui(4.))
                .child(caption(tr("Card color", "Цвет карточки")))
                .children(tags.iter().filter(|t| selected.contains(&t.id)).map(|tag| {
                    let id = tag.id;
                    let active = Some(&id) == selected.first();
                    let name = tag.name.clone();
                    let ink = Ink::new(Some(color(tag)));
                    let choice = row()
                        .id(("primary-tag", id))
                        .size(ui(28.))
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(if active { ink.mark } else { rgb(PANEL) })
                        .cursor_pointer()
                        .aria_label(name.clone())
                        .aria_toggled(active.into())
                        .tooltip(move |w, cx| {
                            gpui_component::tooltip::Tooltip::new(name.clone()).build(w, cx)
                        })
                        .hover(|v| v.bg(rgb(HOVER)))
                        .child(div().size(ui(16.)).rounded_full().bg(ink.mark));
                    change(choice, cx, move |e| {
                        if let Some(i) = e.task.tags.iter().position(|v| *v == id) {
                            e.task.tags[..=i].rotate_right(1);
                        }
                    })
                }));
            view = view.child(options)
        }
        view
    }
}

fn parse_time(value: &str) -> Option<i32> {
    let (hours, rest) = value.trim().split_at_checked(2)?;
    let minutes = rest.strip_prefix(':').unwrap_or(rest);
    if minutes.len() != 2
        || !hours
            .bytes()
            .chain(minutes.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let h = hours.parse::<i32>().ok()?;
    let m = minutes.parse::<i32>().ok()?;
    (m < 60 && h * 60 + m <= 1440).then_some(h * 60 + m)
}

// Round out only the calendar days actually touched by the interval.
fn whole_days(task: &Task) -> Option<i32> {
    let days = (i64::from(task.t) + i64::from(task.l) + 1439) / 1440;
    (i64::from(task.d?) + days <= i64::from(day_id(NaiveDate::MAX)))
        .then(|| i32::try_from(days * 1440).ok())
        .flatten()
}

fn interval_end_day(task: &Task) -> Option<i32> {
    task.end_day().or_else(|| {
        // t + l может выйти за пределы i32 даже при допустимой длительности.
        let days = (i64::from(task.t) + i64::from(task.l)).div_euclid(1440);
        task.d?.checked_add(days as i32)
    })
}

fn parse_minutes(value: &str) -> Result<i32, &'static str> {
    let minutes = value.trim();
    minutes
        .parse::<i32>()
        .ok()
        .filter(|&n| n > 0 && minutes.bytes().all(|b| b.is_ascii_digit()))
        .ok_or(tr(
            "Enter a positive duration in minutes",
            "Введите длительность в минутах больше нуля",
        ))
}

fn with_timing(
    base: &Task,
    end_day: i32,
    start: &str,
    end: &str,
    minutes: &str,
) -> Result<Task, &'static str> {
    let mut task = base.clone();
    if let Some(day) = task.d {
        task.t = parse_time(start).filter(|&t| t < 1440).ok_or(tr(
            "Start must be between 00:00 and 23:59 (HH:MM or HHMM)",
            "Начало от 00:00 до 23:59 (ЧЧ:ММ или ЧЧММ)",
        ))?;
        let end = parse_time(end).ok_or(tr(
            "End must be no later than 24:00 (HH:MM or HHMM)",
            "Конец до 24:00 включительно (ЧЧ:ММ или ЧЧММ)",
        ))?;
        let length = (i64::from(end_day) - i64::from(day)) * 1440 + i64::from(end - task.t);
        if length <= 0 {
            return Err(tr(
                "End time must be after start time",
                "Конец должен быть позже начала",
            ));
        }
        task.l = i32::try_from(length)
            .map_err(|_| tr("Duration is too long", "Слишком большая длительность"))?;
        if end_day > day_id(NaiveDate::MAX) - end / 1440 {
            return Err(tr(
                "End date is out of range",
                "Дата окончания вне диапазона",
            ));
        }
    } else {
        task.l = parse_minutes(minutes)?;
    }
    Ok(task)
}

fn next_slot(items: &[Task], task: &Task) -> Option<(i32, i32)> {
    let mut day = task.d?;
    let mut start = task.t;
    let last = day_id(NaiveDate::MAX);
    if task.l <= 0 {
        return None;
    }
    while day <= last - task.l / 1440 {
        if let Some(t) = model::free_start(items, task, day, start) {
            let d = day.checked_add(t.div_euclid(1440))?;
            return (d <= last).then_some((d, t.rem_euclid(1440)));
        }
        // Даже самый ранний старт пересекает эти записи. Сразу пропускаем их целиком.
        let at = i64::from(day) * 1440 + i64::from(start);
        let next = items
            .iter()
            .filter(|item| item.id != task.id)
            .filter_map(|item| {
                let begin = i64::from(item.d?) * 1440 + i64::from(item.t);
                let end = begin + i64::from(item.l);
                (begin < at + i64::from(task.l) && end > at).then_some(end)
            })
            .max()
            .unwrap_or(at);
        day = (day + 1).max(next.div_euclid(1440) as i32);
        start = 0;
    }
    None
}

fn month_start(day: i32) -> i32 {
    let day = day.clamp(day_id(NaiveDate::MIN), day_id(NaiveDate::MAX));
    day - date(day).day0() as i32
}

fn save_button(
    id: &'static str,
    label: &'static str,
    blocked: bool,
    accent: Rgba,
) -> Stateful<Div> {
    control(button(id, label, false))
        .font_weight(FontWeight::MEDIUM)
        .border_1()
        .border_color(if blocked { rgb(LINE) } else { accent })
        .text_color(rgb(if blocked { MUTED } else { TEXT }))
}

fn control(view: Stateful<Div>) -> Stateful<Div> {
    view.role(Role::Button)
        .tab_index(0)
        .focus_visible(|s| s.border_1().border_color(rgb(TEXT)))
}

fn change(
    view: Stateful<Div>,
    cx: &Context<Planner>,
    update: impl Fn(&mut Editor) + 'static,
) -> Stateful<Div> {
    control(view).on_click(cx.listener(move |this, _, _, cx| {
        if let Some(editor) = &mut this.editor {
            update(editor);
            cx.notify();
        }
    }))
}

fn toggle(id: &'static str, label: &'static str, checked: bool) -> Stateful<Div> {
    let mark = if checked {
        IconName::CircleCheck
    } else {
        IconName::Square
    };
    row()
        .id(id)
        .h(ui(28.))
        .cursor_pointer()
        .rounded(ui(theme::CONTROL))
        .aria_label(label)
        .aria_toggled(checked.into())
        .text_color(rgb(if checked { TEXT } else { MUTED }))
        .hover(|v| v.text_color(rgb(TEXT)))
        .child(icon(mark))
        .child(label)
}

fn row() -> Div {
    div().flex().flex_none().items_center().gap(ui(8.))
}

fn column() -> Div {
    div().flex().flex_col().flex_shrink_0()
}

fn caption(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(ui(12.))
        .text_color(rgb(MUTED))
        .child(text.into())
}

fn text_area(state: &Entity<TextareaState>, label: &'static str) -> Textarea {
    Textarea::new(state)
        .aria_label(label)
        .appearance(false)
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .rounded(ui(theme::CONTROL))
        .text_color(rgb(TEXT))
}
pub(super) struct Journal {
    day: i32,
    summary: Entity<InputState>,
    notes: Entity<TextareaState>,
}
impl Planner {
    pub(super) fn open_journal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.draft.is_some() {
            return;
        }
        let note = self.data.days.get(&self.day).cloned().unwrap_or_default();
        let summary = cx.new(|cx| {
            InputState::new(w, cx)
                .default_value(note.description)
                .placeholder(tr("What matters most today?", "Что главное сегодня?"))
        });
        let notes = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(5, 10)
                .default_value(note.notes)
                .placeholder(tr(
                    "Ideas, decisions, reflections…",
                    "Идеи, решения, итоги…",
                ))
        });
        summary.update(cx, |v, cx| v.focus(w, cx));
        self.journal = Some(Journal {
            day: self.day,
            summary,
            notes,
        });
        cx.notify();
    }
    pub(super) fn journal_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let form = self.journal.as_ref().unwrap();
        column()
            .w(ui(460.))
            .p_5()
            .gap_3()
            .rounded(ui(theme::SHEET))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(LINE))
            .child(
                row()
                    .child(div().text_size(ui(18.)).child(format!(
                        "{} · {}",
                        WD[weekday(form.day)],
                        short(form.day)
                    )))
                    .child(space())
                    .child(
                        icon_button("close-journal", IconName::X, false)
                            .aria_label(tr("Close", "Закрыть"))
                            .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                    ),
            )
            .child(caption(tr("Day description", "Описание дня")))
            .child(
                Input::new(&form.summary)
                    .aria_label(tr("Day description", "Описание дня"))
                    .appearance(false)
                    .h(ui(38.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .rounded(ui(theme::CONTROL))
                    .text_color(rgb(TEXT)),
            )
            .child(caption(tr("Notes", "Заметки")))
            .child(text_area(&form.notes, tr("Notes", "Заметки")))
            .child(
                row()
                    .child(space())
                    .child(
                        button("discard-notes", tr("Cancel", "Отмена"), false)
                            .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                    )
                    .child(
                        save_button("save-notes", tr("Save", "Сохранить"), false, self.accent())
                            .on_click(cx.listener(|s, _, _, cx| {
                                let Some(j) = &s.journal else { return };
                                let value = model::DayNote {
                                    description: j.summary.read(cx).value().trim().to_owned(),
                                    notes: j.notes.read(cx).value().trim().to_owned(),
                                };
                                let mut data = s.data.clone();
                                if value == model::DayNote::default() {
                                    data.days.remove(&j.day);
                                } else {
                                    data.days.insert(j.day, value);
                                }
                                if s.save(data, cx) {
                                    s.close(cx)
                                }
                            })),
                    ),
            )
            .into_any_element()
    }
    pub(super) fn editing_preview(&self, cx: &App) -> Option<Task> {
        let e = self.editor.as_ref()?;
        e.task.d?;
        if !e.existing && e.start.read(cx).value().is_empty() {
            return None;
        }
        let mut t = e.draft(cx).unwrap_or_else(|_| e.task.clone());
        t.n = e.name.read(cx).value().to_string();
        t.description = e.description.read(cx).value().to_string();
        if t.n.trim().is_empty() {
            t.n = tr("New event", "Новое событие").into();
        }
        Some(t)
    }
}

impl Planner {
    pub(super) fn form_snapshot(&self, cx: &App) -> Option<crate::recovery::Form> {
        if let Some(e) = &self.editor {
            let mut task = e.draft(cx).unwrap_or_else(|_| e.task.clone());
            // Do not recover a made-up morning time for an unscheduled draft.
            if !e.existing
                && e.start.read(cx).value().is_empty()
                && e.end.read(cx).value().is_empty()
            {
                task.d = None;
            }
            task.n = e.name.read(cx).value().to_string();
            task.description = e.description.read(cx).value().to_string();
            return Some(crate::recovery::Form::Event(task));
        }
        self.journal.as_ref().map(|j| {
            crate::recovery::Form::Note(
                j.day,
                model::DayNote {
                    description: j.summary.read(cx).value().to_string(),
                    notes: j.notes.read(cx).value().to_string(),
                },
            )
        })
    }
    pub(super) fn resume_note(
        &mut self,
        day: i32,
        note: model::DayNote,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.day = day;
        let old = self.data.days.insert(day, note);
        self.open_journal(w, cx);
        self.data.days.remove(&day);
        if let Some(v) = old {
            self.data.days.insert(day, v);
        }
    }
}

use super::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Off,
    Background,
    Tray,
}
impl State {
    fn read(p: &Prefs) -> Self {
        if p.tray {
            Self::Tray
        } else if system::needed(p) {
            Self::Background
        } else {
            Self::Off
        }
    }
    fn command(self, next: Self) -> &'static str {
        match (self, next) {
            (_, Self::Off) => "stop",
            (Self::Tray, Self::Background) | (Self::Background, Self::Tray) => "restart",
            _ => "start",
        }
    }
}
pub(super) struct Worker {
    applied: std::sync::Arc<std::sync::Mutex<State>>,
    running: bool,
}
impl Worker {
    // Only service control is serialized. The calendar database is independent.
    fn apply(applied: &std::sync::Mutex<State>, root: &std::path::Path) -> bool {
        let Ok(mut state) = applied.lock() else {
            return false;
        };
        let desired = State::read(&system::read_prefs(root));
        if !system::service(state.command(desired)) {
            return false;
        }
        *state = desired;
        true
    }
    pub fn flush(&mut self, root: &std::path::Path) {
        if self.running && Self::apply(&self.applied, root) {
            self.running = false;
        }
    }

    pub fn new(p: &Prefs) -> Self {
        Self {
            applied: std::sync::Arc::new(std::sync::Mutex::new(State::read(p))),
            running: false,
        }
    }
}
pub(super) fn settings_columns(id: &'static str, first: Div, second: Div) -> Stateful<Div> {
    let column = |content: Div| content.flex_basis(ui(480.)).flex_grow_1().min_w_0();
    col()
        .id(id)
        .flex_1()
        .min_h_0()
        .bg(rgb(PANEL))
        .overflow_y_scroll()
        .child(
            row()
                .w_full()
                .flex_shrink_0()
                .flex_wrap()
                .items_start()
                .gap_x(ui(40.))
                .gap_y(ui(20.))
                .pt(ui(8.))
                .pb(ui(24.))
                .child(column(first))
                .child(column(second)),
        )
}

pub(super) fn settings_hint(text: &'static str) -> Div {
    div()
        .text_color(rgb(MUTED))
        .text_size(ui(14.))
        .line_height(ui(20.))
        .child(text)
}

pub(super) fn hour_row(label: &'static str, hour: i32, buttons: [Stateful<Div>; 2]) -> Div {
    let [minus, plus] = buttons.map(|b| outline(b).w(ui(34.)).px_0());
    row()
        .child(label)
        .child(space())
        .child(minus)
        .child(
            row()
                .w(ui(70.))
                .justify_center()
                .child(format!("{hour:02}:00")),
        )
        .child(plus)
}

impl Planner {
    pub(super) fn configure_worker(&mut self, cx: &mut Context<Self>) {
        self.write_prefs(cx);
        if self.worker.running {
            return;
        }
        self.worker.running = true;
        cx.spawn(async move |this, cx| {
            loop {
                // Coalesce rapid toggles and never issue competing systemd jobs.
                cx.background_executor()
                    .timer(Duration::from_millis(280))
                    .await;
                let Ok((desired, applied, root)) = this.update(cx, |s, _| {
                    let target = State::read(&s.prefs);
                    (target, s.worker.applied.clone(), s.root.clone())
                }) else {
                    return;
                };
                let ok = cx
                    .background_executor()
                    .spawn(async move { Worker::apply(&applied, &root) })
                    .await;
                if this
                    .update(cx, |s, cx| {
                        if State::read(&s.prefs) != desired {
                            return true;
                        }
                        s.worker.running = false;
                        if !ok {
                            s.notice(
                                tr(
                                    "Could not update the background service",
                                    "Не удалось применить настройки фоновой службы",
                                )
                                .into(),
                                cx,
                            );
                        }
                        false
                    })
                    .ok()
                    != Some(true)
                {
                    return;
                }
            }
        })
        .detach();
    }
    fn language(&mut self, ru: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.prefs.russian == ru {
            return;
        }
        let old = model::seed(today());
        self.prefs.russian = ru;
        RUSSIAN.store(ru, Ordering::Relaxed);
        if self.data.demo && self.revision == 0 && self.data == old {
            self.data = model::seed(today())
        }
        self.search.update(cx, |v, cx| {
            v.set_placeholder(tr("Find a task or tag", "Найти задачу или тег"), w, cx)
        });
        self.quick.update(cx, |v, cx| {
            v.set_placeholder(tr("Add a task", "Добавить задачу"), w, cx)
        });
        self.library.localize(w, cx);
        if self.prefs.tray {
            self.configure_worker(cx)
        } else {
            self.write_prefs(cx)
        }
    }
    fn test_notification(&self, cx: &mut Context<Self>) {
        let job = cx.background_executor().spawn(async move {
            system::notify(
                "Ritmera",
                tr("Reminders are working", "Напоминания работают"),
            )
        });
        cx.spawn(async move |this, cx| {
            if !job.await {
                let _ = this.update(cx, |s, cx| {
                    s.notice(
                        tr(
                            "Check your system notification settings",
                            "Проверьте системные настройки уведомлений",
                        )
                        .into(),
                        cx,
                    )
                });
            }
        })
        .detach();
    }
    pub(super) fn general_settings(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = &self.prefs;
        let toggle = |id, label, on| panels::setting_switch(id, label, on, self.accent(), p.motion);
        let section = || col().gap(ui(8.));
        let language = section()
            .child(theme::section(tr("Interface", "Интерфейс")))
            .child(
                row()
                    .gap(ui(4.))
                    .child(tr("Language", "Язык"))
                    .child(space())
                    .children(
                        ["English", tr("Russian", "Русский")]
                            .into_iter()
                            .enumerate()
                            .map(|(i, name)| {
                                button(("language", i), name, p.russian == (i == 1)).on_click(
                                    cx.listener(move |s, _, w, cx| s.language(i == 1, w, cx)),
                                )
                            }),
                    ),
            );
        if self.settings_tab == 1 {
            let calendar=section().child(theme::section(tr("Scheduling","Создание событий")))
            .child(
                toggle(
                    "overlap",
                    tr("Allow overlapping events", "Разрешить пересечения событий"),
                    p.allow_overlap,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.prefs.allow_overlap = !s.prefs.allow_overlap;
                    s.write_prefs(cx)
                })),
            )
            .child(settings_hint(tr(
                "Existing overlaps stay in place. Auto-planning uses only free time.",
                "Уже созданные пересечения сохранятся. Автоплан использует только свободное время.",
            )))
            .child(div().mt(ui(10.)).child(tr("Default event length","Длительность новых событий")))
            .child(row().flex_wrap().gap_1().children([15,30,45,60,90,120].map(|n|button(("event-length",n as usize),duration(n),p.event_minutes==n)
                .px_2().on_click(cx.listener(move|s,_,_,cx|{s.prefs.event_minutes=n;s.write_prefs(cx)})))));
            let mut left = section()
                .child(theme::section(tr("Working hours", "Рабочие часы")))
                .child(settings_hint(tr(
                    "Suggested slots stay within these hours.",
                    "Подбор свободного времени учитывает эти границы.",
                )));
            for (i, label, hour) in [
                (0, tr("Start of workday", "Начало работы"), p.work_start),
                (1, tr("End of workday", "Конец работы"), p.work_end),
                (2, tr("Break starts", "Начало перерыва"), p.lunch_start),
                (3, tr("Break ends", "Конец перерыва"), p.lunch_end),
            ] {
                if i == 2 {
                    left = left.child(
                        toggle(
                            "break",
                            tr("Keep lunch break free", "Оставлять перерыв свободным"),
                            p.lunch,
                        )
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.prefs.lunch = !s.prefs.lunch;
                            s.write_prefs(cx)
                        })),
                    );

                    if !p.lunch {
                        break;
                    }
                }
                left = left.child(hour_row(
                    label,
                    hour,
                    [0usize, 1].map(|j| {
                        let d = if j == 0 { -1 } else { 1 };
                        button(("work", i * 2 + j), if j == 0 { "−" } else { "+" }, false).on_click(
                            cx.listener(move |s, _, _, cx| {
                                let p = &mut s.prefs;
                                if i == 0 {
                                    p.work_start = (p.work_start + d).clamp(0, p.work_end - 1)
                                } else if i == 2 {
                                    p.lunch_start = (p.lunch_start + d).clamp(0, p.lunch_end - 1)
                                } else if i == 3 {
                                    p.lunch_end = (p.lunch_end + d).clamp(p.lunch_start + 1, 24)
                                } else {
                                    p.work_end = (p.work_end + d).clamp(p.work_start + 1, 24)
                                }
                                s.write_prefs(cx)
                            }),
                        )
                    }),
                ));
            }
            return settings_columns("calendar-page", calendar, left);
        }
        let session = language
            .child(div().h(ui(6.)))
            .child(theme::section(if cfg!(target_os = "linux") {
                tr("Startup and tray", "Запуск и трей")
            } else {
                tr("Startup", "Запуск")
            }))
            .child(
                toggle(
                    "login",
                    tr("Launch at login", "Запускать при входе в систему"),
                    p.autostart,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    if system::autostart(!s.prefs.autostart).is_ok() {
                        s.prefs.autostart = !s.prefs.autostart;
                        if !s.prefs.autostart {
                            s.prefs.hidden_start = false
                        }
                        s.write_prefs(cx)
                    } else {
                        s.notice(
                            tr(
                                "Could not change startup settings",
                                "Не удалось изменить автозапуск",
                            )
                            .into(),
                            cx,
                        )
                    }
                })),
            );
        #[cfg(not(target_os = "linux"))]
        let session = session.child(settings_hint(tr(
            "Reminders and scheduled backups keep running after you close the window. Enable launch at login to resume them after a restart.",
            "Напоминания и копии по расписанию работают после закрытия окна. Включите автозапуск, чтобы они возобновились после перезагрузки.",
        )));
        #[cfg(target_os = "linux")]
        let session = session
            .child(
                toggle("tray", tr("Show in system tray", "Значок в трее"), p.tray).on_click(
                    cx.listener(|s, _, _, cx| {
                        s.prefs.tray = !s.prefs.tray;
                        if !s.prefs.tray {
                            s.prefs.hidden_start = false
                        }
                        s.configure_worker(cx)
                    }),
                ),
            )
            .child(
                toggle(
                    "hidden",
                    tr("Start in tray at login", "При входе сворачивать в трей"),
                    p.hidden_start && p.autostart,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    if !s.prefs.autostart {
                        if system::autostart(true).is_err() {
                            s.notice(
                                tr("Could not enable startup", "Не удалось включить автозапуск")
                                    .into(),
                                cx,
                            );
                            return;
                        }
                        s.prefs.autostart = true;
                        s.prefs.hidden_start = true
                    } else {
                        s.prefs.hidden_start = !s.prefs.hidden_start
                    }
                    if s.prefs.hidden_start {
                        s.prefs.tray = true
                    }
                    s.configure_worker(cx)
                })),
            );
        let reminder = toggle(
            "reminders",
            tr("Event reminders", "Напоминания о событиях"),
            p.reminders,
        )
        .on_click(cx.listener(|s, _, _, cx| {
            s.prefs.reminders = !s.prefs.reminders;
            s.configure_worker(cx);
        }));
        let leads = [0, 5, 10, 15, 30, 60].map(|n| {
            let label = if n == 0 {
                tr("At start", "В начале").into()
            } else {
                duration(n)
            };
            button(("lead", n as usize), label, p.lead == n as u32)
                .px_2()
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.prefs.lead = n as u32;
                    s.write_prefs(cx)
                }))
        });
        let send = outline(button(
            "notify-test",
            tr("Send test notification", "Проверить уведомления"),
            false,
        ))
        .on_click(cx.listener(|s, _, _, cx| s.test_notification(cx)));
        let right = section()
            .child(theme::section(tr("Notifications", "Уведомления")))
            .child(reminder)
            .child(settings_hint(tr(
                "Shows event names and times even when the window is closed.",
                "Показывает названия и время событий даже при закрытом окне.",
            )))
            .when(p.reminders, |b| {
                b.child(tr("Remind me", "Когда напомнить"))
                    .child(row().gap_1().flex_wrap().children(leads))
            })
            .child(row().child(send))
            .child(self.update_settings(cx));
        settings_columns("general-page", session, right)
    }
}
impl Prefs {
    pub(super) fn working_slot(
        &self,
        items: &[Task],
        task: &Task,
        day: i32,
        from: i32,
    ) -> Option<i32> {
        let mut slot = model::free_start(items, task, day, from.max(self.work_start * 60))?;
        if self.lunch && slot < self.lunch_end * 60 && slot + task.l > self.lunch_start * 60 {
            slot = model::free_start(items, task, day, self.lunch_end * 60)?
        }
        (slot + task.l <= self.work_end * 60).then_some(slot)
    }
}

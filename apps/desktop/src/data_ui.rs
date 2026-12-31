use super::*;
use general::{hour_row, settings_columns, settings_hint};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Job {
    Backup,
    PickImport,
    PickExport,
    Import,
    Export,
    Restore(i64),
}

enum Transfer {
    Import(PathBuf),
    Export(PathBuf),
    Restore(i64),
}
impl Planner {
    fn on_data_page(&self) -> bool {
        self.settings_open
            && self.settings_tab == 3
            && self.quick_edit.is_none()
            && self.draft.is_none()
            && self.editor.is_none()
            && self.overlay.is_none()
    }

    fn data_ready(&self) -> bool {
        self.data_job.is_none() && !self.checking && self.on_data_page()
    }

    fn begin_job(&mut self, job: Job, cx: &mut Context<Self>) {
        self.confirm_clear = false;
        self.data_job = Some(job);
        cx.notify();
    }

    pub(super) fn data_button(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        active: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let control = outline(button(id, label, active))
            .role(Role::Button)
            .aria_label(label);
        if !self.data_ready() {
            return control
                .cursor_default()
                .opacity(if active { 1. } else { 0.5 });
        }
        control
            .tab_index(0)
            .on_click(cx.listener(move |s, _, _, cx| {
                if s.data_ready() {
                    action(s, cx)
                }
            }))
    }

    pub(super) fn schedule_backup(&mut self, force: bool, cx: &mut Context<Self>) {
        let (days, hour) = (self.prefs.backup_interval, self.prefs.backup_hour);
        if self.data_job.is_some() || self.checking || (!force && days == 0) {
            return;
        }
        self.begin_job(Job::Backup, cx);
        let root = self.root.clone();
        let job = cx.background_executor().spawn(async move {
            let result = backups::run(&root, days, hour, force);
            (result, backups::list(&root))
        });
        cx.spawn(async move |this, cx| {
            let (result, last) = job.await;
            let _ = this.update(cx, |s, cx| {
                s.data_job = None;
                s.snapshots = last;
                match result {
                    Ok(true) if force => {
                        s.notice(tr("Backup created", "Резервная копия создана").into(), cx)
                    }
                    Err(_) => s.notice(
                        tr("Could not create a backup", "Не удалось создать копию базы").into(),
                        cx,
                    ),
                    _ => cx.notify(),
                }
            });
        })
        .detach();
    }
    fn choose_calendar(&mut self, import: bool, cx: &mut Context<Self>) {
        let rev = self.revision;
        self.begin_job(
            if import {
                Job::PickImport
            } else {
                Job::PickExport
            },
            cx,
        );
        let open = import.then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(tr("Import", "Импорт").into()),
            })
        });
        let save = (!import).then(|| {
            cx.prompt_for_new_path(
                &std::env::home_dir().unwrap_or_default(),
                Some("Ritmera.ics"),
            )
        });
        cx.spawn(async move |this, cx| {
            let result = if let Some(open) = open {
                open.await
                    .map(|r| r.map(|p| p.and_then(|mut v| v.pop()).map(Transfer::Import)))
            } else if let Some(save) = save {
                save.await.map(|r| r.map(|p| p.map(Transfer::Export)))
            } else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                s.data_job = None;
                cx.notify();
                match result {
                    Ok(Ok(Some(_))) if s.revision != rev => s.notice(
                        tr(
                            "Schedule changed. Try again.",
                            "Расписание изменилось. Повторите операцию.",
                        )
                        .into(),
                        cx,
                    ),
                    Ok(Ok(Some(t))) => s.transfer(t, cx),
                    Ok(Ok(None)) => (),
                    _ => s.notice(
                        tr(
                            "Could not open the file picker",
                            "Не удалось открыть диалог выбора файла",
                        )
                        .into(),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }
    fn transfer(&mut self, op: Transfer, cx: &mut Context<Self>) {
        if !self.data_ready() {
            self.notice(
                tr("Try again in Settings", "Повторите операцию в настройках").into(),
                cx,
            );
            return;
        }
        self.begin_job(
            match &op {
                Transfer::Export(_) => Job::Export,
                Transfer::Import(_) => Job::Import,
                Transfer::Restore(id) => Job::Restore(*id),
            },
            cx,
        );
        let root = self.root.clone();
        let data = self.data.clone();
        let rev = self.revision;
        let allow = self.prefs.allow_overlap;
        let job = cx.background_executor().spawn(async move {
            match op {
                Transfer::Export(path) => ics::export(&data, &path).map(|n| {
                    (
                        None,
                        format!("{} · {n}", tr("Events exported", "Экспортировано событий")),
                    )
                }),
                Transfer::Import(path) => ics::import(&data, &path, allow).map(|new| {
                    let n = new.items.len().saturating_sub(data.items.len());
                    (
                        Some(new),
                        format!("{} · {n}", tr("Added to draft", "Добавлено в черновик")),
                    )
                }),
                Transfer::Restore(id) => backups::restore(&root, id)
                    .map(|d| {
                        (
                            Some(d),
                            tr(
                                "Saving will replace your schedule with this backup",
                                "Восстановление заменит расписание после сохранения",
                            )
                            .into(),
                        )
                    })
                    .map_err(|_| {
                        tr("Cannot read backup", "Не удалось прочитать копию").to_string()
                    }),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.data_job = None;
                match result {
                    Err(e) => s.notice(e, cx),
                    Ok((None, msg)) => s.notice(msg, cx),
                    Ok((Some(next), msg)) => {
                        if !s.on_data_page() || s.revision != rev {
                            s.notice(
                                tr("Try again in Settings", "Повторите операцию в настройках")
                                    .into(),
                                cx,
                            );
                            return;
                        }
                        if next == s.data {
                            s.notice(tr("No changes", "Изменений нет").into(), cx);
                            return;
                        }
                        s.toggle_quick_edit(cx);
                        if s.quick_edit.is_none() {
                            return;
                        }
                        if s.save(next, cx) {
                            s.switch(Mode::Week, cx);
                            s.notice(msg, cx)
                        } else {
                            // The checkpoint failed before the workspace changed.
                            s.end_quick(false, cx);
                            s.settings_open = true;
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }
    pub(super) fn storage_settings(&self, details: Div, cx: &Context<Self>) -> Stateful<Div> {
        let days = self.prefs.backup_interval;
        let job = self.data_job;
        let actions = row()
            .gap_2()
            .flex_wrap()
            .child(self.data_button(
                "backup",
                if job == Some(Job::Backup) {
                    tr("Backing up…", "Создание копии…")
                } else {
                    tr("Back up now", "Создать копию")
                },
                job == Some(Job::Backup),
                cx,
                |s, cx| s.schedule_backup(true, cx),
            ))
            .child(self.data_button(
                "ics-export",
                match job {
                    Some(Job::PickExport) => tr("Save as…", "Сохранить как…"),
                    Some(Job::Export) => tr("Exporting…", "Экспорт…"),
                    _ => tr("Export .ics", "Экспорт .ics"),
                },
                matches!(job, Some(Job::PickExport | Job::Export)),
                cx,
                |s, cx| s.choose_calendar(false, cx),
            ))
            .child(self.data_button(
                "ics-import",
                match job {
                    Some(Job::PickImport) => tr("Choose file…", "Выбор файла…"),
                    Some(Job::Import) => tr("Importing…", "Импорт…"),
                    _ => tr("Import .ics", "Импорт .ics"),
                },
                matches!(job, Some(Job::PickImport | Job::Import)),
                cx,
                |s, cx| s.choose_calendar(true, cx),
            ));
        let mut copies = col()
            .gap(ui(8.))
            .child(theme::section(tr("Backup and transfer", "Копирование и перенос")))
            .child(actions)
            .child(settings_hint(tr(
                "Single events in local time. Exported .ics files include unencrypted titles, descriptions and tags.",
                "В .ics попадают одиночные события в местном времени. Названия, описания и теги не шифруются.",
            )))
            .child(settings_hint(tr(
                "Import and restore open a draft. Review it before saving.",
                "Импорт и восстановление откроют черновик. Проверьте его перед сохранением.",
            )))
            .child(theme::section(tr("Automatic backups", "Автоматические копии")).mt(ui(12.)))
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .child(tr("Frequency", "Частота"))
                    .children(
                        [
                            (0, tr("Off", "Выкл.")),
                            (1, tr("Daily", "Ежедневно")),
                            (7, tr("Weekly", "Раз в неделю")),
                        ]
                        .map(|(n, name)| {
                            button(("interval", n as usize), name, n == days).on_click(cx.listener(
                                move |s, _, _, cx| {
                                    s.prefs.backup_interval = n;
                                    s.configure_worker(cx);
                                    s.schedule_backup(false, cx)
                                },
                            ))
                        }),
                    ),
            );
        if days != 0 {
            copies = copies.child(hour_row(
                tr("Local time", "Местное время"),
                self.prefs.backup_hour as i32,
                [0usize, 1].map(|i| {
                    let d = if i == 0 { -1 } else { 1 };
                    button(("backup-hour", i), if i == 0 { "−" } else { "+" }, false).on_click(
                        cx.listener(move |s, _, _, cx| {
                            s.prefs.backup_hour =
                                (s.prefs.backup_hour as i32 + d).rem_euclid(24) as u32;
                            s.write_prefs(cx);
                            s.schedule_backup(false, cx)
                        }),
                    )
                }),
            ));
            copies = copies.child(settings_hint(tr(
                "Missed backups run at the next launch.",
                "Пропущенная копия создаётся при следующем запуске.",
            )));
        }
        let history = col()
            .gap(ui(8.))
            .child(theme::section(tr("Local backups", "Копии на устройстве")))
            .child(settings_hint(tr(
                "The last seven backups require your profile key.",
                "Хранятся семь последних копий. Для чтения нужен ключ профиля.",
            )))
            .when(self.snapshots.is_empty(), |c| {
                c.child(settings_hint(tr("No backups yet", "Копий пока нет")))
            })
            .children(
                self.snapshots
                    .iter()
                    .enumerate()
                    .map(|(i, &(id, ref label))| {
                        let active = job == Some(Job::Restore(id));
                        row()
                            .gap_2()
                            .flex_wrap()
                            .border_t_1()
                            .border_color(rgb(LINE))
                            .pt(ui(8.))
                            .child(label.clone())
                            .child(self.data_button(
                                ("restore", i),
                                if active {
                                    tr("Reading…", "Чтение…")
                                } else {
                                    tr("Restore", "Восстановить")
                                },
                                active,
                                cx,
                                move |s, cx| s.transfer(Transfer::Restore(id), cx),
                            ))
                    }),
            );
        settings_columns(
            "storage-settings",
            copies.child(details.mt(ui(12.))),
            history,
        )
    }
}

use super::*;
use gpui_component::input::InputEvent;
use std::collections::{HashMap, HashSet};

const ROW_HEIGHT: f32 = 47.;
fn group_names() -> [&'static str; 3] {
    [
        tr("Unscheduled", "Без времени"),
        tr("Scheduled", "В расписании"),
        tr("Completed", "Выполнено"),
    ]
}
const PALETTE: [u32; 10] = [
    0xb6bec7, 0x97beae, 0x8db6bc, 0x97abc8, 0xb7a6bf, 0xc395a7, 0xc9897f, 0xcfa780, 0xc9b87a,
    0xabb98d,
];

fn next_color(tags: &[Tag]) -> String {
    let used: HashSet<_> = tags.iter().map(|t| t.color.to_ascii_lowercase()).collect();
    (0..PALETTE.len())
        .map(|i| format!("#{:06x}", PALETTE[(tags.len() + i) % PALETTE.len()]))
        .find(|color| !used.contains(color))
        .unwrap_or_else(|| format!("#{:06x}", PALETTE[tags.len() % PALETTE.len()]))
}

pub(super) struct Library {
    search: Entity<InputState>,
    group: Option<usize>,
    selection: Option<HashSet<u64>>,
    pub(super) scroll: UniformListScrollHandle,
}

enum Row {
    Heading(String, usize, i32),
    Item(usize),
}

// Each task has one row on its start date. Earlier tasks that are still
// running cover a single prefix of the day, up to the latest end.
fn scheduled_minutes<'a>(
    day: i32,
    tasks: impl Iterator<Item = &'a Task>,
    carry: &mut Option<&'a Task>,
) -> i32 {
    let mut parts = Vec::new();
    if let Some(part) = carry.and_then(|t| t.segment(day)) {
        parts.push(part);
    }
    for task in tasks {
        if let Some(part) = task.segment(day) {
            parts.push(part);
        }
        if carry.is_none_or(|prev| {
            (task.end_day(), task.end_minute()) > (prev.end_day(), prev.end_minute())
        }) {
            *carry = Some(task);
        }
    }
    crate::occupied(parts.iter())
}

fn schedule_text(task: &Task) -> String {
    match task.d {
        None => tr("Schedule", "Назначить время").into(),
        Some(day) if task.done && task.end_day() == Some(day) => {
            format!("{} · {}", short(day), time(task.t))
        }
        Some(_) => range_text(task),
    }
}

struct TagDraft {
    id: Option<u64>,
    name: Entity<InputState>,
    color: String,
    error: Option<&'static str>,
}

type TagForm = Entity<Option<TagDraft>>;

impl Library {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Planner>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr("Search tasks", "Поиск по задачам"))
        });
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.library.reset_list();
                cx.notify();
            }
        })
        .detach();

        Self {
            search,
            group: None,
            selection: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn localize(&mut self, w: &mut Window, cx: &mut Context<Planner>) {
        self.search.update(cx, |v, cx| {
            v.set_placeholder(tr("Search tasks", "Поиск по задачам"), w, cx)
        });
    }

    pub(super) fn reset_list(&mut self) {
        self.selection = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn toggle_selection(&mut self, id: u64) {
        let selection = self.selection.get_or_insert_with(HashSet::new);
        if !selection.insert(id) {
            selection.remove(&id);
        }
    }
}

fn tag_counts<'a>(tasks: impl Iterator<Item = &'a Task>) -> HashMap<u64, usize> {
    let mut counts = HashMap::new();
    for task in tasks {
        for &id in &task.tags {
            *counts.entry(id).or_default() += 1;
        }
    }
    counts
}

fn dot(color: Rgba) -> Div {
    div().size(ui(6.)).flex_shrink_0().rounded_full().bg(color)
}

fn control(view: Stateful<Div>) -> Stateful<Div> {
    view.role(Role::Button)
        .tab_index(0)
        .focus_visible(|s| s.border_1().border_color(rgb(TEXT)))
}

fn field(state: &Entity<InputState>) -> Input {
    Input::new(state)
        .appearance(false)
        .border_1()
        .border_color(rgb(LINE))
        .rounded(ui(6.))
        .bg(rgb(PANEL))
        .text_color(rgb(TEXT))
}

fn filter_row(
    id: impl Into<ElementId>,
    name: &str,
    count: usize,
    active: bool,
    tint: Option<Rgba>,
) -> Stateful<Div> {
    let ink = Ink::new(tint);
    control(row().id(id))
        .aria_toggled(active.into())
        .gap_2()
        .flex_1()
        .min_w_0()
        .h(ui(34.))
        .px_2()
        .rounded(ui(6.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(HOVER)))
        .when(active, |s| {
            s.bg(if tint.is_some() {
                ink.surface
            } else {
                rgb(ACTIVE)
            })
        })
        .when(tint.is_some(), |s| s.child(dot(ink.mark)))
        .child(div().flex_1().min_w_0().truncate().child(name.to_owned()))
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(count.to_string()),
        )
}

impl Planner {
    pub(super) fn focus_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.library
            .search
            .update(cx, |input, cx| input.focus(window, cx));
    }

    fn tags_button(&self, id: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        control(icon_button(id, IconName::Settings, false))
            .aria_label(tr("Manage tags", "Управление тегами"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.overlay = Some(Overlay::Tags);
                cx.notify();
            }))
    }

    fn library_sidebar(&self, counts: [usize; 3], cx: &mut Context<Self>) -> Stateful<Div> {
        let tags = tag_counts(self.data.items.iter());
        let mut sidebar = div()
            .id("library-sidebar")
            .w(ui(242.))
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(rgb(LINE))
            .bg(rgb(PANEL))
            .p_3()
            .child(
                div()
                    .px_2()
                    .py_3()
                    .text_lg()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tr("Tasks", "Задачи")),
            );

        for (i, label) in std::iter::once(tr("All tasks", "Все задачи"))
            .chain(group_names())
            .enumerate()
        {
            let group = i.checked_sub(1);
            let count = group.map_or_else(|| counts.iter().sum(), |g| counts[g]);
            let selected = self.library.group == group;
            sidebar = sidebar.child(
                filter_row(("library-group", i), label, count, selected, None).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.library.group = group;
                        this.library.reset_list();
                        cx.notify();
                    }),
                ),
            );
        }

        sidebar = sidebar.child(
            row()
                .mt_4()
                .pt_3()
                .mb_1()
                .pl_2()
                .border_t_1()
                .border_color(rgb(LINE))
                .justify_between()
                .child(tr("Tags", "Теги"))
                .child(self.tags_button("library-tags", cx)),
        );
        let untagged = self.data.items.iter().filter(|t| t.tags.is_empty()).count();
        let active = self.filter == Filter::Untagged;
        sidebar = sidebar.when(untagged > 0 || active, |b| {
            b.child(
                filter_row(
                    "library-untagged",
                    tr("Untagged", "Без тегов"),
                    untagged,
                    active,
                    Some(rgb(MUTED)),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.set_filter(
                        if active {
                            Filter::All
                        } else {
                            Filter::Untagged
                        },
                        cx,
                    )
                })),
            )
        });
        sidebar.children(self.data.tags.iter().map(|tag| {
            let id = tag.id;
            let active = self.filter == Filter::Tag(id);
            filter_row(
                ("library-tag", id),
                &tag.name,
                tags.get(&id).copied().unwrap_or(0),
                active,
                Some(color(tag)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_filter(if active { Filter::All } else { Filter::Tag(id) }, cx);
            }))
        }))
    }

    pub(super) fn render_library(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let query = self.library.search.read(cx).value().trim().to_lowercase();
        let mut groups: [Vec<usize>; 3] = Default::default();
        for (index, task) in self.data.items.iter().enumerate() {
            if !self.matches(task) || (!query.is_empty() && !task.n.to_lowercase().contains(&query))
            {
                continue;
            }
            let group = if task.done {
                2
            } else {
                usize::from(task.d.is_some())
            };
            groups[group].push(index);
        }

        let counts = groups.each_ref().map(Vec::len);
        let mut rows = Vec::new();
        let current = today();
        for (group, mut items) in groups.into_iter().enumerate() {
            if items.is_empty() || self.library.group.is_some_and(|g| g != group) {
                continue;
            }
            items.sort_by_key(|&index| {
                let task = &self.data.items[index];
                (task.d, if task.d.is_some() { task.t } else { 0 })
            });
            let mut carry = None;
            for batch in
                items.chunk_by(|&a, &b| group != 1 || self.data.items[a].d == self.data.items[b].d)
            {
                let tasks = batch.iter().map(|&i| &self.data.items[i]);
                let total = if group == 1 {
                    scheduled_minutes(self.data.items[batch[0]].d.unwrap(), tasks, &mut carry)
                } else {
                    tasks.map(|task| task.l).fold(0, i32::saturating_add)
                };
                let label = if group == 1 {
                    let d = self.data.items[batch[0]].d.unwrap();
                    let name = if d == current {
                        tr("Today", "Сегодня")
                    } else {
                        WD[weekday(d)]
                    };
                    format!("{name}, {} {}", short(d), date(d).year())
                } else {
                    group_names()[group].to_owned()
                };
                rows.push(Row::Heading(label, batch.len(), total));
                rows.extend(batch.iter().copied().map(Row::Item));
            }
        }

        let selecting = self.library.selection.is_some();
        let toolbar = row()
            .gap_2()
            .py_4()
            .flex_shrink_0()
            .child(
                div().min_w_0().flex_1().child(
                    field(&self.library.search)
                        .prefix(icon(IconName::Search))
                        .cleanable(true),
                ),
            )
            .child(
                control(button(
                    "library-select",
                    if selecting {
                        tr("Cancel", "Отмена")
                    } else {
                        tr("Select", "Выбрать")
                    },
                    selecting,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.library.selection = (!selecting).then(HashSet::new);
                    cx.notify();
                })),
            )
            .child(
                control(primary("library-add", tr("Add", "Добавить")))
                    .flex_shrink_0()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.library.selection = None;
                        this.create(None, None, window, cx);
                    })),
            );

        let mut main = col().flex_1().min_w_0().h_full().px_5().child(toolbar);
        if let Some(selected) = &self.library.selection
            && !rows.is_empty()
        {
            let visible = rows
                .iter()
                .filter_map(|row| match row {
                    Row::Item(i) => Some(self.data.items[*i].id),
                    Row::Heading(..) => None,
                })
                .collect::<HashSet<_>>();
            main = main.child(self.selection_bar(selected, visible, cx));
        }

        if rows.is_empty() {
            let message = if self.filter != Filter::All || !query.is_empty() {
                tr("No matching tasks", "По этому запросу задач нет")
            } else {
                tr("No tasks yet", "Здесь пока нет задач")
            };
            main = main.child(
                div()
                    .py_8()
                    .text_center()
                    .text_color(rgb(MUTED))
                    .child(message),
            );
        } else {
            let list = uniform_list(
                "library-list",
                rows.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    rows[range]
                        .iter()
                        .map(|entry| {
                            let row = match *entry {
                                Row::Heading(ref label, count, total) => row()
                                    .w_full()
                                    .h(ui(ROW_HEIGHT))
                                    .gap_2()
                                    .child(
                                        div().font_weight(FontWeight::MEDIUM).child(label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .child(format!("·  {count}")),
                                    )
                                    .child(space())
                                    .child(
                                        div().w(ui(84.)).text_size(ui(13.)).child(duration(total)),
                                    )
                                    .child(div().w(ui(188.))),
                                Row::Item(index) => div()
                                    .opacity(this.browse.fade(index % 7))
                                    .child(this.library_task(&this.data.items[index], cx)),
                            };
                            row.on_scroll(
                                cx.listener(|s, e, _, cx| s.wheel(motion::Area::Library, e, cx)),
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.library.scroll)
            .flex_1()
            .min_h_0()
            .w_full();
            main = main.child(list);
        }

        div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .text_sm()
            .text_color(rgb(TEXT))
            .child(self.library_sidebar(counts, cx))
            .child(main)
            .into_any_element()
    }

    fn library_task(&self, task: &Task, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = task.id;
        let selected = self
            .library
            .selection
            .as_ref()
            .is_some_and(|s| s.contains(&id));
        let selecting = self.library.selection.is_some();
        let (mark, label) = match (selecting, selected, task.done) {
            (true, true, _) => (IconName::Check, tr("Deselect", "Снять выбор")),
            (true, false, _) => (IconName::Square, tr("Select task", "Выбрать задачу")),
            (false, _, true) => (
                IconName::CircleCheck,
                tr("Mark as incomplete", "Вернуть в работу"),
            ),
            (false, _, false) => (IconName::Square, tr("Mark as complete", "Завершить задачу")),
        };
        let checkbox = control(icon_button(("library-check", id), mark, selected))
            .role(Role::CheckBox)
            .aria_toggled(if selecting { selected } else { task.done }.into())
            .aria_label(label)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if selecting || event.modifiers().secondary(cx) {
                    this.library.toggle_selection(id);
                    cx.notify();
                    return;
                }
                let mut data = this.data.clone();
                if let Some(task) = data.items.iter_mut().find(|t| t.id == id) {
                    task.done = !task.done;
                    this.commit(data, cx);
                }
            }));

        let title = control(row().id(("library-title", id)))
            .child(self.motion.location(id))
            .when(self.motion.tracks(id, motion::Source::Tasks), |v| {
                v.child(self.motion.card())
            })
            .when(selecting, |s| s.aria_toggled(selected.into()))
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_3()
            .cursor_pointer()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(ui(14.))
                    .when(task.done, |b| b.line_through().text_color(rgb(MUTED)))
                    .child(task.n.clone()),
            )
            .child(
                row()
                    .w(relative(0.39))
                    .overflow_hidden()
                    .gap_3()
                    .text_size(ui(13.))
                    .children(task.tags.iter().filter_map(|id| {
                        let tag = self.data.tags.iter().find(|t| t.id == *id)?;
                        let ink = Ink::new(Some(color(tag)));
                        Some(
                            row()
                                .gap(ui(6.))
                                .px_2()
                                .h(ui(22.))
                                .bg(ink.surface)
                                .text_color(ink.secondary)
                                .rounded(ui(5.))
                                .min_w_0()
                                .child(dot(ink.mark))
                                .child(div().truncate().child(tag.name.clone())),
                        )
                    })),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if selecting || event.modifiers().secondary(cx) {
                    this.library.toggle_selection(id);
                    cx.notify();
                } else if let Some(task) = this.data.items.iter().find(|t| t.id == id) {
                    this.edit_from(task.clone(), Some(motion::Source::Tasks), window, cx);
                }
            }));

        let schedule = schedule_text(task);
        let multiday = task.d != task.end_day();
        self.block(row().id(("library-row", id)), task, cx)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e, _, cx| s.item_menu(id, e, cx)),
            )
            .w_full()
            .h(ui(ROW_HEIGHT))
            .px_2()
            .gap_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .hover(|s| s.bg(rgb(HOVER)))
            .when(selected, |s| s.bg(rgb(ACTIVE)))
            .child(checkbox.when(!selecting && !task.done, |b| {
                b.text_color(self.ink(task).mark)
            }))
            .child(title)
            .child(
                div()
                    .w(ui(84.))
                    .text_size(ui(13.))
                    .text_color(rgb(MUTED))
                    .child(duration(task.l)),
            )
            .child(
                control(button(("library-show", id), schedule, false))
                    .when_some(task.d, |v, d| {
                        let when = if multiday {
                            range_text(task)
                        } else {
                            format!("{} {} · {}", short(d), date(d).year(), time(task.t))
                        };
                        let label =
                            format!("{} · {when}", tr("Open in calendar", "Открыть в календаре"));
                        v.aria_label(label.clone()).tooltip(move |w, cx| {
                            gpui_component::tooltip::Tooltip::new(label.clone()).build(w, cx)
                        })
                    })
                    .min_w(ui(176.))
                    .when(multiday, |v| v.text_size(ui(13.)))
                    .justify_between()
                    .flex_shrink_0()
                    .gap_2()
                    .child(icon(IconName::ArrowRight))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(task) = this.data.items.iter().find(|t| t.id == id).cloned() {
                            this.library.selection = None;
                            this.show_task(&task, cx);
                        }
                    })),
            )
    }

    fn selection_bar(
        &self,
        selected: &HashSet<u64>,
        visible: HashSet<u64>,
        cx: &mut Context<Self>,
    ) -> Div {
        let targets = std::rc::Rc::new(
            selected
                .intersection(&visible)
                .copied()
                .collect::<HashSet<_>>(),
        );
        let count = targets.len();
        let all = count == visible.len() && count != 0;
        let bar = row()
            .flex_shrink_0()
            .gap_3()
            .pb_3()
            .child(div().whitespace_nowrap().child(if russian() {
                format!("Выбрано · {count}")
            } else {
                format!("Selected · {count}")
            }))
            .child(
                control(button(
                    "library-all",
                    if all {
                        tr("Deselect all", "Снять выбор")
                    } else {
                        tr("Select all", "Выбрать все")
                    },
                    false,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.library.selection =
                        Some(if all { HashSet::new() } else { visible.clone() });
                    cx.notify();
                })),
            );
        if count == 0 {
            return bar;
        }

        let counts = tag_counts(
            self.data
                .items
                .iter()
                .filter(|task| targets.contains(&task.id)),
        );
        let actions = div()
            .id("library-assign")
            .flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .flex_wrap()
            .max_h(ui(100.))
            .overflow_y_scroll()
            .children(self.data.tags.iter().map(|tag| {
                let targets = targets.clone();
                let id = tag.id;
                let remove = counts.get(&id) == Some(&count);
                let label = format!("{} {}", if remove { "−" } else { "+" }, tag.name);
                control(button(("library-assign", id), label, remove))
                    .aria_toggled(remove.into())
                    .gap_2()
                    .child(dot(Ink::new(Some(color(tag))).mark))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut data = this.data.clone();
                        for task in data.items.iter_mut().filter(|t| targets.contains(&t.id)) {
                            if remove {
                                task.tags.retain(|&t| t != id);
                            } else if !task.tags.contains(&id) {
                                task.tags.push(id);
                            }
                        }
                        if this.save(data, cx) && remove && this.filter == Filter::Tag(id) {
                            this.library.selection = None;
                        }
                    }))
            }));
        bar.child(actions)
            .child(self.tags_button("library-manage", cx))
    }

    fn begin_tag(
        &self,
        form: &TagForm,
        tag: Option<&Tag>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Tag name", "Название тега"))
                .default_value(tag.map(|t| t.name.clone()).unwrap_or_default())
        });
        let weak = form.downgrade();
        cx.subscribe(&name, move |this, _, event: &InputEvent, cx| {
            let Some(form) = weak.upgrade() else { return };
            match event {
                InputEvent::PressEnter { .. } => this.save_tag(&form, cx),
                InputEvent::Change => form.update(cx, |draft, cx| {
                    if let Some(draft) = draft
                        && draft.error.take().is_some()
                    {
                        cx.notify();
                    }
                }),
                _ => {}
            }
        })
        .detach();
        name.update(cx, |state, cx| state.focus(window, cx));
        let color = tag
            .map(|t| t.color.clone())
            .unwrap_or_else(|| next_color(&self.data.tags));
        form.update(cx, |draft, cx| {
            *draft = Some(TagDraft {
                id: tag.map(|t| t.id),
                name,
                color,
                error: None,
            });
            cx.notify();
        });
    }

    fn save_tag(&mut self, form: &TagForm, cx: &mut Context<Self>) {
        let Some(draft) = form.read(cx) else { return };
        let name = draft.name.read(cx).value().trim().to_owned();
        let key = name.to_lowercase();
        let error = if name.is_empty() {
            Some(tr("Enter a tag name", "Введите название тега"))
        } else if name.chars().count() > 26 {
            Some(tr(
                "Tag names can contain up to 26 characters",
                "В названии может быть до 26 символов",
            ))
        } else if self
            .data
            .tags
            .iter()
            .any(|t| Some(t.id) != draft.id && t.name.trim().to_lowercase() == key)
        {
            Some(tr(
                "A tag with this name already exists",
                "Тег с таким названием уже есть",
            ))
        } else {
            None
        };
        if error.is_some() {
            form.update(cx, |draft, cx| {
                if let Some(draft) = draft {
                    draft.error = error;
                    cx.notify();
                }
            });
            return;
        }

        let mut data = self.data.clone();
        let color = draft.color.clone();
        if let Some(id) = draft.id {
            let Some(tag) = data.tags.iter_mut().find(|t| t.id == id) else {
                self.notice(
                    tr("This tag no longer exists", "Тег больше не существует").into(),
                    cx,
                );
                return;
            };
            tag.name = name;
            tag.color = color;
        } else {
            let ids: HashSet<_> = data.tags.iter().map(|t| t.id).collect();
            let id = (0..).find(|id| !ids.contains(id)).unwrap();
            data.tags.push(Tag { id, name, color });
        }
        if self.save(data, cx) {
            form.update(cx, |draft, cx| {
                *draft = None;
                cx.notify();
            });
        }
    }

    fn tag_editor(&self, form: &TagForm, cx: &Context<Self>) -> AnyElement {
        let Some(draft) = form.read(cx) else {
            let form = form.clone();
            return control(primary("new-tag", tr("Create tag", "Создать тег")))
                .justify_center()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin_tag(&form, None, window, cx);
                }))
                .into_any_element();
        };

        let palette = row()
            .justify_between()
            .children(PALETTE.into_iter().map(|tint| {
                let hex = format!("#{tint:06x}");
                let active = draft.color.eq_ignore_ascii_case(&hex);
                let form = form.clone();
                control(div().id(("tag-color", tint)))
                    .aria_toggled(active.into())
                    .aria_label(if russian() {
                        format!("Цвет {hex}")
                    } else {
                        format!("Color {hex}")
                    })
                    .size(ui(28.))
                    .p(ui(3.))
                    .rounded(ui(6.))
                    .border_1()
                    .border_color(rgb(if active { TEXT } else { LINE }))
                    .hover(|s| s.border_color(rgb(TEXT)))
                    .cursor_pointer()
                    .child(div().size_full().rounded(ui(6.)).bg(rgb(tint)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        form.update(cx, |draft, cx| {
                            if let Some(draft) = draft {
                                draft.color.clone_from(&hex);
                                cx.notify();
                            }
                        });
                    }))
            }));

        let cancel = form.clone();
        let save = form.clone();
        col()
            .gap_3()
            .child(if draft.id.is_some() {
                tr("Edit tag", "Изменить тег")
            } else {
                tr("New tag", "Новый тег")
            })
            .child(field(&draft.name))
            .when_some(draft.error, |s, error| {
                s.child(div().text_xs().child(error))
            })
            .child(palette)
            .child(
                row()
                    .justify_end()
                    .gap_2()
                    .child(
                        control(button("cancel-tag", tr("Cancel", "Отмена"), false)).on_click(
                            cx.listener(move |_, _, _, cx| {
                                cancel.update(cx, |draft, cx| {
                                    *draft = None;
                                    cx.notify();
                                });
                            }),
                        ),
                    )
                    .child(
                        control(outline(button("save-tag", tr("Save", "Сохранить"), true)))
                            .on_click(cx.listener(move |this, _, _, cx| this.save_tag(&save, cx))),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_tags(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Черновик живёт только до закрытия окна тегов, в том числе по Escape.
        let form: TagForm = window.use_state(cx, |_, _| None);
        let counts = tag_counts(self.data.items.iter());
        let mut filters = div().id("tag-filters").min_h_0().overflow_y_scroll().child(
            filter_row(
                "tag-all",
                tr("All tasks", "Все задачи"),
                self.data.items.len(),
                self.filter == Filter::All,
                None,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_filter(Filter::All, cx);
                this.close(cx);
            })),
        );

        for tag in &self.data.tags {
            let id = tag.id;
            let edit = form.clone();
            filters = filters.child(
                row()
                    .gap_2()
                    .py_1()
                    .child(
                        filter_row(
                            ("tag-filter", id),
                            &tag.name,
                            counts.get(&id).copied().unwrap_or(0),
                            self.filter == Filter::Tag(id),
                            Some(color(tag)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_filter(Filter::Tag(id), cx);
                            this.close(cx);
                        })),
                    )
                    .child(
                        control(button(("tag-edit", id), tr("Edit", "Изменить"), false)).on_click(
                            cx.listener(move |this, _, window, cx| {
                                if let Some(tag) = this.data.tags.iter().find(|tag| tag.id == id) {
                                    this.begin_tag(&edit, Some(tag), window, cx);
                                }
                            }),
                        ),
                    ),
            );
        }

        let count = self.data.items.iter().filter(|t| t.tags.is_empty()).count();
        if count > 0 || self.filter == Filter::Untagged {
            filters = filters.child(
                filter_row(
                    "tag-untagged",
                    tr("Untagged", "Без тегов"),
                    count,
                    self.filter == Filter::Untagged,
                    None,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.set_filter(Filter::Untagged, cx);
                    s.close(cx)
                })),
            );
        }
        col()
            .id("tags-modal")
            .role(Role::Dialog)
            .aria_label(tr("Tags", "Теги"))
            .tab_group()
            .occlude()
            .w(ui(380.))
            .max_h(window.viewport_size().height - window.rem_size() * 2.5)
            .gap_3()
            .p_4()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(ui(6.))
            .text_sm()
            .text_color(rgb(TEXT))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .flex_shrink_0()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::MEDIUM)
                            .child(tr("Tags", "Теги")),
                    )
                    .child(
                        control(icon_button("close-tags", IconName::Close, false))
                            .aria_label(tr("Close", "Закрыть"))
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .child(filters)
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .pt_3()
                    .flex_shrink_0()
                    .child(self.tag_editor(&form, cx)),
            )
            .into_any_element()
    }
}

#![cfg_attr(windows, windows_subsystem = "windows")]

mod backend;
mod backups;
mod calendar;
mod data_ui;
mod date_picker;
mod editor;
mod general;
mod glyphs;
mod groups;
mod ics;
mod recovery;
mod system;
mod tray;
use groups::{Filter, Ink};
mod library;
mod model;
mod motion;
mod panels;
mod preview;
mod quick;
mod slots;
mod theme;
mod updates;

use calendar::Gesture;
use chrono::{Datelike, Local, NaiveDate, Timelike};
use editor::Editor;
use gpui::{prelude::*, *};
use gpui_component::{
    Icon, Root, Theme, ThemeMode,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
};
use gpui_kit_assets::IconName;
use library::Library;
use model::{Tag, Task, Workspace};
use std::{path::PathBuf, time::Duration};

use std::sync::atomic::{AtomicBool, Ordering};
static RUSSIAN: AtomicBool = AtomicBool::new(false);
fn russian() -> bool {
    RUSSIAN.load(Ordering::Relaxed)
}
fn tr(en: &'static str, ru: &'static str) -> &'static str {
    if russian() { ru } else { en }
}
struct Localized<const N: usize>([&'static str; N], [&'static str; N]);
impl<const N: usize> std::ops::Deref for Localized<N> {
    type Target = [&'static str; N];
    fn deref(&self) -> &Self::Target {
        if russian() { &self.1 } else { &self.0 }
    }
}
fn occupied<'a>(tasks: impl Iterator<Item = &'a Task>) -> i32 {
    let mut spans = tasks.map(|t| (t.t, t.t + t.l)).collect::<Vec<_>>();
    spans.sort_unstable();
    let mut end = 0;
    spans
        .into_iter()
        .map(|(start, until)| {
            let n = (until - end.max(start)).max(0);
            end = end.max(until);
            n
        })
        .sum()
}
const TEXT: u32 = 0xeeeeee;
const MUTED: u32 = 0xa0a0a0;
const LINE: u32 = 0x252525;
const PANEL: u32 = 0;
const HOVER: u32 = 0x101010;
const ACTIVE: u32 = 0x131313;
const CARD: u32 = 0x191919;
const CARD_BORDER: u32 = 0x343434;

const MONTHS: Localized<12> = Localized(
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    [
        "Январь",
        "Февраль",
        "Март",
        "Апрель",
        "Май",
        "Июнь",
        "Июль",
        "Август",
        "Сентябрь",
        "Октябрь",
        "Ноябрь",
        "Декабрь",
    ],
);
const WEEK: Localized<7> = Localized(
    [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ],
    [
        "Понедельник",
        "Вторник",
        "Среда",
        "Четверг",
        "Пятница",
        "Суббота",
        "Воскресенье",
    ],
);
const WD: Localized<7> = Localized(
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
);
fn day_id(d: NaiveDate) -> i32 {
    (d - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days() as i32
}
fn date(d: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(1970, 1, 1).unwrap() + chrono::Duration::days(d as i64)
}
fn today() -> i32 {
    day_id(Local::now().date_naive())
}
fn now() -> i32 {
    let t = Local::now();
    (t.hour() * 60 + t.minute()) as i32
}
fn weekday(d: i32) -> usize {
    date(d).weekday().num_days_from_monday() as usize
}
fn monday(d: i32) -> i32 {
    d - weekday(d) as i32
}
fn short(d: i32) -> String {
    if !russian() {
        return date(d).format("%b %-d").to_string();
    }
    let v = date(d);
    format!(
        "{} {}",
        v.day(),
        [
            "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"
        ][v.month0() as usize]
    )
}
fn time(t: i32) -> String {
    format!("{:02}:{:02}", t / 60, t % 60)
}
fn range_text(t: &Task) -> String {
    match (t.d, t.end_day()) {
        (Some(d), Some(end)) if end != d => {
            let label = |day| {
                if date(end).year() == date(d).year() {
                    short(day)
                } else {
                    format!("{} {}", short(day), date(day).year())
                }
            };
            format!(
                "{} {} – {} {}",
                label(d),
                time(t.t),
                label(end),
                time(t.end_minute())
            )
        }
        (Some(_), _) => format!("{} – {}", time(t.t), time(t.end_minute())),
        _ => duration(t.l),
    }
}
fn duration(l: i32) -> String {
    if l >= 1440 {
        let unit = tr("d", " д");
        let days = format!("{}{unit}", l / 1440);
        return if l % 1440 == 0 {
            days
        } else {
            format!("{days} {}", duration(l % 1440))
        };
    }
    if !russian() {
        return match (l / 60, l % 60) {
            (0, m) => format!("{m}m"),
            (h, 0) => format!("{h}h"),
            (h, m) => format!("{h}h {m}m"),
        };
    }
    match (l / 60, l % 60) {
        (0, m) => format!("{m} мин"),
        (h, 0) => format!("{h} ч"),
        (h, m) => format!("{h} ч {m} мин"),
    }
}
fn color(t: &Tag) -> Rgba {
    rgb(u32::from_str_radix(t.color.trim_start_matches('#'), 16).unwrap_or(MUTED))
}
fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn space() -> Div {
    div().flex_1().min_w_0()
}
// Nominal units at 100%. Hairline rules remain one device-independent pixel.
fn ui(n: f32) -> Rems {
    rems(n / 16.)
}
// The reference density is adaptive. The user controls a relative percentage.
fn display_scale(size: Size<Pixels>, adjustment: i32) -> f32 {
    let w = f32::from(size.width);
    let h = f32::from(size.height);
    let fit = (w / 960.).min(h / 640.).max(1.);
    let base = ((w / 1640.).min(h / 920.).clamp(1., 1.5) * 20.).round() / 20.;
    let normal = (base - 0.2).max(0.9) * 0.95;
    let factor = 1. + adjustment.clamp(-6, 6) as f32 * 0.05;
    (normal * factor).min(fit)
}
fn icon(name: IconName) -> Icon {
    Icon::new(name).size(ui(17.))
}
fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool) -> Stateful<Div> {
    row()
        .id(id)
        .h(ui(34.))
        .px(ui(12.))
        .rounded(ui(theme::CONTROL))
        .justify_center()
        .gap_2()
        .flex_shrink_0()
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(ui(14.))
        .text_color(rgb(if active { TEXT } else { 0xbdbdbd }))
        .border_1()
        .border_color(if active { rgb(0x565656) } else { rgba(0) })
        .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(TEXT)))
        .child(label.into())
}
fn icon_button(id: impl Into<ElementId>, name: IconName, active: bool) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .focus_visible(|b| b.border_1().border_color(rgb(TEXT)))
        .size(ui(34.))
        .flex_shrink_0()
        .justify_center()
        .rounded(ui(theme::CONTROL))
        .text_color(rgb(if active { TEXT } else { 0xc6c6c6 }))
        .border_1()
        .border_color(if active { rgb(0x565656) } else { rgba(0) })
        .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(TEXT)))
        .cursor_pointer()
        .child(glyphs::thin(name))
}
fn outline(b: Stateful<Div>) -> Stateful<Div> {
    b.border_1().border_color(rgb(LINE))
}
fn primary(id: &'static str, label: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .gap_2()
        .h(ui(34.))
        .px(ui(13.))
        .rounded(ui(theme::CONTROL))
        .border_1()
        .border_color(rgb(0x595959))
        .text_color(rgb(TEXT))
        .text_size(ui(14.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|s| s.bg(rgb(HOVER)))
        .child(glyphs::thin(IconName::Plus))
        .child(label)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Day,
    Week,
    Month,
    Tasks,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Overlay {
    Recover,
    Leave,
    Tags,
    Search,
    Date(i32),
    Menu(u64, i32, i32),
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Prefs {
    work_start: i32,
    work_end: i32,
    lunch: bool,
    lunch_start: i32,
    lunch_end: i32,
    event_minutes: i32,
    russian: bool,
    allow_overlap: bool,
    reminders: bool,
    lead: u32,
    autostart: bool,
    tray: bool,
    hidden_start: bool,
    backup_interval: u32,
    backup_hour: u32,
    accent: usize,
    tiles: bool,
    tracks: bool,
    hidden: bool,
    groups_collapsed: bool,
    zoom: i32,
    #[serde(rename = "scale_steps")]
    interface: i32,
    #[serde(default, rename = "interface", skip_serializing)]
    legacy_scale: Option<i32>,
    motion: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            work_start: 9,
            work_end: 18,
            lunch: false,
            lunch_start: 12,
            lunch_end: 13,
            event_minutes: 30,
            russian: false,
            allow_overlap: false,
            reminders: false,
            lead: 0,
            autostart: false,
            tray: false,
            hidden_start: false,
            backup_interval: 0,
            backup_hour: 20,
            accent: 0,
            tiles: true,
            tracks: true,
            hidden: false,
            groups_collapsed: false,
            zoom: 0,
            interface: 0,
            legacy_scale: None,
            motion: true,
        }
    }
}
impl Prefs {
    fn normalize(&mut self) {
        #[cfg(not(target_os = "linux"))]
        {
            self.tray = false;
            self.hidden_start = false;
        }
        if let Some(old) = self.legacy_scale.take() {
            // The former compact preset is now standard.
            self.interface = if old < 0 { (old + 4).min(0) } else { old };
        }
        self.interface = self.interface.clamp(-6, 6);
        self.lunch_start = self.lunch_start.clamp(0, 23);
        self.lunch_end = self.lunch_end.clamp(self.lunch_start + 1, 24);
        if ![15, 30, 45, 60, 90, 120].contains(&self.event_minutes) {
            self.event_minutes = 30;
        }
        self.work_start = self.work_start.clamp(0, 23);
        self.work_end = self.work_end.clamp(self.work_start + 1, 24);
        self.lead = self.lead.min(60);
        self.backup_hour = self.backup_hour.min(23);
        if !matches!(self.backup_interval, 0 | 1 | 7) {
            self.backup_interval = 0;
        }
        self.zoom = self.zoom.clamp(-4, 6);
        if self.accent >= theme::ACCENTS.len() {
            self.accent = 0;
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HistoryAction {
    Undo,
    Redo,
}

impl HistoryAction {
    fn shortcut(key: &str, shift: bool) -> Option<Self> {
        match key {
            "z" | "Z" | "я" | "Я" => Some(if shift { Self::Redo } else { Self::Undo }),
            "y" | "Y" | "н" | "Н" if !shift => Some(Self::Redo),
            _ => None,
        }
    }
}

#[derive(Default)]
struct History {
    past: Vec<Workspace>,
    future: Vec<Workspace>,
}

impl History {
    fn push(&mut self, previous: Workspace) {
        self.future.clear();
        if self.past.len() == 30 {
            self.past.remove(0);
        }
        self.past.push(previous);
    }

    fn target(&self, action: HistoryAction) -> Option<&Workspace> {
        match action {
            HistoryAction::Undo => self.past.last(),
            HistoryAction::Redo => self.future.last(),
        }
    }

    // Only advance after the document or Quick checkpoint was written.
    fn advance(&mut self, action: HistoryAction, previous: Workspace) {
        let (from, to) = match action {
            HistoryAction::Undo => (&mut self.past, &mut self.future),
            HistoryAction::Redo => (&mut self.future, &mut self.past),
        };
        from.pop();
        to.push(previous);
    }
}

struct Planner {
    data: Workspace,
    pending: Option<(i64, recovery::Snapshot)>,
    last_form: Option<recovery::Form>,
    settings_tab: usize,
    discard_selected: bool,
    data_job: Option<data_ui::Job>,
    snapshots: Vec<(i64, String)>,
    revision: i64,
    root: PathBuf,
    undo: History,
    quick_edit: Option<quick::Session>,
    draft: Option<Workspace>,
    day: i32,
    mode: Mode,
    last: Mode,
    filter: Filter,
    picked: Option<u64>,
    overlay: Option<Overlay>,
    editor: Option<Editor>,
    date_menu: Option<date_picker::Menu>,
    motion: motion::Motion,
    browse: motion::Browse,
    timeline: calendar::Timeline,
    journal: Option<editor::Journal>,
    library: Library,
    prefs: Prefs,
    worker: general::Worker,
    updates: updates::Status,
    scale: f32,
    scroll: ScrollHandle,
    gesture: Option<Gesture>,
    overview_grab: Option<f32>,
    hover: Option<(i32, i32)>,
    focus: FocusHandle,
    search: Entity<InputState>,
    quick: Entity<InputState>,
    query: String,
    hit: usize,
    message: Option<String>,
    notice_id: u64,
    selected: Option<u64>,
    free_highlight: Option<(i32, i32, i32)>,
    pointed: Option<u64>,
    confirm_clear: bool,
    settings_open: bool,
    backend: backend::Backend,
    checking: bool,
}
impl Planner {
    fn new(
        root: PathBuf,
        mut backend: backend::Backend,
        revision: i64,
        data: Workspace,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let prefs = system::read_prefs(&root);
        let scale = display_scale(w.viewport_size(), prefs.interface);
        Theme::global_mut(cx).font_size = px(16. * scale);
        w.set_rem_size(px(16. * scale));
        cx.observe_window_bounds(w, |s, w, cx| s.rescale(w, cx))
            .detach();
        let search = cx.new(|cx| {
            InputState::new(w, cx).placeholder(tr("Find a task or tag", "Найти задачу или тег"))
        });
        let quick =
            cx.new(|cx| InputState::new(w, cx).placeholder(tr("Add a task", "Добавить задачу")));
        cx.subscribe_in(&search, w, |s, el, ev: &InputEvent, w, cx| match ev {
            InputEvent::Change => {
                s.query = el.read(cx).value().trim().to_lowercase();
                s.hit = 0;
                cx.notify()
            }
            InputEvent::PressEnter { .. } => s.open_result(w, cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&quick, w, |s, el, ev: &InputEvent, w, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let name = el.read(cx).value().trim().to_owned();
                if name.is_empty() {
                    return;
                }
                let mut next = s.data.clone();
                let mut t = s.new_task(None, None);
                t.n = name;
                t.l = 30;
                next.items.push(t);
                if s.save(next, cx) {
                    el.update(cx, |v, cx| v.set_value("", w, cx))
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let pending = backend
            .recovery
            .take()
            .and_then(|(r, b)| Some((r, serde_json::from_str(&b).ok()?)));
        let mut s = Self {
            overlay: pending.as_ref().map(|_| Overlay::Recover),
            pending,
            last_form: None,
            settings_tab: 0,
            discard_selected: false,
            data_job: None,
            snapshots: backups::list(&root),
            data,
            root,
            revision,
            day: today(),
            mode: Mode::Week,
            last: Mode::Week,
            undo: History::default(),
            quick_edit: None,
            draft: None,
            filter: Filter::All,
            picked: None,

            editor: None,
            date_menu: None,
            motion: Default::default(),
            browse: Default::default(),
            timeline: Default::default(),
            journal: None,
            library: Library::new(w, cx),
            worker: general::Worker::new(&prefs),
            updates: updates::Status::Idle,
            prefs,
            scale,
            scroll: ScrollHandle::new(),
            gesture: None,
            overview_grab: None,
            hover: None,
            focus,
            search,
            quick,
            query: String::new(),
            hit: 0,
            message: None,
            notice_id: 0,
            selected: None,
            free_highlight: None,
            pointed: None,
            confirm_clear: false,
            settings_open: false,
            backend,
            checking: false,
        };
        s.check_updates(false, cx);
        let owner = cx.weak_entity();
        let handle = w.window_handle();
        let wake = s.root.join("activate");
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                if this.upgrade().is_none() {
                    break;
                }
                if wake.exists() && std::fs::remove_file(&wake).is_ok() {
                    let _ = handle.update(cx, |_, w, cx| {
                        w.activate_window();
                        cx.activate(true);
                    });
                }
            }
        })
        .detach();
        w.on_window_should_close(cx, move |_, cx| {
            owner
                .update(cx, |s, cx| {
                    s.worker.flush(&s.root);
                    if s.editor.is_some() || s.journal.is_some() {
                        s.tick_form(cx);
                        return s.form_snapshot(cx) == s.last_form;
                    }
                    if !s.dirty() {
                        return true;
                    }
                    if let Some(q) = &mut s.quick_edit {
                        q.closing = true;
                    }
                    s.overlay = Some(Overlay::Leave);
                    cx.notify();
                    false
                })
                .unwrap_or(true)
        });
        s.scroll_to(8 * 60 + 45);
        s.schedule_backup(false, cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update(cx, |s, cx| {
                        if !s.motion.transitioning() {
                            s.tick_form(cx)
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs((60 - Local::now().second()) as u64))
                    .await;
                if this
                    .update(cx, |s, cx| {
                        if Local::now().minute() == 0 {
                            s.schedule_backup(false, cx)
                        }
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        s
    }
    fn rescale(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let next = display_scale(w.viewport_size(), self.prefs.interface);
        if (next - self.scale).abs() < 0.001 {
            return;
        }
        let off = self.scroll.offset();
        let minute = -f32::from(if self.across() { off.x } else { off.y }) * 60. / self.hour();
        self.scale = next;
        Theme::global_mut(cx).font_size = px(16. * next);
        w.set_rem_size(px(16. * next));
        self.scroll_to(minute.round() as i32);
        self.gesture = None;
        self.overview_grab = None;
        self.hover = None;
        cx.notify();
    }
    fn tag_color(&self, t: &Task) -> Rgba {
        self.ink(t).mark
    }
    fn matches(&self, t: &Task) -> bool {
        self.filter.matches(t)
    }
    fn fits(&self, t: &Task) -> bool {
        if self.prefs.allow_overlap
            || self
                .data
                .items
                .iter()
                .any(|a| a.id == t.id && (a.d, a.t, a.l) == (t.d, t.t, t.l))
        {
            model::fits(&[], t)
        } else {
            model::fits(&self.data.items, t)
        }
    }
    fn visible(&self) -> &Workspace {
        self.draft.as_ref().unwrap_or(&self.data)
    }
    fn link_hover(&mut self, id: u64, over: bool, cx: &mut Context<Self>) {
        if over || self.pointed == Some(id) {
            self.pointed = over.then_some(id);
            cx.notify();
        }
    }
    fn close(&mut self, cx: &mut Context<Self>) {
        self.date_menu = None;
        if self.pending.is_some() {
            return;
        }
        if let Some(q) = &mut self.quick_edit {
            q.closing = false;
        }
        self.free_highlight = None;
        self.pointed = None;
        self.journal = None;
        if let Some(editor) = self.editor.take() {
            self.motion.finish(editor, None);
        }
        self.tick_form(cx);
        self.overlay = None;
        self.confirm_clear = false;
        self.gesture = None;
        self.overview_grab = None;
        self.hover = None;
        cx.notify();
    }
    fn notice(&mut self, msg: String, cx: &mut Context<Self>) {
        self.message = Some(msg);
        self.notice_id += 1;
        let id = self.notice_id;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |s, cx| {
                if s.notice_id == id {
                    s.message = None;
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn save(&mut self, data: Workspace, cx: &mut Context<Self>) -> bool {
        if data == self.data {
            return true;
        }
        let Some(previous) = self.write_workspace(data, cx) else {
            return false;
        };
        self.undo.push(previous);
        true
    }
    fn write_workspace(&mut self, data: Workspace, cx: &mut Context<Self>) -> Option<Workspace> {
        let data = if self.quick_edit.is_some() {
            if !self.checkpoint(&data, None, cx) {
                return None;
            };
            data
        } else {
            match self.backend.save(self.revision, data) {
                Ok(data) => data,
                Err(e) => {
                    self.notice(
                        if e == "conflict" {
                            tr(
                                "Another window changed the schedule. Reopen Ritmera.",
                                "Данные изменились в другом окне. Откройте приложение заново.",
                            )
                        } else {
                            tr("Could not save changes", "Не удалось сохранить изменения")
                        }
                        .into(),
                        cx,
                    );
                    return None;
                }
            }
        };
        if self.quick_edit.is_none() {
            self.revision += 1;
            self.last_form = None;
        }
        let previous = std::mem::replace(&mut self.data, data);
        if self
            .filter
            .tag()
            .is_some_and(|id| !self.data.tags.iter().any(|t| t.id == id))
        {
            self.filter = Filter::All
        }
        self.picked = None;
        self.hover = None;
        self.selected = None;
        self.draft = None;
        cx.notify();
        Some(previous)
    }
    fn commit(&mut self, data: Workspace, cx: &mut Context<Self>) {
        self.save(data, cx);
    }
    fn undo(&mut self, cx: &mut Context<Self>) {
        self.navigate_history(HistoryAction::Undo, cx)
    }
    fn navigate_history(&mut self, action: HistoryAction, cx: &mut Context<Self>) {
        if self.gesture.is_some() {
            return;
        }
        if self.draft.is_some() {
            if action == HistoryAction::Undo {
                self.draft = None;
                cx.notify();
            }
            return;
        }
        if let Some(target) = self.undo.target(action).cloned()
            && let Some(previous) = self.write_workspace(target, cx)
        {
            self.undo.advance(action, previous);
            self.filter = Filter::All;
        }
    }
    fn switch(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if mode == Mode::Tasks && self.draft.is_some() {
            return;
        }
        let old = self.across();
        let offset = self.scroll.offset();
        let start = if old {
            -f32::from(offset.x)
        } else {
            -f32::from(offset.y)
        } * 60.
            / self.hour();
        self.settings_open = false;
        self.mode = mode;
        if mode != Mode::Tasks {
            self.last = mode
        }
        if old != self.across() {
            self.scroll_to(start.round() as i32)
        }
        self.picked = None;
        self.hover = None;
        self.selected = None;
        self.close(cx)
    }
    fn step(&mut self, dir: i32, cx: &mut Context<Self>) {
        self.pointed = None;
        self.hover = None;
        self.day = match self.mode {
            Mode::Day => self.day + dir,
            Mode::Week => self.day + 7 * dir,
            Mode::Month => shift_month(self.day, dir),
            Mode::Tasks => return,
        };
        self.selected = None;
        cx.notify()
    }
    fn jump_today(&mut self, cx: &mut Context<Self>) {
        self.day = today();
        self.hover = None;
        self.selected = None;
        if self.mode == Mode::Tasks {
            self.switch(self.last, cx)
        }
        let minute = now();
        self.scroll_to(if (660..1200).contains(&minute) {
            minute - 150
        } else {
            525
        });
        cx.notify()
    }
    fn show_task(&mut self, t: &Task, cx: &mut Context<Self>) {
        if self.mode != Mode::Day {
            self.switch(Mode::Week, cx)
        }
        if let Some(d) = t.d {
            self.day = d;
            self.selected = Some(t.id);
            self.scroll_to((t.t - 120).max(0))
        } else {
            self.settings_open = false;
            self.prefs.hidden = false;
            self.picked = Some(t.id);
            if (self.mode == Mode::Day && self.day < today()) || monday(self.day) + 6 < today() {
                self.day = today()
            }
            self.scroll_to(525);
        }
        self.close(cx)
    }
    fn new_task(&self, d: Option<i32>, start: Option<i32>) -> Task {
        let morning = self.prefs.work_start * 60;
        let mut t = Task {
            id: quick::next_id(&self.data, self.quick_edit.as_ref().map(|q| &q.original)),
            n: String::new(),
            description: String::new(),
            tags: self.filter.tag().into_iter().collect(),
            d,
            t: start.unwrap_or(morning),
            l: if d.is_some() {
                self.prefs.event_minutes
            } else {
                60
            },
            done: false,
        };
        if d.is_some() && start.is_some() {
            if self.prefs.allow_overlap {
                t.l = t.l.min(1440 - t.t);
            } else {
                let end = self
                    .data
                    .items
                    .iter()
                    .filter(|a| a.d == d && a.t >= t.t)
                    .map(|a| a.t)
                    .min()
                    .unwrap_or(1440);
                t.l = (end - t.t).clamp(15, t.l);
            }
        }
        t
    }
}
fn shift_month(d: i32, n: i32) -> i32 {
    let first = date(d).with_day(1).unwrap();
    let target = if n > 0 {
        first + chrono::Months::new(n as u32)
    } else {
        first - chrono::Months::new(n.unsigned_abs())
    };
    day_id(target)
}
fn main() {
    // Keep existing Linux profiles, including relative and empty XDG overrides.
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    #[cfg(not(target_os = "linux"))]
    let base = dirs::data_local_dir();
    let root = base
        .expect("Missing data directory")
        .join("dev.maltronic.ritmera");
    let prefs = system::read_prefs(&root);
    RUSSIAN.store(prefs.russian, Ordering::Relaxed);
    match std::env::args().nth(1).as_deref() {
        Some("--background") => return system::background(&root),
        Some("--login") if !prefs.autostart => return,
        #[cfg(target_os = "linux")]
        Some("--login") if prefs.hidden_start && prefs.tray && system::service("start") => return,
        _ => (),
    }
    let mut _instance = None;
    let loaded = model::load(&root, today()).and_then(|(r, d)| {
        match system::instance(&root) {
            Ok(Some(lock)) => _instance = Some(lock),
            Ok(None) => std::process::exit(0),
            Err(_) => return Err("storage".into()),
        }
        Ok((r, d, backend::Backend::open(&root)?))
    });
    if loaded.is_ok() && system::needed(&prefs) {
        system::service("start");
    }
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1440.), px(920.)), cx);
            cx.open_window(
                WindowOptions {
                    app_id: Some("dev.maltronic.ritmera".into()),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(960.), px(640.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Ritmera".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |w, cx| {
                    w.set_window_title("Ritmera");
                    let view: AnyView = match loaded {
                        Ok((rev, data, backend)) => cx
                            .new(|cx| Planner::new(root, backend, rev, data, w, cx))
                            .into(),
                        Err(_) => cx.new(|_| Fatal).into(),
                    };
                    cx.new(|cx| Root::new(view, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        })
}
struct Fatal;
impl Render for Fatal {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .size_full()
            .bg(rgb(0))
            .justify_center()
            .text_color(rgb(TEXT))
            .child(tr(
                "Cannot open local data. Check access to the database and key.",
                "Не удалось открыть локальные данные. Проверьте доступ к базе и ключу.",
            ))
    }
}

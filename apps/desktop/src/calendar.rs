mod overview;
pub(crate) mod pages;
pub(super) mod spans;
use super::*;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Timeline {
    pages: pages::Pages,
    zoom: Option<Zoom>,
    slide: Option<overview::Slide>,
    frame_pending: bool,
    hold: Option<EdgeHold>,
}

impl Timeline {
    pub(super) fn cancel_slide(&mut self) {
        self.slide = None;
    }
}
struct EdgeHold {
    step: i32,
    // Dropping the handle cancels the timer on exit, reversal or release.
    _timer: gpui::Task<()>,
}

struct Zoom {
    started: Instant,
    from: f32,
    current: f32,
}

fn zoom_factor(level: i32) -> f32 {
    1. + level.clamp(-4, 6) as f32 * 0.1
}

fn zoom_at(from: f32, target: f32, elapsed: Duration, animate: bool) -> f32 {
    const DURATION: Duration = Duration::from_millis(170);
    if !animate || elapsed >= DURATION {
        return target;
    }
    let t = elapsed.as_secs_f32() / DURATION.as_secs_f32();
    from + (target - from) * (1. - (1. - t).powi(3))
}

const AXIS: f32 = 62.;
const TRACK_DATE: f32 = 120.;
const RULER: f32 = 46.;
pub(super) const HEAD: f32 = 76.;
const PAD: f32 = 13.;
const TRACK_INSET: f32 = 0.09;
const TRACK_HANDLE: f32 = 7.;
pub(super) struct Gesture {
    source: Task,
    origin: Point<Pixels>,
    grab_day: i32,
    scroll: Point<Pixels>,
    edge: i32,
    preview: Option<Task>,
    fresh: bool,
    dragging: bool,
    rail: Option<Bounds<Pixels>>,
}
fn scalar(v: Pixels) -> f32 {
    v.into()
}
fn tile_length(length: f32, across: bool) -> f32 {
    let gap = (length * 0.18).min(if across { 8. } else { 7. });
    (length - gap).max(1.)
}

struct Placement<'a> {
    source: &'a Task,
    task: Task,
    slot: usize,
    count: usize,
}

// Each connected group shares its peak concurrency. Touching ends are free.
fn arrange<'a>(day: i32, tasks: impl Iterator<Item = &'a Task>) -> Vec<Placement<'a>> {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let mut tasks: Vec<_> = tasks
        .filter_map(|source| Some((source, source.segment(day)?)))
        .collect();
    tasks.sort_unstable_by_key(|(_, t)| (t.t, Reverse(t.l), t.id));
    let mut placed = Vec::with_capacity(tasks.len());
    let mut ends = BinaryHeap::new();
    let mut tasks = tasks.into_iter().peekable();
    while let Some((_, first)) = tasks.peek() {
        let start = placed.len();
        let mut until = first.t.saturating_add(first.l);
        ends.clear();
        while let Some((source, task)) =
            tasks.next_if(|(_, t)| placed.len() == start || t.t < until)
        {
            let end = task.t.saturating_add(task.l);
            until = until.max(end);
            let slot = match ends.peek() {
                Some(&Reverse((free, slot))) if free <= task.t => {
                    ends.pop();
                    slot
                }
                _ => ends.len(),
            };
            ends.push(Reverse((end, slot)));
            placed.push(Placement {
                source,
                task,
                slot,
                count: 1,
            });
        }
        for item in &mut placed[start..] {
            item.count = ends.len();
        }
    }
    placed
}

// Work in minutes relative to the original start day, including negative offsets.
fn shifted(day: i32, start: i32, duration: i32, shift: i32, edge: i32) -> (i32, i32, i32) {
    let length = match edge {
        -1 => duration.saturating_sub(shift).max(15),
        1 => duration.saturating_add(shift).max(15),
        _ => duration,
    };
    let delta = match edge {
        -1 => duration - length,
        1 => 0,
        _ => shift,
    };
    let minute = start + delta;
    (
        day + minute.div_euclid(1440),
        minute.rem_euclid(1440),
        length,
    )
}

fn drawn(day: i32, start: i32, target_day: i32, minute: i32) -> (i32, i32, i32) {
    let shift = (target_day - day) * 1440 + minute - start;
    if shift < 0 {
        shifted(day, start, -shift, shift, 0)
    } else {
        (day, start, shift.max(15))
    }
}

fn handle_size(span: f32, across: bool) -> f32 {
    (if across { TRACK_HANDLE } else { 5. }).min(span / 3.)
}

fn ends_here(source: &Task, day: i32) -> bool {
    source.end_day() == Some(day + i32::from(source.end_minute() == 0))
}

impl Planner {
    pub(super) fn across(&self) -> bool {
        self.mode == Mode::Week && self.prefs.tracks
    }
    pub(super) fn time_scale(&self) -> f32 {
        self.timeline
            .zoom
            .as_ref()
            .map_or_else(|| zoom_factor(self.prefs.zoom), |z| z.current)
    }
    pub(super) fn hour(&self) -> f32 {
        self.scale * (if self.across() { 116. } else { 72. }) * self.time_scale()
    }
    pub(super) fn scroll_to(&mut self, minute: i32) {
        self.timeline.slide = None;
        let n = px(-(minute.max(0) as f32) * self.hour() / 60.);
        self.scroll.set_offset(if self.across() {
            point(n, px(0.))
        } else {
            point(px(0.), n)
        });
    }
    pub(super) fn zoom(&mut self, by: i32, cx: &mut Context<Self>) {
        let level = (self.prefs.zoom + by).clamp(-4, 6);
        if level == self.prefs.zoom {
            return;
        }
        let from = self.time_scale();
        self.prefs.zoom = level;
        self.hover = None;
        self.overview_grab = None;
        self.timeline.slide = None;
        self.timeline.zoom = Some(Zoom {
            started: Instant::now(),
            from,
            current: from,
        });
        if !self.prefs.motion || cx.reduce_motion() || from == zoom_factor(level) {
            self.advance_zoom(false);
        } else if !self.timeline.frame_pending {
            // Settings and the calendar share this action. Re-enter the window
            // after its click handler has returned.
            if let Some(window) = cx.active_window() {
                let planner = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = window.update(cx, |_, w, cx| {
                        let _ = planner.update(cx, |s, cx| s.schedule_timeline(w, cx));
                    });
                });
            } else {
                self.advance_zoom(false);
            }
        }
        self.write_prefs(cx)
    }
    fn advance_zoom(&mut self, animate: bool) {
        let Some(mut zoom) = self.timeline.zoom.take() else {
            return;
        };
        let target = zoom_factor(self.prefs.zoom);
        let next = zoom_at(zoom.from, target, zoom.started.elapsed(), animate);
        // Preserve the visible time even after a manual scroll between frames.
        let mut offset = self.scroll.offset();
        let axis = if self.across() {
            &mut offset.x
        } else {
            &mut offset.y
        };
        *axis *= next / zoom.current;
        self.scroll.set_offset(offset);
        zoom.current = next;
        self.timeline.zoom = (next != target).then_some(zoom);
    }
    fn schedule_timeline(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.timeline.frame_pending
            || (self.timeline.zoom.is_none() && self.timeline.slide.is_none())
        {
            return;
        }
        self.timeline.frame_pending = true;
        cx.on_next_frame(w, |s, w, cx| {
            s.timeline.frame_pending = false;
            let animate = s.prefs.motion && !cx.reduce_motion();
            s.advance_zoom(animate);
            if let Some(slide) = s.timeline.slide.take() {
                s.timeline.slide = slide.advance(s, animate);
            }
            cx.notify();
            s.schedule_timeline(w, cx);
        });
    }
    fn count(&self) -> i32 {
        if self.mode == Mode::Day { 1 } else { 7 }
    }
    pub(super) fn first(&self) -> i32 {
        match self.mode {
            Mode::Day => self.day,
            Mode::Month => day_id(date(self.day).with_day(1).unwrap()),
            _ => monday(self.day),
        }
    }
    fn at(&self, p: Point<Pixels>) -> Option<(i32, i32)> {
        self.grid_at(p).map(|(day, t)| (day, t.min(1425)))
    }
    fn grid_at(&self, p: Point<Pixels>) -> Option<(i32, i32)> {
        let (along, offset, span) = self.grid_position(p)?;
        let index = (offset / span * self.count() as f32).floor() as i32;
        let t =
            (((along - PAD * self.scale) * 4. / self.hour()).round() as i32 * 15).clamp(0, 1440);
        Some((self.first() + index.min(self.count() - 1), t))
    }
    fn grid_position(&self, p: Point<Pixels>) -> Option<(f32, f32, f32)> {
        let b = self.scroll.bounds();
        if !b.contains(&p) {
            return None;
        }
        let local = p - b.origin;
        let off = self.scroll.offset();
        let (along, offset, span) = if self.across() {
            (
                scalar(local.x - off.x),
                scalar(local.y) - RULER * self.scale,
                scalar(b.size.height) - RULER * self.scale,
            )
        } else {
            (
                scalar(local.y - off.y),
                scalar(local.x) - AXIS * self.scale,
                scalar(b.size.width) - AXIS * self.scale,
            )
        };
        (span > 0. && (0. ..=span).contains(&offset)).then_some((along, offset, span))
    }
    fn period_step(&self, p: Point<Pixels>) -> Option<i32> {
        if !matches!(self.mode, Mode::Day | Mode::Week) {
            return None;
        }
        let (offset, span) = if let Some(b) = self.gesture.as_ref().and_then(|g| g.rail) {
            if !b.contains(&p) {
                return None;
            }
            (scalar(p.x - b.left()), scalar(b.size.width))
        } else {
            let (_, offset, span) = self.grid_position(p)?;
            (offset, span)
        };
        let width = (18. * self.scale).min(span / self.count() as f32 / 3.);
        if offset <= width {
            Some(-self.count())
        } else if span - offset <= width {
            Some(self.count())
        } else {
            None
        }
    }
    fn hold_edge(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let step = self.period_step(p);
        if self.timeline.hold.as_ref().map(|hold| hold.step) == step {
            return;
        }
        self.timeline.hold = None;
        let (Some(step), Some(window)) = (step, cx.active_window()) else {
            return;
        };
        let timer = cx.spawn(async move |this, cx| {
            loop {
                // A dwell is input, independent of animation preferences.
                cx.background_executor()
                    .timer(Duration::from_millis(600))
                    .await;
                let repeat = window
                    .update(cx, |_, w, cx| {
                        this.update(cx, |s, cx| {
                            let p = w.mouse_position();
                            if !w.is_window_active()
                                || !s.gesture.as_ref().is_some_and(|g| g.dragging)
                                || s.period_step(p) != Some(step)
                            {
                                s.timeline.hold = None;
                                return false;
                            }
                            s.day += step;
                            s.update_preview(p, cx);
                            cx.notify();
                            true
                        })
                        .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !repeat {
                    break;
                }
            }
        });
        self.timeline.hold = Some(EdgeHold {
            step,
            _timer: timer,
        });
    }
    pub(super) fn start(&mut self, e: &MouseDownEvent, task: Option<Task>, cx: &mut Context<Self>) {
        if self.draft.is_some() || self.timeline.pages.turning() {
            return;
        }
        self.timeline.hold = None;
        self.timeline.slide = None;
        self.selected = None;
        self.hover = None;
        let grab_day = self.at(e.position).map_or(self.day, |(d, _)| d);
        let fresh = task.is_none();
        let mut edge = 0;
        let source = if let Some(task) = task {
            if let Some(part) = task.segment(grab_day) {
                let b = self.scroll.bounds();
                let p = e.position - b.origin - self.scroll.offset();
                let delta = scalar(if self.across() { p.x } else { p.y })
                    - PAD * self.scale
                    - part.t as f32 * self.hour() / 60.;
                let across = self.across();
                let length = part.l as f32 * (self.hour() / self.scale) / 60.;
                let span = tile_length(length, across);
                let handle = handle_size(span, across);
                if task.d == Some(grab_day) && delta < handle * self.scale {
                    edge = -1
                } else if ends_here(&task, grab_day) && delta > (span - handle) * self.scale {
                    edge = 1
                }
            }
            task
        } else {
            let Some((d, t)) = self.at(e.position) else {
                return;
            };
            let mut task = self
                .picked
                .and_then(|id| self.data.items.iter().find(|a| a.id == id))
                .cloned()
                .unwrap_or_else(|| self.new_task(Some(d), Some(t)));
            task.t = t;
            task.d = Some(d);
            task
        };
        self.gesture = Some(Gesture {
            source,
            origin: e.position,
            grab_day,
            scroll: self.scroll.offset(),
            edge,
            preview: None,
            fresh,
            dragging: false,
            rail: None,
        });
        cx.notify();
    }
    pub(super) fn drag_task(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.overview_grab.is_some() {
            if e.dragging() && self.across() {
                self.scrub(e.position.x, cx)
            } else {
                self.overview_grab = None;
            }
            return;
        }
        let Some(g) = self.gesture.as_ref() else {
            let at = if (self.picked.is_some() || self.across() || self.mode == Mode::Day)
                && self.draft.is_none()
                && self.editor.is_none()
                && self.overlay.is_none()
                && matches!(self.mode, Mode::Week | Mode::Day)
            {
                self.at(e.position)
            } else {
                None
            };
            if at != self.hover {
                self.hover = at;
                cx.notify()
            }
            return;
        };
        if !e.dragging() {
            self.timeline.hold = None;
            self.gesture = None;
            cx.notify();
            return;
        }
        let delta = e.position - g.origin;
        if scalar(delta.x).abs() + scalar(delta.y).abs() < 5. && !g.dragging {
            return;
        }
        self.gesture.as_mut().unwrap().dragging = true;
        self.hold_edge(e.position, cx);
        self.update_preview(e.position, cx);
    }
    pub(super) fn scroll_preview(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(g) = self.gesture.as_mut()
            && g.rail.is_none()
        {
            g.dragging = true;
            self.update_preview(p, cx)
        }
    }
    fn update_preview(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(g) = self.gesture.as_ref() else {
            return;
        };
        if let Some(b) = g.rail {
            let target = spans::resized(g, b, p, self.first(), self.count());
            if g.preview != target {
                self.gesture.as_mut().unwrap().preview = target;
                cx.notify();
            }
            return;
        }
        let delta = p - g.origin + g.scroll - self.scroll.offset();
        let minutes = (scalar(if self.across() { delta.x } else { delta.y }) * 4. / self.hour())
            .round() as i32
            * 15;
        let target = self.grid_at(p).map(|(d, t)| {
            let mut a = g.source.clone();
            let (day, start, length) = if g.fresh && self.picked.is_none() {
                drawn(g.grab_day, a.t, d, t)
            } else if g.fresh || a.d.is_none() {
                (d, t.min(1425), a.l)
            } else {
                let shift = (d - g.grab_day) * 1440 + minutes;
                shifted(a.d.unwrap(), a.t, a.l, shift, g.edge)
            };
            a.d = Some(day);
            a.t = start;
            a.l = length;
            a
        });
        if target != g.preview {
            self.gesture.as_mut().unwrap().preview = target;
            cx.notify()
        }
    }
    pub(super) fn end_drag(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.overview_grab = None;
        self.timeline.hold = None;
        let Some(g) = self.gesture.as_ref() else {
            return;
        };
        let moved = g.dragging
            || scalar(e.position.x - g.origin.x).abs() + scalar(e.position.y - g.origin.y).abs()
                >= 5.;
        if moved {
            self.update_preview(e.position, cx);
        }
        let g = self.gesture.take().unwrap();
        cx.notify();
        if g.rail.is_some() {
            if moved && let Some(t) = g.preview {
                self.put(t, cx);
            }
            return;
        }
        if !moved && !g.fresh {
            if g.source.d.is_some() {
                self.day = g.grab_day;
                self.edit(g.source, w, cx)
            } else {
                self.pick_task(&g.source, cx)
            }
            return;
        }
        let Some((d, _)) = self.at(e.position) else {
            return;
        };
        let t = if moved {
            let Some(t) = g.preview else { return };
            t
        } else {
            g.source
        };
        if !self.fits(&t) {
            self.notice(
                tr("This time is already taken", "Это время уже занято").into(),
                cx,
            );
            return;
        }
        self.day = if t.overlaps_day(d) {
            d
        } else {
            t.d.unwrap_or(d)
        };
        if g.fresh && self.picked.is_none() {
            self.edit(t, w, cx)
        } else {
            self.put(t, cx)
        }
    }
    pub(super) fn put(&mut self, t: Task, cx: &mut Context<Self>) {
        if !self.fits(&t) {
            self.notice(
                tr(
                    "The task does not fit in this time slot",
                    "Задача не помещается в это окно",
                )
                .into(),
                cx,
            );
            return;
        }
        let mut next = self.data.clone();
        let id = t.id;
        if let Some(item) = next.items.iter_mut().find(|a| a.id == id) {
            *item = t;
        }
        if self.save(next, cx) {
            self.selected = Some(id)
        }
    }
    pub(super) fn pick_task(&mut self, t: &Task, cx: &mut Context<Self>) {
        if self.picked == Some(t.id) {
            self.picked = None;
            cx.notify();
            return;
        }
        if self.mode == Mode::Month {
            self.switch(Mode::Week, cx)
        }
        self.picked = Some(t.id);
        self.selected = None;
        cx.notify()
    }
    fn event(
        &self,
        placement: Placement<'_>,
        preview: bool,
        lane_width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let across = self.across();
        let a = &placement.task;
        let source = placement.source;
        let day = a.d.unwrap();
        let fraction = 1. / placement.count as f32;
        let offset = placement.slot as f32 * fraction;
        let length = a.l as f32 * (self.hour() / self.scale) / 60.;
        let top = PAD + a.t as f32 * (self.hour() / self.scale) / 60.;
        let span = tile_length(length, across);
        let card_height = if across {
            let height = scalar(self.scroll.bounds().size.height) / self.scale;
            // Before the first layout the scroll bounds are empty.
            let full = if height > RULER {
                let row = (height - RULER) / self.count() as f32;
                (row - 1. / self.scale) * (1. - 2. * TRACK_INSET)
            } else {
                56.
            };
            full * fraction
        } else {
            span
        };
        // Keep text inside the visible fragment. The actual interval and
        // both resize handles always stay in time coordinates.
        let (left_clip, right_clip, width) = if across {
            let x = top + scalar(self.scroll.offset().x) / self.scale;
            let left = (-x).clamp(0., span);
            let right = (x + span - lane_width).clamp(0., span);
            (left, right, (span - left - right).max(0.))
        } else {
            (0., 0., lane_width * fraction)
        };
        let busy = !preview && !self.matches(a);
        let invalid = preview && !self.fits(source);
        let ink = if invalid {
            Ink::new(Some(rgb(0xff8989)))
        } else if busy {
            Ink {
                surface: rgb(0x0b0b0b),
                edge: rgb(0x202020),
                hover: rgb(HOVER),
                ..Ink::new(None)
            }
        } else if a.done {
            Ink::new(None)
        } else {
            self.ink(a)
        };
        let tone = ink.mark;
        let roomy = across && card_height >= 58.;
        let secondary_size = if roomy && width >= 72. {
            14.
        } else if (across && width >= 50.) || (!across && width >= 158.) {
            13.
        } else {
            12.
        };
        let range = if width >= 112. || (!across && width >= 106.) || self.mode == Mode::Day {
            format!("{} – {}", time(a.t), time(a.t + a.l))
        } else {
            time(a.t)
        };
        let title = if preview && !invalid && (length < 46. || a.n.is_empty()) {
            time(a.t)
        } else if invalid {
            tr("Busy", "Занято").to_string()
        } else if busy && self.mode == Mode::Day {
            if russian() {
                format!("{range}  ·  Занято")
            } else {
                format!("{range}  ·  Busy")
            }
        } else if busy {
            range.clone()
        } else if a.n.is_empty() {
            time(a.t)
        } else {
            a.n.clone()
        };
        let has_time = !busy
            && !a.n.is_empty()
            && if across {
                width >= 50. && card_height >= 44.
            } else {
                length >= 46.
            };
        let title_size = if busy {
            if across { secondary_size } else { 12. }
        } else if across {
            if !roomy || width < 50. {
                14.
            } else if width < 92. {
                15.
            } else if width < 142. {
                16.
            } else {
                17.
            }
        } else if width < 115. || length < 24. {
            12.
        } else if width >= 158. {
            15.
        } else {
            14.
        };
        let wrap_title = title.contains(' ')
            && !busy
            && self.mode == Mode::Week
            && if across {
                width >= 72. && card_height >= 76.
            } else {
                length >= if width < 132. { 66. } else { 100. }
            };
        let proposed = self.draft.is_some()
            && self
                .data
                .items
                .iter()
                .any(|t| t.id == a.id && t.d.is_none());
        let tiles = self.prefs.tiles || preview || proposed || self.selected == Some(a.id) || busy;
        let id = a.id;
        let task = source.clone();
        let selected =
            preview || proposed || self.selected == Some(id) || (!busy && self.pointed == Some(id));
        let marker = span < 5.
            || (if across {
                card_height < 19.
            } else {
                width < 24.
            });
        let short = !marker && across && (15.0..36.0).contains(&width);
        let track_padding = if width < 36. {
            0.
        } else if width < 64. {
            5.
        } else if width < 108. {
            8.
        } else {
            10.
        };
        let edges = [
            (source.d == Some(day)).then_some(true),
            ends_here(source, day).then_some(false),
        ];
        let anchor_day = if source.overlaps_day(self.day) {
            self.day
        } else {
            source.d.unwrap().max(self.first())
        };
        let mut item = col()
            .absolute()
            .id((if preview { "preview" } else { "event" }, id))
            .child(self.motion.location(id))
            .when(
                day == anchor_day && self.motion.tracks(id, motion::Source::Timeline),
                |v| v.child(self.motion.card()),
            )
            .overflow_hidden()
            .rounded(ui(theme::CONTROL.min(length * 0.25)))
            .when(across, |b| {
                b.left(ui(top))
                    .w(ui(span))
                    .top(relative(offset + TRACK_INSET * fraction))
                    .h(relative(fraction * (1. - 2. * TRACK_INSET)))
                    .pl(ui(left_clip + track_padding))
                    .pr(ui(right_clip + track_padding))
                    .justify_center()
            })
            .when(!across, |b| {
                let gap = if width < 100. { 3.5 } else { 5. };
                let inset = (gap / lane_width.max(1.)).min(fraction * 0.1);
                b.top(ui(top))
                    .h(ui(span))
                    .left(relative(offset + inset))
                    .w(relative(fraction - 2. * inset))
            })
            .when(marker, |b| b.bg(tone))
            .when(tiles && !marker, |b| {
                b.border_1()
                    .border_color(if selected { ink.mark } else { ink.edge })
                    .bg(if selected { ink.hover } else { ink.surface })
            })
            .when(self.quick_edit.is_some() && !marker && !preview, |b| {
                b.border_0().child(quick::edit_outline(self.prefs.motion))
            })
            .when(across && !busy && !marker, |v| {
                let inset = (span * 0.2).min(5.);
                v.child(
                    div()
                        .absolute()
                        .left(ui(inset))
                        .right(ui(inset))
                        .top(ui(if tiles { 0. } else { 4. }))
                        .h(px(1.))
                        .bg(tone),
                )
            })
            .when(!across && !busy && !marker, |v| {
                let inset = (span * 0.2).min(5.);
                let x = if width >= 120. { 10. } else { 5. };
                let mut rail = div()
                    .absolute()
                    .left(ui(x))
                    .top(ui(inset))
                    .bottom(ui(inset))
                    .w(ui(1.))
                    .bg(tone)
                    .rounded_full();
                if length >= 30. && width >= 120. {
                    for start in edges.into_iter().flatten() {
                        rail = rail.child(
                            div()
                                .absolute()
                                .size(ui(5.))
                                .left(ui(-2.))
                                .rounded_full()
                                .when(start, |b| b.top_0())
                                .when(!start, |b| b.bottom_0())
                                .bg(if start { tone } else { ink.surface })
                                .border_1()
                                .border_color(tone),
                        )
                    }
                }
                v.child(rail)
            })
            .when(!across && !marker, |b| {
                let left: f32 = if !busy {
                    if width >= 120. { 21. } else { 11. }
                } else if width < 100. {
                    7.
                } else {
                    10.
                };
                let right: f32 = if width < 100. { 3. } else { 7. };
                b.pl(ui(left.min(width * 0.25)))
                    .pr(ui(right.min(width * 0.1)))
            })
            .when(!across && length >= 46., |b| {
                b.pt(ui(if length >= 60. {
                    8.
                } else if length >= 46. {
                    4.
                } else {
                    2.
                }))
            })
            .when(!across && length < 46., |b| b.justify_center())
            .text_color(rgb(if a.done || busy { MUTED } else { TEXT }))
            .when(short, |b| {
                b.items_center()
                    .text_color(ink.secondary)
                    .text_size(ui(if roomy && width >= 20. { 15. } else { 12. }))
                    .line_height(ui(19.))
                    .child(if busy || preview {
                        "·".to_owned()
                    } else {
                        title.chars().take(1).collect::<String>()
                    })
            })
            .when(
                !marker && if across { width >= 36. } else { span >= 14. },
                |v| {
                    v.child(
                        row()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(ui(title_size))
                                    .when(across && !busy, |s| s.font_weight(FontWeight::MEDIUM))
                                    .line_height(ui(if length < 24. {
                                        14.
                                    } else {
                                        title_size + 4.
                                    }))
                                    .min_w_0()
                                    .when(wrap_title, |s| s.w_full().line_clamp(2))
                                    .when(!wrap_title, |s| s.truncate())
                                    .when(a.done, |s| s.line_through())
                                    .child(title),
                            )
                            .when(
                                self.mode == Mode::Day && width >= 150. && length >= 24. && !busy,
                                |b| {
                                    b.child(space()).child(
                                        div()
                                            .text_size(ui(12.))
                                            .whitespace_nowrap()
                                            .text_color(ink.secondary)
                                            .child(duration(a.l)),
                                    )
                                },
                            ),
                    )
                },
            )
            .when(!marker && has_time, |b| {
                let mut detail = range;
                if (self.mode == Mode::Day || (across && width >= 180.)) && !busy {
                    for id in &a.tags {
                        if let Some(tag) = self.data.tags.iter().find(|t| t.id == *id) {
                            detail.push_str("  ·  ");
                            detail.push_str(&tag.name);
                        }
                    }
                }
                b.child(
                    div()
                        .when(roomy, |s| s.mt(ui(3.)))
                        .text_size(ui(secondary_size))
                        .line_height(ui(if roomy { 19. } else { 17. }))
                        .text_color(if preview { rgb(TEXT) } else { ink.secondary })
                        .truncate()
                        .child(detail),
                )
            });
        if self.mode == Mode::Day
            && width >= 90.
            && length >= 76.
            && !busy
            && !a.description.is_empty()
        {
            item = item.child(
                div()
                    .mt_1()
                    .text_size(ui(14.))
                    .line_height(ui(19.))
                    .text_color(rgb(MUTED))
                    .line_clamp(((length - 55.) / 19.) as usize)
                    .child(a.description.clone()),
            );
        }
        if !across && self.mode == Mode::Week && tiles && !busy && length >= 88. && width >= 132. {
            let group = self
                .data
                .tags
                .iter()
                .find(|t| Some(t.id) == self.filter.color_id(a));
            let info = if let Some(tag) = group.filter(|_| width >= 174.) {
                format!("{}  ·  {}", duration(a.l), tag.name)
            } else {
                duration(a.l)
            };
            item = item.child(space()).child(
                div()
                    .pb(ui(6.))
                    .truncate()
                    .text_size(ui(12.))
                    .text_color(ink.secondary)
                    .child(info),
            );
        }
        if !preview && !busy {
            let handle = handle_size(span, across);
            for start in edges.into_iter().flatten() {
                item = item.child(
                    div()
                        .absolute()
                        .when(across, |b| {
                            b.w(ui(handle))
                                .h_full()
                                .top_0()
                                .cursor(CursorStyle::ResizeLeftRight)
                                .when(start, |b| b.left_0())
                                .when(!start, |b| b.right_0())
                        })
                        .when(!across, |b| {
                            b.h(ui(handle))
                                .w_full()
                                .left_0()
                                .cursor(CursorStyle::ResizeUpDown)
                                .when(start, |b| b.top_0())
                                .when(!start, |b| b.bottom_0())
                        }),
                )
            }
        }
        if !preview {
            let mut label = format!(
                "{} · {}",
                if busy {
                    tr("Busy", "Занято")
                } else {
                    &a.n
                },
                range_text(source)
            );
            if busy {
                label.push_str(tr(
                    " · Clear filter and open event",
                    " · Снять фильтр и открыть событие",
                ));
            } else {
                for id in &a.tags {
                    if let Some(tag) = self.data.tags.iter().find(|t| t.id == *id) {
                        label.push_str(" · ");
                        label.push_str(&tag.name);
                    }
                }
            }
            item = item
                .when(self.editor.is_none() && self.overlay.is_none(), |v| {
                    v.tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(label.clone()).build(w, cx)
                    })
                })
                .cursor_pointer()
                .hover(move |b| b.bg(ink.hover))
                .when(!busy, |v| {
                    v.on_hover(
                        cx.listener(move |s, over: &bool, _, cx| s.link_hover(id, *over, cx)),
                    )
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e, w, cx| {
                        cx.stop_propagation();
                        s.focus.focus(w, cx);
                        if busy {
                            s.set_filter(Filter::All, cx);
                        }
                        s.start(e, Some(task.clone()), cx)
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                        if !busy {
                            s.item_menu(id, e, cx)
                        }
                    }),
                )
        }
        item
    }
    fn open_segment(
        &mut self,
        id: u64,
        day: i32,
        start: i32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.draft.is_some() {
            return;
        }
        if let Some(task) = self.visible().items.iter().find(|t| t.id == id).cloned() {
            self.day = day;
            self.selected = Some(id);
            self.scroll_to(start - 120);
            self.edit(task, w, cx);
        }
    }

    // The full day stays reachable even when only a few hours are in view.
    fn day_strip(&self, d: i32, cell: f32, cx: &mut Context<Self>) -> (i32, Div) {
        let mut events = arrange(d, self.visible().items.iter().filter(|t| self.matches(t)));
        let total = crate::occupied(events.iter().map(|p| &p.task));
        events.retain(|p| !spans::banner(p.source));
        let mut strip = row()
            .relative()
            .w_full()
            .h(ui(18.))
            .child(div().w_full().h(ui(2.)).bg(rgb(0x303030)).rounded_full());
        // Extend hit areas into free space without covering neighbouring events.
        let pad = (7. * 1440. / cell.max(1.)) as i32;
        let mut prev_end = 0;
        for (i, item) in events.iter().enumerate() {
            let t = &item.task;
            let end = t.t + t.l;
            let next = events.get(i + 1).map_or(1440, |n| n.task.t);
            let from = (t.t - pad.min((t.t - prev_end).max(0) / 2)).max(0);
            let to = (end + pad.min((next - end).max(0) / 2)).min(1440);
            prev_end = prev_end.max(end);
            let fraction = 1. / item.count as f32;
            let span = (to - from).max(1) as f32;
            let id = t.id;
            let start = t.t;
            let label = format!("{} · {}", t.n, range_text(item.source));
            let ink = self.ink(t);
            strip = strip.child(
                row()
                    .absolute()
                    .id(("day-strip", id))
                    .on_hover(cx.listener(move |s, over: &bool, _, cx| s.link_hover(id, *over, cx)))
                    .left(relative(from as f32 / 1440.))
                    .w(relative(span / 1440.))
                    .top(relative(item.slot as f32 * fraction))
                    .h(relative(fraction))
                    .overflow_hidden()
                    .cursor_pointer()
                    .aria_label(label.clone())
                    .child(
                        div()
                            .ml(relative((start - from) as f32 / span))
                            .w(relative(t.l as f32 / span))
                            .min_w(px(2.))
                            .h(ui(
                                if self.selected == Some(id) || self.pointed == Some(id) {
                                    6.
                                } else {
                                    3.
                                },
                            ))
                            .bg(if t.done { rgb(MUTED) } else { ink.mark })
                            .rounded(ui(1.5)),
                    )
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(label.clone()).build(w, cx)
                    })
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.open_segment(id, d, start, w, cx);
                    })),
            );
        }
        (total, strip)
    }

    pub(super) fn timeline(
        &self,
        width: f32,
        layers: &[(i32, f32)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let turning = layers.len() > 1;
        let first = self.first();
        let across = self.across();
        let count = self.count();
        let lane_width = if across {
            width - TRACK_DATE
        } else {
            (width - AXIS) / count as f32
        };
        let extent = (self.hour() / self.scale) * 24. + PAD * 2.;
        let mut grid = if across {
            // The scroll bounds used for typography come from the previous layout.
            let scroll = self.scroll.clone();
            let height = scroll.bounds().size.height;
            col()
                .w(ui(extent))
                .h_full()
                .on_children_prepainted(move |_, window, _| {
                    if scroll.bounds().size.height != height {
                        window.request_animation_frame();
                    }
                })
        } else {
            row().h(ui(extent)).w_full()
        };
        let mut ticks = div()
            .absolute()
            .top_0()
            .left_0()
            .when(across, |b| b.h(ui(RULER)).w(ui(extent)))
            .when(!across, |b| b.w(ui(AXIS)).h(ui(extent)));
        let pending = self
            .hover
            .filter(|_| self.picked.is_some())
            .and_then(|(day, start)| {
                let mut task = self
                    .data
                    .items
                    .iter()
                    .find(|t| Some(t.id) == self.picked)?
                    .clone();
                task.d = Some(day);
                task.t = start;
                self.fits(&task).then_some(task)
            });
        let guide = if across && self.editor.is_none() && self.overlay.is_none() {
            if let Some(g) = &self.gesture {
                g.preview.as_ref().and_then(|p| {
                    if g.edge == 1
                        || (g.fresh
                            && self.picked.is_none()
                            && (p.d?, p.t) == (g.grab_day, g.source.t))
                    {
                        let end = p.end_minute();
                        if end == 0 {
                            Some((p.end_day()? - 1, 1440))
                        } else {
                            Some((p.end_day()?, end))
                        }
                    } else if g.edge == 0 && !g.fresh && g.source.d.is_some() {
                        let day = (p.d? + g.grab_day - g.source.d?)
                            .clamp(p.d?, p.end_day()? - i32::from(p.end_minute() == 0));
                        Some((day, if day == p.d? { p.t } else { 0 }))
                    } else {
                        Some((p.d?, p.t))
                    }
                })
            } else if self.picked.is_some() {
                self.hover.filter(|_| pending.is_some())
            } else {
                self.hover
                    .filter(|&(day, t)| self.fits(&self.new_task(Some(day), Some(t))))
            }
        } else {
            None
        };
        let origin =
            (-scalar(self.scroll.offset().x) / self.scale).clamp(0., (extent - lane_width).max(0.));
        let badge = guide.map(|(_, minute)| {
            let at = PAD + self.hour() / self.scale * minute as f32 / 60.;
            (
                (at - 26.).clamp(origin, origin + (lane_width - 52.).max(0.)),
                minute,
            )
        });
        let current = now();
        let day_now = today();
        for h in 0..24 {
            let at = (self.hour() / self.scale) * h as f32 + PAD;
            let tick = div()
                .absolute()
                .text_size(ui(12.))
                .text_color(rgb(MUTED))
                .line_height(ui(16.))
                .child(
                    if across
                        && (at - origin < 9.
                            || at - origin > lane_width - 9.
                            || badge.is_some_and(|(x, _)| (at - x - 26.).abs() < 38.))
                    {
                        String::new()
                    } else if across {
                        format!("{h:02}")
                    } else {
                        time(h * 60)
                    },
                );
            ticks = ticks.child(if across {
                tick.top(ui(9.))
                    .left(ui(at - 9.))
                    .w(ui(18.))
                    .text_center()
                    .text_color(rgb(0xc0c0c0))
                    .text_size(ui(14.))
                    .child(
                        div()
                            .absolute()
                            .left(ui(9.))
                            .top(ui(22.))
                            .w(px(1.))
                            .h(ui(10.))
                            .bg(rgb(0x555555)),
                    )
            } else {
                tick.left(ui(13.)).top(ui(at - 8.))
            })
        }
        if let Some((x, minute)) = badge {
            ticks = ticks.child(
                row()
                    .absolute()
                    .left(ui(x))
                    .top(ui(4.))
                    .h(ui(26.))
                    .w(ui(52.))
                    .justify_center()
                    .text_size(ui(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.accent())
                    .bg(self.selection())
                    .rounded(ui(5.))
                    .child(time(minute)),
            );
        }
        // The labels and the grid share one scroll origin, including at the end of the day.
        grid = grid.child(ticks.relative().flex_shrink_0());
        let editing = self.editing_preview(cx);
        let resizing = self
            .gesture
            .as_ref()
            .filter(|g| g.rail.is_some())
            .and_then(|g| g.preview.as_ref());
        let preview = self
            .gesture
            .as_ref()
            .and_then(|g| g.preview.as_ref())
            .or(editing.as_ref())
            .or(pending.as_ref());
        let mut headers = vec![];
        let mut lanes = vec![];
        for &(start, offset) in layers {
            let day = if self.mode == Mode::Week {
                start + weekday(self.day) as i32
            } else {
                self.day
            };
            let mut dates = if across {
                col().size_full()
            } else {
                row().size_full()
            };
            let mut group = if across { col() } else { row() }
                .size_full()
                .flex_1()
                .min_w_0()
                .min_h_0();
            for i in 0..7 {
                let d = monday(day) + i;
                let chosen = d == day;
                let cell = (width - AXIS) / 7.;
                let number = div()
                    .text_size(ui(if across {
                        28.
                    } else if cell < 108. {
                        18.
                    } else {
                        25.
                    }))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if d == day_now {
                        self.accent()
                    } else {
                        rgb(TEXT)
                    })
                    .child(if across {
                        format!("{:02}", date(d).day())
                    } else {
                        date(d).day().to_string()
                    });
                let weekday_label = div()
                    .text_size(ui(14.))
                    .text_color(rgb(if chosen { TEXT } else { MUTED }))
                    .child(WD[weekday(d)]);
                let mut jump = None;
                let text = if across {
                    let events = self
                        .visible()
                        .items
                        .iter()
                        .filter(|t| self.matches(t))
                        .filter_map(|t| Some((t, t.segment(d)?)))
                        .collect::<Vec<_>>();
                    let total = crate::occupied(events.iter().map(|(_, part)| part));
                    let mut on_screen = false;
                    let minute = self.hour() / self.scale / 60.;
                    let mut distance = f32::INFINITY;
                    for (original, t) in events {
                        if spans::banner(original) {
                            continue;
                        }
                        let begin = PAD + t.t as f32 * minute - origin;
                        let end = begin + t.l as f32 * minute;
                        let gap = (-end).max(begin - lane_width);
                        if gap < 0. {
                            on_screen = true;
                        } else if gap < distance {
                            distance = gap;
                            jump = Some((t.t, begin >= lane_width));
                        }
                    }
                    if on_screen {
                        jump = None;
                    }
                    row()
                        .w_full()
                        .relative()
                        .h(ui(58.))
                        .max_h_full()
                        .gap(ui(8.))
                        .px(ui(14.))
                        .child(number.line_height(ui(36.)).w(ui(34.)).text_right())
                        .child(
                            col()
                                .child(
                                    weekday_label
                                        .line_height(ui(18.))
                                        .font_weight(FontWeight::MEDIUM),
                                )
                                .child(
                                    div()
                                        .text_size(ui(12.))
                                        .line_height(ui(16.))
                                        .text_color(rgb(MUTED))
                                        .child(if total > 0 {
                                            match jump {
                                                Some((t, true)) => format!("{} →", time(t)),
                                                Some((t, false)) => format!("← {}", time(t)),
                                                None => format!("{}:{:02}", total / 60, total % 60),
                                            }
                                        } else {
                                            "—".into()
                                        }),
                                ),
                        )
                } else {
                    let (total, strip) = self.day_strip(d, cell, cx);
                    let mut label = row()
                        .gap(ui(6.))
                        .h(ui(40.))
                        .when(cell < 138., |v| v.justify_center())
                        .relative()
                        .px(ui(if cell < 86. { 6. } else { 11. }))
                        .child(number)
                        .when(cell >= 75., |b| b.child(weekday_label));
                    if total > 0 && cell >= 138. {
                        label = label.child(space()).child(
                            div()
                                .text_size(ui(12.))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .child(if cell >= 170. {
                                    duration(total)
                                } else {
                                    format!("{}:{:02}", total / 60, total % 60)
                                }),
                        );
                    }
                    col()
                        .w_full()
                        .px(ui(4.))
                        .gap(ui(3.))
                        .child(label.when(chosen, |v| {
                            v.child(self.browse.frame(
                                d,
                                self.accent(),
                                self.prefs.motion && !turning,
                            ))
                        }))
                        .child(div().px(ui(7.)).child(strip))
                };
                dates = dates.child(
                    row()
                        .id(("date", i as usize))
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .size_full()
                        .justify_center()
                        .cursor_pointer()
                        .when(across, |b| b.border_t_1().border_color(rgb(LINE)))
                        .when_some(jump, |v, (t, _)| {
                            v.tooltip(move |w, cx| {
                                gpui_component::tooltip::Tooltip::new(if russian() {
                                    format!("Показать запись в {}", time(t))
                                } else {
                                    format!("Show event at {}", time(t))
                                })
                                .build(w, cx)
                            })
                        })
                        .px(ui(if across { 4. } else { 0. }))
                        .py(ui(if across { 4. } else { 0. }))
                        .child(
                            text.when(chosen && across, |v| {
                                v.child(self.browse.frame(
                                    d,
                                    self.accent(),
                                    self.prefs.motion && !turning,
                                ))
                            })
                            .rounded(ui(theme::CONTROL))
                            .when(!chosen, |v| v.hover(|b| b.bg(rgb(PANEL)))),
                        )
                        .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                            s.day = d;
                            s.selected = None;
                            if let Some((t, _)) = jump {
                                s.scroll_to(t - 60);
                            }
                            if e.click_count() >= 2 {
                                s.switch(Mode::Day, cx)
                            }
                            cx.notify();
                        })),
                );
            }
            for i in 0..count {
                let d = start + i;
                let current_day = d == day_now;
                let mut lane = div()
                    .id(("lane", i as usize))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .size_full()
                    .overflow_hidden()
                    .when(across, |b| b.border_t_1().border_color(rgb(LINE)));
                if self.mode == Mode::Day
                    && let Some((_, from, to)) = self.free_highlight.filter(|(day, _, _)| *day == d)
                {
                    let per_minute = self.hour() / self.scale / 60.;
                    lane = lane.child(
                        div()
                            .absolute()
                            .left(ui(4.))
                            .right(ui(4.))
                            .top(ui(PAD + from as f32 * per_minute))
                            .h(ui((to - from) as f32 * per_minute))
                            .bg(self.selection())
                            .border_l_1()
                            .border_color(self.accent()),
                    );
                }
                for h in 0..24 {
                    let tick = ui(PAD + (self.hour() / self.scale) * h as f32);
                    lane = lane.child(
                        div()
                            .absolute()
                            .bg(rgb(0x1c1c1c))
                            .when(across, |b| {
                                b.left(tick).w(px(1.)).h(ui(7.)).bg(rgb(0x383838))
                            })
                            .when(!across, |b| {
                                b.top(tick).h(px(1.)).left(ui(4.)).right(ui(4.))
                            }),
                    )
                }
                if let Some((_, minute)) = guide.filter(|(day, _)| *day == d) {
                    let x = ui(PAD + self.hour() / self.scale * minute as f32 / 60.);
                    lane = lane.child(
                        div()
                            .absolute()
                            .left(x)
                            .w(px(1.))
                            .h_full()
                            .bg(self.accent()),
                    );
                }
                if current_day {
                    let at = ui(PAD + (self.hour() / self.scale) * current as f32 / 60.);
                    lane = lane.child(
                        div()
                            .absolute()
                            .bg(self.accent())
                            .when(across, |b| b.left(at).w(px(1.)).h_full())
                            .when(!across, |b| b.top(at).h(px(1.)).w_full()),
                    )
                }
                let tasks = self
                    .visible()
                    .items
                    .iter()
                    .filter(|t| preview.is_none_or(|p| p.id != t.id))
                    .filter(|t| !spans::banner(t))
                    .chain(preview.filter(|t| {
                        pending.is_some()
                            || (self.gesture.is_some() && resizing.is_none())
                            || !spans::banner(t)
                    }));
                for placement in arrange(d, tasks) {
                    let is_preview = preview.is_some_and(|p| p.id == placement.task.id);
                    lane = lane.child(self.event(placement, is_preview, lane_width, cx));
                }
                group = group.child(lane);
            }
            headers.push((offset, dates));
            lanes.push((offset, group));
        }
        let dates = pages::stack(headers, across)
            .when(across, |v| v.w(ui(TRACK_DATE)))
            .when(!across, |v| v.h(ui(HEAD)));
        grid = grid.child(pages::stack(lanes, across));
        let body = div()
            .id("timeline")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .track_scroll(&self.scroll)
            .when(across, |b| b.overflow_x_scroll())
            .when(!across, |b| b.overflow_y_scroll())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e, w, cx| {
                    s.focus.focus(w, cx);
                    s.start(e, None, cx)
                }),
            )
            .child(
                grid.flex_shrink_0()
                    .on_scroll(cx.listener(|s, e, _, cx| s.wheel(motion::Area::Calendar, e, cx))),
            );
        let zone = row()
            .id("now")
            .h(ui(if across { RULER } else { HEAD }))
            .w(ui(if across { TRACK_DATE } else { AXIS }))
            .flex_shrink_0()
            .justify_center()
            .text_color(self.accent())
            .text_size(ui(13.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(HOVER)))
            .child(time(current))
            .tooltip(|w, cx| {
                gpui_component::tooltip::Tooltip::new(tr(
                    "Go to current time",
                    "К текущему времени",
                ))
                .build(w, cx)
            })
            .on_click(cx.listener(|s, _, _, cx| {
                s.day = today();
                s.scroll_to(now() - 150);
                cx.notify()
            }));
        let banners = self.banners(first, resizing.or(editing.as_ref()), cx);
        let display = if across {
            col()
                .child(self.overview(first, extent, cx))
                .children(banners)
                .child(
                    row()
                        .flex_1()
                        .min_h_0()
                        .child(col().h_full().child(zone).child(dates.flex_1().min_h_0()))
                        .child(body),
                )
        } else {
            col()
                .child(
                    row()
                        .flex_shrink_0()
                        .child(zone)
                        .child(dates.flex_1().min_w_0()),
                )
                .children(banners)
                .child(body)
        };
        display
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(across, |v| v.border_b_1().border_color(rgb(LINE)))
            .into_any_element()
    }
}

//! Geometry is sampled after layout. The animated layer never participates in
//! the calendar's flex layout, including while a date picker changes height.
use super::*;
use std::{cell::Cell, rc::Rc, time::Instant};

type Rect = Bounds<Pixels>;
#[derive(Default)]
pub(super) struct Motion {
    card: Rc<Cell<Option<Rect>>>,
    flight: Option<Flight>,
    pub retiring: Option<Editor>,
    cards: Rc<std::cell::RefCell<Vec<(u64, Rect)>>>,
    pub menu_point: Option<Point<Pixels>>,
    removals: Vec<Removal>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Timeline,
    Banner,
    Agenda,
    Month,
    Tasks,
}
struct Flight {
    task: u64,
    ink: Ink,
    start: Instant,
    closing: bool,
    source: Source,
    origin: Rc<Cell<Option<Rect>>>,
    from: Option<Rect>,
    last: Rc<Cell<Option<Rect>>>,
    openness: f32,
    initial: f32,
    destination: Rc<Cell<Option<Rect>>>,
}

fn measure(target: Rc<Cell<Option<Rect>>>) -> impl IntoElement {
    canvas(
        move |bounds, _, _| target.set(Some(bounds)),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}
fn blend(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn interpolate(a: Rect, b: Rect, t: f32) -> Rect {
    let center = a.center() + (b.center() - a.center()) * t;
    Bounds::centered_at(
        center,
        size(
            a.size.width + (b.size.width - a.size.width) * t,
            a.size.height + (b.size.height - a.size.height) * t,
        ),
    )
}
const OPEN: f32 = 0.155;
const CLOSE: f32 = 0.174;
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn travel(t: f32, closing: bool) -> f32 {
    if closing {
        smooth(t)
    } else {
        1. - (1. - t).powi(2)
    }
}
fn geometry(a: Rect, b: Rect, t: f32, closing: bool) -> Rect {
    interpolate(a, b, travel(t, closing))
}
pub(super) struct Layer {
    card: Rc<Cell<Option<Rect>>>,
    origin: Rc<Cell<Option<Rect>>>,
    last: Rc<Cell<Option<Rect>>>,
    viewport: Rect,
    from: Option<Rect>,
    destination: Rc<Cell<Option<Rect>>>,
    ink: Ink,
    closing: bool,
    t: f32,
    openness: f32,
}
impl Layer {
    fn bounds(&self, form: Size<Pixels>, w: &Window) -> Rect {
        // The calendar has already published this frame's card in prepaint.
        let visible = self
            .card
            .get()
            .filter(|b| b.intersects(&self.viewport))
            .map(|b| b.intersect(&self.viewport));
        let origin = self.origin.get().or(visible).unwrap_or_else(|| {
            Bounds::centered_at(w.viewport_size().center(), size(px(44.), px(32.)))
        });
        self.origin.set(Some(origin));
        let margin = w.rem_size();
        let max = w.viewport_size() - form;
        let mut target = Bounds::centered_at(origin.center(), form);
        target.origin = point(
            target
                .left()
                .clamp(margin, (max.width - margin).max(margin)),
            target
                .top()
                .clamp(margin, (max.height - margin).max(margin)),
        );
        if self.closing {
            let destination = self.destination.get().or(visible).unwrap_or(origin);
            self.destination.set(Some(destination));
            geometry(self.from.unwrap_or(target), destination, self.t, true)
        } else if self.t >= 1. {
            target
        } else {
            geometry(self.from.unwrap_or(origin), target, self.t, false)
        }
    }
    pub fn draw(self, content: AnyElement) -> Div {
        let opacity = smooth((self.openness - 0.08) / 0.74);
        let mut content = div().opacity(opacity).child(content).into_any_element();
        let fraction = 1. - self.openness;
        let ink = self.ink;
        div().absolute().inset_0().child(
            canvas(
                move |_, w, cx| {
                    let form = content.layout_as_root(
                        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                        w,
                        cx,
                    );
                    let r = self.bounds(form, w);
                    self.last.set(Some(r));
                    let mask = Some(ContentMask { bounds: r });
                    w.with_content_mask(mask, |w| {
                        content.prepaint_at(Bounds::centered_at(r.center(), form).origin, w, cx);
                    });
                    (content, r, mask)
                },
                move |_, (mut content, r, mask), w, cx| {
                    let radius = ui(blend(theme::SHEET, theme::CONTROL, fraction))
                        .to_pixels(w.rem_size())
                        .min(r.size.height * 0.45);
                    let alpha = smooth((1. - fraction) / 0.27);
                    if fraction > 0. {
                        let mut bg = groups::mix(rgb(PANEL), ink.surface, fraction);
                        bg.a *= alpha;
                        w.paint_quad(fill(r, bg).corner_radii(radius));
                    }
                    w.with_content_mask(mask, |w| content.paint(w, cx));
                    if fraction > 0. {
                        let mut line = groups::mix(rgb(LINE), ink.mark, fraction);
                        line.a *= alpha;
                        w.paint_quad(
                            gpui::outline(r, line, BorderStyle::Solid).corner_radii(radius),
                        );
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}
impl Motion {
    pub fn begin(&mut self, task: &Task, ink: Ink, source: Option<Source>) {
        let previous = self
            .flight
            .as_ref()
            .filter(|f| f.closing && f.task == task.id && Some(f.source) == source);
        let from = previous.and_then(|f| f.last.get());
        let initial = previous.map_or(0., |f| f.openness);
        self.retiring = None;
        self.card.set(None);
        self.flight = source.map(|source| Flight {
            task: task.id,
            ink,
            start: Instant::now(),
            closing: false,
            source,
            origin: Default::default(),
            from,
            initial,
            openness: initial,
            destination: Default::default(),
            last: Default::default(),
        });
    }
    pub fn finish(&mut self, editor: Editor, saved: Option<Ink>) {
        if let Some(f) = &mut self.flight {
            if f.origin.get().is_none() {
                self.clear();
                return;
            }
            if let Some(ink) = saved {
                f.ink = ink;
                self.card.set(None);
            } else {
                f.destination.set(f.origin.get());
            }
            f.initial = f.openness;
            f.from = f.last.take();
            f.start = Instant::now();
            f.closing = true;
            self.retiring = Some(editor);
        }
    }
    pub fn clear(&mut self) {
        self.retiring = None;
        self.flight = None;
    }
    pub fn tracks(&self, id: u64, source: Source) -> bool {
        self.flight
            .as_ref()
            .is_some_and(|f| f.task == id && f.source == source)
    }
    pub fn card(&self) -> impl IntoElement + use<> {
        measure(self.card.clone())
    }
    pub fn transitioning(&self) -> bool {
        self.flight.as_ref().is_some_and(|f| {
            !f.closing && f.start.elapsed().as_secs_f32() < OPEN && f.openness < 1.
        })
    }
    pub fn frame(&mut self, w: &Window, viewport: Rect, animate: bool) -> (f32, Option<Layer>) {
        let Some(f) = &mut self.flight else {
            return (1., None);
        };
        let t = if animate {
            (f.start.elapsed().as_secs_f32() / if f.closing { CLOSE } else { OPEN }).min(1.)
        } else {
            1.
        };
        if t >= 1. && f.closing {
            self.clear();
            return (1., None);
        }
        if t < 1. {
            w.request_animation_frame();
        }
        f.openness = blend(
            f.initial,
            if f.closing { 0. } else { 1. },
            travel(t, f.closing),
        );
        (
            f.openness,
            Some(Layer {
                card: self.card.clone(),
                origin: f.origin.clone(),
                last: f.last.clone(),
                viewport: if f.source == Source::Timeline {
                    viewport
                } else {
                    Bounds::new(Point::default(), w.viewport_size())
                },
                from: f.from,
                destination: f.destination.clone(),
                ink: f.ink,
                closing: f.closing,
                t,
                openness: f.openness,
            }),
        )
    }
}
#[derive(Clone, Copy)]
struct Marker {
    day: i32,
    start: Instant,
    from: Rect,
    current: Rect,
}
#[derive(Default)]
pub(super) struct Browse {
    marker: Rc<Cell<Option<Marker>>>,
    last: Option<(Mode, i32, i32, Filter, bool)>,
    changed: Option<Instant>,
    direction: f32,
    progress: f32,
    pub agenda: ScrollHandle,
    wheel: Option<Wheel>,
}
impl Browse {
    pub fn hold_position(&mut self) {
        self.direction = 0.;
        self.wheel = None;
    }
    pub fn update(
        &mut self,
        mode: Mode,
        day: i32,
        filter: Filter,
        settings: bool,
        animate: bool,
        w: &Window,
    ) {
        if let Some(mut wheel) = self.wheel.take()
            && wheel.tick(animate)
        {
            self.wheel = Some(wheel);
            w.request_animation_frame();
        }
        let first = match mode {
            Mode::Day => day,
            Mode::Week => monday(day),
            Mode::Month => day_id(date(day).with_day(1).unwrap()),
            Mode::Tasks => 0,
        };
        let key = (mode, day, first, filter, settings);
        if let Some(old) = self.last.replace(key)
            && old != key
        {
            self.direction = if old.0 == mode && old.4 == settings {
                (first - old.2).signum() as f32
            } else {
                0.
            };
            self.changed = animate.then(Instant::now);
            if old.0 != mode || settings {
                self.marker.set(None)
            }
        }
        self.progress = if animate {
            self.changed
                .map_or(1., |time| (time.elapsed().as_secs_f32() / 0.16).min(1.))
        } else {
            1.
        };
        if self.progress < 1. {
            w.request_animation_frame();
        }
    }
    pub fn offset(&self) -> f32 {
        self.direction * 18. * (1. - self.progress).powi(3)
    }
    pub fn fade(&self, index: usize) -> f32 {
        let delay = 0.045 * index.min(6) as f32;
        0.53 + 0.47 * smooth((self.progress - delay) / (1. - delay))
    }
    pub fn frame(&self, day: i32, color: Rgba, animate: bool) -> impl IntoElement + use<> {
        let state = self.marker.clone();
        canvas(
            |_, _, _| {},
            move |bounds, _, w, cx| {
                let goal = bounds;
                let now = Instant::now();
                let at = Marker {
                    day,
                    start: now,
                    from: goal,
                    current: goal,
                };
                let mut m = state.get().unwrap_or(at);
                if !animate
                    || cx.reduce_motion()
                    || (m.current.size.width - goal.size.width).abs() > px(2.)
                    || (m.current.size.height - goal.size.height).abs() > px(2.)
                {
                    m = at;
                } else if m.day != day {
                    m = Marker {
                        from: m.current,
                        current: m.current,
                        ..at
                    };
                }
                let t = (m.start.elapsed().as_secs_f32() / 0.15).min(1.);
                m.current = if t >= 1. {
                    goal
                } else {
                    w.request_animation_frame();
                    interpolate(m.from, goal, 1. - (1. - t).powi(3))
                };
                state.set(Some(m));
                w.paint_quad(
                    gpui::outline(m.current, color.opacity(0.76), Default::default())
                        .corner_radii(ui(theme::CONTROL).to_pixels(w.rem_size())),
                );
            },
        )
        .absolute()
        .inset_0()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Area {
    Calendar,
    Agenda,
    Library,
}
struct Wheel {
    area: Area,
    handle: ScrollHandle,
    from: Point<Pixels>,
    last: Point<Pixels>,
    target: Point<Pixels>,
    start: Instant,
}
impl Wheel {
    fn tick(&mut self, animate: bool) -> bool {
        if self.handle.offset() != self.last {
            return false;
        }
        let t = if animate {
            (self.start.elapsed().as_secs_f32() / 0.115).min(1.)
        } else {
            1.
        };
        self.last = if t >= 1. {
            self.target
        } else {
            self.from + (self.target - self.from) * (1. - (1. - t).powi(3))
        };
        self.handle.set_offset(self.last);
        self.last != self.target
    }
}
impl Planner {
    pub(super) fn wheel(&mut self, area: Area, e: &ScrollEvent, cx: &mut Context<Self>) {
        let handle = match area {
            Area::Calendar => {
                self.timeline.cancel_slide();
                self.hover = None;
                self.scroll.clone()
            }
            Area::Agenda => self.browse.agenda.clone(),
            Area::Library => self.library.scroll.0.borrow().base_handle.clone(),
        };
        let delta = e.delta.pixel_delta(px(40. * self.scale));
        let horizontal = area == Area::Calendar && self.across();
        let delta = if horizontal {
            point(
                if delta.x.abs() > delta.y.abs() {
                    delta.x
                } else {
                    delta.y
                },
                px(0.),
            )
        } else {
            point(px(0.), delta.y)
        };
        let from = handle.offset();
        let precise =
            e.delta.precise() || !self.prefs.motion || cx.reduce_motion() || self.gesture.is_some();
        let prior = self.browse.wheel.take().filter(|v| {
            !precise
                && v.area == area
                && v.last == from
                && (v.target.x - from.x) * f32::from(delta.x)
                    + (v.target.y - from.y) * f32::from(delta.y)
                    > px(0.)
        });
        let mut target = prior.map_or(from, |v| v.target) + delta;
        let max = handle.max_offset();
        target.x = target.x.clamp(-max.x, px(0.));
        target.y = target.y.clamp(-max.y, px(0.));
        if precise {
            handle.set_offset(target);
            if area == Area::Calendar && target != from {
                self.scroll_preview(e.position, cx)
            }
        } else if target != from {
            self.browse.wheel = Some(Wheel {
                area,
                handle,
                from,
                last: from,
                target,
                start: Instant::now(),
            });
        }
        cx.stop_propagation();
        cx.notify();
    }
}
struct Removal {
    id: u64,
    bounds: Rect,
    title: String,
    start: Instant,
}
impl Planner {
    pub(super) fn remove_item(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let Some(task) = self.data.items.iter().find(|t| t.id == id) else {
            return false;
        };
        let title = task.n.clone();
        let bounds = self
            .motion
            .flight
            .as_ref()
            .filter(|f| f.task == id)
            .and_then(|f| f.origin.get())
            .or_else(|| {
                let cards = self.motion.cards.borrow();
                cards
                    .iter()
                    .filter(|(key, _)| *key == id)
                    .max_by_key(|(_, r)| self.motion.menu_point.is_some_and(|p| r.contains(&p)))
                    .map(|(_, r)| *r)
            });
        let mut data = self.data.clone();
        data.items.retain(|t| t.id != id);
        if !self.save(data, cx) {
            return false;
        }
        if let Some(bounds) = bounds
            && self.prefs.motion
            && !cx.reduce_motion()
        {
            self.motion.removals.push(Removal {
                id,
                bounds,
                title,
                start: Instant::now(),
            });
        }
        true
    }
    pub(super) fn removal_layers(&mut self, w: &Window, animate: bool) -> Vec<Div> {
        let mut layers = Vec::new();
        self.motion.removals.retain(|effect| {
            let t = effect.start.elapsed().as_secs_f32() / 0.205;
            if !animate || t >= 1. || self.data.items.iter().any(|a| a.id == effect.id) {
                return false;
            }
            let b = effect.bounds;
            let grow = 1. - (1. - (t / 0.55).min(1.)).powi(3);
            let r = Bounds::centered_at(
                b.center(),
                size(
                    b.size.width + (b.size.width * 0.10).min(px(28.)) * grow,
                    b.size.height + (b.size.height * 0.15).min(px(18.)) * grow,
                ),
            );
            layers.push(
                div()
                    .absolute()
                    .left(r.left())
                    .top(r.top())
                    .w(r.size.width)
                    .h(r.size.height)
                    .rounded(ui(7.))
                    .border_1()
                    .border_color(rgb(0xf47570))
                    .bg(rgb(0x802d30))
                    .opacity(1. - smooth((t - 0.32) / 0.68))
                    .overflow_hidden()
                    .px(ui(8.))
                    .flex()
                    .items_center()
                    .text_size(ui(13.))
                    .child(div().truncate().child(effect.title.clone())),
            );
            true
        });
        if !layers.is_empty() {
            w.request_animation_frame();
        }
        layers
    }
}
impl Motion {
    pub fn reset_cards(&self) {
        self.cards.borrow_mut().clear();
    }
    pub fn location(&self, id: u64) -> impl IntoElement + use<> {
        let cards = self.cards.clone();
        canvas(
            move |bounds, w, _| {
                let visible = bounds.intersect(&w.content_mask().bounds);
                if visible.size.width > px(0.) && visible.size.height > px(0.) {
                    cards.borrow_mut().push((id, visible));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

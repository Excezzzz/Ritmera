use super::*;

const TURN: f32 = 0.235;
#[derive(Clone, Copy)]
struct Turn {
    old: i32,
    new: i32,
    start: Instant,
    from: f32,
    position: f32,
}
impl Turn {
    fn new(old: i32, new: i32, now: Instant) -> Self {
        Self {
            old,
            new,
            start: now,
            from: 0.,
            position: 0.,
        }
    }
    fn advance(&mut self, now: Instant) {
        let t = (now.duration_since(self.start).as_secs_f32()
            / (TURN * (1. - self.from).max(0.35)))
        .min(1.);
        self.position = self.from + (1. - self.from) * t * t * (3. - 2. * t);
    }
    fn redirect(self, day: i32, now: Instant) -> Self {
        if day == self.old {
            let from = 1. - self.position;
            Self {
                old: self.new,
                new: day,
                from,
                position: from,
                start: now,
            }
        } else {
            // Keep both visible pages stable. The latest request follows this turn.
            self
        }
    }
    fn offsets(self, rows: bool) -> [f32; 2] {
        let direction = (self.new - self.old).signum() as f32 * if rows { 1. } else { -1. };
        [direction * self.position, direction * (self.position - 1.)]
    }
}
#[derive(Default)]
pub(super) struct Pages {
    last: Option<(i32, bool, Mode)>,
    turn: Option<Turn>,
}

impl Pages {
    pub(super) fn turning(&self) -> bool {
        self.turn.is_some()
    }
}

pub(crate) fn stack(mut layers: Vec<(f32, Div)>, rows: bool) -> Div {
    if layers.len() == 1 {
        return layers.pop().unwrap().1;
    }
    let mut group = div()
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .size_full()
        .overflow_hidden();
    for (i, (offset, view)) in layers.into_iter().enumerate() {
        group = group.child(
            div()
                .id(("period", i))
                .absolute()
                .size_full()
                .flex()
                .overflow_hidden()
                .when(rows, |v| v.top(relative(offset)))
                .when(!rows, |v| v.left(relative(offset)))
                .child(view),
        );
    }
    group
}
impl Planner {
    pub(crate) fn period_layers(&mut self, w: &Window, cx: &App) -> Vec<(i32, f32)> {
        let rows = self.across() && self.mode == Mode::Week;
        let day = self.first();
        let allowed = self.prefs.motion
            && !cx.reduce_motion()
            && self.gesture.is_none()
            && self.editor.is_none()
            && self.motion.retiring.is_none()
            && self.overlay.is_none();
        let pages = &mut self.timeline.pages;
        let now = Instant::now();
        if let Some((old, axis, mode)) = pages.last.replace((day, rows, self.mode)) {
            if mode != self.mode || axis != rows || !allowed {
                pages.turn = None
            } else if old != day {
                pages.turn = Some(match pages.turn {
                    Some(t) => t.redirect(day, now),
                    None => Turn::new(old, day, now),
                });
            }
        }
        let Some(t) = pages.turn.as_mut() else {
            return vec![(day, 0.)];
        };
        t.advance(now);
        if t.position >= 1. {
            if t.new == day {
                pages.turn = None;
                return vec![(day, 0.)];
            }
            *t = Turn::new(t.new, day, now);
        }
        w.request_animation_frame();
        let [a, b] = t.offsets(rows);
        vec![(t.old, a), (t.new, b)]
    }
    pub(crate) fn clear_pages(&mut self) {
        self.timeline.pages.last = None;
        self.timeline.pages.turn = None;
    }
}

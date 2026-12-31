use super::*;
use std::time::Instant;

pub const MOVE_DURATION: Duration = Duration::from_millis(200);

pub fn move_progress(elapsed: Duration) -> f32 {
    let t = (elapsed.as_secs_f32() / MOVE_DURATION.as_secs_f32()).min(1.);
    1. - (1. - t).powi(3)
}

pub const CONTROL: f32 = 9.;
pub const SHEET: f32 = 17.;
pub const EDITOR_WIDTH: f32 = 420.;
pub fn reveal(v: Div, id: &'static str, motion: bool) -> AnyElement {
    if !motion {
        return v.into_any_element();
    }
    v.with_animation(
        id,
        Animation::new(Duration::from_millis(125)).with_easing(|t| 1. - (1. - t).powi(3)),
        |v, t| v.opacity(t),
    )
    .into_any_element()
}
// Keep the palette index stable when the language changes.
pub struct Accents;
pub static ACCENTS: Accents = Accents;

impl std::ops::Deref for Accents {
    type Target = [(&'static str, u32); 5];

    fn deref(&self) -> &Self::Target {
        const fn palette(names: [&'static str; 5]) -> [(&'static str, u32); 5] {
            [
                (names[0], 0xb2c0ba),
                (names[1], 0xa2b0bc),
                (names[2], 0xb4aebf),
                (names[3], 0xbfac94),
                (names[4], TEXT),
            ]
        }
        const RU: [(&str, u32); 5] =
            palette(["Мятный", "Голубой", "Сиреневый", "Янтарный", "Белый"]);
        const EN: [(&str, u32); 5] = palette(["Mint", "Sky blue", "Lilac", "Amber", "White"]);
        if russian() { &RU } else { &EN }
    }
}

impl Planner {
    pub fn accent(&self) -> Rgba {
        rgb(ACCENTS.get(self.prefs.accent).unwrap_or(&ACCENTS[0]).1)
    }
    pub fn selection(&self) -> Rgba {
        groups::mix(rgb(0x080808), self.accent(), 0.05)
    }
}

fn emblem() -> Div {
    let mut mark = div().relative().size(ui(32.)).flex_shrink_0();
    for (x, y, w, h) in [
        (2., 13., 6., 14.),
        (13., 3., 6., 26.),
        (24., 5., 6., 14.),
        (24., 23., 6., 6.),
    ] {
        mark = mark.child(
            div()
                .absolute()
                .left(ui(x))
                .top(ui(y))
                .w(ui(w))
                .h(ui(h))
                .rounded_full()
                .bg(rgb(if h == 6. { ACCENTS[0].1 } else { TEXT })),
        );
    }
    mark
}

pub fn brand(narrow: bool) -> Div {
    row()
        .gap_2()
        .flex_shrink_0()
        .child(emblem())
        .child(wordmark(narrow))
}
fn wordmark(narrow: bool) -> Div {
    col()
        .flex_shrink_0()
        .child(
            div()
                .text_size(ui(if narrow { 19. } else { 21. }))
                .line_height(ui(26.))
                .font_weight(FontWeight::MEDIUM)
                .child("Ritmera"),
        )
        .child(
            div()
                .text_size(ui(11.))
                .line_height(ui(15.))
                .text_color(rgb(MUTED))
                .child("by Maltronic"),
        )
}

pub fn section(title: &'static str) -> Div {
    div()
        .pt(ui(8.))
        .pb_1()
        .border_b_1()
        .border_color(rgb(LINE))
        .text_size(ui(13.))
        .text_color(rgb(MUTED))
        .child(title)
}

#[derive(Default)]
pub struct TabIndicator(std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>);

impl TabIndicator {
    pub fn measure(&self) -> impl IntoElement + use<> {
        let target = self.0.clone();
        canvas(
            move |bounds, _, _| target.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub fn paint(self, color: Rgba, motion: bool) -> impl IntoElement {
        // Keep the state on the tab strip so a new selection starts at the visible frame.
        canvas(
            |_, _, _| {},
            move |strip, _, w, cx| {
                let Some(mut bounds) = self.0.get() else {
                    return;
                };
                let animate = motion && !cx.reduce_motion();
                w.with_global_id("tab-indicator".into(), |id, w| {
                    w.with_element_state(id, |previous: Option<TabSlide>, w| {
                        let target = [bounds.left() - strip.left(), bounds.size.width];
                        let now = Instant::now();
                        let mut slide = previous.unwrap_or_else(|| TabSlide::at(target, now));
                        if slide.advance(target, now, animate) {
                            w.request_animation_frame();
                        }
                        bounds.origin.x = strip.left() + slide.current[0];
                        bounds.size.width = slide.current[1];
                        ((), slide)
                    });
                });
                w.paint_quad(
                    gpui::outline(bounds, color.opacity(0.78), BorderStyle::Solid)
                        .corner_radii(ui(CONTROL).to_pixels(w.rem_size())),
                );
            },
        )
        .absolute()
        .inset_0()
    }
}

struct TabSlide {
    from: [Pixels; 2],
    current: [Pixels; 2],
    target: [Pixels; 2],
    started: Instant,
}

impl TabSlide {
    fn at(target: [Pixels; 2], started: Instant) -> Self {
        Self {
            from: target,
            current: target,
            target,
            started,
        }
    }

    fn advance(&mut self, target: [Pixels; 2], now: Instant, animate: bool) -> bool {
        if !animate || self.current == target {
            *self = Self::at(target, now);
            return false;
        }
        if self.target != target {
            self.from = self.current;
            self.target = target;
            self.started = now;
        }
        let t = move_progress(now.duration_since(self.started));
        if t >= 1. {
            self.current = target;
            return false;
        }
        self.current = std::array::from_fn(|i| self.from[i] + (target[i] - self.from[i]) * t);
        self.current != target
    }
}

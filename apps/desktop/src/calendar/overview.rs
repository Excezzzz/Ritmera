use super::*;
use theme::MOVE_DURATION;

// The miniature and the time ruler share the same 24-hour extent,
// including the two margins at midnight.
#[derive(Clone, Copy)]
struct Overview {
    start: f32,
    span: f32,
}
impl Overview {
    fn new(offset: f32, width: f32, extent: f32) -> Self {
        let span = (width / extent).clamp(0., 1.);
        Self {
            start: (-offset / extent).clamp(0., 1. - span),
            span,
        }
    }
    fn contains(self, fraction: f32) -> bool {
        (self.start..=self.start + self.span).contains(&fraction)
    }
    fn grab(self, fraction: f32) -> f32 {
        if self.contains(fraction) {
            fraction - self.start
        } else {
            self.span / 2.
        }
    }
    fn target(self, fraction: f32, grab: f32) -> f32 {
        (fraction - grab).clamp(0., 1. - self.span)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Slide {
    press: Pixels,
    started: Instant,
    from: Pixels,
    to: Pixels,
    last: Pixels,
    width: Pixels,
    extent: f32,
}

impl Slide {
    fn position(self, elapsed: Duration, motion: bool) -> Pixels {
        if !motion || elapsed >= MOVE_DURATION {
            return self.to;
        }
        self.from + (self.to - self.from) * theme::move_progress(elapsed)
    }

    pub(super) fn advance(mut self, planner: &Planner, animate: bool) -> Option<Self> {
        // Direct dragging, wheel scrolling and zoom take precedence.
        if planner.settings_open
            || !planner.across()
            || planner.scroll.offset().x != self.last
            || planner.scroll.bounds().size.width != self.width
            || planner.overview_extent() != self.extent
        {
            return None;
        }
        self.last = self.position(self.started.elapsed(), animate);
        planner.scroll.set_offset(point(self.last, px(0.)));
        (self.last != self.to).then_some(self)
    }
}

impl Planner {
    fn overview_extent(&self) -> f32 {
        self.hour() * 24. + PAD * 2. * self.scale
    }

    fn begin_scrub(&mut self, x: Pixels, cx: &mut Context<Self>) -> Option<Slide> {
        self.overview_grab = None;
        self.advance_zoom(false);
        let (overview, fraction) = self.overview_at(x)?;
        let grab = overview.grab(fraction);
        self.overview_grab = Some(grab);
        self.hover = None;
        cx.notify();
        if overview.contains(fraction) {
            return None;
        }
        let extent = self.overview_extent();
        let from = self.scroll.offset().x;
        let to = px(-overview.target(fraction, grab) * extent);
        if !self.prefs.motion || cx.reduce_motion() || from == to {
            self.scroll.set_offset(point(to, px(0.)));
            return None;
        }
        Some(Slide {
            press: x,
            started: Instant::now(),
            from,
            to,
            last: from,
            width: self.scroll.bounds().size.width,
            extent,
        })
    }

    fn overview_at(&self, x: Pixels) -> Option<(Overview, f32)> {
        let bounds = self.scroll.bounds();
        let width = scalar(bounds.size.width);
        if width <= 0. {
            return None;
        }
        let fraction = scalar(x - bounds.origin.x) / width;
        Some((
            Overview::new(
                scalar(self.scroll.offset().x),
                width,
                self.overview_extent(),
            ),
            fraction,
        ))
    }

    pub(super) fn scrub(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if self
            .timeline
            .slide
            .is_some_and(|slide| (x - slide.press).abs() < px(4. * self.scale))
        {
            return;
        }
        self.timeline.slide = None;
        if let (Some(grab), Some((overview, fraction))) = (self.overview_grab, self.overview_at(x))
        {
            let at = overview.target(fraction, grab);
            self.scroll
                .set_offset(point(px(-at * self.overview_extent()), px(0.)));
            self.hover = None;
            cx.notify()
        }
    }

    pub(super) fn overview(&self, first: i32, extent: f32, cx: &mut Context<Self>) -> Div {
        let mut strip = div()
            .id("track-overview")
            .relative()
            .flex_1()
            .h(ui(46.))
            .overflow_hidden()
            .bg(rgb(PANEL))
            .rounded(ui(5.))
            .cursor_pointer()
            .aria_label(tr(
                "Day overview. Click or drag to jump to a time",
                "Обзор суток. Нажмите или потяните, чтобы перейти ко времени",
            ));
        for h in [6., 12., 18.] {
            strip = strip.child(
                div()
                    .absolute()
                    .left(relative((PAD + h * self.hour() / self.scale) / extent))
                    .h_full()
                    .w(px(1.))
                    .bg(rgb(0x303030)),
            );
        }

        let factor = self.hour() / self.scale / 60.;
        for d in first..first + 7 {
            for placement in arrange(d, self.visible().items.iter().filter(|t| !spans::banner(t))) {
                let t = &placement.task;
                let id = t.id;
                let start = t.t;
                let busy = !self.matches(t);
                let label = if !busy {
                    format!("{} · {}", t.n, range_text(placement.source))
                } else {
                    tr(
                        "Busy · Clear filter and open event",
                        "Занято · Снять фильтр и открыть событие",
                    )
                    .to_string()
                };
                let height = 3.2 / placement.count as f32;
                let mark = if t.done || busy {
                    rgb(0x494949)
                } else {
                    self.ink(t).mark
                };
                strip = strip.child(
                    div()
                        .absolute()
                        .left(relative((PAD + t.t as f32 * factor) / extent))
                        .w(relative(t.l as f32 * factor / extent))
                        .min_w(px(4.))
                        .top(ui(9.
                            + (d - first) as f32 * 4.25
                            + placement.slot as f32 * height))
                        .h(ui(height))
                        .rounded(ui(1.))
                        .bg(mark)
                        .id(SharedString::from(format!("overview-{d}-{id}")))
                        .aria_label(label)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            if busy {
                                s.set_filter(Filter::All, cx);
                            }
                            s.open_segment(id, d, start, w, cx)
                        })),
                );
            }
        }
        // Paint against the laid-out strip so zoom and scrolling share one frame.
        let scroll = self.scroll.clone();
        let extent = self.overview_extent();
        let color = self.accent();
        let viewport = canvas(
            |_, _, _| (),
            move |mut bounds, _, w, _| {
                let view =
                    Overview::new(scalar(scroll.offset().x), scalar(bounds.size.width), extent);
                bounds.origin.x += bounds.size.width * view.start;
                bounds.size.width *= view.span;
                bounds = bounds.inset(ui(3.).to_pixels(w.rem_size()));
                let radius = ui(theme::CONTROL).to_pixels(w.rem_size());
                w.paint_quad(gpui::outline(bounds, color, BorderStyle::Solid).corner_radii(radius));
            },
        )
        .absolute()
        .inset_0();
        let mut tools = row().w(ui(TRACK_DATE)).justify_center().gap_1();
        for (dir, icon_name, tip) in [
            (-1, IconName::Minus, tr("Zoom out", "Уменьшить шкалу")),
            (1, IconName::Plus, tr("Zoom in", "Увеличить шкалу")),
        ] {
            tools = tools.child(
                icon_button(("time-zoom", (dir + 1) as usize), icon_name, false)
                    .aria_label(tip)
                    .border_1()
                    .border_color(rgb(LINE))
                    .when(self.prefs.zoom == if dir < 0 { -4 } else { 6 }, |v| {
                        v.opacity(0.35)
                    })
                    .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip).build(w, cx))
                    .on_click(cx.listener(move |s, _, _, cx| s.zoom(dir, cx))),
            );
        }
        row()
            .h(ui(50.))
            .flex_shrink_0()
            .child(tools)
            .child(strip.child(viewport).on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    s.timeline.slide = s.begin_scrub(e.position.x, cx);
                    s.schedule_timeline(w, cx);
                }),
            ))
    }
}

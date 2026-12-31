use super::*;
use gpui_component::tooltip::Tooltip;

pub(super) fn edit_outline(animate: bool) -> impl IntoElement + use<> {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            if !bounds.intersects(&window.content_mask().bounds) {
                return;
            }
            let scale = f32::from(window.rem_size()) / 16.;
            let width = f32::from(bounds.size.width) / scale;
            let height = f32::from(bounds.size.height) / scale;
            let inset = 1.;
            let w = width.max(height) - 2. * inset;
            let h = width.min(height) - 2. * inset;
            if h < 2. {
                return;
            }

            // Start on the longer edge so even narrow events have room for a full dash cycle.
            let r = (theme::CONTROL.min((h + 2. * inset) * 0.25) - inset).max(0.);
            let perimeter = 2. * (w + h - 4. * r) + std::f32::consts::TAU * r;
            let cycles = (perimeter / 11.)
                .round()
                .max((perimeter / (w - 2. * r)).ceil());
            let step = perimeter / cycles;
            // GPUI has no dash offset. Move the start of the closed path by one repeat.
            let phase = if animate && !cx.reduce_motion() {
                use std::{sync::OnceLock, time::Instant};
                static START: OnceLock<Instant> = OnceLock::new();
                window.request_animation_frame();
                START.get_or_init(Instant::now).elapsed().subsec_nanos() as f32 * 1e-9
            } else {
                0.
            };
            let at = |x: f32, y: f32| {
                let (x, y) = if width >= height { (x, y) } else { (h - y, x) };
                bounds.origin + point(px((x + inset) * scale), px((y + inset) * scale))
            };
            let mut path = PathBuilder::stroke(px(1.))
                .dash_array(&[px(step * 0.6 * scale), px(step * 0.4 * scale)]);
            let k = r * 0.552_284_8;
            path.move_to(at(r + step * phase, 0.));
            path.line_to(at(w - r, 0.));
            path.cubic_bezier_to(at(w, r), at(w - r + k, 0.), at(w, r - k));
            path.line_to(at(w, h - r));
            path.cubic_bezier_to(at(w - r, h), at(w, h - r + k), at(w - r + k, h));
            path.line_to(at(r, h));
            path.cubic_bezier_to(at(0., h - r), at(r - k, h), at(0., h - r + k));
            path.line_to(at(0., r));
            path.cubic_bezier_to(at(r, 0.), at(0., r - k), at(r - k, 0.));
            path.close();
            if let Ok(outline) = path.build() {
                window.paint_path(outline, rgb(TEXT).opacity(0.65));
            }
        },
    )
    .absolute()
    .inset_0()
}

pub(super) struct Session {
    pub(super) original: Workspace,
    history: History,
    pub closing: bool,
}
impl Session {
    fn begin(data: &Workspace, history: &mut History) -> Self {
        Self {
            original: data.clone(),
            history: std::mem::take(history),
            closing: false,
        }
    }

    fn swap(&mut self, data: &mut Workspace, history: &mut History) {
        std::mem::swap(&mut self.original, data);
        std::mem::swap(&mut self.history, history);
    }
}

#[derive(Clone)]
struct Block(u64, String);
impl Render for Block {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .rounded(ui(theme::CONTROL))
            .px_3()
            .py_2()
            .max_w(ui(260.))
            .bg(rgb(ACTIVE))
            .text_color(rgb(TEXT))
            .child(div().truncate().child(self.1.clone()))
    }
}

// IDs from the saved schedule remain reserved until the batch commits.
pub(super) fn next_id(current: &Workspace, original: Option<&Workspace>) -> u64 {
    let ids = current
        .items
        .iter()
        .chain(original.into_iter().flat_map(|d| d.items.iter()))
        .map(|t| t.id);
    let max = ids.clone().max().unwrap_or(0).max(18);
    max.checked_add(1)
        .unwrap_or_else(|| (19..).find(|n| !ids.clone().any(|id| id == *n)).unwrap())
}
fn relocate(data: &mut Workspace, source: u64, target: u64, allow: bool) -> bool {
    let Some(a) = data.items.iter().position(|t| t.id == source) else {
        return false;
    };
    let Some(b) = data.items.iter().position(|t| t.id == target) else {
        return false;
    };
    if a == b {
        return true;
    }
    let pair = (&data.items[a], &data.items[b]);
    if pair.0.d.is_none() && pair.1.d.is_none() {
        let item = data.items.remove(a);
        data.items.insert(b, item);
        return true;
    }
    // Validate the final schedule, including both new positions. The same
    // swap restores it on failure without copying or splitting either task.
    let swap_starts = |items: &mut [Task]| {
        let [first, second] = items.get_disjoint_mut([a, b]).unwrap();
        std::mem::swap(&mut first.d, &mut second.d);
        std::mem::swap(&mut first.t, &mut second.t);
    };
    swap_starts(&mut data.items);
    let others: &[Task] = if allow { &[] } else { &data.items };
    let valid = model::fits(others, &data.items[a]) && model::fits(others, &data.items[b]);
    if !valid {
        swap_starts(&mut data.items);
    }
    valid
}
impl Planner {
    pub(super) fn dirty(&self) -> bool {
        self.quick_edit
            .as_ref()
            .is_some_and(|q| q.original != self.data)
    }
    pub(super) fn toggle_quick_edit(&mut self, cx: &mut Context<Self>) {
        if self.draft.is_some() {
            self.notice(
                tr("Finish planning first", "Сначала завершите планирование").into(),
                cx,
            );
            return;
        }
        if self.dirty() {
            self.overlay = Some(Overlay::Leave);
            cx.notify();
            return;
        }
        if self.quick_edit.is_some() {
            self.end_quick(false, cx);
            return;
        }
        self.quick_edit = Some(Session::begin(&self.data, &mut self.undo));
        self.settings_open = false;
        self.close(cx)
    }
    pub(super) fn end_quick(&mut self, apply: bool, cx: &mut Context<Self>) -> bool {
        if !apply && self.dirty() && self.backend.checkpoint(self.revision, None).is_err() {
            self.notice(
                tr("Could not delete the draft", "Не удалось удалить черновик").into(),
                cx,
            );
            return false;
        }
        let Some(mut q) = self.quick_edit.take() else {
            return true;
        };
        // Save the whole batch against the main document and its history.
        q.swap(&mut self.data, &mut self.undo);
        if apply && !self.save(q.original.clone(), cx) {
            q.swap(&mut self.data, &mut self.undo);
            self.quick_edit = Some(q);
            return false;
        }
        self.selected = None;
        self.picked = None;
        self.filter = Filter::All;
        self.library.reset_list();
        self.close(cx);
        if apply {
            self.notice(tr("Changes saved", "Изменения сохранены").into(), cx)
        }
        true
    }
    pub(super) fn quick_delete(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.quick_edit.is_none() {
            return;
        }
        self.remove_item(id, cx);
        self.pointed = None;
    }
    pub(super) fn block(&self, view: Stateful<Div>, t: &Task, cx: &Context<Self>) -> Stateful<Div> {
        if self.quick_edit.is_none() {
            return view;
        }
        let id = t.id;
        let tint = self.accent();
        view.relative()
            .child(edit_outline(self.prefs.motion))
            .drag_over::<Block>(move |v, _, _, _| v.border_b_1().border_color(tint))
            .on_drop(cx.listener(move |s, b: &Block, _, cx| {
                if s.quick_edit.is_none() {
                    return;
                }
                let mut next = s.data.clone();
                if relocate(&mut next, b.0, id, s.prefs.allow_overlap) {
                    s.commit(next, cx)
                } else {
                    s.notice(
                        tr(
                            "Not enough free time to swap",
                            "Для обмена не хватает свободного времени",
                        )
                        .into(),
                        cx,
                    )
                }
            }))
            .child(
                row()
                    .id(("grip", id))
                    .h_full()
                    .w(ui(18.))
                    .flex_shrink_0()
                    .cursor_move()
                    .text_color(tint)
                    .child("⠿")
                    .tooltip(|w, cx| {
                        Tooltip::new(tr("Drag onto another row", "Перетащить на другую строку"))
                            .build(w, cx)
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_drag(Block(id, t.n.clone()), |b, _, _, cx| cx.new(|_| b.clone())),
            )
    }
    pub(super) fn leave_view(&self, cx: &Context<Self>) -> AnyElement {
        col()
            .w(ui(454.))
            .p_5()
            .gap_4()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(CARD_BORDER))
            .rounded(ui(theme::SHEET))
            .child(
                div()
                    .text_size(ui(18.))
                    .child(tr("Save changes?", "Сохранить изменения?")),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        button("stay", tr("Keep editing", "Продолжить"), false)
                            .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                    )
                    .children([false, true].map(|apply| {
                        button(
                            ("end", apply as usize),
                            if apply {
                                tr("Save", "Сохранить")
                            } else {
                                tr("Discard", "Не сохранять")
                            },
                            apply,
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            let close = s.quick_edit.as_ref().is_some_and(|q| q.closing);
                            if s.end_quick(apply, cx) && close {
                                w.remove_window()
                            }
                        }))
                    })),
            )
            .into_any_element()
    }
}

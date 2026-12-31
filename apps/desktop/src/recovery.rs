use super::*;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, PartialEq, Clone)]
pub(super) enum Form {
    Event(Task),
    Note(i32, model::DayNote),
}
#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    data: Workspace,
    form: Option<Form>,
    day: i32,
    quick: bool,
}
impl Planner {
    pub(super) fn checkpoint(
        &mut self,
        next: &Workspace,
        form: Option<Form>,
        cx: &mut Context<Self>,
    ) -> bool {
        let quick = self
            .quick_edit
            .as_ref()
            .is_some_and(|q| q.original != *next);
        let body = if quick || form.is_some() {
            let snap = Snapshot {
                data: next.clone(),
                form: form.clone(),
                day: self.day,
                quick,
            };
            let Ok(body) = serde_json::to_string(&snap) else {
                return false;
            };
            Some(body)
        } else {
            None
        };
        if self.backend.checkpoint(self.revision, body).is_err() {
            self.notice(
                tr("Could not save your draft", "Не удалось записать черновик").into(),
                cx,
            );
            return false;
        }
        self.last_form = form;
        true
    }
    pub(super) fn tick_form(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let form = self.form_snapshot(cx);
        if form != self.last_form {
            self.checkpoint(&self.data.clone(), form, cx);
        }
    }
    fn resume(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.pending.take() else {
            return;
        };
        self.overlay = None;
        self.day = snap.day;
        if snap.quick || self.data != snap.data {
            self.toggle_quick_edit(cx);
            self.undo.push(std::mem::replace(&mut self.data, snap.data));
        }
        match snap.form {
            Some(Form::Event(t)) => self.edit(t, w, cx),
            Some(Form::Note(day, note)) => self.resume_note(day, note, w, cx),
            None => (),
        }
        self.last_form = self.form_snapshot(cx);
        cx.notify();
    }
    pub(super) fn recovery_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        match key {
            "tab" | "left" | "right" => {
                self.discard_selected = !self.discard_selected;
                cx.notify();
            }
            "enter" | "space" if self.discard_selected => self.discard_draft(cx),
            "enter" | "space" => self.resume(w, cx),
            _ => {}
        }
    }
    fn discard_draft(&mut self, cx: &mut Context<Self>) {
        if self.backend.checkpoint(self.revision, None).is_ok() {
            self.pending = None;
            self.close(cx)
        } else {
            self.notice(
                tr("Could not delete the draft", "Не удалось удалить черновик").into(),
                cx,
            )
        }
    }
    pub(super) fn recover_view(&self, cx: &Context<Self>) -> AnyElement {
        let stale = self
            .pending
            .as_ref()
            .is_some_and(|(r, _)| *r != self.revision);
        col().w(ui(456.)).p_5().gap_4().bg(rgb(PANEL)).border_1().border_color(rgb(CARD_BORDER)).rounded(ui(theme::SHEET))
            .child(div().text_size(ui(19.)).child(tr("Pick up where you left off?","Продолжить с места остановки?")))
            .child(div().text_color(rgb(MUTED)).child(if stale{tr("Another window changed the schedule. Saving this draft will replace the current version.","База изменилась в другом окне. Сохранение черновика заменит её текущее содержимое.")}else{tr("Work was interrupted. You can resume your draft or keep the saved schedule.","Остался черновик после прерывания работы. Сохранённое расписание пока не изменилось.")}))
            .child(row().justify_between()
             .child(button("discard-draft",tr("Delete draft","Удалить черновик"),self.discard_selected).on_click(cx.listener(|s,_,_,cx|s.discard_draft(cx))))
             .child(button("resume",tr("Resume","Продолжить"),!self.discard_selected).on_click(cx.listener(|s,_,w,cx|s.resume(w,cx)))))
            .into_any_element()
    }
}

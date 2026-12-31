//! Одиночные VEVENT с местным временем без зоны. Сохранение и проверка
//! ревизии остаются у вызывающего кода.
use super::model::{Tag, Task, Workspace};
use crate::{russian, tr};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike, Utc};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

const LIMIT: usize = 8 * 1024 * 1024;
fn too_large() -> &'static str {
    tr("Calendar exceeds 8 MiB", "Календарь больше 8 МиБ")
}
fn invalid() -> &'static str {
    tr("Invalid iCalendar format", "Некорректный формат iCalendar")
}
fn invalid_time() -> &'static str {
    tr(
        "Use local dates and times without a time zone, with minute precision",
        "Нужны местные дата и время без часового пояса с точностью до минуты",
    )
}
fn invalid_interval() -> &'static str {
    tr(
        "Event duration must be positive and within the supported range",
        "Длительность события должна быть положительной и в допустимых пределах",
    )
}
const FORMAT: &str = "%Y%m%dT%H%M%S";
const DATE: &str = "%Y%m%d";

fn escape(value: &str) -> String {
    value
        .replace("\r\n", "\n")
        .replace('\\', "\\\\")
        .replace(['\r', '\n'], "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn line(out: &mut String, value: &str) -> Result<(), String> {
    let mut width = 0;
    for c in value.chars() {
        if c.is_control() && c != '\t' {
            return Err(invalid().into());
        }
        // В продолжении первый байт занимает пробел.
        if width + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += c.len_utf8();
    }
    out.push_str("\r\n");
    if out.len() > LIMIT {
        return Err(too_large().into());
    }
    Ok(())
}

pub(super) fn export(data: &Workspace, path: &Path) -> Result<usize, String> {
    let tags: HashMap<_, _> = data.tags.iter().map(|t| (t.id, &t.name)).collect();
    let mut out =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Maltronic//Ritmera//RU\r\n");
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut count = 0;
    for task in &data.items {
        let Some(day) = task.d else { continue };
        if !super::model::fits(&[], task) {
            return Err(invalid_interval().into());
        }
        let date = NaiveDate::from_epoch_days(day).ok_or(invalid_time())?;
        let start = date
            .and_hms_opt(task.t as u32 / 60, task.t as u32 % 60, 0)
            .ok_or(invalid_time())?;
        let end = start
            .checked_add_signed(chrono::Duration::minutes(task.l.into()))
            .ok_or(invalid_time())?;
        if date.year() < 1 || end.year() > 9999 {
            return Err(invalid_time().into());
        }
        line(&mut out, "BEGIN:VEVENT")?;
        line(&mut out, &format!("UID:{}@ritmera.local", task.id))?;
        line(&mut out, &format!("DTSTAMP:{stamp}"))?;
        // В модели нет признака DATE. Полные сутки записываем с исключающей датой конца.
        let (param, fmt) = if task.t == 0 && task.end_minute() == 0 {
            (";VALUE=DATE", DATE)
        } else {
            ("", FORMAT)
        };
        line(&mut out, &format!("DTSTART{param}:{}", start.format(fmt)))?;
        line(&mut out, &format!("DTEND{param}:{}", end.format(fmt)))?;
        line(&mut out, &format!("SUMMARY:{}", escape(&task.n)))?;
        if !task.description.is_empty() {
            line(
                &mut out,
                &format!("DESCRIPTION:{}", escape(&task.description)),
            )?;
        }
        if !task.tags.is_empty() {
            let names = task
                .tags
                .iter()
                .map(|id| tags.get(id).map(|name| escape(name)).ok_or(invalid()))
                .collect::<Result<Vec<_>, _>>()?;
            line(&mut out, &format!("CATEGORIES:{}", names.join(",")))?;
        }
        if task.done {
            line(&mut out, "X-RITMERA-DONE:TRUE")?;
        }
        line(&mut out, "END:VEVENT")?;
        count += 1;
    }
    line(&mut out, "END:VCALENDAR")?;
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => tr("File already exists", "Файл уже существует"),
            _ => tr(
                "Could not create the calendar file",
                "Не удалось создать файл календаря",
            ),
        })?;
    if file
        .write_all(out.as_bytes())
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(path);
        return Err(tr(
            "Could not write the calendar",
            "Не удалось записать календарь",
        )
        .into());
    }
    Ok(count)
}

fn texts(value: &str, list: bool) -> Result<Vec<String>, String> {
    let mut values = Vec::new();
    let mut text = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            ',' if list && text.is_empty() => return Err(invalid().into()),
            ',' if list => values.push(std::mem::take(&mut text)),
            '\\' => text.push(match chars.next() {
                Some('N' | 'n') => '\n',
                Some(c @ ('\\' | ',' | ';')) => c,
                _ => return Err(invalid().into()),
            }),
            _ => text.push(c),
        }
    }
    values.push(text);
    Ok(values)
}

fn datetime(value: &str, all_day: bool) -> Result<NaiveDateTime, String> {
    if all_day {
        let date = NaiveDate::parse_from_str(value, DATE).map_err(|_| invalid_time())?;
        if date.year() < 1 || date.format(DATE).to_string() != value {
            return Err(invalid_time().into());
        }
        return Ok(date.into());
    }
    if value.len() != 15 || !value.ends_with("00") {
        return Err(invalid_time().into());
    }
    let dt = NaiveDateTime::parse_from_str(value, FORMAT).map_err(|_| invalid_time())?;
    if dt.year() < 1 || dt.format(FORMAT).to_string() != value {
        return Err(invalid_time().into());
    }
    Ok(dt)
}

#[derive(Default)]
struct Event {
    uid: Option<String>,
    all_day: Option<bool>,
    start: Option<NaiveDateTime>,
    end: Option<NaiveDateTime>,
    title: Option<String>,
    description: Option<String>,
    done: Option<bool>,
    tags: Vec<String>,
}

fn once<T>(field: &mut Option<T>, value: T) -> Result<(), String> {
    if field.replace(value).is_some() {
        return Err(tr("Duplicate event field", "Повтор поля события").into());
    }
    Ok(())
}

impl Event {
    fn property(&mut self, key: &str, value: &str) -> Result<(), String> {
        let mut parts = key.split(';');
        let name = parts.next().unwrap();
        if matches!(
            name,
            "RRULE" | "EXRULE" | "RDATE" | "EXDATE" | "RECURRENCE-ID" | "DURATION"
        ) {
            return Err(tr(
                "Recurring events and DURATION are not supported",
                "Повторяющиеся события и DURATION не поддерживаются",
            )
            .into());
        }
        if matches!(name, "DTSTART" | "DTEND") {
            let all_day = match (parts.next(), parts.next()) {
                (Some("VALUE=DATE"), None) => true,
                (None | Some("VALUE=DATE-TIME"), None) => false,
                _ => return Err(invalid_time().into()),
            };
            if *self.all_day.get_or_insert(all_day) != all_day {
                return Err(invalid_time().into());
            }
            let field = if name == "DTSTART" {
                &mut self.start
            } else {
                &mut self.end
            };
            return once(field, datetime(value, all_day)?);
        }
        if matches!(name, "SUMMARY" | "DESCRIPTION" | "UID" | "CATEGORIES")
            && parts.any(|p| p != "VALUE=TEXT" && !p.starts_with("LANGUAGE="))
        {
            return Err(tr(
                "Unknown text field parameter",
                "Неизвестный параметр текстового поля",
            )
            .into());
        }
        let text = || texts(value, false).map(|parts| parts.concat());
        match name {
            "SUMMARY" => once(&mut self.title, text()?),
            "DESCRIPTION" => once(&mut self.description, text()?),
            "UID" => once(&mut self.uid, text()?),
            "CATEGORIES" => {
                self.tags.extend(texts(value, true)?);
                Ok(())
            }
            "X-RITMERA-DONE" => once(
                &mut self.done,
                match value.to_ascii_uppercase().as_str() {
                    "TRUE" => true,
                    "FALSE" => false,
                    _ => return Err(invalid().into()),
                },
            ),
            "STATUS" if value.eq_ignore_ascii_case("CANCELLED") => {
                Err(tr("Event cancelled", "Событие отменено").into())
            }
            _ => Ok(()),
        }
    }
}

struct Merge {
    data: Workspace,
    slots: BTreeMap<(i32, i32), Vec<usize>>,
    names: HashMap<String, u64>,
    uids: HashMap<String, usize>,
    claimed: HashSet<usize>,
    task_id: u64,
    tag_id: u64,
}

impl Merge {
    fn new(data: &Workspace) -> Self {
        let mut slots = BTreeMap::new();
        for (i, task) in data.items.iter().enumerate() {
            if let Some(day) = task.d {
                slots.entry((day, task.t)).or_insert_with(Vec::new).push(i);
            }
        }
        Self {
            data: data.clone(),
            slots,
            names: data
                .tags
                .iter()
                .map(|t| (t.name.trim().to_lowercase(), t.id))
                .collect(),
            uids: HashMap::new(),
            claimed: HashSet::new(),
            task_id: data.items.iter().map(|t| t.id).max().unwrap_or(0).max(18),
            tag_id: data.tags.iter().map(|t| t.id).max().unwrap_or(0),
        }
    }

    fn tag(&mut self, name: &str) -> Result<u64, String> {
        let name = name.trim();
        let key = name.to_lowercase();
        if let Some(&id) = self.names.get(&key) {
            return Ok(id);
        }
        if name.is_empty() || name.chars().count() > 26 {
            return Err(tr(
                "Tag names must contain 1 to 26 characters",
                "В названии тега должно быть от 1 до 26 символов",
            )
            .into());
        }
        self.tag_id = self.tag_id.checked_add(1).ok_or(invalid())?;
        self.data.tags.push(Tag {
            id: self.tag_id,
            name: name.into(),
            color: "#97beae".into(),
        });
        self.names.insert(key, self.tag_id);
        Ok(self.tag_id)
    }

    fn add(&mut self, event: Event) -> Result<(), String> {
        let start = event.start.ok_or(invalid_time())?;
        let end = match event.end {
            Some(end) => end,
            None if event.all_day == Some(true) => start
                .checked_add_days(chrono::Days::new(1))
                .filter(|end| end.year() <= 9999)
                .ok_or(invalid_time())?,
            None => return Err(invalid_time().into()),
        };
        let d = start.date().to_epoch_days();
        let t = (start.num_seconds_from_midnight() / 60) as i32;
        let l = i32::try_from((end - start).num_minutes()).map_err(|_| invalid_interval())?;
        let mut seen = HashSet::new();
        let mut tags = Vec::new();
        for name in event.tags {
            let id = self.tag(&name)?;
            if seen.insert(id) {
                tags.push(id);
            }
        }
        let mut task = Task {
            id: 0,
            d: Some(d),
            t,
            l,
            tags,
            n: event
                .title
                .filter(|s| !s.trim().is_empty())
                .ok_or(tr("Missing event title", "Нет названия события"))?,
            description: event.description.unwrap_or_default(),
            done: event.done.unwrap_or_default(),
        };
        if !super::model::fits(&[], &task) {
            return Err(invalid_interval().into());
        }
        // Схема 1 не хранит UID. Между импортами сверяем поля события,
        // внутри файла дополнительно проверяем согласованность UID.
        let mut matches = |old: &Task| {
            task.id = old.id;
            task == *old
        };
        if let Some(uid) = &event.uid {
            if uid.trim().is_empty() {
                return Err(invalid().into());
            }
            if let Some(&prior) = self.uids.get(uid) {
                return if matches(&self.data.items[prior]) {
                    Ok(())
                } else {
                    Err(tr("Conflicting event UID", "Конфликт UID события").into())
                };
            }
        }
        let slot = self.slots.entry((d, t)).or_default();
        let index = slot
            .iter()
            .copied()
            .find(|i| {
                (event.uid.is_none() || !self.claimed.contains(i)) && matches(&self.data.items[*i])
            })
            .unwrap_or(self.data.items.len());
        if let Some(uid) = event.uid {
            self.uids.insert(uid, index);
            // Keep every interval in slots for the subsequent conflict check.
            self.claimed.insert(index);
        }
        if index < self.data.items.len() {
            return Ok(());
        }
        self.task_id = self.task_id.checked_add(1).ok_or(invalid())?;
        task.id = self.task_id;
        slot.push(index);
        self.data.items.push(task);
        Ok(())
    }

    fn finish(self, original_len: usize, allow: bool) -> Result<Workspace, String> {
        if allow || original_len == self.data.items.len() {
            return Ok(self.data);
        }
        // Новые интервалы проверяем против всех предыдущих, старые — только
        // против новых. При вложенных событиях нужен самый поздний конец.
        let mut last_end = None;
        let mut new_end = None;
        for ((day, start), indices) in self.slots {
            for i in indices {
                let added = i >= original_len;
                let bound = if added { last_end } else { new_end };
                if bound > Some((day, start)) {
                    let date = NaiveDate::from_epoch_days(day).ok_or(invalid_time())?;
                    return Err(if russian() {
                        format!(
                            "Конфликт событий на {} {:02}:{:02}",
                            date.format("%d.%m.%Y"),
                            start / 60,
                            start % 60
                        )
                    } else {
                        format!(
                            "Events overlap on {} at {:02}:{:02}",
                            date.format("%Y-%m-%d"),
                            start / 60,
                            start % 60
                        )
                    });
                }
                let task = &self.data.items[i];
                let end = Some((task.end_day().ok_or(invalid_interval())?, task.end_minute()));
                last_end = last_end.max(end);
                if added {
                    new_end = new_end.max(end);
                }
            }
        }
        Ok(self.data)
    }
}

pub(super) fn import(data: &Workspace, path: &Path, allow: bool) -> Result<Workspace, String> {
    let file = File::open(path).map_err(|_| {
        tr(
            "Could not open the calendar",
            "Не удалось открыть календарь",
        )
    })?;
    let mut bytes = Vec::new();
    file.take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            tr(
                "Could not read the calendar",
                "Не удалось прочитать календарь",
            )
        })?;
    if bytes.len() > LIMIT {
        return Err(too_large().into());
    }
    // Разворачиваем до декодирования UTF-8 на случай разрыва внутри символа.
    let mut unfolded = Vec::with_capacity(bytes.len());
    for line in bytes.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if matches!(line.first(), Some(b' ' | b'\t')) {
            if unfolded.pop() != Some(b'\n') {
                return Err(invalid().into());
            }
            unfolded.extend_from_slice(&line[1..]);
        } else {
            unfolded.extend_from_slice(line);
        }
        unfolded.push(b'\n');
    }
    let input = std::str::from_utf8(&unfolded)
        .map_err(|_| tr("The calendar must use UTF-8", "Нужен календарь в UTF-8"))?;
    parse(data, input.trim_start_matches('\u{feff}'), allow)
}

fn parse(data: &Workspace, input: &str, allow: bool) -> Result<Workspace, String> {
    let mut lines = input.lines().filter(|s| !s.is_empty());
    if !lines
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
    {
        return Err(invalid().into());
    }
    let mut merge = Merge::new(data);
    let mut event = None;
    while let Some(line) = lines.next() {
        if line.chars().any(|c| c.is_control() && c != '\t') {
            return Err(invalid().into());
        }
        let (key, value) = line.split_once(':').ok_or(invalid())?;
        let key = key.to_ascii_uppercase();
        let name = key.split(';').next().unwrap();
        if matches!(name, "BEGIN" | "END") && name != key {
            return Err(invalid().into());
        }
        match name {
            "BEGIN" if event.is_none() && value.eq_ignore_ascii_case("VEVENT") => {
                event = Some(Event::default())
            }
            "END" if value.eq_ignore_ascii_case("VEVENT") => {
                merge.add(event.take().ok_or(invalid())?)?
            }
            "END"
                if event.is_none()
                    && value.eq_ignore_ascii_case("VCALENDAR")
                    && lines.next().is_none() =>
            {
                return merge.finish(data.items.len(), allow);
            }
            "BEGIN" | "END" => {
                return Err(tr(
                    "Expected a calendar with single events",
                    "Ожидался календарь с одиночными событиями",
                )
                .into());
            }
            "X-WR-TIMEZONE" | "TZID" => return Err(invalid_time().into()),
            "CALSCALE" if !value.eq_ignore_ascii_case("GREGORIAN") => return Err(invalid().into()),
            "DTSTART" | "DTEND" | "RRULE" if event.is_none() => return Err(invalid().into()),
            "VERSION" if value != "2.0" => return Err(invalid().into()),
            "METHOD" if !value.eq_ignore_ascii_case("PUBLISH") => {
                return Err(tr(
                    "Invitations are not supported",
                    "Приглашения не поддерживаются",
                )
                .into());
            }
            _ => {
                if let Some(event) = &mut event {
                    event.property(&key, value)?;
                }
            }
        }
    }
    Err(invalid().into())
}

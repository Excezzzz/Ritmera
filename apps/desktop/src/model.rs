//! Документ схемы 1 совместим с week/local.js и локальной базой Tauri.
use crate::tr;
use chrono::NaiveDate;
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const SCHEMA: u32 = 1;
const DAY: i32 = 24 * 60;
const STEP: i32 = 15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: u64,
    pub n: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Дни от 1970-01-01. В JSON отсутствие даты задаётся явно через null.
    #[serde(deserialize_with = "Option::deserialize")]
    pub d: Option<i32>,
    pub t: i32,
    pub l: i32,
    // React записывал поле только после изменения статуса.
    #[serde(default)]
    pub done: bool,
    pub tags: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tag {
    pub id: u64,
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub schema: u32,
    pub demo: bool,
    pub items: Vec<Task>,
    pub tags: Vec<Tag>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub days: std::collections::BTreeMap<i32, DayNote>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayNote {
    pub description: String,
    pub notes: String,
}

// Calendar coordinates are local civil minutes, independent of DST offsets.
fn absolute(day: i32, minute: i32) -> i64 {
    i64::from(day) * i64::from(DAY) + i64::from(minute)
}
impl Task {
    pub fn end_day(&self) -> Option<i32> {
        self.d?
            .checked_add(self.t.checked_add(self.l)?.div_euclid(DAY))
    }
    pub fn end_minute(&self) -> i32 {
        (i64::from(self.t) + i64::from(self.l)).rem_euclid(i64::from(DAY)) as i32
    }
    fn clipped(&self, day: i32) -> Option<(i32, i32)> {
        let start = absolute(self.d?, self.t) - absolute(day, 0);
        let end = (start + i64::from(self.l)).min(i64::from(DAY));
        let from = start.max(0);
        (from < end).then(|| (from as i32, (end - from) as i32))
    }
    pub fn overlaps_day(&self, day: i32) -> bool {
        self.clipped(day).is_some()
    }
    pub fn segment(&self, day: i32) -> Option<Self> {
        let (t, l) = self.clipped(day)?;
        Some(Self {
            d: Some(day),
            t,
            l,
            ..self.clone()
        })
    }
}
fn fits_at(items: &[Task], task: &Task, day: i32, t: i32) -> bool {
    let Some(end) = t.checked_add(task.l) else {
        return false;
    };
    if task.l <= 0
        || !(0..DAY).contains(&t)
        || NaiveDate::from_epoch_days(day).is_none()
        || day
            .checked_add(end / DAY)
            .and_then(NaiveDate::from_epoch_days)
            .is_none()
    {
        return false;
    }
    let start = absolute(day, t);
    let until = start + i64::from(task.l);
    !items.iter().any(|other| {
        other.id != task.id
            && other.d.is_some_and(|date| {
                let at = absolute(date, other.t);
                at < until && start < at + i64::from(other.l)
            })
    })
}
/// Проверяет интервал [t, t + l). При переносе прежнее место задачи свободно.
pub fn fits(items: &[Task], task: &Task) -> bool {
    match task.d {
        Some(day) => fits_at(items, task, day, task.t),
        None => task.l > 0 && task.t.checked_add(task.l).is_some(),
    }
}

/// Первое начало на четверти часа не раньше start, с учётом занятости всех затронутых дней.
pub fn free_start(items: &[Task], task: &Task, day: i32, start: i32) -> Option<i32> {
    let first = (start.clamp(0, DAY) + STEP - 1) / STEP * STEP;
    (first..DAY)
        .step_by(STEP as usize)
        .find(|&t| fits_at(items, task, day, t))
}

pub fn seed(today: i32) -> Workspace {
    // День 0 — четверг. Номера примеров сохраняем для удаления демоданных.
    let monday = today.saturating_sub((today.rem_euclid(7) + 3) % 7);
    let tags = [
        (tr("Work", "Работа"), "#97beae"),
        (tr("Meetings", "Встречи"), "#97abc8"),
        (tr("Personal", "Личное"), "#cfa780"),
        (tr("Rest", "Отдых"), "#b7a6bf"),
    ]
    .into_iter()
    .enumerate()
    .map(|(id, (name, color))| Tag {
        id: id as u64,
        name: name.into(),
        color: color.into(),
    })
    .collect();
    let items = [
        (Some(0), 540, 105, tr("Website layout", "Макет сайта"), 0),
        (Some(0), 810, 45, tr("Call", "Созвон"), 1),
        (Some(0), 990, 60, tr("Email", "Почта"), 0),
        (Some(1), 600, 60, tr("Stand-up", "Планёрка"), 1),
        (Some(1), 735, 120, tr("Presentation", "Презентация"), 0),
        (Some(1), 1020, 75, tr("Swimming", "Бассейн"), 3),
        (Some(2), 570, 60, tr("Breakfast", "Завтрак"), 2),
        (Some(2), 660, 90, tr("Interview", "Интервью"), 1),
        (Some(2), 885, 105, tr("Prototype", "Прототип"), 0),
        (Some(3), 570, 120, tr("Design", "Дизайн"), 0),
        (Some(3), 840, 60, tr("Lunch", "Обед"), 2),
        (Some(3), 960, 60, tr("Demo", "Демо"), 1),
        (Some(4), 660, 60, tr("Weekly review", "Итоги недели"), 1),
        (Some(4), 840, 120, tr("Edits", "Правки"), 0),
        (Some(5), 630, 90, tr("Tennis", "Теннис"), 3),
        (Some(6), 900, 120, tr("Exhibition", "Выставка"), 2),
        (None, 0, 45, tr("Check the estimate", "Сверить смету"), 0),
        (None, 0, 30, tr("Buy tickets", "Купить билеты"), 2),
        (None, 0, 90, tr("Sort photos", "Разобрать фото"), 3),
    ]
    .into_iter()
    .enumerate()
    .map(|(id, (offset, t, l, n, tag))| Task {
        id: id as u64,
        n: n.into(),
        description: String::new(),
        d: offset.map(|days| monday.saturating_add(days)),
        t,
        l,
        done: false,
        tags: vec![tag],
    })
    .collect();
    Workspace {
        schema: SCHEMA,
        days: Default::default(),
        demo: true,
        items,
        tags,
    }
}

fn validate(data: &Workspace) -> Result<(), &'static str> {
    if data.schema != SCHEMA {
        return Err("schema");
    }
    if data
        .days
        .keys()
        .any(|d| NaiveDate::from_epoch_days(*d).is_none())
    {
        return Err("schema");
    }
    let mut tag_ids = HashSet::new();
    for tag in &data.tags {
        if !tag_ids.insert(tag.id)
            || tag.name.trim().is_empty()
            || !tag
                .color
                .strip_prefix('#')
                .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("schema");
        }
    }

    let mut task_ids = HashSet::new();
    let mut assigned = HashSet::new();

    for task in &data.items {
        assigned.clear();
        if !task_ids.insert(task.id)
            || task.n.trim().is_empty()
            || !(0..DAY).contains(&task.t)
            || !fits(&[], task)
            || task
                .tags
                .iter()
                .any(|id| !tag_ids.contains(id) || !assigned.insert(*id))
        {
            return Err("schema");
        }
        if task
            .d
            .is_some_and(|d| NaiveDate::from_epoch_days(d).is_none())
        {
            return Err("schema");
        }
    }
    Ok(())
}

pub(super) fn connect(
    root: &Path,
    initialize: bool,
) -> Result<Connection, Box<dyn std::error::Error>> {
    let key = root.join("local.key");
    let db = root.join("ritmera.db");
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if initialize {
        let mut dir = fs::DirBuilder::new();
        dir.recursive(true);
        #[cfg(unix)]
        dir.mode(0o700);
        dir.create(root)?;
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
        if !db.try_exists()? && !key.try_exists()? {
            let mut bytes = [0; 32];
            getrandom::fill(&mut bytes).map_err(|_| "random")?;
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            options.mode(0o600);
            let mut file = options.open(&key)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
        }
    }

    let meta = fs::symlink_metadata(&key)?;
    if !meta.is_file() || meta.len() != 32 {
        return Err("key".into());
    }
    let mut bytes = [0; 32];
    fs::File::open(key)?.read_exact(&mut bytes)?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let conn = Connection::open_with_flags(db, flags)?;
    conn.pragma_update(None, "key", format!("x'{hex}'"))?;
    let _: String = conn.query_row("PRAGMA cipher_version", [], |row| row.get(0))?;
    conn.busy_timeout(Duration::from_secs(3))?;
    Ok(conn)
}

pub(super) fn read_row(conn: &Connection) -> Result<(i64, String), &'static str> {
    conn.query_row(
        "SELECT revision, body FROM workspace WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|_| "storage")
}

pub(super) fn decode(revision: i64, body: &str) -> Result<Option<Workspace>, &'static str> {
    if revision < 0 {
        return Err("schema");
    }
    // Только исходная запись Tauri означает первый запуск.
    if revision == 0 && body.trim() == "null" {
        return Ok(None);
    }
    let data: Workspace = serde_json::from_str(body).map_err(|_| "schema")?;
    validate(&data)?;
    Ok(Some(data))
}

/// Возвращает ревизию и документ. Демоданные попадают на диск при первом сохранении.
pub fn load(root: &Path, today: i32) -> Result<(i64, Workspace), String> {
    let conn = connect(root, true).map_err(|_| "storage")?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS workspace(
             id INTEGER PRIMARY KEY CHECK(id=1),
             revision INTEGER NOT NULL,
             body TEXT NOT NULL
         );
         INSERT OR IGNORE INTO workspace(id, revision, body) VALUES(1, 0, 'null');",
    )
    .map_err(|_| "storage")?;
    let (revision, body) = read_row(&conn)?;
    let data = match decode(revision, &body)? {
        Some(data) => data,
        None => {
            NaiveDate::from_epoch_days(today).ok_or("schema")?;
            seed(today)
        }
    };
    Ok((revision, data))
}

pub(super) fn check(root: &Path) -> Result<i64, String> {
    let conn = connect(root, false).map_err(|_| "storage")?;
    conn.execute_batch("PRAGMA query_only=ON; BEGIN;")
        .map_err(|_| "storage")?;
    let status: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|_| "storage")?;
    if status != "ok" {
        return Err("storage".into());
    }
    let (revision, body) = read_row(&conn)?;
    decode(revision, &body)?;
    Ok(revision)
}

pub(super) fn store_on(conn: &Connection, revision: i64, data: &Workspace) -> Result<(), String> {
    validate(data)?;
    let body = serde_json::to_string(data).map_err(|_| "schema")?;
    let (current, previous) = read_row(conn)?;
    if current != revision {
        return Err("conflict".into());
    }
    // Проверяем формат до захвата блокировки записи. UPDATE сверяет и ревизию,
    // и сам проверенный документ в одной транзакции.
    decode(current, &previous)?;
    let next = revision.checked_add(1).ok_or("storage")?;
    match conn.execute(
        "UPDATE workspace SET revision=?1, body=?2 WHERE id=1 AND revision=?3 AND body=?4",
        params![next, body, revision, previous],
    ) {
        Ok(1) => Ok(()),
        Ok(_) => Err("conflict".into()),
        Err(_) => Err("storage".into()),
    }
}

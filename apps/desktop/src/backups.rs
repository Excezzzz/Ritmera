//! Локальные снимки документа. Для чтения нужен исходный local.key профиля.
use super::model::{self, Workspace};
use chrono::{DateTime, Local, NaiveDateTime, Timelike, Utc};
use std::{
    fs::{self, File},
    io,
    path::Path,
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
const KEEP: usize = 7;

fn storage(_: io::Error) -> String {
    "storage".into()
}

fn directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    let mut builder = fs::DirBuilder::new();
    #[cfg(windows)]
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    match builder.create(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.symlink_metadata()?.is_dir() => {
            Ok(())
        }
        result => result,
    }
}

// Блокировка только каталога копий, включая проверку срока и ротацию.
fn lock(root: &Path) -> io::Result<File> {
    let dir = root.join("backups");
    directory(&dir)?;
    #[cfg(unix)]
    let handle = File::open(dir)?;
    #[cfg(windows)]
    let handle = File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(root.join("backups.lock"))?;
    handle.lock()?;
    // После аварийного завершения убираем и временную ссылку на ключ,
    // даже если очередной снимок ещё не нужен.
    let work = root.join(WORK);
    if work.try_exists()? {
        if !work.symlink_metadata()?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        cleanup(&work)?;
    }
    Ok(handle)
}

fn name(stamp: i64) -> String {
    format!("ritmera-{stamp}.db")
}

fn snapshots(root: &Path) -> io::Result<Vec<i64>> {
    let dir = root.join("backups");
    if !dir.symlink_metadata()?.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut stamps = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file = entry.file_name();
        let Some(stamp) = file
            .to_str()
            .and_then(|s| s.strip_prefix("ritmera-"))
            .and_then(|s| s.strip_suffix(".db"))
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        if stamp > 0 && file.to_str() == Some(&name(stamp)) && entry.file_type()?.is_file() {
            stamps.push(stamp);
        }
    }
    stamps.sort_unstable_by(|a, b| b.cmp(a));
    Ok(stamps)
}

fn local(stamp: i64) -> NaiveDateTime {
    DateTime::<Utc>::from_timestamp_nanos(stamp)
        .with_timezone(&Local)
        .naive_local()
}

pub(super) fn list(root: &Path) -> Vec<(i64, String)> {
    snapshots(root)
        .unwrap_or_default()
        .into_iter()
        .take(KEEP)
        .map(|id| (id, local(id).format("%d.%m.%Y   %H:%M:%S").to_string()))
        .collect()
}

fn due(now: NaiveDateTime, last: Option<NaiveDateTime>, interval: u32, hour: u32) -> bool {
    let Some(last) = last else {
        return now.hour() >= hour;
    };
    let days = (now.date() - last.date()).num_days();
    days > i64::from(interval) || (days == i64::from(interval) && now.hour() >= hour)
}

const WORK: &str = ".ritmera-backup-work";

fn cleanup(dir: &Path) -> io::Result<()> {
    for file in [
        "local.key",
        "ritmera.db",
        "ritmera.db-wal",
        "ritmera.db-shm",
        "ritmera.db-journal",
    ] {
        match fs::remove_file(dir.join(file)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            result => result?,
        }
    }
    fs::remove_dir(dir)
}

// model::connect ожидает оба файла в одном каталоге. Временная жёсткая
// ссылка указывает на тот же inode ключа и никогда не попадает в backups.
fn staged<T>(root: &Path, work: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let dir = root.join(WORK);
    directory(&dir).map_err(storage)?;
    let result = fs::hard_link(root.join("local.key"), dir.join("local.key"))
        .map_err(storage)
        .and_then(|_| work(&dir));
    cleanup(&dir).map_err(storage)?;
    result
}

pub(super) fn run(root: &Path, interval: u32, hour: u32, force: bool) -> Result<bool, String> {
    if !force {
        if interval == 0 {
            return Ok(false);
        }
        if !matches!(interval, 1 | 7) || hour >= 24 {
            return Err("schedule".into());
        }
    }
    let handle = lock(root).map_err(storage)?;
    let old = snapshots(root).map_err(storage)?;
    let now = Local::now();
    if !force
        && !due(
            now.naive_local(),
            old.first().copied().map(local),
            interval,
            hour,
        )
    {
        return Ok(false);
    }

    model::check(root)?;
    let today = now.date_naive().to_epoch_days();
    let (_, data) = model::load(root, today)?;
    let dir = root.join("backups");
    let mut stamp = now.timestamp_nanos_opt().ok_or("storage")?;
    if let Some(&last) = old.first() {
        stamp = stamp.max(last.checked_add(1).ok_or("storage")?);
    }
    staged(root, |tmp| {
        let db = tmp.join("ritmera.db");
        let mut options = File::options();
        #[cfg(unix)]
        options.mode(0o600);
        options
            .write(true)
            .create_new(true)
            .open(&db)
            .map_err(storage)?;
        let (revision, _) = model::load(tmp, today)?;
        let conn = model::connect(tmp, false).map_err(|_| "storage")?;
        model::store_on(&conn, revision, &data)?;
        // Закрываем WAL до публикации единственного файла.
        conn.execute_batch("PRAGMA journal_mode=DELETE;")
            .map_err(|_| "storage")?;
        drop(conn);
        model::check(tmp)?;
        File::options()
            .write(true)
            .open(&db)
            .and_then(|f| f.sync_all())
            .map_err(storage)?;
        fs::hard_link(db, dir.join(name(stamp))).map_err(storage)?;
        handle.sync_all().map_err(storage)
    })?;
    for &stamp in old.iter().skip(KEEP - 1) {
        fs::remove_file(dir.join(name(stamp))).map_err(storage)?;
    }
    handle.sync_all().map_err(storage)?;
    Ok(true)
}

pub(super) fn restore(root: &Path, stamp: i64) -> Result<Workspace, String> {
    let _guard = lock(root).map_err(storage)?;
    let stamps = snapshots(root).map_err(storage)?;
    if !stamps.contains(&stamp) {
        return Err("no_backup".into());
    }
    staged(root, |tmp| {
        // load включает WAL и инициализацию, поэтому работаем на отдельном файле.
        fs::copy(
            root.join("backups").join(name(stamp)),
            tmp.join("ritmera.db"),
        )
        .map_err(storage)?;
        if model::check(tmp)? != 1 {
            return Err("schema".into());
        }
        model::load(tmp, local(stamp).date().to_epoch_days()).map(|(_, data)| data)
    })
}

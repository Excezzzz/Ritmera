//! Desktop session integration. The worker reads only committed revisions.
use super::*;
use std::{fs, io, path::Path, process::Command};
#[cfg(target_os = "linux")]
use zbus::{
    blocking::{Proxy, connection::Builder},
    zvariant::Value,
};
pub(super) fn read_prefs(root: &Path) -> Prefs {
    let mut prefs: Prefs = fs::read(root.join("desktop.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    prefs.normalize();
    prefs
}
fn lock_file(path: PathBuf) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

pub(super) fn instance(root: &Path) -> io::Result<Option<fs::File>> {
    let file = lock_file(root.join("window.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => {
            fs::write(root.join("activate"), [])?;
            Ok(None)
        }
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}
pub(super) fn needed(p: &Prefs) -> bool {
    p.reminders || p.tray || p.backup_interval != 0
}
#[cfg(target_os = "linux")]
pub(super) fn service(action: &str) -> bool {
    if !installed() {
        return false;
    }
    Command::new("systemctl")
        .args(["--user", action, "ritmera-background.service"])
        .status()
        .is_ok_and(|s| s.success())
}
#[cfg(target_os = "linux")]
fn installed() -> bool {
    packaged()
        || std::env::home_dir().is_some_and(|home| {
            std::env::current_exe().ok().as_ref() == Some(&home.join(".local/bin/ritmera"))
        })
}
#[cfg(target_os = "linux")]
fn packaged() -> bool {
    std::env::current_exe().as_deref().ok() == Some(Path::new("/usr/bin/ritmera"))
}
#[cfg(target_os = "linux")]
pub(super) fn autostart(enable: bool) -> io::Result<()> {
    // The package owns the XDG entry. --login checks this user's saved preference.
    if packaged() {
        return Ok(());
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".config")))
        .ok_or(io::ErrorKind::NotFound)?;
    let dir = config.join("autostart");
    let file = dir.join("dev.maltronic.ritmera.desktop");
    if !enable {
        return remove_startup_file(&file);
    }
    let exe = std::env::current_exe()?;
    let path = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    if path.contains(['"', '\n', '\r', '`', '$', '\\', '%']) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    fs::create_dir_all(&dir)?;
    let tmp = file.with_extension("tmp");
    fs::write(
        &tmp,
        format!(
            "[Desktop Entry]\nType=Application\nName=Ritmera\nExec=\"{path}\" --login\nIcon=dev.maltronic.ritmera\nTerminal=false\n"
        ),
    )?;
    fs::rename(tmp, file)
}
#[cfg(target_os = "linux")]
pub(super) fn notify(title: &str, body: &str) -> bool {
    let send = || -> zbus::Result<()> {
        let bus = Builder::session()?
            .method_timeout(Duration::from_secs(4))
            .build()?;
        let name = "org.freedesktop.Notifications";
        let p = Proxy::new(&bus, name, "/org/freedesktop/Notifications", name)?;
        let actions: Vec<&str> = vec![];
        let hints = std::collections::HashMap::from([(
            "desktop-entry",
            Value::from("dev.maltronic.ritmera"),
        )]);
        let _: u32 = p.call(
            "Notify",
            &(
                "Ritmera",
                0u32,
                "dev.maltronic.ritmera",
                title,
                body,
                actions,
                hints,
                -1i32,
            ),
        )?;
        Ok(())
    };
    send().is_ok()
}
#[cfg(not(target_os = "linux"))]
pub(super) fn service(action: &str) -> bool {
    use std::process::Stdio;
    // The worker observes disabled settings itself. A new process competes
    // for background.lock, so repeated requests cannot deliver twice.
    if action == "stop" {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Ok(mut child) = Command::new(exe)
        .arg("--background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

#[cfg(windows)]
pub(super) fn autostart(enable: bool) -> io::Result<()> {
    let run = windows_registry::CURRENT_USER
        .create(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(io::Error::other)?;
    if enable {
        let exe = std::env::current_exe()?;
        let path = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let command = format!("\"{path}\" --login");
        if command.encode_utf16().count() > 260 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        run.set_string("Ritmera", command).map_err(io::Error::other)
    } else {
        match run.remove_value("Ritmera") {
            Err(e) if e.code().0 as u32 == 0x80070002 => Ok(()), // ERROR_FILE_NOT_FOUND
            result => result.map_err(io::Error::other),
        }
    }
}

#[cfg(windows)]
pub(super) fn notify(title: &str, body: &str) -> bool {
    windows_registry::CURRENT_USER
        .create(r"Software\Classes\AppUserModelId\dev.maltronic.ritmera")
        .and_then(|key| key.set_string("DisplayName", "Ritmera"))
        .is_ok()
        && tauri_winrt_notification::Toast::new("dev.maltronic.ritmera")
            .title(title)
            .text1(body)
            .show()
            .is_ok()
}

#[cfg(target_os = "macos")]
pub(super) fn autostart(enable: bool) -> io::Result<()> {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    // The bundle targets macOS 13+. The retained service stays alive for all calls.
    unsafe {
        let service = SMAppService::mainAppService();
        match (enable, service.status()) {
            (true, SMAppServiceStatus::Enabled) | (false, SMAppServiceStatus::NotRegistered) => {
                Ok(())
            }
            (true, _) => service.registerAndReturnError(),
            (false, _) => service.unregisterAndReturnError(),
        }
        .map_err(|_| io::Error::other("Could not change the login item"))?;
        if enable && service.status() != SMAppServiceStatus::Enabled {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn notify(title: &str, body: &str) -> bool {
    use std::process::Stdio;
    // Keep event data out of both the script source and the process list.
    let Ok(mut child) = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", r#"
            ObjC.import('Foundation')
            const input = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile
            const data = JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(input, $.NSUTF8StringEncoding)))
            const app = Application.currentApplication()
            app.includeStandardAdditions = true
            app.displayNotification(data[1], {withTitle: data[0]})
        "#])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    // Bound the pipe write and wait so a stalled notification cannot
    // indefinitely delay the next scheduled backup.
    let title: String = title.chars().take(256).collect();
    if let Some(input) = child.stdin.take()
        && serde_json::to_writer(input, &[title.as_str(), body]).is_ok()
    {
        for _ in 0..100 {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

#[cfg(target_os = "linux")]
fn remove_startup_file(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn due(t: &Task, day: i32, minute: i32, lead: u32) -> bool {
    let Some(date) = t.d else { return false };
    let remaining = (i64::from(date) - i64::from(day)) * 1440 + i64::from(t.t - minute);
    !t.done && remaining >= 0 && remaining <= i64::from(lead)
}
pub(super) const CREATE_DELIVERED: &str = "CREATE TABLE IF NOT EXISTS delivered(task TEXT,day INTEGER,start INTEGER,PRIMARY KEY(task,day,start))";
// A deleted event's numeric ID may be reused. Forget it atomically with the edit.
pub(super) fn prune_receipts(tx: &rusqlite::Transaction, data: &Workspace) -> rusqlite::Result<()> {
    let mut statement = tx.prepare("SELECT task,day,start FROM delivered")?;
    let receipts = statement
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i32>(1)?,
                r.get::<_, i32>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if receipts.is_empty() {
        return Ok(());
    }
    let current = data
        .items
        .iter()
        .filter_map(|t| Some((t.id, t.d?, t.t)))
        .collect::<std::collections::HashSet<_>>();
    for (id, day, start) in receipts {
        if !id
            .parse()
            .is_ok_and(|key| current.contains(&(key, day, start)))
        {
            tx.execute(
                "DELETE FROM delivered WHERE task=?1 AND day=?2 AND start=?3",
                rusqlite::params![id, day, start],
            )?;
        }
    }
    Ok(())
}
fn deliver(conn: &rusqlite::Connection, p: &Prefs) -> Result<(), String> {
    let now = Local::now();
    let day = now.date_naive().to_epoch_days();
    let minute = (now.hour() * 60 + now.minute()) as i32;
    let (rev, body) = model::read_row(conn)?;
    let Some(data) = model::decode(rev, &body)? else {
        return Ok(());
    };
    for task in data
        .items
        .iter()
        .filter(|t| (!data.demo || t.id >= 19) && due(t, day, minute, p.lead))
    {
        let key = rusqlite::params![task.id.to_string(), task.d, task.t];
        if conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM delivered WHERE task=?1 AND day=?2 AND start=?3)",
                key,
                |row| row.get::<_, bool>(0),
            )
            .map_err(|_| "storage")?
        {
            continue;
        }
        let body = range_text(task);
        if notify(&task.n, &body) {
            conn.execute("INSERT OR IGNORE INTO delivered VALUES(?1,?2,?3)", key)
                .map_err(|_| "storage")?;
        }
    }
    Ok(())
}
pub(super) fn background(root: &Path) {
    let Ok(lock) = lock_file(root.join("background.lock")) else {
        return;
    };
    loop {
        if lock.try_lock().is_err() {
            return;
        }
        run_worker(root);
        // A concurrent enable may have launched a worker just before unlock.
        if lock.unlock().is_err() || !needed(&read_prefs(root)) {
            return;
        }
    }
}

fn run_worker(root: &Path) {
    let mut p = read_prefs(root);
    if !needed(&p) {
        return;
    }
    #[cfg(target_os = "linux")]
    if p.tray {
        crate::tray::start()
    }
    let Ok(conn) = model::connect(root, false) else {
        std::process::exit(1)
    };
    if conn.execute_batch(CREATE_DELIVERED).is_err() {
        std::process::exit(1)
    }
    #[cfg(unix)]
    let executable = std::env::current_exe().ok().and_then(|path| {
        let metadata = fs::metadata(&path).ok()?;
        Some((path, metadata))
    });
    let mut last = None;
    let mut schedule = None;
    let mut version = None;
    let mut lead = None;
    loop {
        // Stop an orphaned worker on uninstall. Let systemd restart a replaced binary.
        #[cfg(unix)]
        if let Some((path, original)) = &executable {
            use std::os::unix::fs::MetadataExt;
            match fs::metadata(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => std::process::exit(0),
                Ok(now) if (now.dev(), now.ino()) != (original.dev(), original.ino()) => {
                    std::process::exit(1)
                }
                _ => {}
            }
        }
        let at = Local::now();
        let tick = at.timestamp() / 60;
        let current = if p.reminders {
            conn.pragma_query_value(None, "data_version", |row| row.get::<_, i64>(0))
                .ok()
        } else {
            None
        };
        if last != Some(tick) || current != version || lead != Some(p.lead) {
            lead = Some(p.lead);
            version = current;
            if p.reminders {
                let _ = conn.execute(
                    "DELETE FROM delivered WHERE day<?1",
                    [at.date_naive().to_epoch_days() - 1],
                );
                let _ = deliver(&conn, &p);
            }
        }
        let next = (p.backup_interval, p.backup_hour);
        if p.backup_interval != 0 && (last != Some(tick) || schedule != Some(next)) {
            let _ = backups::run(root, p.backup_interval, p.backup_hour, false);
        }
        schedule = Some(next);
        last = Some(tick);
        let remaining = (60 - Local::now().second()) as u64;
        std::thread::sleep(Duration::from_secs(remaining.min(3)));
        p = read_prefs(root);
        RUSSIAN.store(p.russian, Ordering::Relaxed);
        if !needed(&p) {
            break;
        }
    }
}

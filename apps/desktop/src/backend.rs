//! Single owner of the local write connection. A command is acknowledged only
//! after SQLCipher has committed or rejected the requested revision.
use super::model::{self, Workspace};
use std::{
    path::Path,
    sync::mpsc::{self, SyncSender},
    thread,
};

type Result<T> = std::result::Result<T, String>;
enum Command {
    Save(Write),
    Draft(Option<String>, i64, SyncSender<Result<()>>),
}
struct Write {
    expected: i64,
    data: Workspace,
    reply: SyncSender<(Workspace, Result<()>)>,
}
pub struct Backend {
    pub recovery: Option<(i64, String)>,
    requests: Option<SyncSender<Command>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Backend {
    fn drop(&mut self) {
        self.requests.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Backend {
    pub fn open(root: &Path) -> Result<Self> {
        let conn = model::connect(root, false).map_err(|_| "storage")?;
        conn.execute_batch(
            "PRAGMA busy_timeout=150; PRAGMA wal_autocheckpoint=512; PRAGMA synchronous=FULL;",
        )
        .map_err(|_| "storage")?;
        conn.execute_batch(super::system::CREATE_DELIVERED)
            .map_err(|_| "storage")?;
        let pid = std::process::id();
        conn.execute_batch("CREATE TABLE IF NOT EXISTS recovery(pid INTEGER PRIMARY KEY,revision INTEGER NOT NULL,body TEXT NOT NULL)").map_err(|_|"storage")?;
        let recovery = claim(&conn, pid).map_err(|_| "storage")?;
        let (tx, rx) = mpsc::sync_channel::<Command>(4);
        let worker = thread::Builder::new()
            .name("ritmera-db".into())
            .spawn(move || {
                for cmd in rx {
                    let cmd = match cmd {
                        Command::Draft(body, rev, reply) => {
                            let result = if let Some(body) = body {
                                conn.execute(
                                    "INSERT OR REPLACE INTO recovery VALUES(?1,?2,?3)",
                                    rusqlite::params![pid, rev, body],
                                )
                            } else {
                                conn.execute("DELETE FROM recovery WHERE pid=?1", [pid])
                            };
                            let _ = reply.send(result.map(|_| ()).map_err(|_| "storage".into()));
                            continue;
                        }
                        Command::Save(c) => c,
                    };
                    let result = (|| {
                        let tx = conn.unchecked_transaction().map_err(|_| "storage")?;
                        model::store_on(&tx, cmd.expected, &cmd.data)?;
                        super::system::prune_receipts(&tx, &cmd.data).map_err(|_| "storage")?;
                        tx.execute("DELETE FROM recovery WHERE pid=?1", [pid])
                            .map_err(|_| "storage")?;
                        tx.commit().map_err(|_| "storage".to_string())
                    })();
                    let _ = cmd.reply.send((cmd.data, result));
                }
                let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE)");
            })
            .map_err(|_| "storage")?;
        Ok(Self {
            recovery,
            requests: Some(tx),
            worker: Some(worker),
        })
    }

    pub fn save(&self, expected: i64, data: Workspace) -> Result<Workspace> {
        let (reply, rx) = mpsc::sync_channel(1);
        self.requests
            .as_ref()
            .ok_or("storage")?
            .try_send(Command::Save(Write {
                expected,
                data,
                reply,
            }))
            .map_err(|_| "storage")?;
        let (data, result) = rx.recv().map_err(|_| "storage")?;
        result.map(|_| data)
    }
}

impl Backend {
    pub fn checkpoint(&self, revision: i64, body: Option<String>) -> Result<()> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.requests
            .as_ref()
            .ok_or("storage")?
            .try_send(Command::Draft(body, revision, tx))
            .map_err(|_| "storage")?;
        rx.recv().map_err(|_| "storage")?
    }
}
fn claim(conn: &rusqlite::Connection, pid: u32) -> rusqlite::Result<Option<(i64, String)>> {
    let tx = conn.unchecked_transaction()?;
    let ids = tx
        .prepare("SELECT pid FROM recovery ORDER BY pid=?1 DESC,revision DESC")?
        .query_map([pid], |r| r.get::<_, u32>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let Some(id) = ids
        .into_iter()
        .find(|&id| id == pid || matches!(std::fs::exists(format!("/proc/{id}")), Ok(false)))
    else {
        return Ok(None);
    };
    let state = tx.query_row(
        "UPDATE recovery SET pid=?1 WHERE pid=?2 RETURNING revision,body",
        [pid, id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    tx.commit()?;
    Ok(Some(state))
}

use super::*;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};

const API: &str = "https://api.github.com/repos/Excezzzz/Ritmera/releases/latest";
const DOWNLOAD: &str = "https://github.com/Excezzzz/Ritmera/releases/latest";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Deserialize, Serialize)]
struct Release {
    tag_name: String,
}

impl Release {
    fn version(&self) -> Option<Version> {
        let tag = self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name);
        let version = Version::parse(tag).ok()?;
        version.pre.is_empty().then_some(version)
    }
}

#[derive(Deserialize, Serialize)]
struct Cache {
    checked_at: i64,
    release: Release,
}

impl Cache {
    fn fresh_version(&self, now: i64) -> Option<Version> {
        if (0..86400).contains(&now.checked_sub(self.checked_at)?) {
            self.release.version()
        } else {
            None
        }
    }
}

fn fetch() -> Option<Release> {
    let response = reqwest::blocking::Client::builder()
        .user_agent("Ritmera")
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?
        .get(API)
        .send()
        .ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    serde_json::from_reader(response.take(1024 * 1024)).ok()
}

fn latest(path: &Path, manual: bool, request: impl FnOnce() -> Option<Release>) -> Option<Version> {
    let now = chrono::Utc::now().timestamp();
    if !manual
        && let Ok(bytes) = fs::read(path)
        && let Ok(cache) = serde_json::from_slice::<Cache>(&bytes)
        && let Some(version) = cache.fresh_version(now)
    {
        return Some(version);
    }
    let release = request()?;
    let version = release.version()?;
    let cache = Cache {
        checked_at: now,
        release,
    };
    if let Ok(bytes) = serde_json::to_vec(&cache) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
    Some(version)
}

#[derive(PartialEq)]
pub(super) enum Status {
    Idle,
    Checking,
    Failed,
    Current,
    Available(Version),
}

impl Status {
    fn from_latest(latest: Option<Version>) -> Self {
        let Some(version) = latest else {
            return Self::Failed;
        };
        let current = Version::parse(CURRENT).expect("Cargo package version");
        if version.cmp_precedence(&current).is_gt() {
            Self::Available(version)
        } else {
            Self::Current
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Idle => String::new(),
            Self::Checking => tr("Checking for updates…", "Проверяем обновления…").into(),
            Self::Failed => tr(
                "Could not check for updates",
                "Не удалось проверить обновления",
            )
            .into(),
            Self::Current => tr("Ritmera is up to date", "Установлена актуальная версия").into(),
            Self::Available(v) => format!("{} {v}", tr("Update available", "Доступно обновление")),
        }
    }
}

impl Planner {
    pub(super) fn check_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.updates == Status::Checking {
            return;
        }
        self.updates = Status::Checking;
        if manual {
            cx.notify();
        }
        let path = self.root.join("updates.json");
        let job = cx
            .background_executor()
            .spawn(async move { Status::from_latest(latest(&path, manual, fetch)) });
        cx.spawn(async move |this, cx| {
            let status = job.await;
            let _ = this.update(cx, |s, cx| {
                s.updates = status;
                if !manual && matches!(s.updates, Status::Available(_)) && s.message.is_none() {
                    s.notice(s.updates.label(), cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn update_settings(&self, cx: &Context<Self>) -> Div {
        col()
            .mt(ui(6.))
            .gap(ui(8.))
            .child(theme::section(tr("Updates", "Обновления")))
            .child(format!("Ritmera {CURRENT} · {}", self.updates.label()))
            .child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .when(self.updates != Status::Checking, |r| {
                        r.child(
                            outline(button(
                                "check-updates",
                                tr("Check for updates", "Проверить обновления"),
                                false,
                            ))
                            .on_click(cx.listener(|s, _, _, cx| s.check_updates(true, cx))),
                        )
                    })
                    .when(matches!(self.updates, Status::Available(_)), |r| {
                        r.child(
                            button("download-update", tr("Download", "Скачать"), true)
                                .on_click(|_, _, cx| cx.open_url(DOWNLOAD)),
                        )
                    }),
            )
    }
}

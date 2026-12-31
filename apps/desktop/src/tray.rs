//! StatusNotifierItem фонового процесса. Время жизни совпадает с --background.
#![cfg(target_os = "linux")]

use std::{
    collections::HashMap,
    env,
    process::{self, Command},
    sync::{Mutex, Once},
    thread,
    time::{Duration, Instant},
};
use zbus::{
    blocking::{Proxy, connection::Builder},
    object_server::ResponseDispatchNotifier,
    zvariant::{ObjectPath, OwnedValue, Value},
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const APP: &str = "dev.maltronic.ritmera";
const OPEN: i32 = 1;
const QUIT: i32 = 2;
static TOKEN: Mutex<Option<(Instant, String)>> = Mutex::new(None);

pub(super) fn start() {
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = thread::Builder::new()
            .name("ritmera-tray".into())
            .spawn(|| {
                loop {
                    let _ = serve();
                    thread::sleep(Duration::from_secs(5));
                }
            });
    });
}

fn serve() -> zbus::Result<()> {
    let name = format!("org.kde.StatusNotifierItem-{}-1", process::id());
    let bus = Builder::session()?
        .method_timeout(Duration::from_secs(5))
        .serve_at("/StatusNotifierItem", Item)?
        .serve_at("/Menu", Menu)?
        .name(name.as_str())?
        .build()?;
    let watcher = Proxy::new(&bus, WATCHER, "/StatusNotifierWatcher", WATCHER)?;
    // В Niri панель может запуститься позже приложения или перезапуститься.
    let changes = watcher.receive_owner_changed()?;
    let register = || {
        let _: zbus::Result<()> = watcher.call("RegisterStatusNotifierItem", &(name.as_str(),));
    };
    register();
    for _ in changes.flatten() {
        register();
    }
    Ok(())
}

fn open() {
    let Some(home) = env::home_dir() else { return };
    // Отдельная служба оставляет окно открытым при рестарте --background.
    let mut command = Command::new("systemd-run");
    command
        .args(["--user", "--collect", "--quiet"])
        .env_remove("XDG_ACTIVATION_TOKEN");
    if let Some((time, token)) = TOKEN.lock().unwrap().take()
        && time.elapsed() < Duration::from_secs(5)
        && !token.is_empty()
    {
        // systemd-run берёт значение из окружения, токен не виден в argv.
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .arg("--setenv=XDG_ACTIVATION_TOKEN");
    }
    command.arg("--").arg(home.join(".local/bin/ritmera"));
    let _ = thread::Builder::new()
        .name("ritmera-open".into())
        .spawn(move || {
            let _ = command.status();
        });
}

struct Item;

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        APP
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "Ritmera"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn window_id(&self) -> u32 {
        0
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        APP
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str("/Menu").unwrap()
    }
    fn provide_xdg_activation_token(&self, token: String) {
        *TOKEN.lock().unwrap() = Some((Instant::now(), token));
    }
    fn activate(&self, _x: i32, _y: i32) {
        open();
    }
}

type Properties = HashMap<&'static str, Value<'static>>;
type Layout = (i32, Properties, Vec<Value<'static>>);
type Event = (i32, String, OwnedValue, u32);

fn properties(id: i32, names: &[String]) -> Properties {
    let mut props = Properties::new();
    if id == 0 {
        props.insert("children-display", "submenu".into());
    } else {
        let label = if id == OPEN {
            crate::tr("Open", "Открыть")
        } else {
            crate::tr("Quit background", "Завершить фоновый процесс")
        };
        props.insert("label", label.into());
        props.insert("enabled", true.into());
        props.insert("visible", true.into());
    }
    if !names.is_empty() {
        props.retain(|key, _| names.iter().any(|name| name == key));
    }
    props
}

fn dispatch<T>(
    bus: &zbus::Connection,
    events: impl IntoIterator<Item = (i32, String)>,
    reply: T,
) -> ResponseDispatchNotifier<T> {
    let (response, sent) = ResponseDispatchNotifier::new(reply);
    for (id, event) in events {
        if event != "clicked" {
            continue;
        }
        match id {
            OPEN => open(),
            QUIT => {
                // Сначала отправляем ответ панели. Завершается только --background.
                bus.executor()
                    .spawn(
                        async move {
                            sent.await;
                            process::exit(0);
                        },
                        "ritmera-quit",
                    )
                    .detach();
                break;
            }
            _ => (),
        }
    }
    response
}

struct Menu;

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        vec![]
    }

    fn get_layout(
        &self,
        parent: i32,
        depth: i32,
        names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, Layout)> {
        if !(0..=QUIT).contains(&parent) {
            return Err(zbus::fdo::Error::InvalidArgs("parent".into()));
        }
        let mut children = vec![];
        if parent == 0 && depth != 0 {
            for id in [OPEN, QUIT] {
                let child: Layout = (id, properties(id, &names), vec![]);
                children.push(Value::from(child));
            }
        }
        Ok((1, (parent, properties(parent, &names), children)))
    }

    fn get_group_properties(&self, ids: Vec<i32>, names: Vec<String>) -> Vec<(i32, Properties)> {
        (0..=QUIT)
            .filter(|id| ids.is_empty() || ids.contains(id))
            .map(|id| (id, properties(id, &names)))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> zbus::fdo::Result<Value<'static>> {
        properties(id, &[])
            .remove(name.as_str())
            .ok_or(zbus::fdo::Error::InvalidArgs(name))
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn about_to_show_group(&self, ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (
            vec![],
            ids.into_iter()
                .filter(|id| !(0..=QUIT).contains(id))
                .collect(),
        )
    }

    fn event(
        &self,
        #[zbus(connection)] bus: &zbus::Connection,
        id: i32,
        event: String,
        _data: OwnedValue,
        _timestamp: u32,
    ) -> ResponseDispatchNotifier<()> {
        dispatch(bus, [(id, event)], ())
    }

    fn event_group(
        &self,
        #[zbus(connection)] bus: &zbus::Connection,
        events: Vec<Event>,
    ) -> ResponseDispatchNotifier<Vec<i32>> {
        let invalid = events
            .iter()
            .map(|e| e.0)
            .filter(|id| !(0..=QUIT).contains(id))
            .collect();
        dispatch(bus, events.into_iter().map(|e| (e.0, e.1)), invalid)
    }
}

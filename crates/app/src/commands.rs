//! One command for every method of `Bridge` in `ui/src/shared/bridge.ts`, with the same name in snake case.
//! Streams take a Tauri channel and send a snapshot at once. `off` ends one, given the channel's number.

use crate::{
    companion, dialogs,
    flight::{self, News, State as FlightState},
    geometry::Way,
    hub::{Deliver, SubscriberId},
    shell::Shell,
    sounds::Moment,
    system,
    types::*,
    uninstall, window,
};
use contract::{
    say,
    ui::{UiCommand, UiEvent},
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use tauri::{
    AppHandle, Manager, State, WebviewWindow,
    ipc::{Channel, Invoke, InvokeResponseBody},
};
use tokio::sync::oneshot;

use crate::settings::Settings;

type Answer<T = ()> = Result<T, Fault>;

macro_rules! commands {
    ($($name:ident),* $(,)?) => {
        /// Every command the pages can call. The permission file must list the same names.
        #[cfg(test)]
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];

        pub fn handler() -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
            tauri::generate_handler![$($name),*]
        }
    };
}

commands! {
    on_event, on_signal, on_download, on_permissions, on_engine, on_notch, on_hover, on_settings, on_page, on_flight, off,
    send,
    permissions, request_permission, open_permission_settings, allow_app,
    hardware, models, download_model, pause_download, cancel_download, activate_model, remove_model, add_local_model, engine,
    apps, set_app_rule,
    history, clear_history,
    memory, save_memory, routines, save_routine, remove_routine, restore_routine,
    speech_languages, moment,
    settings, save_settings, version,
    notch, resize_companion, show_main_window, finish_onboarding,
    prepare_flight, fly, flight_is, end_flight, welcome, open_storage, open_licences, restart, uninstall,
    companion_visible,
}

/// Runs something that may block, away from the main thread and from the async workers.
async fn away<T: Send + 'static>(
    shell: &State<'_, Arc<Shell>>,
    work: impl FnOnce(&Arc<Shell>) -> T + Send + 'static,
) -> Answer<T> {
    let shell = shell.inner().clone();
    tauri::async_runtime::spawn_blocking(move || work(&shell))
        .await
        .map_err(|_| {
            Fault::new("Something went wrong inside Tippamitt. Quit it and open it again.")
        })
}

async fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&AppHandle) -> T + Send + 'static,
) -> Answer<T> {
    let (sender, answer) = oneshot::channel();
    let handle = app.clone();
    let gone = |_| Fault::new("Tippamitt is closing.");
    app.run_on_main_thread(move || drop(sender.send(work(&handle))))
        .map_err(gone)?;
    answer
        .await
        .map_err(|_| Fault::new("Tippamitt is closing."))
}

fn json_to<T: Serialize + 'static>(channel: Channel<Value>) -> Deliver<T> {
    Box::new(move |item| serde_json::to_value(item).is_ok_and(|v| channel.send(v).is_ok()))
}

#[tauri::command]
fn on_event(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    if window.label() != companion::LABEL {
        return shell
            .hub
            .on_event(window.label(), channel.id(), json_to(channel));
    }
    let app = window.app_handle().clone();
    let deliver = Arc::new(json_to::<UiEvent>(channel.clone()));
    shell.hub.on_event(
        window.label(),
        channel.id(),
        Box::new(move |event| {
            let (deliver, event) = (deliver.clone(), event.clone());
            companion::gate(&app).pass(move || deliver(&event))
        }),
    );
}

/// Raw bytes, see [`Signal::to_bytes`].
#[tauri::command]
fn on_signal(
    window: WebviewWindow,
    shell: State<'_, Arc<Shell>>,
    channel: Channel<InvokeResponseBody>,
) {
    shell.hub.on_signal(
        window.label(),
        channel.id(),
        Box::new(move |signal| {
            channel
                .send(InvokeResponseBody::Raw(signal.to_bytes()))
                .is_ok()
        }),
    );
}

#[tauri::command]
fn on_download(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_download(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_permissions(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_permissions(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_engine(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_engine(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_notch(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_notch(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_hover(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_hover(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_settings(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_settings(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_page(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_page(window.label(), channel.id(), json_to(channel));
}

#[tauri::command]
fn on_flight(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    shell
        .hub
        .on_flight(window.label(), channel.id(), json_to::<News>(channel));
}

#[tauri::command]
fn off(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: SubscriberId) {
    shell.hub.unsubscribe(window.label(), channel);
}

#[tauri::command]
async fn send(shell: State<'_, Arc<Shell>>, command: UiCommand) -> Answer {
    shell.send(command).await
}

#[tauri::command]
async fn permissions(shell: State<'_, Arc<Shell>>) -> Answer<Permissions> {
    away(&shell, |s| s.backend.permissions()).await
}

#[tauri::command]
async fn request_permission(shell: State<'_, Arc<Shell>>, kind: PermissionKind) -> Answer {
    away(&shell, move |s| s.backend.request_permission(kind)).await?
}

#[tauri::command]
async fn open_permission_settings(shell: State<'_, Arc<Shell>>, kind: PermissionKind) -> Answer {
    away(&shell, move |s| s.backend.open_permission_settings(kind)).await?
}

#[tauri::command]
async fn allow_app(shell: State<'_, Arc<Shell>>, bundle_id: String) -> Answer {
    away(&shell, move |s| s.backend.allow_app(&bundle_id)).await?
}

#[tauri::command]
async fn hardware(shell: State<'_, Arc<Shell>>) -> Answer<Hardware> {
    away(&shell, |s| s.backend.hardware()).await
}

#[tauri::command]
async fn models(shell: State<'_, Arc<Shell>>) -> Answer<Vec<Model>> {
    away(&shell, |s| s.backend.models()).await
}

#[tauri::command]
async fn download_model(shell: State<'_, Arc<Shell>>, id: String, anyway: bool) -> Answer {
    away(&shell, move |s| s.backend.download_model(&id, anyway)).await?
}

#[tauri::command]
async fn pause_download(shell: State<'_, Arc<Shell>>, id: String) -> Answer {
    away(&shell, move |s| s.backend.pause_download(&id)).await?
}

#[tauri::command]
async fn cancel_download(shell: State<'_, Arc<Shell>>, id: String) -> Answer {
    away(&shell, move |s| s.backend.cancel_download(&id)).await?
}

#[tauri::command]
async fn activate_model(shell: State<'_, Arc<Shell>>, id: String) -> Answer {
    away(&shell, move |s| s.backend.activate_model(&id)).await?
}

#[tauri::command]
async fn remove_model(shell: State<'_, Arc<Shell>>, id: String) -> Answer {
    away(&shell, move |s| s.backend.remove_model(&id)).await?
}

#[tauri::command]
async fn add_local_model(
    window: WebviewWindow,
    shell: State<'_, Arc<Shell>>,
) -> Answer<Option<Model>> {
    match dialogs::pick_model_file(&window).await? {
        Some(path) => away(&shell, move |s| s.backend.add_local_model(&path))
            .await?
            .map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
async fn engine(shell: State<'_, Arc<Shell>>) -> Answer<EngineStatus> {
    away(&shell, |s| s.backend.engine()).await
}

#[tauri::command]
async fn apps(shell: State<'_, Arc<Shell>>) -> Answer<Vec<AppEntry>> {
    away(&shell, |s| s.backend.apps()).await
}

#[tauri::command]
async fn set_app_rule(shell: State<'_, Arc<Shell>>, bundle_id: String, rule: AppRule) -> Answer {
    away(&shell, move |s| s.backend.set_app_rule(&bundle_id, rule)).await?
}

#[tauri::command]
async fn history(shell: State<'_, Arc<Shell>>) -> Answer<Vec<HistoryItem>> {
    Ok(shell.history())
}

#[tauri::command]
async fn clear_history(shell: State<'_, Arc<Shell>>) -> Answer {
    away(&shell, |s| s.clear_history()).await?
}

#[tauri::command]
async fn memory(shell: State<'_, Arc<Shell>>) -> Answer<Memory> {
    away(&shell, |s| s.backend.memory()).await?
}

#[tauri::command]
async fn save_memory(shell: State<'_, Arc<Shell>>, memory: Memory) -> Answer<Memory> {
    away(&shell, move |s| s.backend.save_memory(memory)).await?
}

#[tauri::command]
async fn routines(shell: State<'_, Arc<Shell>>) -> Answer<Vec<Routine>> {
    away(&shell, |s| s.backend.routines()).await?
}

#[tauri::command]
async fn save_routine(
    shell: State<'_, Arc<Shell>>,
    id: String,
    name: String,
    schedule: Option<Schedule>,
) -> Answer<Routine> {
    away(&shell, move |s| {
        s.backend.save_routine(&id, &name, schedule)
    })
    .await?
}

#[tauri::command]
async fn remove_routine(shell: State<'_, Arc<Shell>>, id: String) -> Answer {
    away(&shell, move |s| s.backend.remove_routine(&id)).await?
}

#[tauri::command]
async fn restore_routine(shell: State<'_, Arc<Shell>>, id: String) -> Answer<Routine> {
    away(&shell, move |s| s.backend.restore_routine(&id)).await?
}

#[tauri::command]
async fn speech_languages(shell: State<'_, Arc<Shell>>) -> Answer<Vec<SpeechLanguage>> {
    away(&shell, |s| s.backend.speech_languages()).await?
}

/// Straight to the backend, because a sound that waits in a queue comes too late.
#[tauri::command]
fn moment(shell: State<'_, Arc<Shell>>, moment: Moment) {
    shell.backend.moment(moment);
}

#[tauri::command]
async fn settings(shell: State<'_, Arc<Shell>>) -> Answer<Settings> {
    away(&shell, |s| s.settings_now()).await
}

#[tauri::command]
async fn save_settings(
    shell: State<'_, Arc<Shell>>,
    patch: Map<String, Value>,
) -> Answer<Settings> {
    away(&shell, move |s| s.change_settings(patch)).await?
}

#[tauri::command]
async fn notch(app: AppHandle) -> Answer<Option<Notch>> {
    on_main(&app, companion::notch).await
}

#[tauri::command]
fn version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// The page says how big the hollow is going to be. The window around it keeps its size.
#[tauri::command]
async fn resize_companion(app: AppHandle, width: f64, height: f64) -> Answer {
    on_main(&app, move |app| companion::resize(app, width, height)).await
}

/// Not part of the bridge. The shell's own script in the companion page calls it.
#[tauri::command]
fn companion_visible(app: AppHandle) {
    companion::gate(&app).open();
}

#[tauri::command]
async fn show_main_window(app: AppHandle, page: Option<Page>) -> Answer {
    window::open(&app, page);
    Ok(())
}

#[tauri::command]
async fn finish_onboarding(shell: State<'_, Arc<Shell>>) -> Answer {
    let Value::Object(patch) = json!({ "onboarded": true }) else {
        unreachable!()
    };
    away(&shell, move |s| s.change_settings(patch))
        .await?
        .map(drop)
}

/// While nothing moves, because making a page holds everything up for a moment.
#[tauri::command]
async fn prepare_flight(app: AppHandle) -> Answer {
    on_main(&app, flight::prepare).await
}

/// `leap` is for the page of the layer alone.
#[tauri::command]
async fn fly(window: WebviewWindow, app: AppHandle, leap: Value) -> Answer<Option<Way>> {
    on_main(&app, move |app| flight::fly(app, &window, leap)).await
}

#[tauri::command]
async fn flight_is(app: AppHandle, state: FlightState) -> Answer {
    on_main(&app, move |app| flight::follow(app, state)).await
}

#[tauri::command]
async fn end_flight(app: AppHandle, fades: bool) -> Answer {
    on_main(&app, if fades { flight::cut } else { flight::end }).await
}

#[tauri::command]
fn welcome(shell: State<'_, Arc<Shell>>) {
    shell.welcome();
}

/// The demo touches nothing outside itself.
#[tauri::command]
async fn open_storage(shell: State<'_, Arc<Shell>>) -> Answer {
    away(&shell, |s| {
        if s.backend.is_demo() {
            return Ok(());
        }
        system::open_storage()
    })
    .await?
}

#[tauri::command]
async fn open_licences(shell: State<'_, Arc<Shell>>) -> Answer {
    away(&shell, |_| system::open_licences()).await?
}

/// macOS shows an app the screen only after it was opened again.
#[tauri::command]
async fn restart(app: AppHandle, shell: State<'_, Arc<Shell>>) -> Answer {
    away(&shell, |_| system::open_again_later()).await??;
    app.exit(0);
    Ok(())
}

/// Quits when it is done. If the person keeps Tippamitt, nothing happens.
#[tauri::command]
async fn uninstall(app: AppHandle, window: WebviewWindow, shell: State<'_, Arc<Shell>>) -> Answer {
    let (title, text) = uninstall::question(shell.backend.is_demo());
    let (act, keep) = (say!("Remove"), say!("Keep Tippamitt"));
    if dialogs::confirm(&window, &title, &text, &act, &keep).await? {
        away(&shell, uninstall::run).await??;
        app.exit(0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn snake(name: &str) -> String {
        name.chars()
            .flat_map(|c| {
                if c.is_uppercase() {
                    vec!['_', c.to_ascii_lowercase()]
                } else {
                    vec![c]
                }
            })
            .collect()
    }

    /// Method names and their parameter names, from the TypeScript interface.
    fn bridge() -> Vec<(String, Vec<String>)> {
        let text = include_str!("../../../ui/src/shared/bridge.ts");
        let body = &text[text.find("export interface Bridge {").unwrap()..];
        body.lines()
            .skip(1)
            .take_while(|l| *l != "}")
            .map(str::trim)
            .filter(|l| !l.starts_with("/*") && !l.starts_with('*'))
            .filter_map(|l| l.split_once('('))
            .map(|(name, rest)| {
                let inside = rest.split("): ").next().unwrap();
                let parameters = if inside.contains("=>") {
                    vec![]
                } else {
                    inside
                        .split(',')
                        .filter_map(|p| p.split_once(':'))
                        .map(|(n, _)| n.trim_end_matches('?').trim().to_owned())
                        .collect()
                };
                (name.to_owned(), parameters)
            })
            .collect()
    }

    #[test]
    fn every_bridge_method_has_a_command_and_nothing_else_does() {
        let mut wanted: BTreeSet<String> = bridge().iter().map(|(name, _)| snake(name)).collect();
        assert!(wanted.len() > 30);
        wanted.extend(["off".into(), "companion_visible".into()]);
        assert_eq!(
            NAMES.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>(),
            wanted
        );
    }

    #[test]
    fn parameters_have_the_same_names() {
        let source = include_str!("commands.rs");
        for (method, parameters) in bridge() {
            let start = source.find(&format!("fn {}(", snake(&method))).unwrap();
            let signature = &source[start..start + source[start..].find('{').unwrap()];
            for parameter in parameters {
                assert!(
                    signature.contains(&format!("{}: ", snake(&parameter))),
                    "{method} takes {parameter}"
                );
            }
        }
    }

    fn permission_sets() -> Vec<(String, BTreeSet<String>)> {
        let file: toml::Value = toml::from_str(include_str!("../permissions/bridge.toml")).unwrap();
        let names = |p: &toml::Value| {
            p["commands"]["allow"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect()
        };
        file["permission"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["identifier"].as_str().unwrap().to_owned(), names(p)))
            .collect()
    }

    #[test]
    fn the_permission_file_covers_every_command_once() {
        let sets = permission_sets();
        let listed: Vec<&String> = sets.iter().flat_map(|(_, names)| names).collect();
        assert_eq!(listed.len(), NAMES.len());
        assert_eq!(
            listed
                .into_iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            NAMES.iter().copied().collect()
        );
    }

    #[test]
    fn the_companion_cannot_reach_what_it_does_not_need() {
        let capability: Value =
            serde_json::from_str(include_str!("../capabilities/companion.json")).unwrap();
        assert_eq!(capability["windows"], json!([companion::LABEL]));
        assert_eq!(
            capability["permissions"],
            json!(["bridge-shared", "bridge-companion"])
        );
        let sets = permission_sets();
        let reach: BTreeSet<&str> = sets
            .iter()
            .filter(|(id, _)| id != "bridge-main")
            .flat_map(|(_, n)| n)
            .map(String::as_str)
            .collect();
        for guarded in [
            "uninstall",
            "remove_model",
            "history",
            "save_settings",
            "set_app_rule",
            "request_permission",
            "memory",
            "save_memory",
            "routines",
            "save_routine",
            "remove_routine",
            "restore_routine",
        ] {
            assert!(!reach.contains(guarded), "{guarded}");
        }
    }

    /// It lies over the whole display, so it can draw and nothing else.
    #[test]
    fn the_layer_of_the_flight_can_only_tell_how_it_goes() {
        let capability: Value =
            serde_json::from_str(include_str!("../capabilities/flight.json")).unwrap();
        assert_eq!(capability["windows"], json!([flight::LABEL]));
        assert_eq!(
            capability["permissions"],
            json!(["bridge-flight", "bridge-flight-news"])
        );
        let reach: BTreeSet<String> = permission_sets()
            .into_iter()
            .filter(|(id, _)| id.starts_with("bridge-flight"))
            .flat_map(|(_, names)| names)
            .collect();
        assert_eq!(
            reach,
            BTreeSet::from(["flight_is".to_owned(), "on_flight".to_owned()])
        );
    }

    #[test]
    fn the_content_policy_stays_strict() {
        let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let policy = config["app"]["security"]["csp"].as_str().unwrap();
        let rules: std::collections::BTreeMap<&str, &str> = policy
            .split("; ")
            .filter_map(|r| r.split_once(' '))
            .collect();
        assert_eq!(
            (
                rules["default-src"],
                rules["script-src"],
                rules["style-src"]
            ),
            ("'none'", "'self'", "'self'")
        );
        assert_eq!(rules["connect-src"], "'self' ipc: http://ipc.localhost");
        assert!(
            !policy.contains("https:") && !policy.contains('*') && !policy.contains("unsafe-eval")
        );
    }

    #[test]
    fn a_fault_reaches_the_page_as_a_plain_sentence() {
        assert_eq!(
            json!(Fault::new("Choose another shortcut.")),
            json!("Choose another shortcut.")
        );
    }
}

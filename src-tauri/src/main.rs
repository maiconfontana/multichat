#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assistant;
#[cfg(target_os = "macos")]
mod atp;
mod links;
mod memory;
mod model;
#[cfg(all(feature = "native-qa", debug_assertions))]
mod qa;
#[cfg(target_os = "macos")]
mod system_auth;
#[cfg(test)]
mod tests;
mod update;
mod views;

use model::{Account, Hub, Running, Settings};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    menu::{MenuBuilder, MenuItem, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::{NewWindowResponse, WebviewBuilder},
    window::WindowBuilder,
    AppHandle, LogicalPosition, Manager, Webview, WebviewUrl, WindowEvent,
};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_notification::NotificationExt;
use uuid::Uuid;

// Only Rust may send OS notifications. The plugin's default page script
// overwrites window.Notification and calls privileged IPC on every origin.
// Keep the native backend and its lifecycle, with no JS or IPC extension.
struct NativeNotifications(tauri::plugin::TauriPlugin<tauri::Wry>);
impl tauri::plugin::Plugin<tauri::Wry> for NativeNotifications {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn initialize(
        &mut self,
        app: &AppHandle,
        config: Value,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        self.0.initialize(app, config)
    }
    fn on_event(&mut self, app: &AppHandle, event: &tauri::RunEvent) {
        self.0.on_event(app, event)
    }
}

type Result<T> = std::result::Result<T, String>;
fn label(id: Uuid) -> String {
    format!("account-{id}")
}
fn shell_only(view: &Webview) -> Result<()> {
    if view.label() != "shell" {
        return Err("Ação exclusiva da interface local.".into());
    }
    Ok(())
}
fn push(app: &AppHandle, kind: &str, data: Value) {
    if let Some(v) = app.get_webview("shell") {
        let _ = v.eval(format!("window.multichatEvent?.({},{})", json!(kind), data));
    }
}
fn show(app: &AppHandle) {
    if let Some(w) = app.get_window("main") {
        memory::leave_tray(app);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn snapshot(hub: &Hub) -> Value {
    let c = hub.config.lock().unwrap();
    let r = hub.running.lock().unwrap();
    json!({"atpLogin": cfg!(target_os="macos"), "narrowShell":true, "accounts":c.accounts,"dark":c.dark,"tray":c.tray,"collapsed":c.collapsed,
    "preferred":c.preferred,"active":r.active,"loaded":r.loaded.keys().collect::<Vec<_>>(),
    "unread":r.unread,"capturing":r.capturing,"legacy":hub.legacy.is_some() && c.accounts.is_empty() && !c.imported,
    "defaultMinutes":model::default_minutes(),"version":env!("CARGO_PKG_VERSION"),"seen":c.seen,"cleanup":c.cleanup.len()})
}

#[tauri::command]
async fn atp_login(app: AppHandle, webview: Webview, id: Uuid) -> Result<()> {
    shell_only(&webview)?;
    #[cfg(target_os = "macos")]
    {
        atp::login(&app, id).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, id);
        Err("A entrada pelo navegador está disponível no macOS.".into())
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Command {
    Init,
    State,
    Import,
    Seen,
    News,
    Cleanup,
    Layout {
        rect: Option<[u32; 4]>,
        #[serde(default)]
        narrow: bool,
    },
    Save {
        account: Account,
        create: bool,
    },
    Activate {
        id: Uuid,
    },
    Link {
        raw: String,
    },
    Follow {
        id: Uuid,
        raw: String,
        remember: bool,
    },
    Click {
        id: Uuid,
        token: String,
    },
    Mute {
        id: Uuid,
    },
    Reload {
        id: Uuid,
    },
    Suspend {
        id: Uuid,
    },
    SuspendAll,
    Remove {
        id: Uuid,
    },
    Order {
        ids: Vec<Uuid>,
    },
    Preferences {
        collapsed: bool,
        dark: bool,
        tray: bool,
    },
}
#[tauri::command]
async fn control(app: AppHandle, webview: Webview, command: Command) -> Result<Value> {
    shell_only(&webview)?;
    let hub = app.state::<Hub>();
    let _guard = hub.serial.lock().await;
    match command {
        Command::Layout { rect, narrow } => {
            if rect.is_some_and(|r| r.iter().any(|v| *v > 65535)) {
                return Err("Dimensões inválidas.".into());
            }
            let rect = views::resize_shell(&webview, &hub, rect, narrow)?;
            hub.running.lock().unwrap().rect = rect;
            views::layout(&app)?;
            return Ok(Value::Null);
        }
        Command::Init => {
            let last = hub.config.lock().unwrap().last;
            if let Err(msg) = views::cleanup(&app).await {
                push(&app, "error", json!(msg))
            }
            if let Some(id) = last.filter(|id| hub.config.lock().unwrap().account(*id).is_ok()) {
                if let Err(msg) = views::activate(&app, id, None) {
                    push(&app, "error", json!(msg))
                }
            }
            let mut data = snapshot(&hub);
            let args = std::env::args().skip(1).collect::<Vec<_>>();
            let mut initial = args
                .iter()
                .filter_map(|s| links::parse(s))
                .collect::<Vec<_>>();
            if initial.is_empty() {
                initial = app
                    .deep_link()
                    .get_current()
                    .ok()
                    .flatten()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|u| links::parse(u.as_str()))
                    .collect();
            }
            data["links"] = json!(initial);
            data["preview"] = json!(args.iter().any(|s| s == "--whats-new-preview"));
            data["reset"] = json!(args.iter().any(|s| s == "--whats-new-reset"));
            return Ok(data);
        }
        Command::State => (),
        Command::Cleanup => views::cleanup(&app).await?,
        Command::News => {
            return serde_json::from_str(include_str!("../../src/whats-new.json"))
                .map_err(|e| e.to_string())
        }
        Command::Seen => hub.commit(|s| {
            s.seen = env!("CARGO_PKG_VERSION").into();
            Ok(())
        })?,
        Command::Import => hub.commit(|s| {
            s.import(
                hub.legacy
                    .as_deref()
                    .ok_or("Nenhum cadastro anterior encontrado.")?,
            )
        })?,
        Command::Save {
            mut account,
            create,
        } => {
            if create {
                account.id = Uuid::new_v4()
            }
            account.validate()?;
            let id = account.id;
            hub.commit(|s| {
                if create {
                    s.accounts.push(account.clone())
                } else {
                    let item = s
                        .accounts
                        .iter_mut()
                        .find(|a| a.id == id)
                        .ok_or("Conta inexistente.")?;
                    if item.url != account.url || item.service != account.service {
                        return Err("Crie outra conta para trocar o site ou o serviço.".into());
                    }
                    *item = account.clone();
                }
                Ok(())
            })?;
            if create {
                views::activate(&app, id, None)?
            } else if let Some(v) = app.get_webview(&label(id)) {
                if !account.notifications {
                    hub.running.lock().unwrap().notifications.remove(&id);
                }
                let _ = v.eval(format!(
                    "window.__multichat?.enable({})",
                    account.notifications
                ));
            }
        }
        Command::Activate { id } => {
            views::activate(&app, id, None)?;
            return Ok(hub.running.lock().unwrap().selection());
        }
        Command::Link { raw } => {
            return links::parse(&raw)
                .map(|l| {
                    let ids = hub
                        .config
                        .lock()
                        .unwrap()
                        .accounts
                        .iter()
                        .filter(|a| a.matches(l.service))
                        .map(|a| a.id)
                        .collect::<Vec<_>>();
                    json!({"ids":ids,"service":l.service,"url":l.url})
                })
                .ok_or_else(|| "Link não reconhecido.".into())
        }
        Command::Follow { id, raw, remember } => {
            let link = links::parse(&raw).ok_or("Link inválido.")?;
            if !hub
                .config
                .lock()
                .unwrap()
                .account(id)?
                .matches(link.service)
            {
                return Err("Conta incompatível.".into());
            }
            views::activate(&app, id, Some(link.url))?;
            if remember {
                hub.commit(|s| {
                    s.preferred.insert(link.service, id);
                    Ok(())
                })?
            }
        }
        Command::Click { id, token } => {
            views::activate(&app, id, None)?;
            if let Some(v) = app.get_webview(&label(id)) {
                let _ = v.eval(format!("window.__multichat?.click({})", json!(token)));
            }
            return Ok(hub.running.lock().unwrap().selection());
        }
        Command::Mute { id } => {
            hub.commit(|s| {
                let a = s
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == id)
                    .ok_or("Conta inexistente.")?;
                a.notifications = !a.notifications;
                Ok(())
            })?;
            if let Some(v) = app.get_webview(&label(id)) {
                let enabled = hub.config.lock().unwrap().account(id)?.notifications;
                if !enabled {
                    hub.running.lock().unwrap().notifications.remove(&id);
                }
                let _ = v.eval(format!("window.__multichat?.enable({enabled})"));
            }
        }
        Command::Reload { id } => {
            let view = app
                .get_webview(&label(id))
                .ok_or("Abra a conta antes de recarregá-la.")?;
            view.reload().map_err(|e| e.to_string())?;
        }
        Command::Suspend { id } => {
            if hub.running.lock().unwrap().capturing.contains(&id) {
                return Err("Encerre a captura de mídia antes de hibernar.".into());
            }
            views::close(&app, id)?;
            let active = hub.running.lock().unwrap().active;
            hub.commit(|s| {
                s.last = active;
                Ok(())
            })?;
        }
        Command::SuspendAll => {
            let ids = {
                let r = hub.running.lock().unwrap();
                r.loaded
                    .keys()
                    .filter(|id| !r.capturing.contains(id))
                    .copied()
                    .collect::<Vec<_>>()
            };
            for id in ids {
                views::close(&app, id)?
            }
            let active = hub.running.lock().unwrap().active;
            hub.commit(|s| {
                s.last = active;
                Ok(())
            })?;
        }
        Command::Remove { id } => {
            hub.config.lock().unwrap().account(id)?;
            #[cfg(not(target_os = "macos"))]
            if let Some(view) = app.get_webview(&label(id)) {
                // Flush the profile through the engine while it is still attached.
                // A failed clear is followed by deletion of its dedicated directory.
                let _ = view.clear_all_browsing_data();
            }
            views::close(&app, id)?;
            let active = hub.running.lock().unwrap().active;
            hub.commit(|s| {
                s.accounts.retain(|a| a.id != id);
                s.last = active;
                s.preferred.retain(|_, p| *p != id);
                s.assistant
                    .selections
                    .retain(|k, _| !k.starts_with(&format!("{id}:")));
                s.cleanup.push(id);
                #[cfg(not(target_os = "macos"))]
                s.verify_cleanup.push(id);
                Ok(())
            })?;
            #[cfg(not(target_os = "macos"))]
            tokio::time::sleep(Duration::from_millis(500)).await;
            if let Err(msg) = views::cleanup(&app).await {
                push(&app, "error", json!(msg))
            }
        }
        Command::Order { ids } => hub.commit(|s| s.reorder(&ids))?,
        Command::Preferences {
            collapsed,
            dark,
            tray,
        } => {
            if tray && app.tray_by_id("multichat").is_none() {
                return Err("Bandeja indisponível neste sistema.".into());
            }
            if let Some(icon) = app.tray_by_id("multichat") {
                icon.set_visible(tray).map_err(|e| e.to_string())?
            }
            hub.commit(|s| {
                s.collapsed = collapsed;
                s.dark = dark;
                s.tray = tray;
                Ok(())
            })?;
        }
    }
    Ok(snapshot(&hub))
}

fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let main = SubmenuBuilder::new(app, "MultiChat")
        .text("settings", "Preferências…")
        .text("news", "Novidades")
        .separator()
        .hide()
        .quit_with_text("Encerrar")
        .build()?;
    let edit = SubmenuBuilder::new(app, "Editar")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let mut accounts = SubmenuBuilder::new(app, "Contas");
    for (id, title, accel) in [
        ("add", "Adicionar conta", "CmdOrCtrl+N"),
        ("reload", "Recarregar", "CmdOrCtrl+R"),
        ("next", "Próxima", "Ctrl+Tab"),
        ("previous", "Anterior", "Ctrl+Shift+Tab"),
        ("assistant", "Assistente", "CmdOrCtrl+Shift+A"),
        ("sidebar", "Alternar barra lateral", "CmdOrCtrl+B"),
    ] {
        accounts = accounts.item(&MenuItem::with_id(app, id, title, true, Some(accel))?);
    }
    accounts = accounts
        .text("sleep", "Hibernar contas sem captura")
        .separator();
    for i in 1..=9 {
        accounts = accounts.item(&MenuItem::with_id(
            app,
            format!("slot-{i}"),
            format!("Conta {i}"),
            true,
            Some(format!("CmdOrCtrl+{i}")),
        )?);
    }
    let help = SubmenuBuilder::new(app, "Ajuda")
        .text("check", "Verificar atualizações…")
        .text("help", "Página do projeto")
        .text("issues", "Relatar problema")
        .build()?;
    MenuBuilder::new(app)
        .items(&[&main, &edit, &accounts.build()?, &help])
        .build()
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    #[cfg(all(feature = "native-qa", debug_assertions))]
    let file = qa::path()?;
    #[cfg(not(all(feature = "native-qa", debug_assertions)))]
    let file = app.path().app_config_dir()?.join("settings.json");
    #[cfg(all(feature = "native-qa", debug_assertions))]
    let base = file.parent().unwrap().to_path_buf();
    #[cfg(not(all(feature = "native-qa", debug_assertions)))]
    let base = app.path().config_dir()?;
    let legacy = ["MultiChat", "multichat"]
        .into_iter()
        .map(|n| base.join(n).join("config.json"))
        .find(|p| p.is_file());
    let settings = Settings::read(&file).map_err(std::io::Error::other)?;
    let (width, height) = settings.size;
    let tray = settings.tray;
    app.manage(Hub {
        config: Mutex::new(settings),
        running: Mutex::new(Running::default()),
        file,
        legacy,
        serial: tokio::sync::Mutex::new(()),
    });
    let tray_menu = MenuBuilder::new(app)
        .text("show", "Abrir MultiChat")
        .text("sleep", "Hibernar contas sem captura")
        .separator()
        .text("quit", "Encerrar")
        .build()?;
    let icon = if cfg!(target_os = "macos") {
        tauri::image::Image::from_bytes(include_bytes!("../../assets/trayTemplate@2x.png"))?
    } else {
        app.default_window_icon().unwrap().clone()
    };
    let has_tray = match TrayIconBuilder::with_id("multichat")
        .icon_templated(icon)
        .menu(&tray_menu)
        .tooltip("MultiChat")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|icon, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let app = icon.app_handle();
                if let Some(w) = app
                    .get_window("main")
                    .filter(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
                {
                    memory::hide_to_tray(&w);
                } else {
                    show(app)
                }
            }
        })
        .build(app)
    {
        Ok(icon) => {
            icon.set_visible(tray)?;
            true
        }
        Err(e) => {
            eprintln!("Bandeja indisponível. {e}");
            false
        }
    };
    let hidden = tray && has_tray && std::env::args().any(|arg| arg == "--start-in-tray");
    if hidden {
        memory::entered_tray(app.handle());
    }
    let window = WindowBuilder::new(app, "main")
        .title("MultiChat")
        .inner_size(
            width.clamp(800, 6000) as f64,
            height.clamp(560, 4000) as f64,
        )
        .min_inner_size(800., 560.)
        .center()
        .visible(!hidden)
        .build()?;
    let shell = WebviewBuilder::new("shell", WebviewUrl::App("index.html".into()))
        .disable_drag_drop_handler()
        .auto_resize()
        .on_navigation(|u| {
            matches!(
                (u.scheme(), u.host_str()),
                ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
            )
        })
        .on_new_window(|_, _| NewWindowResponse::Deny);
    let _shell = window.add_child(shell, LogicalPosition::new(0., 0.), window.inner_size()?)?;
    #[cfg(target_os = "linux")]
    memory::configure(&_shell).map_err(std::io::Error::other)?;
    #[cfg(windows)]
    if hidden {
        _shell.hide()?;
    }
    let handle = app.handle().clone();
    app.deep_link().on_open_url(move |event| {
        show(&handle);
        for url in event.urls() {
            if let Some(link) = links::parse(url.as_str()) {
                push(&handle, "link", json!(link))
            }
        }
    });
    let handle = app.handle().clone();
    app.notification().on_action(move |action| {
        if let Some(n) = action.notification() {
            if let (Some(id), Some(token)) = (n.extra().get("account"), n.extra().get("token")) {
                show(&handle);
                push(&handle, "click", json!({"id":id,"token":token}));
            }
        }
    })?;
    #[cfg(all(feature = "native-qa", debug_assertions))]
    qa::start(app.handle().clone());
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let hub = handle.state::<Hub>();
            let _guard = hub.serial.lock().await;
            let due = {
                let settings = hub.config.lock().unwrap();
                let running = hub.running.lock().unwrap();
                running.due(&settings, Instant::now())
            };
            if !due.is_empty() {
                for id in due {
                    if let Err(msg) = views::close(&handle, id) {
                        push(&handle, "error", json!(msg))
                    }
                }
                push(&handle, "refresh", Value::Null);
            }
            #[cfg(any(target_os = "macos", windows))]
            {
                // Minimizing an already unfocused window need not change its
                // size or focus. Reconcile alongside the existing timer.
                if let Some(window) = handle.get_window("main") {
                    memory::sync_minimized(&window);
                }
                let _ = memory::release_background(&handle, Instant::now());
            }
        }
    });
    Ok(())
}
fn main() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(|view| {
        let _ = view.reload();
    });
    builder
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            show(app);
            for link in args.iter().skip(1).filter_map(|arg| links::parse(arg)) {
                push(app, "link", json!(link))
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(NativeNotifications(tauri_plugin_notification::init()))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .menu(menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show(app),
            "quit" => app.exit(0),
            id => push(app, "menu", json!(id)),
        })
        .on_window_event(|w, event| {
            #[cfg(any(target_os = "macos", windows))]
            if matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
                memory::sync_minimized(w);
            }
            if matches!(
                event,
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
            ) && w.state::<Hub>().running.lock().unwrap().sidebar_only
            {
                // A width-only resize doesn't always resize the narrow sidebar.
                push(w.app_handle(), "resize", Value::Null);
            }
            if let WindowEvent::Focused(true) = event {
                memory::leave_tray(w.app_handle());
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let hub = w.state::<Hub>();
                if !w.is_maximized().unwrap_or(false) {
                    if let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) {
                        let s = size.to_logical::<u32>(scale);
                        let _ = hub.commit(|c| {
                            c.size = (s.width, s.height);
                            Ok(())
                        });
                    }
                }
                if hub.config.lock().unwrap().tray
                    && w.app_handle().tray_by_id("multichat").is_some()
                {
                    api.prevent_close();
                    memory::hide_to_tray(w);
                }
            }
        })
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            control,
            atp_login,
            views::report,
            assistant::assistant,
            update::update
        ])
        .build(tauri::generate_context!())
        .expect("Não foi possível iniciar o MultiChat")
        .run(|_app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show(_app)
            }
            #[cfg(not(target_os = "macos"))]
            let _ = event;
        });
}

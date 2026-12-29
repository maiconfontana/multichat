use crate::{
    label, links,
    model::{safe_web_url, Hub, Service},
    push, Result,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::{
    utils::config::BackgroundThrottlingPolicy,
    webview::{NewWindowResponse, PermissionKind, PermissionResponse, WebviewBuilder},
    AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Webview, WebviewUrl,
};
use tauri_plugin_notification::NotificationExt;
use url::Url;
use uuid::Uuid;

pub(crate) fn account_permission(kind: PermissionKind) -> PermissionResponse {
    // The bridge owns notifications so muting applies even after reload.
    // Wry maps Default to WKPermissionDecisionPrompt for media. This callback
    // has no requesting frame/origin, so it must never grant media itself.
    match kind {
        PermissionKind::Notifications => PermissionResponse::Deny,
        _ => PermissionResponse::Default,
    }
}

// WKWebView omits the Version and Safari tokens. Some messengers use
// those tokens before checking the engine's capabilities.
#[cfg(target_os = "macos")]
fn webkit_agent() -> Option<String> {
    let info = plist::Value::from_file("/Applications/Safari.app/Contents/Info.plist").ok()?;
    let version = info
        .as_dictionary()?
        .get("CFBundleShortVersionString")?
        .as_string()?;
    let (major, minor) = version.split_once('.')?;
    let major = major.parse::<u32>().ok()?;
    let minor = minor.split('.').next()?.parse::<u32>().ok()?;
    Some(format!("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{major}.{minor} Safari/605.1.15"))
}

fn create(
    app: &AppHandle,
    id: Uuid,
    service: Service,
    notifications: bool,
    home: url::Origin,
    url: Url,
) -> Result<Webview> {
    let window = app.get_window("main").ok_or("Janela indisponível.")?;
    let nav = app.clone();
    let popup = app.clone();
    let code = format!(
        "window.__multichatEnabled={};\n{}",
        notifications,
        include_str!("bridge.js")
    );
    let builder = WebviewBuilder::new(label(id), WebviewUrl::External(url))
        .disable_drag_drop_handler()
        // WebKit throttles CPU for detached idle pages. Suspend would stop
        // JavaScript and break background notification delivery.
        .background_throttling(BackgroundThrottlingPolicy::Throttle)
        .initialization_script(code)
        .initialization_script_for_all_frames(include_str!("media.js"))
        .on_page_load(move |view, _| {
            let hub = view.state::<Hub>();
            let enabled = hub
                .config
                .lock()
                .unwrap()
                .account(id)
                .is_ok_and(|a| a.notifications);
            let _ = view.eval(format!("window.__multichat?.enable({enabled})"));
        })
        .on_permission_request(move |_view, kind| {
            let decision = account_permission(kind);
            #[cfg(any(target_os = "macos", windows))]
            if decision == PermissionResponse::Default {
                let _ = crate::memory::restore(_view.app_handle(), id, false);
            }
            decision
        })
        .on_navigation(move |url| {
            if url.as_str() == "about:blank" {
                return true;
            }
            if matches!(url.scheme(), "whatsapp" | "msteams" | "ms-teams")
                || (service != Service::Custom
                    && links::parse(url.as_str()).is_some_and(|l| l.service != service))
            {
                if let Some(link) = links::parse(url.as_str()) {
                    if link.service != service {
                        push(&nav, "link", json!(link))
                    }
                }
                return false;
            }
            safe_web_url(url)
        })
        .on_new_window(move |url, _| {
            if let Some(link) = links::parse(url.as_str()) {
                push(&popup, "link", json!(link))
            } else if safe_web_url(&url) {
                if url.origin() == home {
                    if let Some(v) = popup.get_webview(&label(id)) {
                        let _ = v.navigate(url);
                    }
                } else {
                    let _ = open::that_detached(url.as_str());
                }
            }
            NewWindowResponse::Deny
        });
    #[cfg(target_os = "macos")]
    let builder = {
        let builder = builder.profile_identifier(*id.as_bytes());
        match (service, webkit_agent()) {
            (Service::Custom, _) | (_, None) => builder,
            (_, Some(agent)) => builder.user_agent(&agent),
        }
    };
    #[cfg(not(target_os = "macos"))]
    let builder = builder.data_directory(profile_dir(app, id)?);
    let view = window
        .add_child(
            builder,
            LogicalPosition::new(0., 0.),
            LogicalSize::new(1., 1.),
        )
        .map_err(|e| e.to_string())?;
    view.hide().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    crate::memory::register(&view, id)?;
    #[cfg(target_os = "linux")]
    crate::memory::configure(&view)?;
    Ok(view)
}

#[cfg(not(target_os = "macos"))]
fn profile_dir(app: &AppHandle, id: Uuid) -> Result<std::path::PathBuf> {
    #[cfg(all(feature = "native-qa", debug_assertions))]
    let base = app.state::<Hub>().file.parent().unwrap().to_path_buf();
    #[cfg(not(all(feature = "native-qa", debug_assertions)))]
    let base = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    Ok(base.join("profiles").join(id.to_string()))
}

// On high-DPI displays a full-window local view behind a second full-size page
// can retain a whole extra set of drawing surfaces. In compact mode keep
// only the fixed-width sidebar, restoring full width for panels and dialogs.
pub fn resize_shell(
    shell: &Webview,
    hub: &Hub,
    mut rect: Option<[u32; 4]>,
    narrow: bool,
) -> Result<Option<[u32; 4]>> {
    let narrow = narrow && rect.is_some_and(|[left, ..]| left > 0);
    if narrow || hub.running.lock().unwrap().sidebar_only {
        let window = shell.window();
        let scale = window.scale_factor().map_err(|e| e.to_string())?;
        let size = window
            .inner_size()
            .map_err(|e| e.to_string())?
            .to_logical::<u32>(scale);
        if size.width == 0 || size.height == 0 {
            return Ok(None);
        }
        let mut width = size.width;
        if let Some([left, _, child_width, _]) = rect.as_mut().filter(|_| narrow) {
            width = *left;
            *child_width = size.width.saturating_sub(width).max(1);
        }
        // GTK's menu can take up part of the client height. Keep the height
        // assigned by Tauri's auto-resize and only change the width.
        let current = shell
            .bounds()
            .map_err(|e| e.to_string())?
            .size
            .to_logical::<u32>(scale);
        if current.width != width {
            shell
                .set_size(LogicalSize::new(width, current.height))
                .map_err(|e| e.to_string())?;
        }
        hub.running.lock().unwrap().sidebar_only = narrow;
    }
    Ok(rect)
}

pub fn layout(app: &AppHandle) -> Result<()> {
    let hub = app.state::<Hub>();
    let (active, rect) = {
        let r = hub.running.lock().unwrap();
        (r.active, r.rect)
    };
    // Children start hidden. Only a switch needs to hide the old one, so
    // resizes and modal changes never touch unrelated background WebViews.
    if let Some(id) = active {
        if let Some(v) = app.get_webview(&label(id)) {
            if let Some([x, y, w, h]) = rect {
                // The account is flush with the bottom of the shell. On macOS
                // WKWebView excludes the native title bar from its CSS viewport,
                // while the child view's coordinates include it. Derive the inset
                // from the native frame instead of assuming a title bar height.
                #[cfg(target_os = "macos")]
                let y = {
                    let window = v.window();
                    let scale = window.scale_factor().map_err(|e| e.to_string())?;
                    let height = window
                        .inner_size()
                        .map_err(|e| e.to_string())?
                        .to_logical::<u32>(scale)
                        .height;
                    y.max(height.saturating_sub(h))
                };
                #[cfg(any(target_os = "macos", windows))]
                crate::memory::restore(app, id, false)?;
                v.set_bounds(Rect {
                    position: LogicalPosition::new(x as f64, y as f64).into(),
                    size: LogicalSize::new(w.max(1) as f64, h.max(1) as f64).into(),
                })
                .map_err(|e| e.to_string())?;
                #[cfg(windows)]
                if hub.running.lock().unwrap().hidden_since().is_some() {
                    return v.hide().map_err(|e| e.to_string());
                }
                v.show().map_err(|e| e.to_string())?;
            } else {
                v.hide().map_err(|e| e.to_string())?
            }
        }
    }
    Ok(())
}
pub fn activate(app: &AppHandle, id: Uuid, target: Option<Url>) -> Result<()> {
    let hub = app.state::<Hub>();
    if let Some(view) = app.get_webview(&label(id)) {
        hub.config.lock().unwrap().account(id)?;
        if let Some(url) = target {
            view.navigate(url).map_err(|e| e.to_string())?
        }
    } else {
        let (service, notifications, home, url) = {
            let settings = hub.config.lock().unwrap();
            let a = settings.account(id)?;
            (
                a.service,
                a.notifications,
                a.url.origin(),
                target.unwrap_or_else(|| a.url.clone()),
            )
        };
        create(app, id, service, notifications, home, url)?;
    }
    let previous = hub.running.lock().unwrap().active;
    if let Some(old) = previous
        .filter(|old| *old != id)
        .and_then(|old| app.get_webview(&label(old)))
    {
        old.hide().map_err(|e| e.to_string())?;
    }
    hub.running.lock().unwrap().activate(id, Instant::now());
    layout(app)?;
    hub.remember_active(id)
}
// The timer, the account menu and "hibernate all" need the same final
// capture check. Explicit deletion remains a separate operation.
pub async fn hibernate(app: &AppHandle, id: Uuid) -> Result<bool> {
    #[cfg(target_os = "macos")]
    if crate::memory::native_capture(app, id).await? {
        return Ok(false);
    }
    if app
        .state::<Hub>()
        .running
        .lock()
        .unwrap()
        .capturing
        .contains(&id)
    {
        return Ok(false);
    }
    close(app, id)?;
    Ok(true)
}

pub fn close(app: &AppHandle, id: Uuid) -> Result<()> {
    let hub = app.state::<Hub>();
    if let Some(v) = app.get_webview(&label(id)) {
        #[cfg(target_os = "macos")]
        crate::memory::restore(app, id, true)?;
        v.close().map_err(|e| e.to_string())?;
    }
    let changed = {
        let settings = hub.config.lock().unwrap();
        let mut running = hub.running.lock().unwrap();
        let active = running.active;
        running.close(id, &settings);
        running.active != active
    };
    if changed {
        layout(app)?;
    }
    badges(app);
    Ok(())
}
pub async fn cleanup(app: &AppHandle) -> Result<()> {
    let hub = app.state::<Hub>();
    let pending = hub.config.lock().unwrap().cleanup.clone();
    for id in pending {
        #[cfg(target_os = "macos")]
        {
            let ids = app
                .fetch_profile_identifiers()
                .await
                .map_err(|e| e.to_string())?;
            if ids.contains(id.as_bytes()) {
                app.remove_profile(*id.as_bytes())
                    .await
                    .map_err(|e| format!("Exclusão do perfil pendente. {e}"))?;
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let path = profile_dir(app, id)?;
            if path.try_exists().map_err(|e| e.to_string())? {
                std::fs::remove_dir_all(&path)
                    .map_err(|e| format!("O perfil será removido ao reiniciar. {e}"))?;
            }
        }
        hub.commit(|s| {
            s.cleanup.retain(|p| *p != id);
            Ok(())
        })?;
    }
    Ok(())
}
pub fn badges(app: &AppHandle) {
    let total: u64 = app
        .state::<Hub>()
        .running
        .lock()
        .unwrap()
        .unread
        .values()
        .map(|x| *x as u64)
        .sum();
    let text = match total {
        0 => None,
        1..=99 => Some(total.to_string()),
        _ => Some("99+".to_owned()),
    };
    if let Some(tray) = app.tray_by_id("multichat") {
        let _ = tray.set_tooltip(Some(format!("MultiChat · {total} não lidas")));
        let _ = tray.set_title(text.as_deref());
    }
    if let Some(w) = app.get_window("main") {
        #[cfg(target_os = "macos")]
        let _ = w.set_badge_label(text.clone());
        #[cfg(target_os = "linux")]
        let _ = w.set_badge_count((total != 0).then_some(total as i64));
        let _ =
            w.set_title(&text.map_or_else(|| "MultiChat".into(), |s| format!("({s}) MultiChat")));
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Notification {
        token: String,
        title: String,
        body: String,
    },
    Unread {
        count: u32,
    },
    Hints {
        show: bool,
    },
    Media {
        active: bool,
    },
}
#[tauri::command]
pub async fn report(app: AppHandle, webview: Webview, event: Event) -> Result<()> {
    let id = webview
        .label()
        .strip_prefix("account-")
        .and_then(|s| s.parse::<Uuid>().ok())
        .ok_or("Origem inválida.")?;
    let hub = app.state::<Hub>();
    if !hub.running.lock().unwrap().loaded.contains_key(&id) {
        return Ok(());
    }
    match event {
        Event::Unread { count } => {
            let count = count.min(99999);
            if hub.running.lock().unwrap().unread.insert(id, count) != Some(count) {
                badges(&app);
                push(&app, "unread", json!({"id":id,"count":count}));
            }
        }
        Event::Notification { token, title, body } => {
            if token.len() > 32 || title.len() > 1000 || body.len() > 3000 {
                return Ok(());
            }
            if !hub.config.lock().unwrap().account(id)?.notifications {
                return Ok(());
            }
            // Serialize small bursts instead of dropping the second notification
            // in each 500 ms interval. Bound outstanding work per remote origin.
            let queue = {
                let mut r = hub.running.lock().unwrap();
                if !r.loaded.contains_key(&id) {
                    return Ok(());
                }
                let queue = r.notifications.entry(id).or_default();
                if Arc::strong_count(queue) > 64 {
                    return Err("Fila de notificações cheia.".into());
                }
                Arc::clone(queue)
            };
            let mut last = queue.lock().await;
            if let Some(sent) = *last {
                tokio::time::sleep_until((sent + Duration::from_millis(500)).into()).await;
            }
            if !hub
                .running
                .lock()
                .unwrap()
                .notifications
                .get(&id)
                .is_some_and(|q| Arc::ptr_eq(q, &queue))
            {
                return Ok(());
            }
            let name = {
                let config = hub.config.lock().unwrap();
                let account = config.account(id)?;
                if !account.notifications {
                    return Ok(());
                }
                account.name.clone()
            };
            *last = Some(Instant::now());
            #[cfg(all(feature = "native-qa", debug_assertions))]
            if webview
                .url()
                .is_ok_and(|url| url.host_str() == Some("127.0.0.1"))
            {
                // Stand in for the OS click exclusively on the disposable fixture.
                return webview
                    .eval(format!("window.__multichat.click({})", json!(token)))
                    .map_err(|e| e.to_string());
            }
            app.notification()
                .builder()
                .title(format!("{name} · {title}"))
                .body(body)
                .extra("account", id)
                .extra("token", token)
                .show()
                .map_err(|e| e.to_string())?;
        }
        Event::Hints { show } => {
            if hub.running.lock().unwrap().active == Some(id) {
                push(&app, "hints", json!(show))
            }
        }
        Event::Media { active } => {
            let mut running = hub.running.lock().unwrap();
            if !running.loaded.contains_key(&id) {
                return Ok(());
            }
            if active {
                running.capturing.insert(id);
                drop(running);
                #[cfg(any(target_os = "macos", windows))]
                crate::memory::restore(&app, id, false)?;
            } else if running.capturing.remove(&id) {
                running.loaded.insert(id, Instant::now());
            }
        }
    }
    Ok(())
}

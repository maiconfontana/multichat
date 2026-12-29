//! Reduce the cost of live WebViews without suspending scripts or connections.
use tauri::{AppHandle, Manager, Window};
#[cfg(any(target_os = "macos", windows))]
use {
    crate::{model::Running, Hub, Result},
    std::time::{Duration, Instant},
    uuid::Uuid,
};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{native_capture, register, restore};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::restore;

#[cfg(target_os = "linux")]
pub fn configure(view: &tauri::Webview) -> crate::Result<()> {
    use webkit2gtk::{
        CacheModel, HardwareAccelerationPolicy, SettingsExt, WebContextExt, WebViewExt,
    };
    let shell = view.label() == "shell";
    // Only the opt-in, disposable two-profile benchmark needs Wry defaults.
    #[cfg(all(feature = "native-qa", debug_assertions))]
    if std::env::var("MULTICHAT_QA_PHASE").as_deref() == Ok("memory-control") {
        return Ok(());
    }
    view.with_webview(move |native| {
        // A newly opened account can also change the shell's reported cache
        // model on WebKitGTK. Use one policy, but keep acceleration per view.
        let web = native.inner();
        if let Some(context) = web.context() {
            context.set_cache_model(CacheModel::DocumentBrowser);
        }
        if let Some(settings) = web.settings() {
            settings.set_enable_page_cache(false);
            if shell {
                settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
            }
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "macos", windows))]
impl Running {
    pub fn hidden_since(&self) -> Option<Instant> {
        self.tray_since
            .into_iter()
            .chain(self.minimized_since)
            .min()
    }

    pub fn can_reduce(&self, id: Uuid, now: Instant) -> bool {
        let Some(&loaded) = self.loaded.get(&id) else {
            return false;
        };
        // A tray transition is NOT a switch to another account. Keep 'active'
        // and its hibernation deadline intact, even after hours in the tray.
        let since = if self.active == Some(id) {
            let Some(hidden) = self.hidden_since() else {
                return false;
            };
            hidden.max(loaded)
        } else {
            loaded
        };
        !self.capturing.contains(&id)
            && !self.reduced.contains(&id)
            && now.saturating_duration_since(since) >= Duration::from_secs(15)
    }
}

pub fn hide_to_tray(window: &Window) {
    if window.hide().is_ok() {
        entered_tray(window.app_handle());
    }
}
pub fn entered_tray(_app: &AppHandle) {
    #[cfg(any(target_os = "macos", windows))]
    visibility(_app, true, true);
}

pub fn leave_tray(_app: &AppHandle) {
    #[cfg(any(target_os = "macos", windows))]
    visibility(_app, true, false);
}

#[cfg(any(target_os = "macos", windows))]
pub fn sync_minimized(window: &Window) {
    if let Ok(minimized) = window.is_minimized() {
        visibility(window.app_handle(), false, minimized);
    }
}

// The OS can restore a minimized window while it is still in the tray.
// Only transition on the first hide or the last reveal. Never change loaded.
#[cfg(any(target_os = "macos", windows))]
fn visibility(app: &AppHandle, tray: bool, hide: bool) {
    let (active, _has_rect) = {
        let hub = app.state::<Hub>();
        let mut r = hub.running.lock().unwrap();
        let was_hidden = r.hidden_since().is_some();
        let slot = if tray {
            &mut r.tray_since
        } else {
            &mut r.minimized_since
        };
        if hide {
            slot.get_or_insert_with(Instant::now);
        } else {
            *slot = None;
        }
        if was_hidden == r.hidden_since().is_some() {
            return;
        }
        (r.active, r.rect.is_some())
    };
    if let Some(id) = active.filter(|_| !hide) {
        let _ = restore(app, id, false);
    }
    #[cfg(windows)]
    {
        // WebView2 controllers don't inherit the parent HWND visibility.
        // Wry show/hide also sets ICoreWebView2Controller::IsVisible.
        let child = active.filter(|_| _has_rect).map(crate::label);
        for label in std::iter::once("shell").chain(child.as_deref()) {
            if let Some(v) = app.get_webview(label) {
                let _ = if hide { v.hide() } else { v.show() };
            }
        }
    }
}

#[cfg(any(target_os = "macos", windows))]
pub fn release_background(app: &AppHandle, now: Instant) -> Result<()> {
    let ids = {
        let hub = app.state::<Hub>();
        let r = hub.running.lock().unwrap();
        r.loaded
            .keys()
            .copied()
            .filter(|id| r.can_reduce(*id, now))
            .collect::<Vec<_>>()
    };
    if ids.is_empty() {
        return Ok(());
    }
    let handle = app.clone();
    app.run_on_main_thread(move || {
        for id in ids {
            #[cfg(target_os = "macos")]
            macos::reduce(&handle, id, now);
            #[cfg(windows)]
            windows::reduce(&handle, id, now);
        }
    })
    .map_err(|e| e.to_string())
}

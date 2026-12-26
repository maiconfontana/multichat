use crate::{label, Hub, Result};
use std::time::Instant;
use tauri::{AppHandle, Manager};
use uuid::Uuid;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows_core::Interface;

// A hint to WebView2, never TrySuspend. Older runtimes without interface 19
// keep working normally. The COM handles never leave the UI apartment.
fn request(app: &AppHandle, id: Uuid, reduce_at: Option<Instant>) -> Result<()> {
    let Some(view) = app.get_webview(&label(id)) else {
        return Ok(());
    };
    let handle = app.clone();
    view.with_webview(move |native| {
        let hub = handle.state::<Hub>();
        let target = {
            let r = hub.running.lock().unwrap();
            match reduce_at {
                Some(now) if r.can_reduce(id, now) => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                None if r.reduced.contains(&id) => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
                _ => return,
            }
        };
        // SAFETY: Tauri invokes this on the controller's owning thread.
        let Ok(web) = (unsafe { native.controller().CoreWebView2() })
            .and_then(|web| web.cast::<ICoreWebView2_19>())
        else {
            return;
        };
        if unsafe { web.SetMemoryUsageTargetLevel(target) }.is_ok() {
            let mut r = hub.running.lock().unwrap();
            if reduce_at.is_some() && r.loaded.contains_key(&id) {
                r.reduced.insert(id);
            } else {
                r.reduced.remove(&id);
            }
        }
    })
    .map_err(|e| e.to_string())
}
pub(super) fn reduce(app: &AppHandle, id: Uuid, now: Instant) {
    let _ = request(app, id, Some(now));
}

pub fn restore(app: &AppHandle, id: Uuid, _closing: bool) -> Result<()> {
    request(app, id, None)
}

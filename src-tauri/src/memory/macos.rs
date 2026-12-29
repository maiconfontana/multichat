//! Let WebKit discard the drawing resources of inactive accounts on macOS.
//! Wry still owns the WKWebView and its persistent per-account data store.
use crate::{Hub, Result};
use objc2::rc::{Retained, Weak};
use objc2_app_kit::NSView;
use objc2_web_kit::{WKMediaCaptureState, WKWebView};
use std::{cell::RefCell, collections::HashMap, time::Instant};
use tauri::{AppHandle, Manager, Webview};
use uuid::Uuid;

// AppKit objects never cross threads. Wry requires a window for with_webview
// and bounds calls, so register once while attached and restore before layout.
// Weak references cannot keep a closed account or its window alive.
struct Child {
    web: Weak<WKWebView>,
    parent: Weak<NSView>,
}
thread_local! {
    static CHILDREN: RefCell<HashMap<Uuid, Child>> = RefCell::new(HashMap::new());
}

pub fn register(view: &Webview, id: Uuid) -> Result<()> {
    view.with_webview(move |native| {
        // SAFETY: Tauri provides a live WKWebView on the AppKit main thread.
        let web = unsafe { &*native.inner().cast::<WKWebView>() };
        if let Some(parent) = unsafe { web.superview() } {
            CHILDREN.with_borrow_mut(|views| {
                views.insert(
                    id,
                    Child {
                        web: Weak::new(web),
                        parent: Weak::from_retained(&parent),
                    },
                )
            });
        }
    })
    .map_err(|e| e.to_string())
}
fn child(id: Uuid) -> Option<(Retained<WKWebView>, Retained<NSView>)> {
    CHILDREN.with_borrow(|views| {
        let view = views.get(&id)?;
        Some((view.web.load()?, view.parent.load()?))
    })
}

// Enqueued on the same event loop as Wry's bounds, visibility and close
// operations. Always restore the original parent, including on account removal.
pub fn restore(app: &AppHandle, id: Uuid, closing: bool) -> Result<()> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Some((web, parent)) = child(id) {
            // SAFETY: both objects are retained on their owning thread.
            if unsafe { web.superview().is_none() } {
                parent.addSubview(&web);
            }
        }
        handle
            .state::<Hub>()
            .running
            .lock()
            .unwrap()
            .reduced
            .remove(&id);
        if closing {
            CHILDREN.with_borrow_mut(|views| views.remove(&id));
        }
    })
    .map_err(|e| e.to_string())
}

fn capturing(web: &WKWebView) -> bool {
    // SAFETY: public WKWebView properties on the owning main thread. They
    // include muted devices and embedded frames. Screen/window state isn't
    // public on WKWebView, so media.js tracks those streams in every frame.
    unsafe {
        web.cameraCaptureState() != WKMediaCaptureState::None
            || web.microphoneCaptureState() != WKMediaCaptureState::None
    }
}

pub async fn native_capture(app: &AppHandle, id: Uuid) -> Result<bool> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(child(id).is_some_and(|(web, _)| capturing(&web)));
    })
    .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())
}

// This changes only the view hierarchy. The page, its event loop, storage
// and history all stay live. Never invoke page JS or clear website data here.
pub(super) fn reduce(app: &AppHandle, id: Uuid, now: Instant) {
    let Some((web, _parent)) = child(id) else {
        return;
    };
    if capturing(&web) {
        return;
    }
    {
        let hub = app.state::<Hub>();
        let mut r = hub.running.lock().unwrap();
        if !r.can_reduce(id, now) || (!web.isHidden() && r.hidden_since().is_none()) {
            return;
        }
        r.reduced.insert(id);
    }
    web.removeFromSuperview();
}

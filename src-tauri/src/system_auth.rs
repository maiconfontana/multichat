//! macOS owns the browser and delivers the callback directly to the session.
//! Do not register the ATP Suite URL scheme globally on the user's computer.
use crate::Result;
use block2::RcBlock;
use objc2::{
    define_class, msg_send, rc::Retained, runtime::ProtocolObject, AnyThread, DefinedClass,
    MainThreadOnly,
};
use objc2_authentication_services::{
    ASPresentationAnchor, ASWebAuthenticationPresentationContextProviding,
    ASWebAuthenticationSession,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSError, NSObject, NSObjectProtocol, NSString, NSURL,
};
use std::cell::RefCell;
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

define_class!(
    // SAFETY: NSObject has no additional subclass invariants. The retained
    // NSWindow (typed as ASPresentationAnchor by the bindings) stays on main.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<ASPresentationAnchor>]
    struct Anchor;

    unsafe impl NSObjectProtocol for Anchor {}
    unsafe impl ASWebAuthenticationPresentationContextProviding for Anchor {
        #[unsafe(method_id(presentationAnchorForWebAuthenticationSession:))]
        fn anchor(&self, _session: &ASWebAuthenticationSession) -> Retained<ASPresentationAnchor> {
            self.ivars().clone()
        }
    }
);

// The system holds its presentation context weakly. Keep both objects on the
// AppKit thread until completion, cancellation or the server's deadline.
struct Presentation {
    session: Retained<ASWebAuthenticationSession>,
    _anchor: Retained<Anchor>,
}
thread_local! {
    static ACTIVE: RefCell<Option<Presentation>> = const { RefCell::new(None) };
}

fn prepare(
    app: &AppHandle,
    address: &str,
    sender: mpsc::Sender<Result<String>>,
) -> Result<Presentation> {
    let mtm = MainThreadMarker::new().ok_or("Janela de autenticação indisponível.")?;
    let window = app.get_window("main").ok_or("Janela fechada.")?;
    let ptr = window.ns_window().map_err(|_| "Janela indisponível.")?;
    let url =
        NSURL::URLWithString(&NSString::from_str(address)).ok_or("URL de entrada inválida.")?;
    let callback = RcBlock::new(move |url: *mut NSURL, error: *mut NSError| {
        // SAFETY: AuthenticationServices owns both arguments through this call.
        let value = if error.is_null() {
            unsafe { url.as_ref() }
                .and_then(|s| s.absoluteString())
                .map(|s| s.to_string())
                .ok_or_else(|| "O navegador não devolveu uma resposta.".to_string())
        } else {
            Err("Entrada cancelada ou interrompida pelo navegador.".into())
        };
        let _ = sender.try_send(value);
    });
    // SAFETY: Tauri provides the underlying NSWindow on the main thread.
    // AuthenticationServices copies the completion block before returning.
    unsafe {
        let window =
            Retained::retain(ptr.cast::<ASPresentationAnchor>()).ok_or("Janela indisponível.")?;
        let anchor = Anchor::alloc(mtm).set_ivars(window);
        let anchor: Retained<Anchor> = msg_send![super(anchor), init];
        // The replacement initializer requires macOS 14.4. Support macOS 14.0 too.
        #[allow(deprecated)]
        let session = ASWebAuthenticationSession::initWithURL_callbackURLScheme_completionHandler(
            ASWebAuthenticationSession::alloc(),
            &url,
            Some(ns_string!("atpsuite")),
            RcBlock::as_ptr(&callback),
        );
        session.setPresentationContextProvider(Some(ProtocolObject::from_ref(&*anchor)));
        session.setPrefersEphemeralWebBrowserSession(false);
        Ok(Presentation {
            session,
            _anchor: anchor,
        })
    }
}

fn launch(app: &AppHandle, address: &str, sender: mpsc::Sender<Result<String>>) -> Result<()> {
    let browser = prepare(app, address, sender)?;
    // SAFETY: prepare constructed the session and anchor on the main thread.
    if !unsafe { browser.session.start() } {
        return Err("Não foi possível abrir o navegador do sistema.".into());
    }
    ACTIVE.replace(Some(browser));
    Ok(())
}

#[cfg(all(feature = "native-qa", debug_assertions))]
pub async fn check_browser(app: &AppHandle) -> Result<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let target = app.clone();
    app.run_on_main_thread(move || {
        let browser = prepare(&target, "https://suite.atp.run/", mpsc::channel(1).0);
        let _ = tx.send(browser.map(|browser| {
            // SAFETY: only checking availability on the AppKit thread. No sign-in.
            unsafe {
                browser.session.canStart() && !browser.session.prefersEphemeralWebBrowserSession()
            }
        }));
    })
    .map_err(|e| e.to_string())?;
    if !rx.await.map_err(|e| e.to_string())?? {
        return Err("macOS authentication unavailable".into());
    }
    Ok(())
}

pub async fn authorize(
    app: &AppHandle,
    url: String,
    deadline: std::time::Duration,
) -> Result<String> {
    let (tx, mut rx) = mpsc::channel(1);
    let target = app.clone();
    app.run_on_main_thread(move || {
        if let Err(e) = launch(&target, &url, tx.clone()) {
            let _ = tx.try_send(Err(e));
        }
    })
    .map_err(|_| "Não foi possível abrir a entrada do sistema.")?;
    let result = tokio::time::timeout(deadline, rx.recv()).await;
    let timeout = result.is_err();
    let _ = app.run_on_main_thread(move || {
        if let Some(active) = ACTIVE.take() {
            if timeout {
                // SAFETY: retained session, cancelled from the AppKit thread.
                unsafe { active.session.cancel() }
            }
        }
    });
    result
        .map_err(|_| "Pedido expirado. Tente entrar de novo.")?
        .ok_or("O navegador foi fechado.")?
}

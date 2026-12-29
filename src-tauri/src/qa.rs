// Only compiled in an opt-in debug build. Exercise the packaged UI, ACL,
// IPC and platform webviews against a disposable origin, without user data.
use super::*;
pub fn path() -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::var_os("MULTICHAT_QA_DIR")
        .ok_or_else(|| std::io::Error::other("Use npm run test:native"))?;
    Ok(std::path::PathBuf::from(dir).join("settings.json"))
}
async fn eval(view: &Webview, code: impl Into<String>) -> Result<Value> {
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    view.eval_with_callback(code.into(), move |s| {
        let _ = tx.try_send(s);
    })
    .map_err(|e| e.to_string())?;
    let raw = tokio::time::timeout(Duration::from_secs(4), rx.recv())
        .await
        .map_err(|_| "eval timeout")?
        .ok_or("eval failed")?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}
// Wry may defer scripts during the first navigation on macOS and drop the
// result callback. Read the public login page through WKWebView directly in
// this debug-only probe. Keep exercising Tauri IPC for the entire local test.
#[cfg(target_os = "macos")]
async fn probe_site(view: &Webview, script: &str) -> Result<Value> {
    use block2::RcBlock;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::WKWebView;
    let script = format!("JSON.stringify({script})");
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    view.with_webview(move |native| {
        let callback = RcBlock::new(move |value: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit owns the optional value for this callback. Copy
            // only NSString results before returning to the main run loop.
            let json = unsafe { value.as_ref() }
                .and_then(|v| v.downcast_ref::<NSString>())
                .map(|s| s.to_string());
            let _ = tx.try_send(json);
        });
        // SAFETY: Tauri provides a live view on its main thread. WebKit
        // copies the completion block when starting the evaluation.
        unsafe {
            let web = &*native.inner().cast::<WKWebView>();
            web.evaluateJavaScript_completionHandler(&NSString::from_str(&script), Some(&callback));
        }
    })
    .map_err(|e| e.to_string())?;
    let raw = tokio::time::timeout(Duration::from_secs(4), rx.recv())
        .await
        .map_err(|_| "WebKit timeout")?
        .flatten()
        .ok_or("navigation in progress")?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}
#[cfg(not(target_os = "macos"))]
async fn probe_site(view: &Webview, script: &str) -> Result<Value> {
    eval(view, script).await
}
// Compare the content of the native child to the local WebView, including
// the macOS title bar inset that a browser-only DOM test cannot see.
async fn check_geometry(app: &AppHandle, shell: &Webview) -> Result<()> {
    let id = app
        .state::<Hub>()
        .running
        .lock()
        .unwrap()
        .active
        .ok_or("no account")?;
    let view = app.get_webview(&label(id)).ok_or("missing child")?;
    let mut diagnostic = String::new();
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let width = shell
            .window()
            .inner_size()
            .map_err(|e| e.to_string())?
            .to_logical::<u32>(shell.window().scale_factor().map_err(|e| e.to_string())?)
            .width;
        let target = eval(shell,format!(
            "[((state.narrowShell && state.collapsed) ? {width} : innerWidth) - document.querySelector('nav').offsetWidth, innerHeight]"
        )).await?;
        let actual = eval(&view, "[innerWidth,innerHeight]").await?;
        let aligned = {
            #[cfg(target_os = "macos")]
            {
                let scale = shell.window().scale_factor().map_err(|e| e.to_string())?;
                let child = view.bounds().map_err(|e| e.to_string())?;
                let parent = shell.bounds().map_err(|e| e.to_string())?;
                let y = child.position.to_logical::<i32>(scale).y;
                let height = child.size.to_logical::<i32>(scale).height;
                let sidebar = app.state::<Hub>().running.lock().unwrap().sidebar_only;
                let expected = if sidebar {
                    child.position.to_logical::<u32>(scale).x
                } else {
                    width
                };
                y + height == parent.size.to_logical::<i32>(scale).height
                    && parent.size.to_logical::<u32>(scale).width == expected
                    && sidebar
                        == eval(shell, "state.collapsed")
                            .await?
                            .as_bool()
                            .unwrap_or_default()
            }
            #[cfg(not(target_os = "macos"))]
            {
                true
            }
        };
        diagnostic = format!("shell {target}, child {actual}, aligned {aligned}");
        if aligned && target == actual {
            println!("QA {diagnostic}");
            return Ok(());
        }
    }
    Err(diagnostic)
}
// Check actual engine properties in the disposable native windows.
#[cfg(any(target_os = "linux", windows))]
async fn check_policy(view: &Webview, _background: bool) -> Result<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    view.with_webview(move |native| {
        #[cfg(target_os = "linux")]
        let ok = {
            use webkit2gtk::{CacheModel, SettingsExt, WebContextExt, WebViewExt};
            let web = native.inner();
            web.context()
                .is_some_and(|ctx| ctx.cache_model() == CacheModel::DocumentBrowser)
                && web.settings().is_some_and(|s| !s.enables_page_cache())
        };
        #[cfg(windows)]
        let ok = {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW as LOW,
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL as NORMAL,
            };
            use windows_core::Interface;
            let mut level = NORMAL;
            let mut visible = windows_core::BOOL::default();
            // SAFETY: query the controller on the WebView2 thread.
            unsafe {
                let controller = native.controller();
                controller.IsVisible(&mut visible).is_ok()
                    && visible.as_bool() != _background
                    && controller
                        .CoreWebView2()
                        .and_then(|web| web.cast::<ICoreWebView2_19>())
                        .and_then(|web| web.MemoryUsageTargetLevel(&mut level))
                        .is_ok()
                    && level == if _background { LOW } else { NORMAL }
            }
        };
        let _ = tx.send(ok);
    })
    .map_err(|e| e.to_string())?;
    if tokio::time::timeout(Duration::from_secs(5), rx).await.ok() != Some(Ok(true)) {
        return Err("unexpected WebView memory policy".into());
    }
    Ok(())
}
async fn check_memory(app: &AppHandle, in_tray: bool) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{
            CacheModel, HardwareAccelerationPolicy, SettingsExt, WebContextExt, WebViewExt,
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.get_webview("shell")
            .ok_or("missing shell")?
            .with_webview(move |v| {
                let w = v.inner();
                let valid = w
                    .context()
                    .is_some_and(|c| c.cache_model() == CacheModel::DocumentBrowser)
                    && w.settings().is_some_and(|s| {
                        !s.enables_page_cache()
                            && s.hardware_acceleration_policy() == HardwareAccelerationPolicy::Never
                    });
                let _ = tx.send(valid);
            })
            .map_err(|e| e.to_string())?;
        if tokio::time::timeout(Duration::from_secs(5), rx).await.ok() != Some(Ok(true)) {
            return Err("unexpected shell memory policy".into());
        }
    }
    #[cfg(any(target_os = "macos", windows))]
    memory::release_background(app, Instant::now() + Duration::from_secs(30))?;
    let hub = app.state::<Hub>();
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(25)).await;
        let (active, loaded) = {
            let r = hub.running.lock().unwrap();
            if r.loaded.len() != 2 {
                continue;
            }
            let active = r.active.ok_or("missing selection")?;
            #[cfg(any(target_os = "macos", windows))]
            if r.reduced.len() != 1 + usize::from(in_tray) || r.reduced.contains(&active) != in_tray
            {
                continue;
            }
            (active, r.loaded.keys().copied().collect::<Vec<_>>())
        };
        if !loaded.contains(&active) {
            return Err("unexpected live account count".into());
        }
        #[cfg(any(target_os = "linux", windows))]
        for id in loaded {
            let view = app.get_webview(&label(id)).ok_or("missing live view")?;
            check_policy(&view, in_tray || id != active).await?;
        }
        return Ok(());
    }
    Err("memory policy transition timed out".into())
}
async fn run(app: &AppHandle) -> Result<()> {
    let shell = app.get_webview("shell").ok_or("shell missing")?;
    let mut ready = false;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if eval(&shell, "!!document.getElementById('startup')?.hidden")
            .await
            .unwrap_or_default()
            == true
        {
            ready = true;
            break;
        }
    }
    if !ready {
        return Err(format!(
            "startup: {:?}",
            eval(&shell, "document.body.innerText.slice(0,300)").await
        ));
    }
    let phase = std::env::var("MULTICHAT_QA_PHASE").unwrap();
    let base = std::env::var("MULTICHAT_QA_URL").unwrap();
    if !base.starts_with("http://127.0.0.1:") {
        return Err("invalid fixture".into());
    }
    shell
        .eval(format!(
            "window.qaPhase={};window.qaUrl={};\n{}",
            json!(phase),
            json!(base),
            include_str!("../../test/native-ui.js")
        ))
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut previous = String::new();
    let mut since = Instant::now();
    let mut failed = Vec::new();
    let mut last_probe = String::new();
    while start.elapsed() < Duration::from_secs(275) {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let status = eval(&shell, "window.qaResult || ''").await?;
        let status = status.as_str().unwrap_or("");
        // The UI can finish stepping through the sites even if one native
        // probe failed. Never announce a passing phase before checking both.
        if status == "PASS" && !failed.is_empty() {
            return Err(format!("Sem tela de login em {failed:?}"));
        }
        if status != previous {
            previous = status.to_owned();
            since = Instant::now();
            if status.starts_with("frame:") && phase == "restart" {
                let id = app
                    .state::<Hub>()
                    .running
                    .lock()
                    .unwrap()
                    .active
                    .ok_or("no active account")?;
                let view = app.get_webview(&label(id)).ok_or("missing account")?;
                let action = if status == "frame:start" {
                    "const f = document.createElement('iframe'); f.src = '/call'; document.body.append(f);"
                } else {
                    "frames[0].frames[0].postMessage('stop', location.origin);"
                };
                view.eval(format!(
                    "if (location.hostname === '127.0.0.1') {{ {action} }}"
                ))
                .map_err(|e| e.to_string())?;
            }
            if status.starts_with("trim:") {
                if status == "trim:tray" {
                    let window = shell.window();
                    memory::hide_to_tray(&window);
                    if window.is_visible().map_err(|e| e.to_string())? {
                        return Err("window still visible".into());
                    }
                    check_memory(app, true).await?;
                    memory::leave_tray(app);
                    window.show().map_err(|e| e.to_string())?;
                }
                check_memory(app, false).await?;
                shell
                    .eval("window.qaNext=true")
                    .map_err(|e| e.to_string())?;
            }
            if status.starts_with("ping:") && phase == "memory-soak" {
                let count = status[5..].parse::<u32>().map_err(|e| e.to_string())?;
                let id = {
                    let hub = app.state::<Hub>();
                    let r = hub.running.lock().unwrap();
                    *r.loaded
                        .keys()
                        .find(|id| Some(**id) != r.active)
                        .ok_or("no background account")?
                };
                let view = app.get_webview(&label(id)).ok_or("missing account")?;
                let sent = eval(&view, format!(r#"(() => {{
                    if (location.hostname !== '127.0.0.1' || Notification.permission !== 'granted') return false;
                    const n = new Notification('QA', {{data: {count}}});
                    n.onclick = () => {{ document.title = '(' + n.data + ') Received'; }};
                    return true;
                }})()"#)).await?;
                if sent != true {
                    return Err("background notification failed".into());
                }
            }
            if status == "notify:background" && phase == "first" {
                let id = {
                    let hub = app.state::<Hub>();
                    let running = hub.running.lock().unwrap();
                    running
                        .loaded
                        .keys()
                        .find(|id| Some(**id) != running.active)
                        .copied()
                        .ok_or("missing background profile")?
                };
                let view = app.get_webview(&label(id)).ok_or("missing child")?;
                let sent = eval(&view, r#"(() => {
                    if (location.hostname !== '127.0.0.1' || Notification.permission !== 'granted'
                        || localStorage.name !== 'alpha' || !document.cookie.includes('profile=alpha')) return false;
                    let received = 0;
                    for (let i = 0; i < 3; i++) {
                        const n = new Notification('QA', {data:i});
                        n.onclick = () => { document.title = '(' + (20 + ++received) + ') QA'; };
                    }
                    return true;
                })()"#).await?;
                if sent != true {
                    return Err("background profile lost data or permissions".into());
                }
            }
            println!("QA {phase} {status}");
            if status.starts_with("bounds:") {
                if status != "bounds:initial" {
                    let size = match status {
                        "bounds:resize" => (1050., 670.),
                        "bounds:width" => (1200., 670.),
                        _ => (1150., 730.),
                    };
                    shell
                        .window()
                        .set_size(tauri::LogicalSize::new(size.0, size.1))
                        .map_err(|e| e.to_string())?;
                }
                check_geometry(app, &shell).await?;
                #[cfg(target_os = "macos")]
                if status == "bounds:initial" && phase == "first" {
                    system_auth::check_browser(app).await?;
                    atp::check_cookie(app)?;
                    println!(
                        "QA macOS authentication available, isolated HttpOnly session verified"
                    );
                }
                shell
                    .eval("window.qaNext=true")
                    .map_err(|e| e.to_string())?;
            }
        }
        if status.starts_with("FAIL") {
            return Err(status.into());
        }
        if status == "PASS" {
            return Ok(());
        }
        if status.starts_with("inspect:") {
            let id = app
                .state::<Hub>()
                .running
                .lock()
                .unwrap()
                .active
                .ok_or("no active account")?;
            let view = app.get_webview(&label(id)).ok_or("child view missing")?;
            let diagnostic=probe_site(&view,r#"(()=>{try { return ({
                host:location.hostname,
                state:document.readyState,
                title:document.title.slice(0,100),
                text:(document.body?.innerText||'').trim().slice(0,350),
                bridge:!!window.__multichat,
                input:!!document.querySelector('input[type=email], input[name=loginfmt], input[type=tel]'),
                camera:!!navigator.mediaDevices?.getUserMedia,
                screen:!!navigator.mediaDevices?.getDisplayMedia
            }); } catch(e) {return {reason: String(e)}} })()"#).await.unwrap_or_else(|e|json!({"error":e}));
            let words = diagnostic["text"].to_string().to_lowercase();
            let markers: &[&str] = match status {
                "inspect:whatsapp" => &[
                    "qr code",
                    "código qr",
                    "escaneie",
                    "link with phone",
                    "número de telefone",
                ],
                "inspect:teams" => &[
                    "entrar em sua conta",
                    "sign in to your account",
                    "insira seu email",
                    "entrar na sua conta",
                    "email, phone",
                    "escolha uma conta",
                    "email, telefone",
                    "iniciar sessão",
                ],
                "inspect:telegram" => &[
                    "qr code",
                    "código qr",
                    "log in to telegram",
                    "entrar no telegram",
                ],
                "inspect:discord" => &["welcome back", "boas-vindas", "qr code", "acesso por qr"],
                "inspect:atpsuite" => &[
                    "entrar com",
                    "entrar no atp",
                    "sua conta",
                    "criar conta",
                    "sign in",
                ],
                "inspect:slack" => &[
                    "entrar no workspace",
                    "enter your workspace",
                    "find your workspace",
                    "entrar no slack",
                    "sign in to slack",
                    "faça login no slack",
                    "seu endereço de e-mail",
                    "enter your email",
                    "e-mail profissional",
                ],
                _ => &[],
            };
            let summary = diagnostic.to_string().to_lowercase();
            let blocked = [
                "sem suporte",
                "não suportad",
                "atualize o safari",
                "unsupported browser",
                "browser is not supported",
                "browser isn't supported",
                "update safari",
                "mude de navegador",
                "switch browsers",
                "oops",
            ]
            .iter()
            .any(|pattern| summary.contains(pattern));
            let ok = (status != "inspect:atpsuite" || diagnostic["host"] == "suite.atp.run")
                && diagnostic["bridge"] == true
                && !blocked
                && (diagnostic["input"] == true
                    || markers.iter().any(|pattern| words.contains(pattern)));
            if !ok && last_probe != summary {
                last_probe = summary;
                println!("PENDING {diagnostic}");
            }
            if !ok && since.elapsed() < Duration::from_secs(47) {
                continue;
            }
            println!("PAGE ok={ok} {diagnostic}");
            if !ok {
                failed.push(status.to_owned());
            }
            shell
                .eval("window.qaResult='next';window.qaNext=true;")
                .map_err(|e| e.to_string())?;
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
    }
    Err(format!("timeout: {previous}"))
}
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        match run(&app).await {
            Ok(()) => app.exit(0),
            Err(e) => {
                eprintln!("QA ERROR {e}");
                app.exit(1)
            }
        }
    });
}

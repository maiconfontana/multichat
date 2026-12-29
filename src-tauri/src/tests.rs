use super::*;
use crate::assistant::{extract, Context, Message, Preferences};
use crate::model::{safe_web_url, Service};
use std::fs;
use url::Url;

fn account(name: &str) -> Account {
    Account {
        id: Uuid::new_v4(),
        name: name.into(),
        service: Service::Whatsapp,
        url: Url::parse(Service::Whatsapp.home()).unwrap(),
        notifications: true,
        minutes: 60,
        avatar: None,
    }
}
fn settings() -> Settings {
    Settings {
        accounts: vec![account("Pessoal"), account("Trabalho"), account("Outro")],
        ..Settings::default()
    }
}
#[test]
fn account_media_preserves_browser_consent_and_notification_bridge() {
    use tauri::webview::{PermissionKind as Kind, PermissionResponse as Response};
    for kind in [Kind::Microphone, Kind::Camera, Kind::DisplayCapture] {
        assert_eq!(views::account_permission(kind), Response::Default);
    }
    assert_eq!(
        views::account_permission(Kind::Notifications),
        Response::Deny
    );
}
#[test]
fn known_services_are_canonical() {
    for service in [
        Service::Whatsapp,
        Service::Teams,
        Service::Telegram,
        Service::Discord,
        Service::Slack,
        Service::AtpSuite,
    ] {
        let mut a = account(" Serviço ");
        a.url = Url::parse("https://example.org").unwrap();
        a.service = service;
        a.validate().unwrap();
        assert_eq!(a.url.as_str(), service.home());
        assert_eq!(a.name, "Serviço");
    }
}
#[test]
fn atp_suite_keeps_the_official_origin_and_its_own_profile() {
    let mut a = account("ATP Suite");
    a.service = Service::AtpSuite;
    a.url = Url::parse("https://example.org/").unwrap();
    a.validate().unwrap();
    assert_eq!(a.url.as_str(), "https://suite.atp.run/");
    let data = serde_json::to_value(&a).unwrap();
    assert_eq!(data["service"], "atpsuite");
    let restored: Account = serde_json::from_value(data).unwrap();
    assert_eq!(restored.id, a.id);
    assert_eq!(restored.service, Service::AtpSuite);
    assert!(!restored.matches(Service::Whatsapp));
}
#[test]
fn url_policy() {
    for raw in [
        "javascript:alert(1)",
        "data:text/html,x",
        "file:///tmp/a",
        "http://unsafe.test",
        "https://a:b@test.com",
        "tauri://localhost",
        "http://tauri.localhost",
        "https://ipc.localhost",
        "https://tauri.localhost",
        "http://127.0.0.1.test:88",
    ] {
        assert!(!safe_web_url(&Url::parse(raw).unwrap()), "{raw}");
    }
    for raw in [
        "https://example.com/foo",
        "http://localhost:3000",
        "http://127.0.0.1:3434",
    ] {
        assert!(safe_web_url(&Url::parse(raw).unwrap()), "{raw}");
    }
}
#[test]
fn limits() {
    for invalid in ["", "  ", "ab\nd"] {
        assert!(account(invalid).validate().is_err())
    }
    let mut a = account("A");
    a.minutes = 1441;
    assert!(a.validate().is_err());
    a.minutes = 0;
    a.avatar = Some("data:image/png;base64,QUJD".into());
    assert!(a.validate().is_err());
    a.avatar = Some("data:image/png;base64,iVBORw0KGgo=".into());
    a.validate().unwrap();
}
#[test]
fn reorder_is_a_permutation() {
    let mut s = settings();
    let mut ids = s.accounts.iter().map(|a| a.id).collect::<Vec<_>>();
    assert!(s.reorder(&ids[0..2]).is_err());
    assert!(s.reorder(&[ids[0], ids[0], ids[2]]).is_err());
    assert!(s.reorder(&[ids[0], ids[1], Uuid::new_v4()]).is_err());
    ids.reverse();
    s.reorder(&ids).unwrap();
    assert_eq!(s.accounts[0].name, "Outro");
}
#[test]
fn switching_keeps_runtime_state_and_omits_profile_payloads() {
    let mut r = Running::default();
    let now = Instant::now();
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    r.activate(a, now);
    r.activate(b, now);
    r.capturing.insert(a);
    r.unread.insert(a, 8);
    let delta = r.selection();
    let changed = &delta["selection"];
    assert_eq!(changed["active"], json!(b));
    assert_eq!(changed["loaded"].as_array().unwrap().len(), 2);
    assert_eq!(changed["capturing"], json!([a]));
    assert_eq!(changed["unread"][a.to_string()], 8);
    assert!(changed.get("accounts").is_none());
    assert!(delta.to_string().len() < 400);
}
#[cfg(any(target_os = "macos", windows))]
#[test]
fn tray_grace_never_hibernates_the_selected_account() {
    let s = settings();
    let id = s.accounts[0].id;
    let mut r = Running::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    r.activate(id, start);
    r.tray_since = Some(at(600));
    assert!(!r.can_reduce(id, at(614)));
    assert!(r.can_reduce(id, at(615)));
    assert!(r.due(&s, at(86400)).is_empty());
    r.capturing.insert(id);
    assert!(!r.can_reduce(id, at(650)));
    r.capturing.clear();
    r.tray_since = None;
    assert!(!r.can_reduce(id, at(651)));
    assert_eq!(r.active, Some(id));
    assert_eq!(r.loaded[&id], start);
}
#[test]
fn switching_restarts_only_the_departing_accounts_deadline() {
    let mut s = settings();
    let (whatsapp, suite) = (s.accounts[0].id, s.accounts[1].id);
    s.accounts[0].minutes = 120;
    s.accounts[1].service = Service::AtpSuite;
    s.accounts[1].url = Url::parse(Service::AtpSuite.home()).unwrap();
    s.accounts[1].minutes = 60;
    let mut r = Running::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    r.activate(suite, start);
    r.activate(whatsapp, at(10));
    r.unread.insert(suite, 1);
    assert!(r.due(&s, at(3609)).is_empty());
    assert_eq!(r.due(&s, at(3610)), vec![suite]);
    r.close(suite, &s);
    r.activate(suite, at(4000));
    r.unread.insert(whatsapp, 2);
    assert!(r.due(&s, at(11199)).is_empty());
    r.capturing.insert(whatsapp);
    assert!(r.due(&s, at(11200)).is_empty());
    r.capturing.remove(&whatsapp);
    assert_eq!(r.due(&s, at(11200)), vec![whatsapp]);
    assert_eq!(r.active, Some(suite));
    assert!(s.accounts.iter().all(|a| a.notifications));
}
#[test]
fn deadline_only_applies_to_background_accounts() {
    let mut s = settings();
    let mut r = Running::default();
    let now = Instant::now();
    s.accounts[0].minutes = 1;
    s.accounts[2].minutes = 0;
    let a = s.accounts[0].id;
    r.activate(a, now);
    assert!(r.due(&s, now + Duration::from_secs(4000)).is_empty());
    r.activate(s.accounts[2].id, now + Duration::from_secs(4001));
    r.activate(s.accounts[1].id, now + Duration::from_secs(4002));
    assert!(r.due(&s, now + Duration::from_secs(4060)).is_empty());
    assert_eq!(r.due(&s, now + Duration::from_secs(4061)), vec![a]);
    r.capturing.insert(a);
    assert!(r.due(&s, now + Duration::from_secs(9999)).is_empty());
}
#[cfg(any(target_os = "macos", windows))]
#[test]
fn memory_maintenance_preserves_custom_deadlines_and_capture() {
    let mut s = settings();
    let (a, b, c) = (s.accounts[0].id, s.accounts[1].id, s.accounts[2].id);
    s.accounts[0].minutes = 120;
    s.accounts[1].minutes = 60;
    s.accounts[2].minutes = 0;
    let mut r = Running::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    assert!(!r.can_reduce(a, at(60)));
    r.activate(a, start);
    r.activate(b, start);
    r.activate(c, start);
    assert!(!r.can_reduce(c, at(7200)));
    assert!(!r.can_reduce(a, at(14)));
    assert!(r.can_reduce(a, at(15)));
    r.capturing.insert(b);
    assert!(!r.can_reduce(b, at(20)));
    r.capturing.remove(&b);
    r.reduced.insert(a);
    assert!(!r.can_reduce(a, at(620)));
    r.unread.insert(a, 7);
    assert!(r.can_reduce(b, at(20)));
    r.reduced.insert(b);
    assert_eq!(r.loaded.len(), 3);
    assert_eq!(r.unread[&a], 7);
    assert_eq!(r.active, Some(c));
    assert!(r.due(&s, at(3599)).is_empty());
    assert_eq!(r.due(&s, at(3600)), vec![b]);
    assert_eq!(r.due(&s, at(7199)), vec![b]);
    assert_eq!(r.due(&s, at(7200)), vec![a, b]);
    r.close(a, &s);
    assert!(!r.reduced.contains(&a));
    r.activate(b, at(7300));
    assert!(r.due(&s, at(20000)).is_empty());
    assert!(s.accounts.iter().all(|a| a.notifications));
}
#[cfg(any(target_os = "macos", windows))]
#[test]
fn minimizing_and_tray_do_not_shift_account_deadlines() {
    let mut s = settings();
    let (a, b) = (s.accounts[0].id, s.accounts[1].id);
    s.accounts[0].minutes = 120;
    s.accounts[1].minutes = 60;
    let mut r = Running::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    r.activate(b, start);
    r.activate(a, start);
    r.minimized_since = Some(at(30));
    assert!(!r.can_reduce(a, at(44)));
    r.tray_since = Some(at(38));
    assert!(r.can_reduce(a, at(45)));
    r.capturing.insert(a);
    assert!(!r.can_reduce(a, at(60)));
    r.capturing.clear();
    r.minimized_since = None;
    assert!(r.can_reduce(a, at(61)));
    r.tray_since = None;
    assert!(!r.can_reduce(a, at(9000)));
    assert!(r.due(&s, at(3599)).is_empty());
    assert_eq!(r.due(&s, at(3600)), vec![b]);
    assert_eq!(r.due(&s, at(7200)), vec![b]);
    assert_eq!(r.active, Some(a));
}
#[test]
fn close_only_returns_to_a_loaded_account() {
    let s = settings();
    let mut r = Running::default();
    let now = Instant::now();
    for a in &s.accounts[1..] {
        r.activate(a.id, now)
    }
    let last = s.accounts[2].id;
    r.unread.insert(last, 7);
    r.close(last, &s);
    assert_eq!(r.active, Some(s.accounts[1].id));
    assert!(r.unread.is_empty());
    r.close(s.accounts[1].id, &s);
    assert!(r.active.is_none());
    r.activate(last, now);
    assert_eq!(r.active, Some(last));
}
#[test]
fn persistence_rejects_duplicate_and_pending_profile_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    let mut s = settings();
    s.write(&path).unwrap();
    assert_eq!(
        Settings::read(&path).unwrap().accounts[1].id,
        s.accounts[1].id
    );
    s.cleanup.push(s.accounts[0].id);
    s.write(&path).unwrap();
    assert!(Settings::read(&path).is_err());
    s.cleanup.clear();
    s.accounts[1].id = s.accounts[0].id;
    s.write(&path).unwrap();
    assert!(Settings::read(&path).is_err());
}
#[test]
fn failed_writes_do_not_mutate_live_state() {
    let tmp = tempfile::tempdir().unwrap();
    let hub = Hub {
        config: Mutex::new(settings()),
        running: Mutex::default(),
        serial: tokio::sync::Mutex::new(()),
        file: tmp.path().into(),
        legacy: None,
    };
    assert!(hub
        .commit(|s| {
            s.accounts.clear();
            Ok(())
        })
        .is_err());
    assert_eq!(hub.config.lock().unwrap().accounts.len(), 3);
    let id = hub.config.lock().unwrap().accounts[0].id;
    assert!(hub.remember_active(id).is_err());
    assert!(hub.config.lock().unwrap().last.is_none());
}
#[test]
fn damaged_config_is_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings.json");
    fs::write(&file, "{bad}").unwrap();
    assert!(Settings::read(&file).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "{bad}");
}
#[test]
fn imports_only_selected_fields_and_remaps_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config.json");
    let input = json!({"accounts":[{"id":"old1","name":"Trabalho","notifications":{"enabled":false},"suspend":{"enabled":false}},
        {"id":"old2","name":"Empresa","type":"custom","url":"https://teams.microsoft.com/v2/","suspend":{"afterMinutes":90}}],
        "sidebarCollapsed":true,"trayEnabled":false,"darkMode":true,"deeplinkPreferred":{"whatsapp":"old1"},
        "assistant":{"gateway":{"baseUrl":"https://private.test"},"apiKey":"do-not-copy","profiles":[{"id":"sales","name":"Vendas","systemPrompt":"Seja breve."}],"defaultProfileId":"sales"}});
    fs::write(&file, input.to_string()).unwrap();
    let mut s = Settings::default();
    s.import(&file).unwrap();
    assert!(s.imported && s.collapsed && !s.tray && s.dark);
    assert_eq!(s.accounts.len(), 2);
    assert!(!s.accounts[0].notifications);
    assert_eq!(s.accounts[0].minutes, 0);
    assert_eq!(s.accounts[1].minutes, 90);
    assert!(s.accounts[1].matches(Service::Teams));
    assert_eq!(s.preferred[&Service::Whatsapp], s.accounts[0].id);
    assert_eq!(s.assistant.default_profile, "sales");
    let saved = serde_json::to_string(&s).unwrap();
    assert!(!saved.contains("do-not-copy") && !saved.contains("private.test"));
    assert!(s.import(&file).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), input.to_string());
}
#[test]
fn import_is_atomic_and_does_not_follow_unsafe_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config.json");
    for invalid in ["../name", "a", ""] {
        fs::write(
            &file,
            json!({"accounts":[{"id":"a","name":"A"},{"id":invalid,"name":"B"}]}).to_string(),
        )
        .unwrap();
        let mut s = Settings::default();
        assert!(s.import(&file).is_err());
        assert!(s.accounts.is_empty());
    }
}
#[test]
fn links_to_whatsapp() {
    for (raw, want) in [
        (
            "whatsapp://send?phone=5511987654321&text=oi%20time",
            "https://web.whatsapp.com/send?phone=5511987654321&text=oi+time",
        ),
        (
            "https://wa.me/+5511987654321?text=oi",
            "https://web.whatsapp.com/send?phone=5511987654321&text=oi",
        ),
        (
            "https://chat.whatsapp.com/AbCdEf123",
            "https://chat.whatsapp.com/AbCdEf123",
        ),
        ("whatsapp://chat", "https://web.whatsapp.com/"),
        (
            "whatsapp://send?phone=12&text=oi",
            "https://web.whatsapp.com/send?text=oi",
        ),
    ] {
        let link = links::parse(raw).unwrap();
        assert_eq!(link.service, Service::Whatsapp);
        assert_eq!(link.url.as_str(), want);
    }
}
#[test]
fn teams_links_preserve_escaped_meeting_and_context() {
    let path = "/l/meetup-join/19%3ameeting_abc/0?context=%7b%7d#frag";
    for scheme in ["msteams", "ms-teams", "https"] {
        let link = links::parse(&format!("{scheme}://teams.microsoft.com{path}")).unwrap();
        assert_eq!(link.service, Service::Teams);
        assert_eq!(
            link.url.as_str(),
            format!("https://teams.microsoft.com{path}")
        );
    }
    assert_eq!(
        links::parse("ms-teams://teams.live.com/meet/123")
            .unwrap()
            .url
            .as_str(),
        "https://teams.live.com/meet/123"
    );
    assert_eq!(
        links::parse("https://teams.microsoft.com/")
            .unwrap()
            .url
            .as_str(),
        Service::Teams.home()
    );
}
#[test]
fn rejects_untrusted_links() {
    for raw in [
        "",
        "file:///tmp/x",
        "javascript:1",
        "https://evil.example/wa.me/55555",
        "https://teams.live.com.evil.example",
        "https://wa.me@evil.example/55555",
        "https://user@wa.me/55555",
        "https://wa.me:4500/55555",
    ] {
        assert!(links::parse(raw).is_none(), "{raw}");
    }
}
#[test]
fn gateway_rejects_insecure_urls_and_secret_headers() {
    for url in [
        "http://vendor.test",
        "https://vendor.test/?key=secret",
        "https://user:pass@vendor.test",
        "file:///dev/null",
    ] {
        let mut g = Preferences::default().gateway;
        g.base_url = url.into();
        assert!(g.validate().is_err())
    }
    for (key, value) in [
        ("cOOkie", "abc"),
        ("Authorization", "Bearer"),
        ("X-Api-Key", "test"),
        ("X_Password", "abc"),
        ("Host", "else.test"),
        ("X-Test", "a\nb"),
    ] {
        let mut g = Preferences::default().gateway;
        g.extra_headers.insert(key.into(), value.into());
        assert!(g.validate().is_err());
    }
    let mut g = Preferences::default().gateway;
    g.extra_headers.insert("X-Project".into(), "test".into());
    g.validate().unwrap();
}
#[test]
fn gateway_modes_and_web_search() {
    let mut g = Preferences::default().gateway;
    let body = g.body("sys", "input", true).unwrap();
    assert_eq!(body["tools"][0]["type"], "web_search_preview");
    g.web_search_capable = false;
    assert!(g.body("sys", "input", true).is_err());
    g.api_mode = "chat-completions".into();
    g.web_search_capable = true;
    assert!(g.body("sys", "input", true).is_err());
    let chat = g.body("sys", "input", false).unwrap();
    assert_eq!(chat["messages"][1]["content"], "input");
    assert!(chat.get("tools").is_none())
}
#[test]
fn gateways_read_both_formats_and_handle_empty_or_long_answers() {
    assert_eq!(
        extract(&json!({"choices":[{"message":{"content":" OK "}}]})).unwrap(),
        "OK"
    );
    assert_eq!(extract(&json!({"output":[{"content":[{"type":"output_text","text":"abc"},{"type":"text","text":"def"}]}]})).unwrap(),"abc\ndef");
    assert!(extract(&json!({"output_text":" "})).is_err());
    assert_eq!(
        extract(&json!({"output_text":"ã".repeat(9000)}))
            .unwrap()
            .chars()
            .count(),
        8000
    )
}
#[test]
fn prompt_limits_and_direction() {
    let mut ctx = Context {
        conversation_id: "abc".into(),
        title: "Vendas".into(),
        messages: vec![],
    };
    assert!(ctx.prompt("").is_err());
    for i in 0..34 {
        ctx.messages.push(Message {
            direction: "in".into(),
            text: format!("msg-{i};"),
        })
    }
    ctx.messages.push(Message {
        direction: "out".into(),
        text: "última".into(),
    });
    let p = ctx.prompt("responda").unwrap();
    assert!(
        !p.contains("msg-4;") && p.contains("msg-5;") && p.contains("Você") && p.contains("última")
    );
    for message in &mut ctx.messages {
        message.text = "ç".repeat(3000)
    }
    assert_eq!(ctx.prompt("").unwrap().matches('ç').count(), 24000);
}
#[test]
fn invalid_or_removed_profiles() {
    let mut p = Preferences::default();
    p.selections.insert("a:123".into(), "missing".into());
    p.validate().unwrap();
    assert!(p.selections.is_empty());
    p.profiles.push(p.profiles[0].clone());
    assert!(p.validate().is_err());
    p.profiles.clear();
    assert!(p.validate().is_err());
}
#[tokio::test]
async fn gateway_auth_and_no_redirect() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut g = Preferences::default().gateway;
    g.base_url = format!("http://{}", server.local_addr().unwrap());
    g.validate().unwrap();
    let fixture = std::thread::spawn(move || {
        for (endpoint, status, content) in [
            ("/responses", "200 OK", r#"{"output_text":"Tudo certo"}"#),
            (
                "/chat/completions",
                "302 Found\r\nLocation: http://127.0.0.1:1/",
                "",
            ),
        ] {
            let (mut stream, _) = server.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap();
            let text = String::from_utf8_lossy(&buf[..n]);
            assert!(text.starts_with(&format!("POST {endpoint} ")));
            assert!(text
                .to_lowercase()
                .contains("authorization: bearer fixture"));
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{content}",
                content.len()
            )
            .unwrap();
        }
    });
    assert_eq!(
        g.request("fixture", "sys", "in", false).await.unwrap(),
        "Tudo certo"
    );
    g.api_mode = "chat-completions".into();
    assert!(g
        .request("fixture", "sys", "in", false)
        .await
        .unwrap_err()
        .contains("302"));
    fixture.join().unwrap()
}

#[test]
fn deferred_cleanup_never_touches_live_profiles() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings.json");
    let mut s = settings();
    let deleted = s.accounts.pop().unwrap().id;
    s.verify_cleanup = vec![deleted];
    s.write(&file).unwrap();
    let next = Settings::read(&file).unwrap();
    assert_eq!(next.cleanup, vec![deleted]);
    assert!(next.verify_cleanup.is_empty());
    s.verify_cleanup.push(s.accounts[0].id);
    s.write(&file).unwrap();
    assert!(Settings::read(&file).is_err());
}

#[test]
#[ignore = "requires an explicitly selected legacy settings file"]
fn inspect_legacy_read_only() {
    let path = std::path::PathBuf::from(std::env::var_os("MULTICHAT_LEGACY_CHECK").unwrap());
    let before = fs::read(&path).unwrap();
    let data: Value = serde_json::from_slice(&before).unwrap();
    let mut s = Settings::default();
    s.import(&path).unwrap();
    let old = data["accounts"].as_array().unwrap();
    assert_eq!(s.accounts.len(), old.len());
    for (a, b) in old.iter().zip(&s.accounts) {
        assert!(a["name"].as_str().unwrap().trim() == b.name);
        assert_eq!(a["notifications"]["enabled"] != false, b.notifications);
    }
    assert!(s.assistant.credential.is_none());
    assert!(fs::read(path).unwrap() == before);
    println!(
        "Importação em memória confirmada para {} cadastros.",
        s.accounts.len()
    );
}

//! ATP Suite's native desktop login via the macOS authentication session.
//! The verifier and the exchanged session never cross the shell IPC boundary.
use crate::{
    label, model::Service, show, system_auth, AppHandle, Hub, Manager, Result, Uuid, Webview,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use cookie::{Cookie, SameSite};
use reqwest::{header, Client, Response};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

const ORIGIN: &str = "https://suite.atp.run";
const CHANGED: &str = "A conta mudou durante a entrada. Selecione o ATP Suite e tente de novo.";
const INVALID: &str = "O ATP Suite devolveu uma resposta inválida. Tente entrar de novo.";
const CONNECTION: &str =
    "Não foi possível conectar ao ATP Suite. Verifique a conexão e tente de novo.";
const STORAGE: &str = "Não foi possível salvar a sessão neste perfil.";
static IN_PROGRESS: Mutex<()> = Mutex::const_new(());

fn urlsafe(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Flow {
    flow_id: String,
    login_url: String,
    expires_at: u64,
}

impl Flow {
    fn remaining(&self) -> Result<Duration> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| INVALID)?
            .as_millis() as u64;
        let ttl = self.expires_at.saturating_sub(now);
        if !urlsafe(&self.flow_id, 32)
            || self.login_url != format!("{ORIGIN}/?native={}", self.flow_id)
        {
            return Err(INVALID.into());
        }
        if !(1..=605_000).contains(&ttl) {
            return Err(
                "A solicitação expirou. Confira o relógio do Mac e tente novamente.".into(),
            );
        }
        Ok(Duration::from_millis(ttl.min(600_000)))
    }

    fn code<'a>(&self, callback: &'a str) -> Result<&'a str> {
        self.remaining()?;
        let prefix = format!("atpsuite://auth/callback?flow={}&code=", self.flow_id);
        callback
            .strip_prefix(&prefix)
            .filter(|s| urlsafe(s, 43))
            .ok_or_else(|| INVALID.into())
    }
}

struct Attempt {
    client: Client,
    verifier: String,
    flow: Flow,
}

async fn post(client: &Client, path: &str, body: Value) -> Result<Response> {
    let response = client
        .post(format!("{ORIGIN}/api/auth/native/{path}"))
        .header(header::ORIGIN, ORIGIN)
        .header(header::ACCEPT, "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|_| CONNECTION)?;
    match response.status().as_u16() {
        200..=299 => Ok(response),
        403 | 404 | 410 => {
            Err("Solicitação recusada ou expirada. Inicie a entrada novamente.".into())
        }
        429 => Err("Muitas tentativas. Aguarde um minuto e tente novamente.".into()),
        _ => Err("O login pelo navegador está indisponível no ATP Suite.".into()),
    }
}

impl Attempt {
    async fn start(previous: Option<&str>) -> Result<Self> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("MultiChat/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| CONNECTION)?;
        // A cookie can outlive the server session. Only an explicit 401
        // allows replacing it, never a timeout or a failed permissions check.
        if let Some(sid) = previous {
            let status = client
                .get(format!("{ORIGIN}/api/auth/me"))
                .header(header::COOKIE, format!("sid={sid}"))
                .send()
                .await
                .map_err(|_| CONNECTION)?
                .status();
            if status.is_success() {
                return Err("Este perfil já está conectado. Para usar outra conta, crie um perfil ATP Suite ou saia da conta atual.".into());
            }
            if status != reqwest::StatusCode::UNAUTHORIZED {
                return Err(CONNECTION.into());
            }
        }
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| "Não foi possível iniciar a autenticação.")?;
        let verifier = URL_SAFE_NO_PAD.encode(bytes);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let flow = post(&client,"start",json!({
            "platform":"desktop","deviceName":"MultiChat macOS","appVersion":env!("CARGO_PKG_VERSION"),
            "challenge":challenge,"desktopCookie":true,
        })).await?.json::<Flow>().await.map_err(|_| INVALID)?;
        let attempt = Self {
            client,
            verifier,
            flow,
        };
        if let Err(error) = attempt.flow.remaining() {
            if urlsafe(&attempt.flow.flow_id, 32) {
                let _ = attempt.cancel().await;
            }
            return Err(error);
        }
        Ok(attempt)
    }

    async fn cancel(&self) -> Result<()> {
        post(
            &self.client,
            "cancel",
            json!({"flowId":self.flow.flow_id,"verifier":self.verifier}),
        )
        .await?;
        Ok(())
    }

    async fn authorize(&self, app: &AppHandle, profile: &Profile) -> Result<()> {
        profile.checked_view(app)?;
        let callback =
            system_auth::authorize(app, self.flow.login_url.clone(), self.flow.remaining()?)
                .await?;
        let code = self.flow.code(&callback)?;
        profile.checked_view(app)?;
        let response = post(
            &self.client,
            "desktop/exchange",
            json!({
                "flowId":self.flow.flow_id,"code":code,"verifier":self.verifier,
            }),
        )
        .await?;
        let issued = session_cookie(response.headers())?;
        #[derive(Deserialize)]
        struct Exchange {
            ok: bool,
        }
        let result = match response.json::<Exchange>().await {
            Ok(Exchange { ok: true }) => profile.commit(app, &issued).await,
            _ => Err(INVALID.into()),
        };
        if result.is_err() {
            // Revoke only this newly issued session if the target disappeared.
            let _ = self
                .client
                .post(format!("{ORIGIN}/api/auth/logout"))
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, format!("sid={}", issued.value()))
                .json(&json!({}))
                .send()
                .await;
        }
        result
    }
}

fn secure(cookie: &Cookie<'_>) -> bool {
    cookie.name() == "sid"
        && urlsafe(cookie.value(), 32)
        && cookie.path() == Some("/")
        && cookie.secure() == Some(true)
        && cookie.http_only() == Some(true)
        && cookie.same_site() == Some(SameSite::Lax)
}

fn session_cookie(headers: &header::HeaderMap) -> Result<Cookie<'static>> {
    let mut values = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter(|v| v.starts_with("sid="));
    let mut sid = Cookie::parse(values.next().ok_or(INVALID)?.to_owned()).map_err(|_| INVALID)?;
    if values.next().is_some()
        || !secure(&sid)
        || sid.domain().is_some()
        || !sid
            .max_age()
            .is_some_and(|t| (1..=366 * 86400).contains(&t.whole_seconds()))
    {
        return Err(INVALID.into());
    }
    // The WKHTTPCookieStore setter takes a host, not a response URL.
    sid.set_domain("suite.atp.run");
    Ok(sid)
}

fn current(view: &Webview) -> Result<Option<Cookie<'static>>> {
    Ok(view
        .cookies_for_url(Service::AtpSuite.home().parse().unwrap())
        .map_err(|_| STORAGE)?
        .into_iter()
        .find(|c| c.name() == "sid" && c.path() == Some("/")))
}

fn save(view: &Webview, sid: &Cookie<'static>) -> Result<()> {
    view.set_cookie(sid.clone()).map_err(|_| STORAGE)?;
    if !current(view)?.is_some_and(|c| secure(&c) && c.value() == sid.value()) {
        return Err(STORAGE.into());
    }
    Ok(())
}

// Activation time changes even if the user closes and reopens the same UUID.
#[derive(PartialEq)]
struct Profile {
    id: Uuid,
    activation: Instant,
    previous: Option<String>,
}
impl Profile {
    fn from_running(id: Uuid, running: &crate::Running, previous: Option<String>) -> Result<Self> {
        if running.active != Some(id) {
            return Err(CHANGED.into());
        }
        Ok(Self {
            id,
            activation: *running.loaded.get(&id).ok_or(CHANGED)?,
            previous,
        })
    }

    fn selected(app: &AppHandle, id: Uuid) -> Result<(Self, Webview)> {
        let hub = app.state::<Hub>();
        if hub.config.lock().unwrap().account(id)?.service != Service::AtpSuite {
            return Err(CHANGED.into());
        }
        let view = app.get_webview(&label(id)).ok_or(CHANGED)?;
        let previous = match current(&view)? {
            Some(cookie) if secure(&cookie) => Some(cookie.value().to_owned()),
            Some(_) => return Err(
                "Há uma sessão inesperada neste perfil. Crie outro perfil ATP Suite para entrar."
                    .into(),
            ),
            None => None,
        };
        let profile = Self::from_running(id, &hub.running.lock().unwrap(), previous)?;
        Ok((profile, view))
    }

    fn checked_view(&self, app: &AppHandle) -> Result<Webview> {
        let (profile, view) = Self::selected(app, self.id)?;
        if profile != *self {
            return Err(CHANGED.into());
        }
        Ok(view)
    }

    async fn commit(&self, app: &AppHandle, sid: &Cookie<'static>) -> Result<()> {
        let hub = app.state::<Hub>();
        let _guard = hub.serial.lock().await;
        let view = self.checked_view(app)?;
        let result = save(&view, sid).and_then(|()| {
            view.navigate(Service::AtpSuite.home().parse().unwrap())
                .map_err(|_| STORAGE.into())
        });
        if result.is_err() && current(&view)?.is_some_and(|c| c.value() == sid.value()) {
            let _ = view.delete_cookie(sid.clone());
        }
        result
    }
}

pub async fn login(app: &AppHandle, id: Uuid) -> Result<()> {
    let _guard = IN_PROGRESS
        .try_lock()
        .map_err(|_| "Uma entrada já está em andamento.")?;
    let (profile, _) = Profile::selected(app, id)?;
    let attempt = Attempt::start(profile.previous.as_deref()).await?;
    let result = attempt.authorize(app, &profile).await;
    if result.is_err() {
        let _ = attempt.cancel().await;
    }
    show(app);
    result
}

#[cfg(any(test, all(feature = "native-qa", debug_assertions)))]
const FIXTURE: &str =
    "sid=0123456789abcdef0123456789abcdef; Max-Age=7776000; Path=/; HttpOnly; Secure; SameSite=Lax";

#[cfg(all(feature = "native-qa", debug_assertions))]
pub fn check_cookie(app: &AppHandle) -> Result<()> {
    let hub = app.state::<Hub>();
    let id = hub.running.lock().unwrap().active.ok_or(CHANGED)?;
    let view = app.get_webview(&label(id)).ok_or(CHANGED)?;
    if view.url().map_err(|_| CHANGED)?.host_str() != Some("127.0.0.1")
        || current(&view)?.is_some()
        || Profile::selected(app, id).is_ok()
    {
        return Err("Expected a disposable non-ATP profile".into());
    }
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        header::HeaderValue::from_static(FIXTURE),
    );
    let sid = session_cookie(&headers)?;
    save(&view, &sid)?;
    if current(&view)?.and_then(|s| s.expires_datetime()).is_none() {
        return Err("Cookie lifetime lost".into());
    }
    view.delete_cookie(sid).map_err(|_| STORAGE)?;
    if current(&view)?.is_some() {
        return Err("Fixture cookie still present".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Flow {
        let flow_id = "A_9-".repeat(8);
        let expires_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
            + 60_000;
        Flow {
            login_url: format!("{ORIGIN}/?native={flow_id}"),
            flow_id,
            expires_at,
        }
    }

    #[test]
    fn exact_start_and_deadline() {
        assert_eq!(format!("{ORIGIN}/"), Service::AtpSuite.home());
        let mut flow = fixture();
        assert!(flow.remaining().is_ok());
        for url in [
            flow.login_url
                .replace("suite.atp.run", "suite.atp.run.example.com"),
            format!("{}&redirect=x", flow.login_url),
            flow.login_url.replace("https", "http"),
            flow.login_url.replace("?native=", "?native=b"),
        ] {
            assert!(Flow {
                login_url: url,
                ..fixture()
            }
            .remaining()
            .is_err());
        }
        flow.expires_at = u64::MAX;
        assert!(flow.remaining().is_err());
        flow.expires_at = 0;
        assert!(flow.remaining().is_err());
    }

    #[test]
    fn callback_bound_to_pending_flow() {
        let flow = fixture();
        let code = "a".repeat(43);
        let url = format!("atpsuite://auth/callback?flow={}&code={code}", flow.flow_id);
        assert_eq!(flow.code(&url).unwrap(), code);
        for bad in [
            url.replace("atpsuite:", "https:"),
            url.replace("auth/", "auth.example/"),
            url.replace(&flow.flow_id, &"x".repeat(32)),
            url.replace(&code, &"a".repeat(42)),
            format!("{url}&code={code}"),
            format!("{url}#extra"),
            url.replace(&code, &"/".repeat(43)),
        ] {
            assert!(flow.code(&bad).is_err());
        }
    }

    #[test]
    fn only_secure_desktop_session() {
        let mut headers = header::HeaderMap::new();
        let valid = header::HeaderValue::from_static(FIXTURE);
        headers.insert(header::SET_COOKIE, valid.clone());
        let issued = session_cookie(&headers).unwrap();
        assert_eq!(issued.domain(), Some("suite.atp.run"));
        headers.append(header::SET_COOKIE, valid);
        assert!(session_cookie(&headers).is_err());
        for bad in [
            FIXTURE.replace("HttpOnly", ""),
            FIXTURE.replace("Secure", ""),
            FIXTURE.replace("Path=/", "Path=/foo"),
            FIXTURE.replace("Lax", "None"),
            FIXTURE.replace("7776000", "0"),
            FIXTURE.replace("7776000", "99999999"),
            format!("{FIXTURE}; Domain=.atp.run"),
            FIXTURE.replace("sid=", "sid=x"),
        ] {
            headers.insert(
                header::SET_COOKIE,
                header::HeaderValue::from_str(&bad).unwrap(),
            );
            assert!(session_cookie(&headers).is_err());
        }
    }

    #[test]
    fn changed_profile_refuses_late_callback() {
        let mut running = crate::Running::default();
        let id = Uuid::new_v4();
        let now = Instant::now();
        running.activate(id, now);
        let selected = Profile::from_running(id, &running, None).unwrap();
        assert!(Profile::from_running(id, &running, Some("other".into())).unwrap() != selected);
        running.activate(Uuid::new_v4(), now + Duration::from_millis(1));
        assert!(Profile::from_running(id, &running, None).is_err());
        running.activate(id, now + Duration::from_millis(2));
        assert!(Profile::from_running(id, &running, None).unwrap() != selected);
        running.close(id, &crate::Settings::default());
        assert!(Profile::from_running(id, &running, None).is_err());
        running.activate(id, now + Duration::from_millis(3));
        assert!(Profile::from_running(id, &running, None).unwrap() != selected);
    }

    #[tokio::test]
    #[ignore = "Solicita e cancela uma entrada sem usuário no serviço real"]
    async fn live_start_cancel() {
        let attempt = Attempt::start(None).await.unwrap();
        let result = attempt.flow.remaining();
        attempt.cancel().await.unwrap();
        assert!(result.is_ok());
    }
}

use crate::{assistant::Preferences, links, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};
use url::Url;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    #[default]
    Whatsapp,
    Teams,
    Telegram,
    Discord,
    Slack,
    AtpSuite,
    Custom,
}

impl Service {
    pub fn home(self) -> &'static str {
        match self {
            Self::Whatsapp => "https://web.whatsapp.com/",
            Self::Teams => "https://teams.microsoft.com/v2/",
            Self::Telegram => "https://web.telegram.org/a/",
            Self::Discord => "https://discord.com/app",
            Self::Slack => "https://app.slack.com/client",
            Self::AtpSuite => "https://suite.atp.run/",
            Self::Custom => "",
        }
    }
}
pub fn safe_web_url(url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| {
            h != "localhost.tauri"
                && !h.ends_with(".localhost")
                && (url.scheme() == "https"
                    || (url.scheme() == "http" && matches!(h, "localhost" | "127.0.0.1" | "[::1]")))
        })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: Uuid,
    pub name: String,
    pub service: Service,
    pub url: Url,
    pub notifications: bool,
    pub minutes: u32,
    pub avatar: Option<String>,
}
impl Account {
    pub fn validate(&mut self) -> Result<()> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty()
            || self.name.chars().count() > 80
            || self.name.chars().any(char::is_control)
        {
            return Err("Informe um nome com até 80 caracteres.".into());
        }
        if self.service != Service::Custom {
            self.url = Url::parse(self.service.home()).unwrap();
        }
        if !safe_web_url(&self.url) || self.url.as_str().len() > 4096 {
            return Err(
                "Use uma URL HTTPS sem credenciais. HTTP só é permitido no computador local."
                    .into(),
            );
        }
        if self.minutes > 1440 {
            return Err("Escolha de 1 a 1440 minutos ou desligue a hibernação.".into());
        }
        if let Some(avatar) = &self.avatar {
            let data = avatar
                .strip_prefix("data:image/png;base64,")
                .unwrap_or_default();
            if data.len() > 256_000
                || !STANDARD
                    .decode(data)
                    .is_ok_and(|d| d.starts_with(b"\x89PNG\r\n\x1a\n"))
            {
                return Err("Imagem inválida ou muito grande.".into());
            }
        }
        Ok(())
    }
    pub fn matches(&self, service: Service) -> bool {
        self.service == service
            || (self.service == Service::Custom
                && links::parse(self.url.as_str()).is_some_and(|l| l.service == service))
    }
}

pub fn default_minutes() -> u32 {
    std::env::var("MULTICHAT_SUSPEND_MINUTES")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|m| *m <= 1440)
        .unwrap_or(60)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub accounts: Vec<Account>,
    pub collapsed: bool,
    pub dark: bool,
    pub tray: bool,
    pub size: (u32, u32),
    pub last: Option<Uuid>,
    pub preferred: HashMap<Service, Uuid>,
    pub assistant: Preferences,
    pub seen: String,
    pub imported: bool,
    pub cleanup: Vec<Uuid>,
    // A web engine can finish a pending disk write after its view is closed.
    pub verify_cleanup: Vec<Uuid>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            accounts: vec![],
            collapsed: false,
            dark: false,
            tray: true,
            size: (1180, 780),
            last: None,
            preferred: HashMap::new(),
            assistant: Preferences::default(),
            seen: env!("CARGO_PKG_VERSION").into(),
            imported: false,
            cleanup: vec![],
            verify_cleanup: vec![],
        }
    }
}
impl Settings {
    pub fn account(&self, id: Uuid) -> Result<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id == id)
            .ok_or_else(|| "Conta não encontrada.".into())
    }
    pub fn read(path: &Path) -> Result<Self> {
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(Self::default());
        }
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mut s: Self = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Configuração inválida. O arquivo foi preservado. {e}"))?;
        for id in std::mem::take(&mut s.verify_cleanup) {
            if !s.cleanup.contains(&id) {
                s.cleanup.push(id)
            }
        }
        let mut ids = HashSet::new();
        for a in &mut s.accounts {
            a.validate()?;
            if !ids.insert(a.id) || s.cleanup.contains(&a.id) {
                return Err("Conflito entre perfis. Dados preservados.".into());
            }
        }
        s.assistant.validate()?;
        Ok(s)
    }
    pub fn write(&self, path: &Path) -> Result<()> {
        let dir = path.parent().ok_or("Pasta de dados inválida.")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut tmp, self).map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn reorder(&mut self, ids: &[Uuid]) -> Result<()> {
        let order: HashMap<_, _> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        if ids.len() != self.accounts.len()
            || order.len() != ids.len()
            || self.accounts.iter().any(|a| !order.contains_key(&a.id))
        {
            return Err("A ordem não corresponde às contas atuais.".into());
        }
        self.accounts.sort_by_key(|a| order[&a.id]);
        Ok(())
    }
    pub fn import(&mut self, path: &Path) -> Result<()> {
        if self.imported || !self.accounts.is_empty() {
            return Err("A importação só está disponível antes da primeira conta.".into());
        }
        let raw: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|_| "Configuração anterior ilegível.")?;
        let mut previous = HashMap::new();
        let mut accounts = Vec::new();
        for item in raw["accounts"]
            .as_array()
            .ok_or("Não há contas para importar.")?
        {
            let old = item["id"]
                .as_str()
                .ok_or("Conta antiga sem identificador.")?;
            let service: Service =
                serde_json::from_value(item.get("type").cloned().unwrap_or("whatsapp".into()))
                    .map_err(|_| "Serviço antigo desconhecido.")?;
            if old.is_empty()
                || !old.bytes().all(|b| b.is_ascii_alphanumeric())
                || previous.contains_key(old)
            {
                return Err("Identificador antigo inválido ou duplicado.".into());
            }
            let id = Uuid::new_v4();
            let avatar = fs::read(path.with_file_name("avatars").join(format!("{old}.png")))
                .ok()
                .filter(|b| b.len() < 180_000 && b.starts_with(b"\x89PNG\r\n\x1a\n"))
                .map(|b| format!("data:image/png;base64,{}", STANDARD.encode(b)));
            let url = if service == Service::Custom {
                item["url"].as_str().unwrap_or_default()
            } else {
                service.home()
            };
            let mut a = Account {
                id,
                name: item["name"].as_str().unwrap_or_default().to_owned(),
                service,
                url: Url::parse(url).map_err(|_| "Endereço antigo inválido.")?,
                avatar,
                notifications: item["notifications"]["enabled"] != false,
                minutes: if item["suspend"]["enabled"] == false {
                    0
                } else {
                    item["suspend"]["afterMinutes"]
                        .as_u64()
                        .filter(|m| *m <= 1440)
                        .map(|m| m as u32)
                        .unwrap_or_else(default_minutes)
                },
            };
            a.validate()?;
            accounts.push(a);
            previous.insert(old, id);
        }
        if accounts.is_empty() {
            return Err("Não há contas para importar.".into());
        }
        self.accounts = accounts;
        self.collapsed = raw["sidebarCollapsed"] == true;
        self.tray = raw["trayEnabled"] != false;
        self.dark = raw["darkMode"] == true;
        for (key, service) in [("whatsapp", Service::Whatsapp), ("teams", Service::Teams)] {
            if let Some(id) = raw["deeplinkPreferred"][key]
                .as_str()
                .and_then(|k| previous.get(k))
            {
                self.preferred.insert(service, *id);
            }
        }
        // Only explicitly selected fields cross the version boundary. Never copy
        // Chromium stores, encrypted keys, endpoint URLs or private headers.
        if let Some(profiles) = raw["assistant"].get("profiles") {
            if let Ok(profiles) = serde_json::from_value(profiles.clone()) {
                let mut next = Preferences {
                    profiles,
                    default_profile: raw["assistant"]["defaultProfileId"]
                        .as_str()
                        .unwrap_or("geral")
                        .into(),
                    ..Preferences::default()
                };
                if next.validate().is_ok() {
                    self.assistant = next
                }
            }
        }
        self.imported = true;
        Ok(())
    }
}
#[derive(Default)]
pub struct Running {
    pub active: Option<Uuid>,
    pub loaded: HashMap<Uuid, Instant>,
    pub unread: HashMap<Uuid, u32>,
    pub notifications: HashMap<Uuid, Arc<tokio::sync::Mutex<Option<Instant>>>>,
    pub capturing: HashSet<Uuid>,
    #[cfg(any(target_os = "macos", windows))]
    pub reduced: HashSet<Uuid>,
    #[cfg(any(target_os = "macos", windows))]
    pub tray_since: Option<Instant>,
    #[cfg(any(target_os = "macos", windows))]
    pub minimized_since: Option<Instant>,
    pub sidebar_only: bool,
    pub rect: Option<[u32; 4]>,
}
impl Running {
    // Switching accounts changes no profile metadata. In particular, never
    // serialize every base64 avatar again for a keyboard shortcut or OS click.
    pub fn selection(&self) -> Value {
        serde_json::json!({"selection": {
            "active": self.active,
            "loaded": self.loaded.keys().collect::<Vec<_>>(),
            "unread": self.unread,
            "capturing": self.capturing
        }})
    }
    pub fn activate(&mut self, id: Uuid, now: Instant) {
        if let Some(old) = self.active.replace(id) {
            self.loaded.insert(old, now);
        }
        self.loaded.insert(id, now);
    }
    pub fn close(&mut self, id: Uuid, settings: &Settings) {
        self.loaded.remove(&id);
        self.unread.remove(&id);
        self.notifications.remove(&id);
        self.capturing.remove(&id);
        #[cfg(any(target_os = "macos", windows))]
        self.reduced.remove(&id);
        if self.active == Some(id) {
            self.active = settings
                .accounts
                .iter()
                .find(|a| self.loaded.contains_key(&a.id))
                .map(|a| a.id);
        }
    }
    pub fn due(&self, settings: &Settings, now: Instant) -> Vec<Uuid> {
        settings
            .accounts
            .iter()
            .filter(|a| {
                Some(a.id) != self.active
                    && a.minutes > 0
                    && !self.capturing.contains(&a.id)
                    && self.loaded.get(&a.id).is_some_and(|t| {
                        now.duration_since(*t).as_secs() >= 60 * u64::from(a.minutes)
                    })
            })
            .map(|a| a.id)
            .collect()
    }
}
pub struct Hub {
    pub config: Mutex<Settings>,
    pub running: Mutex<Running>,
    pub serial: tokio::sync::Mutex<()>,
    pub file: PathBuf,
    pub legacy: Option<PathBuf>,
}
impl Hub {
    pub fn remember_active(&self, id: Uuid) -> Result<()> {
        let mut settings = self.config.lock().unwrap();
        if settings.last == Some(id) {
            return Ok(());
        }
        let previous = settings.last.replace(id);
        if let Err(error) = settings.write(&self.file) {
            settings.last = previous;
            return Err(error);
        }
        Ok(())
    }
    pub fn commit(&self, edit: impl FnOnce(&mut Settings) -> Result<()>) -> Result<()> {
        let mut lock = self.config.lock().unwrap();
        let mut next = lock.clone();
        edit(&mut next)?;
        next.write(&self.file)?;
        *lock = next;
        Ok(())
    }
}

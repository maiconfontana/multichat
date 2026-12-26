use crate::model::Service;
use serde::Serialize;
use url::Url;
#[derive(Serialize)]
pub struct Link {
    pub service: Service,
    pub url: Url,
}
pub fn parse(raw: &str) -> Option<Link> {
    if raw.len() > 8192 {
        return None;
    }
    let u = Url::parse(raw.trim()).ok()?;
    if !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = u.host_str().unwrap_or_default().trim_start_matches("www.");
    let http = matches!(u.scheme(), "https" | "http");
    let teams = matches!(host, "teams.microsoft.com" | "teams.live.com");
    if matches!(u.scheme(), "msteams" | "ms-teams") || http && teams {
        let mut url = Url::parse(if host == "teams.live.com" {
            "https://teams.live.com"
        } else {
            "https://teams.microsoft.com"
        })
        .ok()?;
        url.set_path(u.path());
        url.set_query(u.query());
        url.set_fragment(u.fragment());
        if url.path() == "/" && url.query().is_none() && url.fragment().is_none() {
            url.set_path("/v2/")
        }
        return Some(Link {
            service: Service::Teams,
            url,
        });
    }
    let service = Service::Whatsapp;
    let first = u.path().trim_start_matches('/').split('/').next()?;
    if u.scheme() != "whatsapp" {
        if !http {
            return None;
        }
        match host {
            "chat.whatsapp.com"
                if !first.is_empty() && first.bytes().all(|b| b.is_ascii_alphanumeric()) =>
            {
                return Some(Link {
                    service,
                    url: Url::parse(&format!("https://chat.whatsapp.com/{first}")).ok()?,
                })
            }
            "web.whatsapp.com" if !matches!(u.path(), "/" | "/send" | "/send/") => return None,
            "wa.me" | "web.whatsapp.com" | "api.whatsapp.com" | "whatsapp.com"
            | "chat.whatsapp.com" => (),
            _ => return None,
        }
    }
    let param = |name: &str| {
        u.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    let mut phone = if host == "wa.me" && !matches!(first, "" | "message" | "send") {
        first.to_owned()
    } else {
        param("phone")
    };
    if phone.is_empty() {
        phone = param("abid")
    }
    phone.retain(|c| c.is_ascii_digit());
    let text = param("text");
    let mut url = Url::parse(service.home()).ok()?;
    if (5..=15).contains(&phone.len()) || !text.is_empty() {
        url.set_path("/send");
        if (5..=15).contains(&phone.len()) {
            url.query_pairs_mut().append_pair("phone", &phone);
        }
        if !text.is_empty() {
            url.query_pairs_mut().append_pair("text", &text);
        }
    }
    Some(Link { service, url })
}

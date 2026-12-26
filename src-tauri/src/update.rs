use crate::{shell_only, Result};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Webview};
use tauri_plugin_updater::UpdaterExt;

const RELEASE: &str = "https://github.com/maiconfontana/multichat/releases/latest";
const API: &str = "https://api.github.com/repos/maiconfontana/multichat/releases/latest";

#[tauri::command]
pub async fn update(
    app: AppHandle,
    webview: Webview,
    action: String,
    version: Option<String>,
) -> Result<Value> {
    shell_only(&webview)?;
    let timeout = Duration::from_secs(10);
    match action.as_str() {
        "download" | "help" | "issues" => {
            let url = match action.as_str() {
                "help" => "https://maiconfontana.github.io/multichat/",
                "issues" => "https://github.com/maiconfontana/multichat/issues/new/choose",
                _ => RELEASE,
            };
            open::that_detached(url).map_err(|e| e.to_string())?;
            return Ok(Value::Null);
        }
        "check" | "install" => (),
        _ => return Err("Ação desconhecida.".into()),
    }
    if let Some(key) = option_env!("MULTICHAT_UPDATER_PUBKEY").filter(|s| !s.trim().is_empty()) {
        let updater = app
            .updater_builder()
            .pubkey(key)
            .timeout(timeout)
            .endpoints(vec![format!("{RELEASE}/download/latest.json")
                .parse()
                .unwrap()])
            .map_err(|e| e.to_string())?
            .build()
            .map_err(|e| e.to_string())?;
        if let Some(release) = updater.check().await.map_err(|e| e.to_string())? {
            if action == "install" {
                if version.as_deref() != Some(release.version.as_str()) {
                    return Err("A versão mudou. Verifique novamente.".into());
                }
                release
                    .download_and_install(|_, _| {}, || {})
                    .await
                    .map_err(|e| e.to_string())?;
                app.restart();
            }
            return Ok(json!({"version":release.version,"signed":true}));
        }
    } else {
        if action == "install" {
            return Err("Este pacote não tem chave pública de atualização.".into());
        }
        let response = reqwest::Client::new()
            .get(API)
            .header("User-Agent", "MultiChat")
            .timeout(timeout)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Falha ao consultar o GitHub.")?;
        let data: Value = response
            .json()
            .await
            .map_err(|_| "Resposta inválida do GitHub.")?;
        let tag = data["tag_name"]
            .as_str()
            .ok_or("Versão ausente.")?
            .trim_start_matches('v');
        let latest = semver::Version::parse(tag).map_err(|_| "Versão inválida.")?;
        if latest > app.package_info().version && latest.pre.is_empty() {
            return Ok(json!({"version":tag,"signed":false}));
        }
    }
    Ok(Value::Null)
}

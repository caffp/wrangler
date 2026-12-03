use std::sync::Mutex;

use async_trait::async_trait;
use serde::Deserialize;

use crate::error::{AppResult, WranglerError};
use crate::models::{GameFlavor, ProviderKind, ReleaseChannel, SearchResult};
use crate::providers::{AddonProvider, ProviderContext, RemoteAddonInfo};

pub struct WowInterfaceProvider {
    base_url: String,
    catalog_cache: Mutex<Option<Vec<WowiFileItem>>>,
}

impl WowInterfaceProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://api.mmoui.com/v4/game/WOW".to_string(),
            catalog_cache: Mutex::new(None),
        }
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            catalog_cache: Mutex::new(None),
        }
    }

    async fn load_catalog(&self, ctx: &ProviderContext<'_>) -> AppResult<Vec<WowiFileItem>> {
        if let Some(cached) = self.catalog_cache.lock().expect("wowi cache").clone() {
            return Ok(cached);
        }

        let url = format!("{}/filelist.json", self.base_url);
        let resp = ctx.client.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "WoWInterface".into(),
                message: format!("HTTP {}", resp.status()),
            });
        }
        let items: Vec<WowiFileItem> = resp.json().await?;
        *self.catalog_cache.lock().expect("wowi cache") = Some(items.clone());
        Ok(items)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct WowiFileItem {
    #[serde(rename = "id", default)]
    id: serde_json::Value,
    #[serde(rename = "title", default)]
    title: String,
    #[serde(rename = "author", default)]
    author: String,
    #[serde(rename = "version", default)]
    version: String,
    #[serde(rename = "downloads", default)]
    downloads: Option<u64>,
    #[serde(rename = "fileInfoUri", default)]
    file_info_uri: Option<String>,
    #[serde(rename = "downloadUri", default)]
    download_uri: Option<String>,
    #[serde(rename = "lastUpdate", default)]
    last_update: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct WowiFileDetail {
    #[serde(rename = "id", default)]
    id: serde_json::Value,
    #[serde(rename = "title", default)]
    title: String,
    #[serde(rename = "author", default)]
    author: String,
    #[serde(rename = "version", default)]
    version: String,
    #[serde(rename = "downloadUri", default)]
    download_uri: Option<String>,
    #[serde(rename = "description", default)]
    description: Option<String>,
    #[serde(rename = "changeLog", default)]
    changelog: Option<String>,
}

fn json_id_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

#[async_trait]
impl AddonProvider for WowInterfaceProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::WowInterface
    }

    async fn search(
        &self,
        ctx: &ProviderContext<'_>,
        query: &str,
        _flavor: GameFlavor,
    ) -> AppResult<Vec<SearchResult>> {
        let catalog = self.load_catalog(ctx).await?;
        let needle = query.trim().to_ascii_lowercase();

        let mut matched: Vec<&WowiFileItem> = if needle.is_empty() {
            catalog.iter().collect()
        } else {
            catalog
                .iter()
                .filter(|item| {
                    item.title.to_ascii_lowercase().contains(&needle)
                        || item.author.to_ascii_lowercase().contains(&needle)
                })
                .collect()
        };

        matched.sort_by(|a, b| {
            let a_exact = !needle.is_empty() && a.title.to_ascii_lowercase() == needle;
            let b_exact = !needle.is_empty() && b.title.to_ascii_lowercase() == needle;
            b_exact
                .cmp(&a_exact)
                .then_with(|| b.downloads.unwrap_or(0).cmp(&a.downloads.unwrap_or(0)))
        });

        Ok(matched
            .into_iter()
            .take(20)
            .map(|item| {
                let id = json_id_to_string(&item.id);
                SearchResult {
                    provider: ProviderKind::WowInterface,
                    external_id: id.clone(),
                    name: item.title.clone(),
                    summary: format!("WoWInterface addon by {}", item.author),
                    author: item.author.clone(),
                    download_count: item.downloads,
                    thumbnail_url: None,
                    external_url: item.file_info_uri.clone().or_else(|| {
                        Some(format!("https://www.wowinterface.com/downloads/info{id}"))
                    }),
                    latest_version: if item.version.is_empty() {
                        None
                    } else {
                        Some(item.version.clone())
                    },
                    download_url: item.download_uri.clone(),
                    changelog: None,
                    game_flavors: vec!["retail".to_string(), "classic".to_string()],
                    updated_at: item.last_update.map(|ts| ts.to_string()),
                }
            })
            .collect())
    }

    async fn get_addon(
        &self,
        ctx: &ProviderContext<'_>,
        external_id: &str,
        _flavor: GameFlavor,
        _channel: ReleaseChannel,
    ) -> AppResult<RemoteAddonInfo> {
        let url = format!("{}/filedetails/{}.json", self.base_url, external_id);
        let resp = ctx.client.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "WoWInterface".into(),
                message: format!("HTTP {} for addon {}", resp.status(), external_id),
            });
        }
        let details: Vec<WowiFileDetail> = resp.json().await?;
        let detail = details.into_iter().next().ok_or_else(|| {
            WranglerError::NotFound(format!("WoWInterface addon {external_id}"))
        })?;
        let id = json_id_to_string(&detail.id);
        let download_url = detail.download_uri.ok_or_else(|| WranglerError::Provider {
            provider: "WoWInterface".into(),
            message: "Missing downloadUri".into(),
        })?;

        Ok(RemoteAddonInfo {
            provider: ProviderKind::WowInterface,
            external_id: if id.is_empty() {
                external_id.to_string()
            } else {
                id.clone()
            },
            name: detail.title,
            author: Some(detail.author),
            summary: detail.description,
            version: detail.version,
            download_url,
            external_url: Some(format!(
                "https://www.wowinterface.com/downloads/info{}",
                if id.is_empty() { external_id } else { &id }
            )),
            changelog: detail.changelog,
        })
    }
}

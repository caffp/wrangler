use std::sync::Mutex;

use async_trait::async_trait;
use serde::Deserialize;

use crate::error::{AppResult, WranglerError};
use crate::models::{GameFlavor, ProviderKind, ReleaseChannel, SearchResult};
use crate::providers::{AddonProvider, ProviderContext, RemoteAddonInfo};

pub struct TukUiProvider {
    base_url: String,
    catalog_cache: Mutex<Option<Vec<TukUiAddon>>>,
}

impl TukUiProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://api.tukui.org/v1".to_string(),
            catalog_cache: Mutex::new(None),
        }
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            catalog_cache: Mutex::new(None),
        }
    }

    async fn load_catalog(&self, ctx: &ProviderContext<'_>) -> AppResult<Vec<TukUiAddon>> {
        if let Some(cached) = self.catalog_cache.lock().expect("tukui cache").clone() {
            return Ok(cached);
        }

        let url = format!("{}/addons", self.base_url);
        let resp = ctx.client.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "TukUI".into(),
                message: format!("HTTP {}", resp.status()),
            });
        }
        let items: Vec<TukUiAddon> = resp.json().await?;
        *self.catalog_cache.lock().expect("tukui cache") = Some(items.clone());
        Ok(items)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct TukUiAddon {
    #[serde(default)]
    id: serde_json::Value,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    version: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    web_url: Option<String>,
    #[serde(default)]
    changelog_url: Option<String>,
    #[serde(default)]
    small_desc: Option<String>,
    #[serde(default)]
    last_update: Option<String>,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    screenshot_url: Option<String>,
    #[serde(default)]
    directories: Vec<String>,
}

impl TukUiAddon {
    fn id_str(&self) -> String {
        if let Some(slug) = &self.slug {
            if !slug.is_empty() {
                return slug.clone();
            }
        }
        match &self.id {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => self.name.to_ascii_lowercase(),
        }
    }

    fn matches_identifier(&self, needle: &str) -> bool {
        let lower = needle.to_ascii_lowercase();
        let id_raw = match &self.id {
            serde_json::Value::String(s) => s.to_ascii_lowercase(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        id_raw == lower
            || self
                .slug
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&lower))
            || self.name.eq_ignore_ascii_case(&lower)
            || self
                .directories
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&lower))
    }
}

#[async_trait]
impl AddonProvider for TukUiProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::TukUi
    }

    async fn search(
        &self,
        ctx: &ProviderContext<'_>,
        query: &str,
        _flavor: GameFlavor,
    ) -> AppResult<Vec<SearchResult>> {
        let catalog = self.load_catalog(ctx).await?;
        let needle = query.trim().to_ascii_lowercase();

        let filtered: Vec<&TukUiAddon> = if needle.is_empty() {
            catalog.iter().collect()
        } else {
            catalog
                .iter()
                .filter(|item| {
                    item.name.to_ascii_lowercase().contains(&needle)
                        || item
                            .small_desc
                            .as_deref()
                            .is_some_and(|d| d.to_ascii_lowercase().contains(&needle))
                        || item
                            .slug
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(&needle))
                })
                .collect()
        };

        Ok(filtered
            .into_iter()
            .take(20)
            .map(|item| SearchResult {
                provider: ProviderKind::TukUi,
                external_id: item.id_str(),
                name: item.name.clone(),
                summary: item.small_desc.clone().unwrap_or_default(),
                author: item.author.clone().unwrap_or_else(|| "Tukui".to_string()),
                download_count: None,
                thumbnail_url: item.logo.clone().or_else(|| item.screenshot_url.clone()),
                external_url: item.web_url.clone(),
                latest_version: if item.version.is_empty() {
                    None
                } else {
                    Some(item.version.clone())
                },
                download_url: item.url.clone(),
                changelog: item.changelog_url.clone(),
                game_flavors: vec!["retail".into(), "classic".into(), "classic_era".into()],
                updated_at: item.last_update.clone(),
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
        // First try direct slug endpoint `/addon/{slug}` (used for elvui / tukui)
        let direct_url = format!("{}/addon/{}", self.base_url, external_id.to_ascii_lowercase());
        if let Ok(resp) = ctx.client.get(&direct_url).send().await {
            if resp.status().is_success() {
                if let Ok(addon) = resp.json::<TukUiAddon>().await {
                    if let Some(download_url) = addon.url.clone() {
                        return Ok(RemoteAddonInfo {
                            provider: ProviderKind::TukUi,
                            external_id: addon.id_str(),
                            name: addon.name,
                            author: addon.author.or_else(|| Some("Tukui".to_string())),
                            summary: addon.small_desc,
                            version: addon.version,
                            download_url,
                            external_url: addon.web_url,
                            changelog: addon.changelog_url,
                        });
                    }
                }
            }
        }

        // Fallback to catalog search by slug/id/name
        let catalog = self.load_catalog(ctx).await?;
        let found = catalog
            .into_iter()
            .find(|a| a.matches_identifier(external_id))
            .ok_or_else(|| WranglerError::NotFound(format!("TukUI addon {external_id}")))?;
        let download_url = found.url.clone().ok_or_else(|| WranglerError::Provider {
            provider: "TukUI".into(),
            message: "Missing download URL".into(),
        })?;

        Ok(RemoteAddonInfo {
            provider: ProviderKind::TukUi,
            external_id: found.id_str(),
            name: found.name,
            author: found.author.or_else(|| Some("Tukui".to_string())),
            summary: found.small_desc,
            version: found.version,
            download_url,
            external_url: found.web_url,
            changelog: found.changelog_url,
        })
    }
}

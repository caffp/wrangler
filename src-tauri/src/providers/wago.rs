use async_trait::async_trait;
use serde::Deserialize;

use crate::error::{AppResult, WranglerError};
use crate::models::{GameFlavor, ProviderKind, ReleaseChannel, SearchResult};
use crate::providers::wowup_hub::urlencoding_simple;
use crate::providers::{AddonProvider, ProviderContext, RemoteAddonInfo};

pub struct WagoProvider {
    base_url: String,
}

impl WagoProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://addons.wago.io/api/external".to_string(),
        }
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    fn token<'a>(ctx: &'a ProviderContext<'a>) -> Option<&'a str> {
        ctx.settings
            .wago_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
    }

    fn flavor_param(flavor: GameFlavor) -> &'static str {
        match flavor {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => "retail",
            GameFlavor::Classic | GameFlavor::ClassicPtr => "cata",
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => "classic",
        }
    }
}

#[derive(Debug, Deserialize)]
struct WagoSearchResponse {
    #[serde(default)]
    data: Vec<WagoAddon>,
}

#[derive(Debug, Deserialize)]
struct WagoAddon {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    authors: Vec<String>,
    #[serde(default)]
    downloads: Option<u64>,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default)]
    website_url: Option<String>,
    #[serde(default)]
    recent_release: Option<WagoRelease>,
    #[serde(default)]
    releases: Option<WagoReleasesMap>,
}

#[derive(Debug, Deserialize)]
struct WagoReleasesMap {
    stable: Option<WagoRelease>,
    beta: Option<WagoRelease>,
    alpha: Option<WagoRelease>,
}

#[derive(Debug, Clone, Deserialize)]
struct WagoRelease {
    #[serde(default)]
    label: String,
    #[serde(default)]
    download_link: Option<String>,
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
}

impl WagoAddon {
    fn pick_release(&self, channel: ReleaseChannel) -> Option<WagoRelease> {
        if let Some(map) = &self.releases {
            let chosen = match channel {
                ReleaseChannel::Stable => map.stable.clone(),
                ReleaseChannel::Beta => map.beta.clone().or_else(|| map.stable.clone()),
                ReleaseChannel::Alpha => map
                    .alpha
                    .clone()
                    .or_else(|| map.beta.clone())
                    .or_else(|| map.stable.clone()),
            };
            if chosen.is_some() {
                return chosen;
            }
        }
        self.recent_release.clone()
    }
}

#[async_trait]
impl AddonProvider for WagoProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Wago
    }

    async fn search(
        &self,
        ctx: &ProviderContext<'_>,
        query: &str,
        flavor: GameFlavor,
    ) -> AppResult<Vec<SearchResult>> {
        // Wago's external client API requires an access token; silently return empty
        // during multi-source search if the user has not configured one.
        let Some(token) = Self::token(ctx) else {
            return Ok(Vec::new());
        };
        let trimmed = query.trim();
        let url = format!(
            "{}/addons/_search?query={}&game_version={}",
            self.base_url,
            urlencoding_simple(trimmed),
            Self::flavor_param(flavor)
        );
        let resp = ctx
            .client
            .get(&url)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Wago Addons".into(),
                message: format!("HTTP {}", resp.status()),
            });
        }

        let parsed: WagoSearchResponse = resp.json().await?;
        Ok(parsed
            .data
            .into_iter()
            .take(20)
            .map(|item| {
                let rel = item.pick_release(ReleaseChannel::Stable);
                let download_url = rel
                    .as_ref()
                    .and_then(|r| r.download_link.clone().or_else(|| r.link.clone()));
                SearchResult {
                    provider: ProviderKind::Wago,
                    external_id: item.id.clone(),
                    name: item.display_name,
                    summary: item.summary.unwrap_or_default(),
                    author: item.authors.join(", "),
                    download_count: item.downloads,
                    thumbnail_url: item.thumbnail,
                    external_url: item
                        .website_url
                        .or_else(|| Some(format!("https://addons.wago.io/addons/{}", item.id))),
                    latest_version: rel.as_ref().map(|r| r.label.clone()),
                    download_url,
                    changelog: None,
                    game_flavors: vec![flavor.provider_tag().to_string()],
                    updated_at: rel.and_then(|r| r.created_at),
                }
            })
            .collect())
    }

    async fn get_addon(
        &self,
        ctx: &ProviderContext<'_>,
        external_id: &str,
        flavor: GameFlavor,
        channel: ReleaseChannel,
    ) -> AppResult<RemoteAddonInfo> {
        let token = Self::token(ctx).ok_or_else(|| WranglerError::Provider {
            provider: "Wago Addons".into(),
            message: "Wago API token not configured in Settings".into(),
        })?;

        let url = format!(
            "{}/addons/{}?game_version={}",
            self.base_url,
            external_id,
            Self::flavor_param(flavor)
        );
        let resp = ctx
            .client
            .get(&url)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Wago Addons".into(),
                message: format!("HTTP {} for addon {}", resp.status(), external_id),
            });
        }

        let addon: WagoAddon = resp.json().await?;
        let rel = addon.pick_release(channel).ok_or_else(|| {
            WranglerError::NotFound(format!("No Wago release for {external_id}"))
        })?;
        let download_url = rel
            .download_link
            .or(rel.link)
            .ok_or_else(|| WranglerError::Provider {
                provider: "Wago Addons".into(),
                message: "Wago release did not include a download link".into(),
            })?;

        Ok(RemoteAddonInfo {
            provider: ProviderKind::Wago,
            external_id: addon.id.clone(),
            name: addon.display_name,
            author: if addon.authors.is_empty() {
                None
            } else {
                Some(addon.authors.join(", "))
            },
            summary: addon.summary,
            version: rel.label,
            download_url,
            external_url: addon
                .website_url
                .or_else(|| Some(format!("https://addons.wago.io/addons/{}", addon.id))),
            changelog: None,
        })
    }
}

use async_trait::async_trait;
use serde::Deserialize;

use crate::error::{AppResult, WranglerError};
use crate::models::{GameFlavor, ProviderKind, ReleaseChannel, SearchResult};
use crate::providers::{AddonProvider, ProviderContext, RemoteAddonInfo};

pub struct WowUpHubProvider {
    base_url: String,
}

impl WowUpHubProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://hub.wowup.io".to_string(),
        }
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    fn matches_flavor(game_type: &str, flavor: GameFlavor) -> bool {
        let gt = game_type.to_ascii_lowercase();
        match flavor {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => {
                gt.contains("retail") || gt.contains("mainline")
            }
            GameFlavor::Classic | GameFlavor::ClassicPtr => {
                gt.contains("cata")
                    || gt.contains("mists")
                    || gt.contains("wotlk")
                    || gt == "classic"
            }
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => {
                gt.contains("classic")
                    || gt.contains("vanilla")
                    || gt.contains("era")
                    || gt.contains("forever")
            }
        }
    }

    fn pick_release<'a>(
        releases: &'a [HubRelease],
        flavor: GameFlavor,
        channel: ReleaseChannel,
    ) -> Option<&'a HubRelease> {
        let allow_prerelease = !matches!(channel, ReleaseChannel::Stable);
        let flavor_matches: Vec<&HubRelease> = releases
            .iter()
            .filter(|r| {
                r.game_type
                    .as_deref()
                    .is_none_or(|gt| Self::matches_flavor(gt, flavor))
            })
            .filter(|r| allow_prerelease || !r.prerelease.unwrap_or(false))
            .collect();

        if let Some(found) = flavor_matches.into_iter().next() {
            return Some(found);
        }

        // Only fall back to a prerelease if it still matches the requested flavor
        releases.iter().find(|r| {
            r.game_type
                .as_deref()
                .is_none_or(|gt| Self::matches_flavor(gt, flavor))
        })
    }
}

#[derive(Debug, Deserialize)]
struct HubSearchResponse {
    #[serde(default)]
    addons: Vec<HubAddon>,
}

#[derive(Debug, Deserialize)]
struct HubSingleResponse {
    addon: Option<HubAddon>,
    #[serde(flatten)]
    direct: Option<HubAddon>,
}

#[derive(Debug, Deserialize)]
struct HubAddon {
    #[serde(default)]
    id: serde_json::Value,
    #[serde(default)]
    repository_name: Option<String>,
    #[serde(default)]
    addon_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    owner_name: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    total_download_count: Option<u64>,
    #[serde(default)]
    image_url: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    external_url: Option<String>,
    #[serde(default)]
    releases: Vec<HubRelease>,
}

#[derive(Debug, Deserialize)]
struct HubRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    game_type: Option<String>,
    #[serde(default)]
    prerelease: Option<bool>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
}

impl HubAddon {
    fn id_string(&self) -> String {
        match &self.id {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        }
    }

    fn display_name(&self) -> String {
        self.addon_name
            .clone()
            .or_else(|| self.name.clone())
            .or_else(|| self.repository_name.clone())
            .unwrap_or_else(|| "Unknown Addon".to_string())
    }

    fn display_author(&self) -> String {
        self.author
            .clone()
            .or_else(|| self.owner_name.clone())
            .unwrap_or_else(|| "Unknown".to_string())
    }
}

#[async_trait]
impl AddonProvider for WowUpHubProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::WowUpHub
    }

    async fn search(
        &self,
        ctx: &ProviderContext<'_>,
        query: &str,
        flavor: GameFlavor,
    ) -> AppResult<Vec<SearchResult>> {
        let trimmed = query.trim();
        let url = if trimmed.is_empty() {
            format!("{}/addons/featured/{}", self.base_url, flavor.provider_tag())
        } else {
            format!(
                "{}/addons/search?query={}&limit=20",
                self.base_url,
                urlencoding_simple(trimmed)
            )
        };

        let resp = ctx.client.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "WowUp Hub".into(),
                message: format!("HTTP {}", resp.status()),
            });
        }

        let parsed: HubSearchResponse = resp.json().await?;
        let mut results = Vec::new();
        for addon in parsed.addons {
            let id = addon.id_string();
            if id.is_empty() {
                continue;
            }
            let rel = Self::pick_release(&addon.releases, flavor, ReleaseChannel::Stable);
            let flavors: Vec<String> = addon
                .releases
                .iter()
                .filter_map(|r| r.game_type.clone())
                .collect();

            results.push(SearchResult {
                provider: ProviderKind::WowUpHub,
                external_id: id,
                name: addon.display_name(),
                summary: addon
                    .summary
                    .clone()
                    .or_else(|| addon.description.clone())
                    .unwrap_or_default(),
                author: addon.display_author(),
                download_count: addon.total_download_count,
                thumbnail_url: addon.image_url.clone(),
                external_url: addon.external_url.clone().or_else(|| addon.repository.clone()),
                latest_version: rel.and_then(|r| r.tag_name.clone().or_else(|| r.version.clone())),
                download_url: rel.and_then(|r| r.download_url.clone()),
                changelog: rel.and_then(|r| r.body.clone()),
                game_flavors: flavors,
                updated_at: rel.and_then(|r| r.published_at.clone()),
            });
        }
        Ok(results)
    }

    async fn get_addon(
        &self,
        ctx: &ProviderContext<'_>,
        external_id: &str,
        flavor: GameFlavor,
        channel: ReleaseChannel,
    ) -> AppResult<RemoteAddonInfo> {
        let url = format!("{}/addons/{}", self.base_url, external_id);
        let resp = ctx.client.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "WowUp Hub".into(),
                message: format!("HTTP {} for addon {}", resp.status(), external_id),
            });
        }

        let payload: HubSingleResponse = resp.json().await?;
        let addon = payload.addon.or(payload.direct).ok_or_else(|| {
            WranglerError::NotFound(format!("WowUp Hub addon {external_id}"))
        })?;
        let rel = Self::pick_release(&addon.releases, flavor, channel).ok_or_else(|| {
            WranglerError::NotFound(format!("No compatible release for WowUp Hub {external_id}"))
        })?;
        let version = rel
            .tag_name
            .clone()
            .or_else(|| rel.version.clone())
            .unwrap_or_else(|| "latest".to_string());
        let download_url = rel.download_url.clone().ok_or_else(|| {
            WranglerError::Provider {
                provider: "WowUp Hub".into(),
                message: "Release has no download URL".into(),
            }
        })?;

        Ok(RemoteAddonInfo {
            provider: ProviderKind::WowUpHub,
            external_id: external_id.to_string(),
            name: addon.display_name(),
            author: Some(addon.display_author()),
            summary: addon.summary.or(addon.description),
            version,
            download_url,
            external_url: addon.external_url.or(addon.repository),
            changelog: rel.body.clone(),
        })
    }
}

pub fn urlencoding_simple(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

use async_trait::async_trait;
use serde::Deserialize;

use crate::error::{AppResult, WranglerError};
use crate::models::{GameFlavor, ProviderKind, ReleaseChannel, SearchResult};
use crate::providers::wowup_hub::urlencoding_simple;
use crate::providers::{AddonProvider, ProviderContext, RemoteAddonInfo};

pub struct GitHubProvider {
    base_url: String,
}

impl GitHubProvider {
    pub fn new() -> Self {
        Self {
            base_url: "https://api.github.com".to_string(),
        }
    }

    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    fn apply_auth(
        req: reqwest::RequestBuilder,
        ctx: &ProviderContext<'_>,
    ) -> reqwest::RequestBuilder {
        let req = req.header("Accept", "application/vnd.github+json");
        if let Some(token) = ctx
            .settings
            .github_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            req.bearer_auth(token)
        } else {
            req
        }
    }

    fn asset_conflicts_with_flavor(name: &str, flavor: GameFlavor) -> bool {
        let n = name.to_ascii_lowercase();
        let has_retail = n.contains("-retail")
            || n.contains("_retail")
            || n.contains("-mainline")
            || n.contains("_mainline");
        let has_classic_prog = n.contains("-mists")
            || n.contains("-cata")
            || n.contains("-wrath")
            || n.contains("-wotlk");
        let has_classic_era = n.contains("-forever")
            || n.contains("-vanilla")
            || n.contains("-era")
            || n.contains("-bcc");
        let has_generic_classic = n.contains("-classic") || n.contains("_classic");

        match flavor {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => {
                !has_retail && (has_classic_prog || has_classic_era || has_generic_classic)
            }
            GameFlavor::Classic | GameFlavor::ClassicPtr => {
                !(has_classic_prog || has_generic_classic) && (has_retail || has_classic_era)
            }
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => {
                !(has_classic_era || has_generic_classic) && (has_retail || has_classic_prog)
            }
        }
    }

    /// Select the best `.zip` asset for `flavor` from a GitHub release's asset list.
    fn select_zip_asset<'a>(
        assets: &'a [GhAsset],
        flavor: GameFlavor,
    ) -> Option<&'a GhAsset> {
        let mut zips: Vec<&GhAsset> = assets
            .iter()
            .filter(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
            .filter(|a| !a.name.to_ascii_lowercase().contains("nolib"))
            .filter(|a| !Self::asset_conflicts_with_flavor(&a.name, flavor))
            .collect();

        if zips.is_empty() {
            zips = assets
                .iter()
                .filter(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
                .filter(|a| !Self::asset_conflicts_with_flavor(&a.name, flavor))
                .collect();
        }

        if zips.is_empty() {
            return None;
        }
        if zips.len() == 1 {
            return Some(zips[0]);
        }

        let preferred_tokens: &[&str] = match flavor {
            GameFlavor::Retail | GameFlavor::Ptr | GameFlavor::XPtr | GameFlavor::Beta => {
                &["-retail", "_retail", "-mainline", "_mainline"]
            }
            GameFlavor::Classic | GameFlavor::ClassicPtr => {
                &["-mists", "-cata", "-wrath", "-wotlk", "-classic"]
            }
            GameFlavor::ClassicEra | GameFlavor::ClassicTitan => {
                &["-forever", "-classic", "-vanilla", "-era", "-bcc"]
            }
        };

        for token in preferred_tokens {
            if let Some(found) = zips
                .iter()
                .find(|a| a.name.to_ascii_lowercase().contains(token))
            {
                return Some(found);
            }
        }

        Some(zips[0])
    }
}

#[derive(Debug, Deserialize)]
struct GhSearchResponse {
    #[serde(default)]
    items: Vec<GhRepo>,
}

#[derive(Debug, Deserialize)]
struct GhRepo {
    full_name: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    html_url: String,
    #[serde(default)]
    stargazers_count: u64,
    #[serde(default)]
    updated_at: Option<String>,
    owner: GhOwner,
}

#[derive(Debug, Deserialize)]
struct GhOwner {
    login: String,
    #[serde(default)]
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[async_trait]
impl AddonProvider for GitHubProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::GitHub
    }

    async fn search(
        &self,
        ctx: &ProviderContext<'_>,
        query: &str,
        flavor: GameFlavor,
    ) -> AppResult<Vec<SearchResult>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        // If the user typed `owner/repo`, resolve it directly!
        if trimmed.matches('/').count() == 1 && !trimmed.contains(' ') {
            if let Ok(info) = self
                .get_addon(ctx, trimmed, flavor, ReleaseChannel::Stable)
                .await
            {
                return Ok(vec![SearchResult {
                    provider: ProviderKind::GitHub,
                    external_id: info.external_id,
                    name: info.name,
                    summary: info.summary.unwrap_or_default(),
                    author: info.author.unwrap_or_else(|| "GitHub".into()),
                    download_count: None,
                    thumbnail_url: None,
                    external_url: info.external_url,
                    latest_version: Some(info.version),
                    download_url: Some(info.download_url),
                    changelog: info.changelog,
                    game_flavors: vec![flavor.provider_tag().to_string()],
                    updated_at: None,
                }]);
            }
        }

        let search_q = format!("{trimmed} topic:wow-addon");
        let url = format!(
            "{}/search/repositories?q={}&sort=stars&per_page=10",
            self.base_url,
            urlencoding_simple(&search_q)
        );
        let resp = Self::apply_auth(ctx.client.get(&url), ctx).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "GitHub".into(),
                message: format!("HTTP {}", resp.status()),
            });
        }
        let parsed: GhSearchResponse = resp.json().await?;
        Ok(parsed
            .items
            .into_iter()
            .map(|repo| SearchResult {
                provider: ProviderKind::GitHub,
                external_id: repo.full_name,
                name: repo.name,
                summary: repo.description.unwrap_or_default(),
                author: repo.owner.login,
                download_count: Some(repo.stargazers_count),
                thumbnail_url: repo.owner.avatar_url,
                external_url: Some(repo.html_url),
                latest_version: None,
                download_url: None,
                changelog: None,
                game_flavors: vec![flavor.provider_tag().to_string()],
                updated_at: repo.updated_at,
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
        let repo = external_id
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_start_matches("http://github.com/")
            .trim_end_matches(".git")
            .trim_end_matches('/');

        if !repo.contains('/') {
            return Err(WranglerError::InvalidInput(format!(
                "Invalid GitHub repository '{external_id}', expected 'owner/repo'"
            )));
        }

        let url = format!("{}/repos/{}/releases?per_page=10", self.base_url, repo);
        let resp = Self::apply_auth(ctx.client.get(&url), ctx).send().await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "GitHub".into(),
                message: format!("HTTP {} fetching releases for {}", resp.status(), repo),
            });
        }

        let releases: Vec<GhRelease> = resp.json().await?;
        let allow_prerelease = !matches!(channel, ReleaseChannel::Stable);

        let selected = releases
            .iter()
            .filter(|r| !r.draft)
            .filter(|r| allow_prerelease || !r.prerelease)
            .find(|r| Self::select_zip_asset(&r.assets, flavor).is_some())
            .or_else(|| {
                releases
                    .iter()
                    .filter(|r| !r.draft)
                    .find(|r| Self::select_zip_asset(&r.assets, flavor).is_some())
            })
            .ok_or_else(|| {
                WranglerError::NotFound(format!(
                    "No GitHub release with a .zip asset found for {repo}"
                ))
            })?;

        let asset = Self::select_zip_asset(&selected.assets, flavor).ok_or_else(|| {
            WranglerError::NotFound(format!("No .zip asset in release {}", selected.tag_name))
        })?;

        let (owner, repo_name) = repo.split_once('/').unwrap_or(("GitHub", repo));
        Ok(RemoteAddonInfo {
            provider: ProviderKind::GitHub,
            external_id: repo.to_string(),
            name: repo_name.to_string(),
            author: Some(owner.to_string()),
            summary: selected.name.clone(),
            version: selected.tag_name.clone(),
            download_url: asset.browser_download_url.clone(),
            external_url: selected
                .html_url
                .clone()
                .or_else(|| Some(format!("https://github.com/{repo}"))),
            changelog: selected.body.clone(),
        })
    }
}

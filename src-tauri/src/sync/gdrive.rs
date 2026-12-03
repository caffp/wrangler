use std::collections::HashMap;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::error::{AppResult, WranglerError};
use crate::models::{
    BackupManifest, BackupRecord, BackupScope, DownloadTarget, GoogleDriveCredentials,
    GoogleDriveStatus,
};
use crate::providers::wowup_hub::urlencoding_simple;
use crate::wow::wtf::build_backup_filename;

pub const BACKUP_FOLDER_NAME: &str = "Wrangler Backups";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_DRIVE_API: &str = "https://www.googleapis.com/drive/v3";
const GOOGLE_DRIVE_UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const DRIVE_SCOPE: &str =
    "https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email";

pub struct GoogleDriveClient {
    client: reqwest::Client,
    token_url: String,
    api_base: String,
    upload_base: String,
    userinfo_url: String,
}

impl GoogleDriveClient {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Wrangler/0.1.0 (+https://github.com/caffp/wrangler)")
            .timeout(Duration::from_secs(60))
            .build()
            .expect("failed to build google drive http client");
        Self {
            client,
            token_url: GOOGLE_TOKEN_URL.to_string(),
            api_base: GOOGLE_DRIVE_API.to_string(),
            upload_base: GOOGLE_DRIVE_UPLOAD.to_string(),
            userinfo_url: GOOGLE_USERINFO_URL.to_string(),
        }
    }

    pub fn with_endpoints(
        token_url: impl Into<String>,
        api_base: impl Into<String>,
        upload_base: impl Into<String>,
        userinfo_url: impl Into<String>,
    ) -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Wrangler/0.1.0-test")
            .timeout(Duration::from_secs(15))
            .build()
            .expect("failed to build test google drive client");
        Self {
            client,
            token_url: token_url.into(),
            api_base: api_base.into().trim_end_matches('/').to_string(),
            upload_base: upload_base.into().trim_end_matches('/').to_string(),
            userinfo_url: userinfo_url.into(),
        }
    }

    pub fn status_from_creds(creds: &GoogleDriveCredentials) -> GoogleDriveStatus {
        let has_client_id = creds
            .client_id
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let has_client_secret = creds
            .client_secret
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let connected = creds
            .refresh_token
            .as_deref()
            .is_some_and(|s| !s.is_empty())
            || creds
                .access_token
                .as_deref()
                .is_some_and(|s| !s.is_empty());

        GoogleDriveStatus {
            connected,
            has_client_id,
            client_id: creds.client_id.clone(),
            has_client_secret,
            email: creds.connected_email.clone(),
            folder_name: BACKUP_FOLDER_NAME.to_string(),
        }
    }

    /// Generate PKCE verifier (base64url of 32 CSPRNG bytes) and S256 challenge.
    pub fn generate_pkce_pair() -> (String, String) {
        let mut raw = [0u8; 32];
        raw[..16].copy_from_slice(Uuid::new_v4().as_bytes());
        raw[16..].copy_from_slice(Uuid::new_v4().as_bytes());
        let verifier = URL_SAFE_NO_PAD.encode(raw);
        let digest = Sha256::digest(verifier.as_bytes());
        let challenge = URL_SAFE_NO_PAD.encode(digest);
        (verifier, challenge)
    }

    /// Run an OAuth 2.0 PKCE loopback login flow directly against Google (no third-party server).
    /// `open_browser` receives the Google consent URL to launch in the user's system browser.
    pub async fn authenticate_loopback<F>(
        &self,
        mut creds: GoogleDriveCredentials,
        open_browser: F,
    ) -> AppResult<GoogleDriveCredentials>
    where
        F: FnOnce(&str) -> AppResult<()>,
    {
        let client_id = creds
            .client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                WranglerError::InvalidInput(
                    "Enter your free Google OAuth Desktop Client ID first.".into(),
                )
            })?
            .to_string();

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");

        let (verifier, challenge) = Self::generate_pkce_pair();
        let state = Uuid::new_v4().to_string();

        let auth_url = format!(
            "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&code_challenge={}&code_challenge_method=S256&state={}",
            urlencoding_simple(&client_id),
            urlencoding_simple(&redirect_uri),
            urlencoding_simple(DRIVE_SCOPE),
            urlencoding_simple(&challenge),
            urlencoding_simple(&state),
        );

        open_browser(&auth_url)?;

        // Wait up to 3 minutes for the single loopback OAuth redirect
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(180), listener.accept())
            .await
            .map_err(|_| WranglerError::Provider {
                provider: "Google Drive".into(),
                message: "Sign-in timed out after 3 minutes. Please try again.".into(),
            })??;

        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await?;
        let req_text = String::from_utf8_lossy(&buf[..n]);
        let request_line = req_text.lines().next().unwrap_or_default();
        let path_and_query = request_line.split_whitespace().nth(1).unwrap_or_default();
        let query = path_and_query.split_once('?').map(|(_, q)| q).unwrap_or("");

        let params = parse_query_params(query);
        if let Some(err) = params.get("error") {
            let html = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<html><body style='font-family:Segoe UI,sans-serif;padding:40px;background:#181a1f;color:#eef2f7'><h2>Google Drive connection canceled</h2><p>You can close this tab and return to Wrangler.</p></body></html>";
            let _ = stream.write_all(html.as_bytes()).await;
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("OAuth error: {err}"),
            });
        }

        if params.get("state").map(String::as_str) != Some(state.as_str()) {
            let html = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nInvalid OAuth state.";
            let _ = stream.write_all(html.as_bytes()).await;
            return Err(WranglerError::Security(
                "OAuth state mismatch during Google Drive login".into(),
            ));
        }

        let code = params
            .get("code")
            .cloned()
            .ok_or_else(|| WranglerError::Provider {
                provider: "Google Drive".into(),
                message: "Missing authorization code in Google OAuth callback".into(),
            })?;

        let ok_html = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<html><body style='font-family:Segoe UI,sans-serif;padding:40px;background:#181a1f;color:#eef2f7'><h2>Connected to Wrangler</h2><p>Google Drive backup sync is ready. You can close this browser tab.</p></body></html>";
        let _ = stream.write_all(ok_html.as_bytes()).await;

        let token_resp = self
            .exchange_code(
                &client_id,
                creds.client_secret.as_deref(),
                &code,
                &verifier,
                &redirect_uri,
            )
            .await?;

        let expires_at =
            (Utc::now() + ChronoDuration::seconds(token_resp.expires_in.unwrap_or(3600) - 60))
                .to_rfc3339();
        creds.access_token = Some(token_resp.access_token.clone());
        if let Some(rt) = token_resp.refresh_token {
            creds.refresh_token = Some(rt);
        }
        creds.expires_at = Some(expires_at);
        creds.connected_email = self.fetch_user_email(&token_resp.access_token).await.ok();
        creds.backup_folder_id = None;

        Ok(creds)
    }

    async fn exchange_code(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> AppResult<TokenResponse> {
        let mut form = vec![
            ("client_id", client_id),
            ("code", code),
            ("code_verifier", code_verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ];
        if let Some(secret) = client_secret.map(str::trim).filter(|s| !s.is_empty()) {
            form.push(("client_secret", secret));
        }

        let resp = self.client.post(&self.token_url).form(&form).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Token exchange failed (HTTP {status}): {body}"),
            });
        }
        Ok(resp.json().await?)
    }

    /// Ensure we have a valid access token, refreshing ONLY when the user triggers a Drive action.
    pub async fn ensure_fresh_access_token(
        &self,
        creds: &mut GoogleDriveCredentials,
    ) -> AppResult<String> {
        let is_valid = match (&creds.access_token, &creds.expires_at) {
            (Some(tok), Some(exp)) if !tok.is_empty() => DateTime::parse_from_rfc3339(exp)
                .map(|dt| dt.with_timezone(&Utc) > Utc::now())
                .unwrap_or(false),
            (Some(tok), None) if !tok.is_empty() => true,
            _ => false,
        };

        if is_valid {
            return Ok(creds.access_token.clone().unwrap());
        }

        let client_id = creds
            .client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| WranglerError::Provider {
                provider: "Google Drive".into(),
                message: "Google OAuth Client ID is missing".into(),
            })?
            .to_string();

        let refresh_token = creds
            .refresh_token
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| WranglerError::Provider {
                provider: "Google Drive".into(),
                message: "Google Drive session expired — click Connect Google Drive to sign in again.".into(),
            })?
            .to_string();

        let mut form: Vec<(&str, &str)> = vec![
            ("client_id", &client_id),
            ("refresh_token", &refresh_token),
            ("grant_type", "refresh_token"),
        ];
        let secret_trimmed = creds
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref sec) = secret_trimmed {
            form.push(("client_secret", sec));
        }

        let resp = self.client.post(&self.token_url).form(&form).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Token refresh failed (HTTP {status}). Reconnect Google Drive."),
            });
        }

        let tok: TokenResponse = resp.json().await?;
        let expires_at =
            (Utc::now() + ChronoDuration::seconds(tok.expires_in.unwrap_or(3600) - 60))
                .to_rfc3339();
        creds.access_token = Some(tok.access_token.clone());
        creds.expires_at = Some(expires_at);
        Ok(tok.access_token)
    }

    async fn fetch_user_email(&self, access_token: &str) -> AppResult<String> {
        let resp = self
            .client
            .get(&self.userinfo_url)
            .bearer_auth(access_token)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Failed to read user profile (HTTP {})", resp.status()),
            });
        }
        let info: UserInfoResponse = resp.json().await?;
        Ok(info.email)
    }

    pub async fn ensure_backup_folder(
        &self,
        access_token: &str,
        creds: &mut GoogleDriveCredentials,
    ) -> AppResult<String> {
        if let Some(id) = creds
            .backup_folder_id
            .as_deref()
            .filter(|s| !s.is_empty())
        {
            return Ok(id.to_string());
        }

        let q = format!(
            "mimeType='application/vnd.google-apps.folder' and name='{BACKUP_FOLDER_NAME}' and trashed=false"
        );
        let list_url = format!(
            "{}/files?q={}&fields=files(id,name)&spaces=drive",
            self.api_base,
            urlencoding_simple(&q)
        );
        let resp = self
            .client
            .get(&list_url)
            .bearer_auth(access_token)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Failed to locate backup folder (HTTP {})", resp.status()),
            });
        }
        let list: DriveFileList = resp.json().await?;
        if let Some(existing) = list.files.into_iter().next() {
            creds.backup_folder_id = Some(existing.id.clone());
            return Ok(existing.id);
        }

        // Create "Wrangler Backups" folder inside the user's Drive
        let create_url = format!("{}/files?fields=id,name", self.api_base);
        let meta = serde_json::json!({
            "name": BACKUP_FOLDER_NAME,
            "mimeType": "application/vnd.google-apps.folder"
        });
        let create_resp = self
            .client
            .post(&create_url)
            .bearer_auth(access_token)
            .json(&meta)
            .send()
            .await?;
        if !create_resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!(
                    "Failed to create '{BACKUP_FOLDER_NAME}' folder (HTTP {})",
                    create_resp.status()
                ),
            });
        }
        let created: DriveFile = create_resp.json().await?;
        creds.backup_folder_id = Some(created.id.clone());
        Ok(created.id)
    }

    pub async fn upload_backup(
        &self,
        access_token: &str,
        folder_id: &str,
        zip_bytes: &[u8],
        manifest: &BackupManifest,
    ) -> AppResult<BackupRecord> {
        let filename =
            build_backup_filename(manifest.target, &manifest.label, &manifest.created_at);
        let target_key = match manifest.target {
            DownloadTarget::WowRetail => "wow_retail",
            DownloadTarget::WowClassic => "wow_classic",
            DownloadTarget::WowForever => "wow_forever",
        };

        let metadata = serde_json::json!({
            "name": filename,
            "parents": [folder_id],
            "mimeType": "application/zip",
            "appProperties": {
                "wranglerTarget": target_key,
                "wranglerScope": manifest.scope.as_str(),
                "wranglerLabel": manifest.label,
                "wranglerFileCount": manifest.file_count.to_string(),
            }
        });
        let metadata_bytes = serde_json::to_vec(&metadata)?;

        let boundary = format!("wrangler_boundary_{}", Uuid::new_v4().simple());
        let mut body = Vec::with_capacity(metadata_bytes.len() + zip_bytes.len() + 256);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(&metadata_bytes);
        body.extend_from_slice(
            format!("\r\n--{boundary}\r\nContent-Type: application/zip\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(zip_bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let url = format!(
            "{}/files?uploadType=multipart&fields=id,name,size,createdTime,appProperties",
            self.upload_base
        );
        let resp = self
            .client
            .post(&url)
            .bearer_auth(access_token)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Upload failed (HTTP {status}): {err_txt}"),
            });
        }

        let uploaded: DriveFile = resp.json().await?;
        Ok(drive_file_to_record(uploaded))
    }

    pub async fn list_backups(
        &self,
        access_token: &str,
        folder_id: &str,
        target_filter: Option<DownloadTarget>,
    ) -> AppResult<Vec<BackupRecord>> {
        let q = format!("'{folder_id}' in parents and trashed=false and mimeType='application/zip'");
        let url = format!(
            "{}/files?q={}&orderBy=createdTime%20desc&pageSize=50&fields=files(id,name,size,createdTime,appProperties)",
            self.api_base,
            urlencoding_simple(&q)
        );
        let resp = self
            .client
            .get(&url)
            .bearer_auth(access_token)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Failed to list Google Drive backups (HTTP {})", resp.status()),
            });
        }

        let parsed: DriveFileList = resp.json().await?;
        let records = parsed
            .files
            .into_iter()
            .map(drive_file_to_record)
            .filter(|rec| target_filter.is_none_or(|t| rec.target == t))
            .collect();
        Ok(records)
    }

    pub async fn download_backup(&self, access_token: &str, file_id: &str) -> AppResult<Vec<u8>> {
        let url = format!("{}/files/{}?alt=media", self.api_base, file_id);
        let resp = self
            .client
            .get(&url)
            .bearer_auth(access_token)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Download failed (HTTP {})", resp.status()),
            });
        }
        Ok(resp.bytes().await?.to_vec())
    }

    pub async fn delete_backup(&self, access_token: &str, file_id: &str) -> AppResult<()> {
        let url = format!("{}/files/{}", self.api_base, file_id);
        let resp = self
            .client
            .delete(&url)
            .bearer_auth(access_token)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(WranglerError::Provider {
                provider: "Google Drive".into(),
                message: format!("Delete failed (HTTP {})", resp.status()),
            });
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct UserInfoResponse {
    email: String,
}

#[derive(Debug, Deserialize)]
struct DriveFileList {
    #[serde(default)]
    files: Vec<DriveFile>,
}

#[derive(Debug, Deserialize, Serialize)]
struct DriveFile {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(rename = "createdTime", default)]
    created_time: Option<String>,
    #[serde(rename = "appProperties", default)]
    app_properties: HashMap<String, String>,
}

fn parse_target_str(s: &str) -> DownloadTarget {
    match s {
        "wow_classic" => DownloadTarget::WowClassic,
        "wow_forever" => DownloadTarget::WowForever,
        _ => DownloadTarget::WowRetail,
    }
}

fn drive_file_to_record(file: DriveFile) -> BackupRecord {
    let target = file
        .app_properties
        .get("wranglerTarget")
        .map(|s| parse_target_str(s))
        .unwrap_or_else(|| {
            let lower = file.name.to_ascii_lowercase();
            if lower.contains("wow-forever") {
                DownloadTarget::WowForever
            } else if lower.contains("wow-classic") {
                DownloadTarget::WowClassic
            } else {
                DownloadTarget::WowRetail
            }
        });

    let scope = file
        .app_properties
        .get("wranglerScope")
        .map(|s| BackupScope::from_str_lossy(s))
        .unwrap_or(BackupScope::SavedVariablesOnly);

    let label = file
        .app_properties
        .get("wranglerLabel")
        .cloned()
        .unwrap_or_else(|| file.name.trim_end_matches(".zip").to_string());

    let file_count = file
        .app_properties
        .get("wranglerFileCount")
        .and_then(|s| s.parse::<usize>().ok());

    let size_bytes = file
        .size
        .as_deref()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);

    BackupRecord {
        id: file.id,
        filename: file.name,
        label,
        target,
        scope,
        source: "google_drive".to_string(),
        size_bytes,
        file_count,
        created_at: file.created_time.unwrap_or_else(|| Utc::now().to_rfc3339()),
        local_path: None,
    }
}

fn parse_query_params(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        }
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn test_gdrive_token_refresh_folder_upload_list_and_download() {
        let server = MockServer::start().await;

        // 1. Mock OAuth token refresh
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "fresh-token-123",
                "expires_in": 3600
            })))
            .mount(&server)
            .await;

        // 2. Mock folder lookup returning existing "Wrangler Backups" folder
        Mock::given(method("GET"))
            .and(path("/drive/v3/files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "files": [
                    {
                        "id": "folder-abc",
                        "name": "Wrangler Backups",
                        "size": "1024",
                        "createdTime": "2026-12-03T10:00:00Z",
                        "appProperties": {
                            "wranglerTarget": "wow_forever",
                            "wranglerScope": "saved_variables_only",
                            "wranglerLabel": "Raid Config",
                            "wranglerFileCount": "14"
                        }
                    }
                ]
            })))
            .mount(&server)
            .await;

        // 3. Mock multipart upload
        Mock::given(method("POST"))
            .and(path("/upload/drive/v3/files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "file-999",
                "name": "wrangler-wow-forever-20261203.zip",
                "size": "512",
                "createdTime": "2026-12-03T12:00:00Z",
                "appProperties": {
                    "wranglerTarget": "wow_forever",
                    "wranglerScope": "saved_variables_only",
                    "wranglerLabel": "Raid Config",
                    "wranglerFileCount": "14"
                }
            })))
            .mount(&server)
            .await;

        // 4. Mock file download
        Mock::given(method("GET"))
            .and(path("/drive/v3/files/file-999"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"PK_FAKE_ZIP".to_vec()))
            .mount(&server)
            .await;

        let gdrive = GoogleDriveClient::with_endpoints(
            format!("{}/token", server.uri()),
            format!("{}/drive/v3", server.uri()),
            format!("{}/upload/drive/v3", server.uri()),
            format!("{}/userinfo", server.uri()),
        );

        let mut creds = GoogleDriveCredentials {
            client_id: Some("test-client-id".into()),
            client_secret: None,
            access_token: Some("expired".into()),
            refresh_token: Some("refresh-xyz".into()),
            expires_at: Some("2020-01-01T00:00:00Z".into()),
            connected_email: Some("player@example.com".into()),
            backup_folder_id: None,
        };

        let token = gdrive.ensure_fresh_access_token(&mut creds).await.unwrap();
        assert_eq!(token, "fresh-token-123");

        let folder_id = gdrive.ensure_backup_folder(&token, &mut creds).await.unwrap();
        assert_eq!(folder_id, "folder-abc");

        let manifest = BackupManifest {
            target: DownloadTarget::WowForever,
            flavor: DownloadTarget::WowForever.flavor(),
            scope: BackupScope::SavedVariablesOnly,
            label: "Raid Config".into(),
            created_at: "2026-12-03T12:00:00Z".into(),
            file_count: 14,
            app_version: "0.1.0".into(),
        };

        let uploaded = gdrive
            .upload_backup(&token, &folder_id, b"zip-content", &manifest)
            .await
            .unwrap();
        assert_eq!(uploaded.id, "file-999");
        assert_eq!(uploaded.target, DownloadTarget::WowForever);
        assert_eq!(uploaded.label, "Raid Config");

        let listed = gdrive
            .list_backups(&token, &folder_id, Some(DownloadTarget::WowForever))
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);

        let downloaded = gdrive.download_backup(&token, "file-999").await.unwrap();
        assert_eq!(downloaded, b"PK_FAKE_ZIP");
    }
}

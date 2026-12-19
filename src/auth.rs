use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::launch;

// Public client id used by the official Minecraft launcher (not a secret).
const CLIENT_ID: &str = "00000000402b5328";
const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const DEVICE_CODE_URL: &str = "https://login.live.com/oauth20_connect.srf";
const TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Debug, Clone)]
pub struct DeviceCodeInfo {
    pub user_code: String,
    pub verification_uri: String,
    pub message: String,
}

struct DeviceCode {
    info: DeviceCodeInfo,
    device_code: String,
    interval: u64,
    expires_in: u64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub uuid: String,
    pub name: String,
    pub expires_at: u64,
    /// Offline ("cracked") account: no Microsoft login, no token.
    pub offline: bool,
}

pub enum AuthEvent {
    Code(DeviceCodeInfo),
    Done(Result<Session>),
}

#[derive(Serialize, Deserialize)]
struct StoredAuth {
    refresh_token: Option<String>,
    access_token: String,
    expires_at: u64,
    uuid: String,
    name: String,
    #[serde(default)]
    offline: bool,
}

/// All saved accounts plus the uuid of the active one.
#[derive(Serialize, Deserialize, Default)]
struct Store {
    #[serde(default)]
    active: String,
    #[serde(default)]
    accounts: Vec<StoredAuth>,
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
    #[serde(default)]
    message: String,
}

fn default_interval() -> u64 {
    5
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct TokenError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: DisplayClaims,
}

#[derive(Deserialize)]
struct DisplayClaims {
    xui: Vec<Xui>,
}

#[derive(Deserialize)]
struct Xui {
    uhs: String,
}

#[derive(Deserialize)]
struct McLoginResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct McProfile {
    id: String,
    name: String,
}

enum Poll {
    Pending,
    SlowDown,
    Ready { access_token: String, refresh_token: Option<String> },
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn http() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("failed to build http client")
}

fn auth_path() -> Result<PathBuf> {
    Ok(launch::data_dir()?.join("auth").join("session.json"))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .with_context(|| format!("failed to set permissions on {}", path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

fn accounts_path() -> Result<PathBuf> {
    Ok(launch::data_dir()?.join("auth").join("accounts.json"))
}

fn to_session(a: &StoredAuth) -> Session {
    Session {
        access_token: a.access_token.clone(),
        refresh_token: a.refresh_token.clone(),
        uuid: a.uuid.clone(),
        name: a.name.clone(),
        expires_at: a.expires_at,
        offline: a.offline,
    }
}

fn to_stored(s: &Session) -> StoredAuth {
    StoredAuth {
        refresh_token: s.refresh_token.clone(),
        access_token: s.access_token.clone(),
        expires_at: s.expires_at,
        uuid: s.uuid.clone(),
        name: s.name.clone(),
        offline: s.offline,
    }
}

fn write_store(store: &Store) -> Result<()> {
    let path = accounts_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).context("failed to create auth dir")?;
        set_mode(parent, 0o700)?;
    }
    let text = serde_json::to_string_pretty(store).context("failed to encode accounts")?;
    let mut f = fs::File::create(&path).context("failed to create accounts file")?;
    f.write_all(text.as_bytes())
        .context("failed to write accounts file")?;
    set_mode(&path, 0o600)?;
    Ok(())
}

/// Loads the account list; a single-account `session.json` from older
/// versions is migrated into it (and removed).
fn load_store() -> Store {
    if let Some(store) = accounts_path()
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Store>(&t).ok())
    {
        return store;
    }
    let mut store = Store::default();
    if let Ok(legacy) = auth_path() {
        if let Some(old) = fs::read_to_string(&legacy)
            .ok()
            .and_then(|t| serde_json::from_str::<StoredAuth>(&t).ok())
        {
            store.active = old.uuid.clone();
            store.accounts.push(old);
            if write_store(&store).is_ok() {
                let _ = fs::remove_file(&legacy);
            }
        }
    }
    store
}

fn active_of(store: &Store) -> Option<&StoredAuth> {
    store
        .accounts
        .iter()
        .find(|a| a.uuid == store.active)
        .or_else(|| store.accounts.first())
}

/// The active account, if any.
pub fn load_session() -> Result<Option<Session>> {
    let store = load_store();
    Ok(active_of(&store).map(to_session))
}

/// Every saved account.
pub fn list_accounts() -> Vec<Session> {
    load_store().accounts.iter().map(to_session).collect()
}

/// Saves the account (replacing one with the same uuid) and makes it active.
pub fn save_session(session: &Session) -> Result<()> {
    let mut store = load_store();
    let stored = to_stored(session);
    match store.accounts.iter_mut().find(|a| a.uuid == stored.uuid) {
        Some(existing) => *existing = stored,
        None => store.accounts.push(stored),
    }
    store.active = session.uuid.clone();
    write_store(&store)
}

/// Updates an existing account's tokens without changing which one is active.
fn update_session(session: &Session) -> Result<()> {
    let mut store = load_store();
    if let Some(existing) = store.accounts.iter_mut().find(|a| a.uuid == session.uuid) {
        *existing = to_stored(session);
        write_store(&store)?;
    }
    Ok(())
}

/// Makes the account active and returns it.
pub fn set_active(uuid: &str) -> Result<Option<Session>> {
    let mut store = load_store();
    if !store.accounts.iter().any(|a| a.uuid == uuid) {
        return Ok(None);
    }
    store.active = uuid.to_string();
    write_store(&store)?;
    Ok(active_of(&store).map(to_session))
}

/// Removes one account. If it was active, the first remaining one becomes active.
pub fn remove_account(uuid: &str) -> Result<()> {
    let mut store = load_store();
    store.accounts.retain(|a| a.uuid != uuid);
    if store.active == uuid {
        store.active = store
            .accounts
            .first()
            .map(|a| a.uuid.clone())
            .unwrap_or_default();
    }
    write_store(&store)
}

/// Same uuid vanilla servers give an offline-mode player (undashed).
pub fn offline_uuid(name: &str) -> String {
    use md5::{Digest, Md5};
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{name}").as_bytes());
    let mut b: [u8; 16] = hasher.finalize().into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn validate_offline_name(name: &str) -> Result<()> {
    if !(3..=16).contains(&name.len()) {
        bail!("Username must be 3 to 16 characters.");
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("Use only letters, numbers and underscores.");
    }
    Ok(())
}

/// Adds an offline account and makes it active.
pub fn add_offline(name: &str) -> Result<Session> {
    let name = name.trim();
    validate_offline_name(name)?;
    let session = Session {
        access_token: "0".to_string(),
        refresh_token: None,
        uuid: offline_uuid(name),
        name: name.to_string(),
        expires_at: u64::MAX,
        offline: true,
    };
    save_session(&session)?;
    Ok(session)
}

/// Value for the game's `--userType` argument.
pub fn user_type(session: &Session) -> &'static str {
    if session.offline {
        "legacy"
    } else {
        "msa"
    }
}

fn begin_device_login(client: &reqwest::blocking::Client) -> Result<DeviceCode> {
    let resp = client
        .post(DEVICE_CODE_URL)
        .form(&[
            ("client_id", CLIENT_ID),
            ("scope", SCOPE),
            ("response_type", "device_code"),
        ])
        .send()
        .context("failed to start Microsoft sign-in")?
        .error_for_status()
        .context("Microsoft device code request failed")?;
    let body: DeviceCodeResponse = resp
        .json()
        .context("failed to parse device code response")?;
    let message = if body.message.is_empty() {
        format!(
            "Open {} and enter the code {}.",
            body.verification_uri, body.user_code
        )
    } else {
        body.message
    };
    Ok(DeviceCode {
        info: DeviceCodeInfo {
            user_code: body.user_code,
            verification_uri: body.verification_uri,
            message,
        },
        device_code: body.device_code,
        interval: body.interval.max(3),
        expires_in: body.expires_in,
    })
}

fn poll_device_token(client: &reqwest::blocking::Client, device_code: &str) -> Result<Poll> {
    let resp = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", CLIENT_ID),
            ("device_code", device_code),
        ])
        .send()
        .context("failed to poll Microsoft sign-in")?;
    let status = resp.status();
    let text = resp.text().context("failed to read token response")?;
    if status.is_success() {
        let t: TokenResponse =
            serde_json::from_str(&text).context("failed to parse token response")?;
        return Ok(Poll::Ready {
            access_token: t.access_token,
            refresh_token: t.refresh_token,
        });
    }
    let err: TokenError = match serde_json::from_str(&text) {
        Ok(e) => e,
        Err(_) => bail!("Microsoft sign-in failed (HTTP {status})"),
    };
    match err.error.as_str() {
        "authorization_pending" => Ok(Poll::Pending),
        "slow_down" => Ok(Poll::SlowDown),
        "authorization_declined" => bail!("Microsoft sign-in was declined"),
        "expired_token" => bail!("Microsoft sign-in code expired"),
        other => {
            let desc = err.error_description.unwrap_or_default();
            if desc.is_empty() {
                bail!("Microsoft sign-in failed: {other}");
            }
            bail!("Microsoft sign-in failed: {desc}");
        }
    }
}

fn xbl_authenticate(
    client: &reqwest::blocking::Client,
    msa_access_token: &str,
) -> Result<(String, String)> {
    let body = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("t={msa_access_token}")
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let resp = client
        .post(XBL_URL)
        .json(&body)
        .send()
        .context("Xbox Live authentication request failed")?;
    let status = resp.status();
    let text = resp.text().context("failed to read Xbox Live response")?;
    if !status.is_success() {
        bail!("Xbox Live authentication failed (HTTP {status})");
    }
    let body: XblResponse = serde_json::from_str(&text)
        .context("failed to parse Xbox Live response")?;
    let uhs = body
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .context("Xbox Live response missing user hash")?;
    Ok((body.token, uhs))
}

fn xsts_authorize(
    client: &reqwest::blocking::Client,
    xbl_token: &str,
) -> Result<String> {
    let body = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let resp = client
        .post(XSTS_URL)
        .json(&body)
        .send()
        .context("Xbox Live authorization request failed")?;
    let status = resp.status();
    let text = resp.text().context("failed to read XSTS response")?;
    if !status.is_success() {
        bail!("Xbox Live authorization failed (HTTP {status}). Is this account allowed to play Minecraft?");
    }
    let body: XblResponse =
        serde_json::from_str(&text).context("failed to parse XSTS response")?;
    Ok(body.token)
}

fn mc_login(
    client: &reqwest::blocking::Client,
    uhs: &str,
    xsts_token: &str,
) -> Result<McLoginResponse> {
    let body = json!({
        "identityToken": format!("XBL3.0 x={uhs};{xsts_token}")
    });
    let resp = client
        .post(MC_LOGIN_URL)
        .json(&body)
        .send()
        .context("Minecraft authentication request failed")?
        .error_for_status()
        .context("Minecraft authentication failed")?;
    resp.json()
        .context("failed to parse Minecraft authentication response")
}

fn mc_profile(client: &reqwest::blocking::Client, access_token: &str) -> Result<McProfile> {
    // 404 right after login can be a propagation delay; retry briefly.
    for attempt in 0..5 {
        let resp = client
            .get(MC_PROFILE_URL)
            .bearer_auth(access_token)
            .send()
            .context("failed to fetch Minecraft profile")?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            if attempt < 4 {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
            break;
        }
        let resp = resp
            .error_for_status()
            .context("failed to fetch Minecraft profile")?;
        return resp.json().context("failed to parse Minecraft profile");
    }
    bail!("This Microsoft account does not own Minecraft: Java Edition.")
}

fn authenticate_minecraft(client: &reqwest::blocking::Client, msa_token: &str) -> Result<Session> {
    let (xbl_token, uhs) = xbl_authenticate(client, msa_token)?;
    let xsts_token = xsts_authorize(client, &xbl_token)?;
    let login = mc_login(client, &uhs, &xsts_token)?;
    let profile = mc_profile(client, &login.access_token)?;
    Ok(Session {
        access_token: login.access_token,
        refresh_token: None,
        uuid: profile.id,
        name: profile.name,
        expires_at: now_secs() + login.expires_in,
        offline: false,
    })
}

fn refresh_msa_token(
    client: &reqwest::blocking::Client,
    refresh_token: &str,
) -> Result<(String, Option<String>)> {
    let resp = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", CLIENT_ID),
            ("refresh_token", refresh_token),
            ("scope", SCOPE),
        ])
        .send()
        .context("failed to refresh Microsoft token")?
        .error_for_status()
        .context("Microsoft token refresh failed; sign in again")?;
    let body: TokenResponse = resp
        .json()
        .context("failed to parse Microsoft refresh response")?;
    Ok((body.access_token, body.refresh_token))
}

/// Returns a session that is valid for at least the next minute, refreshing if needed.
pub fn ensure_valid(session: &Session) -> Result<Session> {
    if session.offline || session.expires_at > now_secs() + 60 {
        return Ok(session.clone());
    }
    force_refresh(session)
}

/// Refreshes the session even if its expiry time has not passed (the token may have been revoked).
pub fn force_refresh(session: &Session) -> Result<Session> {
    let refresh_token = session
        .refresh_token
        .as_deref()
        .context("session expired and no refresh token is stored; sign in again")?;
    let client = http()?;
    let (msa_token, new_refresh) = refresh_msa_token(&client, refresh_token)?;
    let mut fresh = authenticate_minecraft(&client, &msa_token)?;
    fresh.refresh_token = new_refresh.or_else(|| session.refresh_token.clone());
    update_session(&fresh)?;
    Ok(fresh)
}

fn run_login(tx: &Sender<AuthEvent>) -> Result<Session> {
    let client = http()?;
    let device = begin_device_login(&client)?;
    let _ = tx.send(AuthEvent::Code(device.info.clone()));

    let deadline = SystemTime::now() + Duration::from_secs(device.expires_in);
    let mut interval = device.interval;
    loop {
        if SystemTime::now() > deadline {
            bail!("Microsoft sign-in code expired; try again");
        }
        std::thread::sleep(Duration::from_secs(interval));
        match poll_device_token(&client, &device.device_code)? {
            Poll::Pending => {}
            Poll::SlowDown => interval += 5,
            Poll::Ready {
                access_token,
                refresh_token,
            } => {
                let mut session = authenticate_minecraft(&client, &access_token)?;
                session.refresh_token = refresh_token;
                save_session(&session)?;
                return Ok(session);
            }
        }
    }
}

/// Starts the device-code flow on a background thread. The receiver yields the
/// code to show the user, then the final result.
pub fn spawn_login() -> Receiver<AuthEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let result = run_login(&tx);
        let _ = tx.send(AuthEvent::Done(result));
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_vanilla() {
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
    }

    #[test]
    fn offline_name_rules() {
        assert!(validate_offline_name("Steve_1").is_ok());
        assert!(validate_offline_name("ab").is_err());
        assert!(validate_offline_name("has space").is_err());
        assert!(validate_offline_name("seventeen_chars_xx").is_err());
    }
}

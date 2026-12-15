use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::blocking::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};
use url::Url;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Service {
    Google,
    Spotify,
    GoogleDrive,
}
impl Service {
    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "YouTube",
            Self::Spotify => "Spotify",
            Self::GoogleDrive => "Google Drive",
        }
    }
}
#[derive(Clone)]
pub struct Session {
    pub service: Service,
    token: String,
    expires: Instant,
}
impl Session {
    pub fn from_token(service: Service, token: String, expires_in_secs: u64) -> Self {
        Self {
            service,
            token,
            expires: Instant::now() + Duration::from_secs(expires_in_secs.min(86400)),
        }
    }
    pub fn bearer_token(&self) -> &str {
        &self.token
    }
    pub fn expired(&self) -> bool {
        Instant::now() >= self.expires
    }
}
#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub subtitle: String,
    pub url: String,
    pub playlist: Option<String>,
}
#[derive(Clone, Debug)]
pub enum Query {
    Playlists,
    Tracks(String),
    Search(String),
    Liked,
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()?)
}
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 160
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
pub fn open(link: &str) -> Result<()> {
    let u = Url::parse(link)?;
    ensure!(
        link == crate::integrations::PROJECT_URL
            || crate::integrations::valid_release_url(link)
            || u.scheme() == "https"
            && matches!(
                u.host_str(),
                Some(
                    "accounts.google.com"
                        | "accounts.spotify.com"
                        | "www.youtube.com"
                        | "music.youtube.com"
                        | "open.spotify.com"
                        | "www.last.fm"
                        | "libre.fm"
                )
            ),
        "Unknown service"
    );
    #[cfg(unix)]{
        let opener=if cfg!(target_os="macos"){"open"}else{"xdg-open"};
        let mut child=std::process::Command::new(opener).arg(link).spawn()?;
        std::thread::spawn(move||{let _=child.wait();});
    }
    #[cfg(windows)]{
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, w},
    };
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(link),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        result.0 as usize > 32,
        "Windows could not open the default browser"
    );
    }
    Ok(())
}
fn callback(request: &str, state: &str) -> Result<String> {
    let path = request
        .lines()
        .next()
        .and_then(|s| s.strip_prefix("GET "))
        .and_then(|s| s.split_once(' '))
        .context("Invalid callback")?
        .0;
    ensure!(path.starts_with("/?"), "Unexpected callback");
    let u = Url::parse(&format!("http://127.0.0.1{path}"))?;
    let param = |key: &str| {
        u.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.to_string())
    };
    ensure!(
        param("state").as_deref() == Some(state),
        "Sign-in state mismatch"
    );
    param("code").context("Authorization declined")
}
pub fn login(service: Service, config: String) -> Result<Session> {
    let google = matches!(service, Service::Google | Service::GoogleDrive);
    let (id, secret) = if google {
        let root: Value = serde_json::from_reader(std::fs::File::open(config)?)?;
        let installed = &root["installed"];
        (
            installed["client_id"]
                .as_str()
                .context("Choose a Google desktop OAuth client JSON")?
                .to_string(),
            installed["client_secret"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        )
    } else {
        ensure!(valid(config.trim()), "Invalid Spotify client ID");
        (config.trim().to_string(), String::new())
    };
    let listener = TcpListener::bind(("127.0.0.1", if google { 0 } else { 43829 }))?;
    listener.set_nonblocking(true)?;
    let redirect = format!("http://{}/", listener.local_addr()?);
    let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    let (auth, token, scope) = match service {
        Service::Google => (
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token",
            "https://www.googleapis.com/auth/youtube.readonly",
        ),
        Service::GoogleDrive => (
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token",
            "https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile",
        ),
        Service::Spotify => (
            "https://accounts.spotify.com/authorize",
            "https://accounts.spotify.com/api/token",
            "playlist-read-private user-library-read",
        ),
    };
    let mut u = Url::parse(auth)?;
    u.query_pairs_mut().extend_pairs([
        ("client_id", &*id),
        ("response_type", "code"),
        ("scope", scope),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    open(u.as_str())?;
    let start = Instant::now();
    let code = loop {
        if start.elapsed().as_secs() > 150 {
            bail!("Sign-in timed out")
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(Duration::from_secs(3)))?;
                let mut req = [0u8; 8192];
                let n = stream.read(&mut req)?;
                let data = String::from_utf8_lossy(&req[..n]);
                if data.starts_with("GET /favicon") {
                    continue;
                }
                let result = callback(&data, &state);
                let _=stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Sonus to see the sign-in result.");
                break result?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(75))
            }
            Err(e) => return Err(e.into()),
        }
    };
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("client_id", &id),
        ("code", &code),
        ("redirect_uri", &redirect),
        ("code_verifier", &verifier),
    ];
    if google && !secret.is_empty() {
        form.push(("client_secret", &secret))
    }
    let data: Value = client()?
        .post(token)
        .form(&form)
        .send()?
        .error_for_status()?
        .json()?;
    let token = data["access_token"]
        .as_str()
        .context("Missing access token")?
        .into();
    let expires = Instant::now()
        + Duration::from_secs(data["expires_in"].as_u64().unwrap_or(3600).min(86400));
    Ok(Session {
        service,
        token,
        expires,
    })
}
impl Session {
    pub fn fetch(&self, query: Query) -> Result<Vec<Entry>> {
        ensure!(
            Instant::now() < self.expires,
            "Session expired. Sign in again."
        );
        let google = self.service == Service::Google;
        let api = client()?;
        let mut rows = vec![];
        let list = matches!(query, Query::Playlists);
        let search = matches!(query, Query::Search(_));
        if let Query::Tracks(id) = &query {
            ensure!(valid(id), "Invalid playlist identifier")
        }
        let endpoint = if google {
            match &query {
                Query::Playlists => "playlists?part=snippet&mine=true".into(),
                Query::Liked => "videos?part=snippet&myRating=like".into(),
                Query::Tracks(id) => format!("playlistItems?part=snippet&playlistId={id}"),
                Query::Search(_) => "search?part=snippet&type=video&videoCategoryId=10".into(),
            }
        } else {
            match &query {
                Query::Playlists => "me/playlists".into(),
                Query::Liked => "me/tracks".into(),
                Query::Tracks(id) => format!("playlists/{id}/items"),
                Query::Search(_) => "search?type=track".into(),
            }
        };
        let base = if google {
            "https://www.googleapis.com/youtube/v3/"
        } else {
            "https://api.spotify.com/v1/"
        };
        let mut page = String::new();
        for _ in 0..100 {
            let mut u = Url::parse(&format!("{base}{endpoint}"))?;
            if let Query::Search(q) = &query {
                u.query_pairs_mut().append_pair("q", q);
            }
            if google {
                u.query_pairs_mut().append_pair("maxResults", "50");
                if !page.is_empty() {
                    u.query_pairs_mut().append_pair("pageToken", &page);
                }
            } else {
                u.query_pairs_mut()
                    .append_pair("limit", if search { "10" } else { "50" })
                    .append_pair("offset", &page.parse::<usize>().unwrap_or(0).to_string());
            }
            let data: Value = api
                .get(u)
                .bearer_auth(&self.token)
                .send()?
                .error_for_status()
                .map_err(|e| e.without_url())?
                .json()?;
            let data = if !google && search {
                &data["tracks"]
            } else {
                &data
            };
            let items = data["items"].as_array().context("Missing results")?;
            for v in items {
                let item = if google || list || search {
                    v
                } else {
                    v.get("item").or_else(|| v.get("track")).unwrap_or(v)
                };
                let s = if google { &item["snippet"] } else { item };
                let id = if google && matches!(query, Query::Tracks(_)) {
                    &s["resourceId"]["videoId"]
                } else if google && search {
                    &item["id"]["videoId"]
                } else {
                    &item["id"]
                };
                let Some(id) = id.as_str().filter(|x| valid(x)) else {
                    continue;
                };
                let name = s[if google { "title" } else { "name" }]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let sub = if google {
                    &s["channelTitle"]
                } else if list {
                    &s["owner"]["display_name"]
                } else {
                    &s["artists"][0]["name"]
                };
                let prefix = match (google, list) {
                    (true, true) => "https://www.youtube.com/playlist?list=",
                    (true, false) => "https://www.youtube.com/watch?v=",
                    (false, true) => "https://open.spotify.com/playlist/",
                    _ => "https://open.spotify.com/track/",
                };
                rows.push(Entry {
                    name,
                    subtitle: sub.as_str().unwrap_or_default().into(),
                    url: format!("{prefix}{id}"),
                    playlist: list.then(|| id.to_string()),
                });
            }
            if search || items.is_empty() {
                break;
            }
            if google {
                if let Some(s) = data["nextPageToken"].as_str() {
                    page = s.into()
                } else {
                    break;
                }
            } else if data["next"].is_null() {
                break;
            } else {
                page = (page.parse::<usize>().unwrap_or_default() + items.len()).to_string()
            }
        }
        Ok(rows)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_check() {
        assert!(callback("GET /?code=x&state=no HTTP/1.1", "ok").is_err());
        assert_eq!(
            callback("GET /?code=x%2By&state=ok HTTP/1.1", "ok").unwrap(),
            "x+y"
        );
        assert!(callback("GET /?state=ok&error=access_denied HTTP/1.1", "ok").is_err())
    }
    #[test]
    fn id_check() {
        assert!(!valid("../me"));
        assert!(valid("PLab_4-a"))
    }
}

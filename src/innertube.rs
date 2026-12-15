use crate::model::{Line, lrc};
use anyhow::{Result, bail, ensure};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use url::Url;

const MUSIC_BASE: &str = "https://music.youtube.com/youtubei/v1";
const YOUTUBE_BASE: &str = "https://www.youtube.com/youtubei/v1";
const MUSIC_ORIGIN: &str = "https://music.youtube.com";
const WEB_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
const DEFAULT_WEB_REMIX_VERSION: &str = "1.20260707.12.00";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchFilter {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
    Videos,
}

impl SearchFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Songs => "Songs",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Playlists => "Playlists",
            Self::Videos => "Videos",
        }
    }

    pub fn params(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Songs => Some("EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"),
            Self::Albums => Some("EgWKAQIYAWoKEAkQBRAKEAMQBA%3D%3D"),
            Self::Artists => Some("EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D"),
            Self::Playlists => Some("EgWKAQIoAWoKEAkQBRAKEAMQBA%3D%3D"),
            Self::Videos => Some("EgWKAQIQAWoKEAkQBRAKEAMQBA%3D%3D"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct YtTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub artist_browse_id: Option<String>,
    pub album: String,
    pub album_browse_id: Option<String>,
    pub duration_secs: f32,
    pub duration_text: String,
    pub thumbnail_url: String,
    pub is_video: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct YtBrowse {
    pub browse_id: String,
    pub params: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
    pub thumbnail_url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum YtEntry {
    Track(YtTrack),
    Browse(YtBrowse),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct YtShelf {
    pub title: String,
    pub items: Vec<YtEntry>,
    pub is_grid: bool,
    pub more_browse_id: Option<String>,
    pub more_params: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct YtPage {
    pub browse_id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub meta: String,
    pub description: String,
    pub thumbnail_url: String,
    pub artist_name: String,
    pub artist_browse_id: Option<String>,
    pub artist_params: Option<String>,
    pub shelves: Vec<YtShelf>,
    pub tracks: Vec<YtTrack>,
    pub continuation: Option<String>,
    pub radio_playlist_id: Option<String>,
    pub shuffle_playlist_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedStream {
    pub url: String,
    pub mime_type: String,
    pub format_label: String,
    pub kbps: u32,
    pub client_name: String,
    pub headers: Vec<(String, String)>,
    pub loudness_db: Option<f32>,
    pub content_length: Option<u64>,
    pub range_chunk_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct InnertubeSession {
    pub base_url: String,
    pub cookie: Option<String>,
    pub visitor_data: Option<String>,
    pub client_version: String,
    pub data_sync_id: Option<String>,
    pub page_id: Option<String>,
    pub auth_user: String,
    pub logged_in: bool,
}

impl Default for InnertubeSession {
    fn default() -> Self {
        Self {
            base_url: MUSIC_BASE.into(),
            cookie: None,
            visitor_data: None,
            client_version: DEFAULT_WEB_REMIX_VERSION.into(),
            data_sync_id: None,
            page_id: None,
            auth_user: "0".into(),
            logged_in: false,
        }
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 160
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub fn sha1_hex(input: &[u8]) -> String {
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, slot) in w[..16].iter_mut().enumerate() {
            let o = i * 4;
            *slot = u32::from_be_bytes([chunk[o], chunk[o + 1], chunk[o + 2], chunk[o + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }
    format!("{h0:08x}{h1:08x}{h2:08x}{h3:08x}{h4:08x}")
}

pub fn extract_sapisid(cookie: &str) -> Option<&str> {
    for name in ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"] {
        for part in cookie.split(';') {
            let trimmed = part.trim();
            if let Some((k, v)) = trimmed.split_once('=')
                && k.trim() == name
                && !v.trim().is_empty()
            {
                return Some(v.trim());
            }
        }
    }
    None
}

pub fn sapisid_hash(cookie: &str, origin: &str, timestamp: u64) -> Option<String> {
    let sapisid = extract_sapisid(cookie)?;
    let input = format!("{timestamp} {sapisid} {origin}");
    Some(format!(
        "SAPISIDHASH {timestamp}_{}",
        sha1_hex(input.as_bytes())
    ))
}

fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn build_client(https_only: bool) -> Result<Client> {
    let mut builder = Client::builder()
        .https_only(https_only)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(25));
    if !https_only {
        builder = builder.no_proxy();
    }
    Ok(builder.build()?)
}

fn is_visitor_token(s: &str) -> bool {
    s.len() >= 42
        && s.starts_with("Cg")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'%'))
}

fn find_visitor_data(val: &Value) -> Option<String> {
    match val {
        Value::String(s) if is_visitor_token(s) => Some(s.clone()),
        Value::Array(arr) => arr.iter().find_map(find_visitor_data),
        Value::Object(map) => map.values().find_map(find_visitor_data),
        _ => None,
    }
}

fn extract_quoted_field(html: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = html.find(&needle)?;
    let after = html[pos + needle.len()..].trim_start();
    let after = after.strip_prefix(':')?.trim_start();
    if let Some(rest) = after.strip_prefix('"') {
        let end = rest.find('"')?;
        let val = &rest[..end];
        (!val.is_empty()).then(|| val.to_string())
    } else {
        let end = after
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(after.len());
        let val = &after[..end];
        (!val.is_empty()).then(|| val.to_string())
    }
}

impl InnertubeSession {
    fn https_only(&self) -> bool {
        !self.base_url.starts_with("http://")
    }

    pub fn ensure_visitor_data(&mut self) -> Option<String> {
        if let Some(v) = &self.visitor_data {
            return Some(v.clone());
        }
        if !self.https_only() {
            return None;
        }
        let client = build_client(true).ok()?;
        let body = client
            .get("https://www.youtube.com/sw.js_data")
            .header(reqwest::header::USER_AGENT, WEB_USER_AGENT)
            .send()
            .ok()?
            .text()
            .ok()?;
        let json_str = body.split_once('\n').map(|(_, rest)| rest).unwrap_or(&body);
        let parsed: Value = serde_json::from_str(json_str).ok()?;
        let found = find_visitor_data(&parsed);
        if let Some(v) = &found {
            self.visitor_data = Some(v.clone());
        }
        found
    }

    pub fn adopt_cookie(&mut self, raw_cookie: String) -> Result<bool> {
        let trimmed = raw_cookie.trim().to_string();
        ensure!(!trimmed.is_empty(), "Paste a YouTube Music session cookie");
        ensure!(
            extract_sapisid(&trimmed).is_some(),
            "Cookie does not contain SAPISID / __Secure-3PAPISID"
        );
        self.cookie = Some(trimmed.clone());
        self.data_sync_id = None;
        self.page_id = None;
        self.visitor_data = None;
        self.logged_in = false;

        let client = build_client(true)?;
        let mut req = client
            .get(format!("{MUSIC_ORIGIN}/"))
            .header(reqwest::header::USER_AGENT, WEB_USER_AGENT)
            .header(reqwest::header::COOKIE, &trimmed);
        if let Some(auth) = sapisid_hash(&trimmed, MUSIC_ORIGIN, epoch()) {
            req = req.header(reqwest::header::AUTHORIZATION, auth);
        }
        let html = req.send()?.error_for_status()?.text()?;
        if let Some(ver) = extract_quoted_field(&html, "INNERTUBE_CLIENT_VERSION") {
            self.client_version = ver;
        }
        let logged_in = extract_quoted_field(&html, "LOGGED_IN").as_deref() == Some("true");
        if !logged_in {
            self.cookie = None;
            bail!("YouTube Music returned a signed-out session. Refresh your cookie.");
        }
        self.page_id = extract_quoted_field(&html, "DELEGATED_SESSION_ID");
        self.data_sync_id = self
            .page_id
            .clone()
            .or_else(|| extract_quoted_field(&html, "DATASYNC_ID"))
            .map(|id| id.split("||").next().unwrap_or(&id).to_string());
        self.auth_user = extract_quoted_field(&html, "SESSION_INDEX").unwrap_or_else(|| "0".into());
        if let Some(v) = extract_quoted_field(&html, "VISITOR_DATA") {
            self.visitor_data = Some(v);
        }
        self.logged_in = true;
        Ok(true)
    }

    pub fn sign_out(&mut self) {
        *self = Self::default();
    }

    fn web_remix_context(&self) -> Value {
        let mut client_obj = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": self.client_version,
            "hl": "en",
            "gl": "US",
        });
        if let Some(v) = &self.visitor_data {
            client_obj["visitorData"] = json!(v);
        }
        let mut user = json!({});
        if self.logged_in
            && let Some(id) = &self.data_sync_id
        {
            user["onBehalfOfUser"] = json!(id);
        }
        json!({
            "client": client_obj,
            "user": user,
        })
    }

    fn post_music(&mut self, endpoint: &str, mut body: Value) -> Result<Value> {
        let _ = self.ensure_visitor_data();
        body["context"] = self.web_remix_context();
        let url = format!(
            "{}/{}?prettyPrint=false",
            self.base_url.trim_end_matches('/'),
            endpoint
        );
        let client = build_client(self.https_only())?;
        let mut req = client
            .post(&url)
            .header(reqwest::header::USER_AGENT, WEB_USER_AGENT)
            .header(reqwest::header::ORIGIN, MUSIC_ORIGIN)
            .header(reqwest::header::REFERER, format!("{MUSIC_ORIGIN}/"))
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", &self.client_version)
            .header("X-Origin", MUSIC_ORIGIN)
            .json(&body);
        if let Some(v) = &self.visitor_data {
            req = req.header("X-Goog-Visitor-Id", v);
        }
        if let Some(cookie) = &self.cookie
            && self.logged_in
        {
            req = req
                .header(reqwest::header::COOKIE, cookie)
                .header("X-Goog-AuthUser", &self.auth_user);
            if let Some(page_id) = &self.page_id {
                req = req.header("X-Goog-PageId", page_id);
            }
            if let Some(auth) = sapisid_hash(cookie, MUSIC_ORIGIN, epoch()) {
                req = req.header(reqwest::header::AUTHORIZATION, auth);
            }
        }
        let resp = req.send().map_err(|e| e.without_url())?;
        let status = resp.status();
        ensure!(
            status.is_success(),
            "Innertube {endpoint} failed ({status})"
        );
        Ok(resp.json()?)
    }

    pub fn browse(&mut self, browse_id: &str, params: Option<&str>) -> Result<YtPage> {
        let mut body = json!({ "browseId": browse_id });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        let root = self.post_music("browse", body)?;
        let mut page = parse_browse_page(&root);
        page.browse_id = browse_id.to_string();
        if page.kind.is_empty() {
            page.kind = infer_page_kind(browse_id).to_string();
        }
        Ok(page)
    }

    pub fn browse_continuation(&mut self, token: &str) -> Result<YtPage> {
        let root = self.post_music("browse", json!({ "continuation": token }))?;
        Ok(parse_browse_page(&root))
    }

    pub fn search(&mut self, query: &str, filter: SearchFilter) -> Result<YtPage> {
        let mut body = json!({ "query": query });
        if let Some(p) = filter.params() {
            body["params"] = json!(p);
        }
        let root = self.post_music("search", body)?;
        let mut page = parse_search_page(&root, filter == SearchFilter::Videos);
        page.title = format!("Search: {query}");
        Ok(page)
    }

    pub fn search_suggestions(&mut self, query: &str) -> Result<Vec<String>> {
        let root = self.post_music("music/get_search_suggestions", json!({ "input": query }))?;
        Ok(parse_search_suggestions(&root))
    }

    pub fn next(
        &mut self,
        video_id: &str,
        playlist_id: Option<&str>,
    ) -> Result<(Vec<YtTrack>, Option<String>)> {
        let mut body = json!({
            "videoId": video_id,
            "isAudioOnly": true,
        });
        if let Some(pid) = playlist_id {
            body["playlistId"] = json!(pid);
        }
        let root = self.post_music("next", body)?;
        Ok((parse_next_tracks(&root), extract_lyrics_browse_id(&root)))
    }

    pub fn lyrics(&mut self, video_id: &str) -> Result<Vec<Line>> {
        let (_, Some(browse_id)) = self.next(video_id, None)? else {
            return Ok(vec![]);
        };
        self.lyrics_from_browse_id(&browse_id)
    }

    pub fn lyrics_from_browse_id(&mut self, browse_id: &str) -> Result<Vec<Line>> {
        let _ = self.ensure_visitor_data();
        let mut client_obj = json!({
            "clientName": "ANDROID_MUSIC",
            "clientVersion": "7.21.50",
            "clientFormFactor": "SMALL_FORM_FACTOR",
            "androidSdkVersion": 33,
            "osName": "Android",
            "osVersion": "13",
            "platform": "MOBILE",
            "hl": "en",
            "gl": "US",
        });
        if let Some(v) = &self.visitor_data {
            client_obj["visitorData"] = json!(v);
        }
        let body = json!({
            "context": { "client": client_obj },
            "browseId": browse_id,
        });
        let url = format!(
            "{}/browse?prettyPrint=false",
            self.base_url.trim_end_matches('/')
        );
        let client = build_client(self.https_only())?;
        let resp = client
            .post(&url)
            .header(
                reqwest::header::USER_AGENT,
                "com.google.android.apps.youtube.music/7.21.50 (Linux; U; Android 13) gzip",
            )
            .header("X-YouTube-Client-Name", "21")
            .header("X-YouTube-Client-Version", "7.21.50")
            .json(&body)
            .send()
            .map_err(|e| e.without_url())?;
        if resp.status().is_success()
            && let Ok(root) = resp.json::<Value>()
        {
            let lines = parse_lyrics(&root);
            if lyrics_are_synced(&lines) {
                return Ok(lines);
            }
            if let Ok(web_root) = self.post_music("browse", json!({ "browseId": browse_id })) {
                let web_lines = parse_lyrics(&web_root);
                if lyrics_are_synced(&web_lines) || (lines.is_empty() && !web_lines.is_empty()) {
                    return Ok(web_lines);
                }
            }
            return Ok(lines);
        }
        if let Ok(web_root) = self.post_music("browse", json!({ "browseId": browse_id })) {
            return Ok(parse_lyrics(&web_root));
        }
        Ok(vec![])
    }

    pub fn resolve_stream(
        &mut self,
        video_id: &str,
        max_kbps: Option<u32>,
    ) -> Result<ResolvedStream> {
        ensure!(valid_id(video_id), "Invalid video identifier");
        let _ = self.ensure_visitor_data();
        let player_base = if self.base_url == MUSIC_BASE {
            YOUTUBE_BASE
        } else {
            self.base_url.trim_end_matches('/')
        };
        let client = build_client(self.https_only())?;
        let mut last_reason = String::new();

        for profile in player_profiles() {
            let mut client_obj = json!({
                "clientName": profile.client_name,
                "clientVersion": profile.client_version,
                "osName": profile.os_name,
                "osVersion": profile.os_version,
                "deviceMake": profile.device_make,
                "deviceModel": profile.device_model,
                "hl": "en",
                "gl": "US",
            });
            if let Some(sdk) = profile.android_sdk {
                client_obj["androidSdkVersion"] = json!(sdk);
            }
            if let Some(v) = &self.visitor_data {
                client_obj["visitorData"] = json!(v);
            }
            let body = json!({
                "context": { "client": client_obj },
                "videoId": video_id,
                "contentCheckOk": true,
                "racyCheckOk": true,
            });
            let url = format!("{player_base}/player?prettyPrint=false");
            let mut req = client
                .post(&url)
                .header(reqwest::header::USER_AGENT, profile.user_agent)
                .header("X-YouTube-Client-Name", profile.client_id)
                .header("X-YouTube-Client-Version", profile.client_version)
                .json(&body);
            if let Some(v) = &self.visitor_data {
                req = req.header("X-Goog-Visitor-Id", v);
            }
            let Ok(resp) = req.send() else {
                last_reason = format!("{} request failed", profile.client_name);
                continue;
            };
            if !resp.status().is_success() {
                if matches!(resp.status().as_u16(), 401 | 403) {
                    bail!("YouTube denied playback (HTTP {})", resp.status())
                }
                last_reason = format!("Player returned HTTP {}", resp.status());
                continue;
            }
            let Ok(root) = resp.json::<Value>() else {
                continue;
            };
            let status = root["playabilityStatus"]["status"]
                .as_str()
                .unwrap_or_default();
            if status != "OK" {
                if status == "LOGIN_REQUIRED" {
                    bail!("LOGIN_REQUIRED")
                }
                let reason = root["playabilityStatus"]["reason"]
                    .as_str()
                    .unwrap_or(status);
                if !reason.is_empty() {
                    last_reason = reason.to_string();
                }
                continue;
            }
            if let Some(stream) = pick_playable_audio(&root, *profile, max_kbps) {
                let start = match stream.content_length {
                    Some(len) if len > 1024 * 1024 + 16_384 => 1024 * 1024,
                    _ => 0,
                };
                let end = match stream.content_length {
                    Some(len) if len > start => {
                        start.saturating_add(stream.range_chunk_bytes).min(len) - 1
                    }
                    _ => start + stream.range_chunk_bytes - 1,
                };
                let mut probe = client
                    .get(&stream.url)
                    .header(reqwest::header::RANGE, format!("bytes={start}-{end}"));
                for (k, v) in &stream.headers {
                    probe = probe.header(k.as_str(), v.as_str());
                }
                match probe.send() {
                    Ok(mut resp) if resp.status().is_success() => {
                        let ct = resp
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|s| s.to_str().ok())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if !ct.starts_with("audio/") && !ct.is_empty() {
                            last_reason = format!(
                                "{} stream returned non-audio content-type {ct}",
                                profile.client_name
                            );
                            continue;
                        }
                        let mut first_bytes = [0u8; 4096];
                        match std::io::Read::read(&mut resp, &mut first_bytes) {
                            Ok(n) if n > 0 => return Ok(stream),
                            _ => {
                                last_reason = format!(
                                    "{} stream probe yielded empty body",
                                    profile.client_name
                                );
                                continue;
                            }
                        }
                    }
                    Ok(resp) => {
                        if matches!(resp.status().as_u16(), 401 | 403) {
                            bail!("YouTube denied playback (HTTP {})", resp.status())
                        }
                        last_reason = format!("Stream rejected with HTTP {}", resp.status());
                        continue;
                    }
                    Err(err) => {
                        last_reason = format!(
                            "{} stream probe failed: {}",
                            profile.client_name,
                            err.without_url()
                        );
                        continue;
                    }
                }
            }
            last_reason = format!(
                "{} returned no direct Symphonia-playable AAC/Vorbis stream",
                profile.client_name
            );
        }
        if last_reason.is_empty() {
            bail!("No playable YouTube audio stream found")
        } else {
            bail!("{last_reason}")
        }
    }
}

#[derive(Clone, Copy)]
struct PlayerProfile {
    client_name: &'static str,
    client_id: &'static str,
    client_version: &'static str,
    user_agent: &'static str,
    os_name: &'static str,
    os_version: &'static str,
    device_make: &'static str,
    device_model: &'static str,
    android_sdk: Option<u32>,
}

fn player_profiles() -> &'static [PlayerProfile] {
    &[
        PlayerProfile {
            client_name: "VISIONOS",
            client_id: "101",
            client_version: "1.02",
            user_agent: "com.google.ios.youtube/21.26.4 (RealityDevice14,1; U; CPU visionOS 1_0 like Mac OS X;)",
            os_name: "VISION_OS",
            os_version: "1.0",
            device_make: "Apple",
            device_model: "RealityDevice14,1",
            android_sdk: None,
        },
        PlayerProfile {
            client_name: "ANDROID_VR",
            client_id: "28",
            client_version: "1.43.32",
            user_agent: "com.google.android.apps.youtube.vr.oculus/1.43.32 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/107.0.5284.2)",
            os_name: "Android",
            os_version: "12",
            device_make: "Oculus",
            device_model: "Quest 3",
            android_sdk: Some(32),
        },
        PlayerProfile {
            client_name: "ANDROID_MUSIC",
            client_id: "21",
            client_version: "8.39.42",
            user_agent: "com.google.android.apps.youtube.music/8.39.42 (Linux; U; Android 15; en_US; Pixel 9 Pro; Build/AP4A.250205.002) gzip",
            os_name: "Android",
            os_version: "15",
            device_make: "Google",
            device_model: "Pixel 9 Pro",
            android_sdk: Some(35),
        },
        PlayerProfile {
            client_name: "IOS",
            client_id: "5",
            client_version: "21.26.4",
            user_agent: "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            os_name: "iOS",
            os_version: "18.3.2",
            device_make: "Apple",
            device_model: "iPhone16,2",
            android_sdk: None,
        },
        PlayerProfile {
            client_name: "ANDROID_VR",
            client_id: "28",
            client_version: "1.65.10",
            user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            os_name: "Android",
            os_version: "12L",
            device_make: "Oculus",
            device_model: "Quest 3",
            android_sdk: Some(32),
        },
    ]
}

fn pick_playable_audio(
    root: &Value,
    profile: PlayerProfile,
    max_kbps: Option<u32>,
) -> Option<ResolvedStream> {
    let streaming = &root["streamingData"];
    let loudness_db = root["playerConfig"]["audioConfig"]["loudnessDb"]
        .as_f64()
        .map(|v| v as f32);

    let mut candidates = Vec::new();
    for key in ["adaptiveFormats", "formats"] {
        if let Some(arr) = streaming[key].as_array() {
            for f in arr {
                let Some(url_str) = f["url"].as_str() else {
                    continue;
                };
                let Ok(parsed) = Url::parse(url_str) else {
                    continue;
                };
                if parsed.scheme() != "https"
                    && !matches!(parsed.host_str(), Some("127.0.0.1" | "localhost"))
                {
                    continue;
                }
                let mime = f["mimeType"].as_str().unwrap_or_default();
                let lower = mime.to_ascii_lowercase();
                if !lower.starts_with("audio/") {
                    continue;
                }
                // Symphonia 0.5.5 decodes AAC-in-MP4 and Vorbis-in-WebM/Ogg natively, not Opus.
                let (tier, format_label) =
                    if lower.contains("mp4a") || lower.starts_with("audio/mp4") {
                        (2u8, "M4A")
                    } else if lower.contains("vorbis") {
                        (1u8, "WEBM")
                    } else {
                        continue;
                    };
                let bitrate = f["averageBitrate"]
                    .as_u64()
                    .or_else(|| f["bitrate"].as_u64())
                    .unwrap_or(0);
                let kbps = (bitrate / 1000) as u32;
                let content_length = f["contentLength"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .or_else(|| f["contentLength"].as_u64())
                    .or_else(|| {
                        parsed.query_pairs().find_map(|(k, v)| {
                            (k == "clen").then(|| v.parse::<u64>().ok()).flatten()
                        })
                    });
                let within_cap = max_kbps.is_none_or(|cap| kbps <= cap || kbps == 0);
                candidates.push((
                    within_cap,
                    tier,
                    kbps,
                    url_str.to_string(),
                    mime.to_string(),
                    format_label.to_string(),
                    content_length,
                ));
            }
        }
    }

    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .reverse()
    });
    let (_, _, kbps, url, mime_type, format_label, content_length) =
        candidates.into_iter().next()?;
    let headers = vec![("User-Agent".to_string(), profile.user_agent.to_string())];
    let range_chunk_bytes = if matches!(profile.client_name, "ANDROID_VR" | "TVHTML5_SIMPLY") {
        512 * 1024
    } else {
        1024 * 1024
    };
    Some(ResolvedStream {
        url,
        mime_type,
        format_label,
        kbps,
        client_name: profile.client_name.to_string(),
        headers,
        loudness_db,
        content_length,
        range_chunk_bytes,
    })
}

fn runs_text(val: &Value) -> String {
    if let Some(s) = val["simpleText"].as_str() {
        return s.to_string();
    }
    if let Some(runs) = val["runs"].as_array() {
        return runs
            .iter()
            .filter_map(|r| r["text"].as_str())
            .collect::<String>();
    }
    String::new()
}

fn best_thumbnail(val: &Value) -> String {
    val["thumbnails"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .max_by_key(|t| t["width"].as_u64().unwrap_or(0))
                .and_then(|t| t["url"].as_str())
        })
        .unwrap_or_default()
        .to_string()
}

fn renderer_thumbnail(renderer: &Value) -> String {
    for path in [
        &renderer["thumbnail"]["musicThumbnailRenderer"]["thumbnail"],
        &renderer["thumbnailRenderer"]["musicThumbnailRenderer"]["thumbnail"],
        &renderer["thumbnail"],
    ] {
        let url = best_thumbnail(path);
        if !url.is_empty() {
            return url;
        }
    }
    String::new()
}

pub fn parse_duration_text(text: &str) -> f32 {
    let mut parts = text.trim().split(':').collect::<Vec<_>>();
    if parts.len() < 2 || parts.len() > 3 {
        return 0.;
    }
    parts.reverse();
    let mut total = 0f32;
    let mut mult = 1f32;
    for p in parts {
        let Ok(n) = p.parse::<f32>() else {
            return 0.;
        };
        total += n * mult;
        mult *= 60.;
    }
    total
}

fn collect_renderers<'a>(root: &'a Value, name: &str, out: &mut Vec<&'a Value>) {
    match root {
        Value::Object(map) => {
            if let Some(v) = map.get(name) {
                out.push(v);
            }
            for v in map.values() {
                collect_renderers(v, name, out);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                collect_renderers(v, name, out);
            }
        }
        _ => {}
    }
}

fn continuation_token(root: &Value) -> Option<String> {
    let mut tokens = Vec::new();
    collect_renderers(root, "nextContinuationData", &mut tokens);
    if let Some(t) = tokens
        .first()
        .and_then(|d| d["continuation"].as_str())
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    let mut cmds = Vec::new();
    collect_renderers(root, "continuationCommand", &mut cmds);
    cmds.first()
        .and_then(|c| c["token"].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn page_type_label(page_type: &str) -> &'static str {
    if page_type.contains("ARTIST") {
        "Artist"
    } else if page_type.contains("ALBUM") {
        "Album"
    } else if page_type.contains("PLAYLIST") {
        "Playlist"
    } else {
        "Mood"
    }
}

fn parse_browse_endpoint(endpoint: &Value) -> Option<(String, Option<String>, &'static str)> {
    let browse = &endpoint["browseEndpoint"];
    let browse_id = browse["browseId"].as_str()?.to_string();
    if browse_id.is_empty() {
        return None;
    }
    let params = browse["params"].as_str().map(str::to_string);
    let page_type = browse["browseEndpointContextSupportedConfigs"]
        ["browseEndpointContextMusicConfig"]["pageType"]
        .as_str()
        .unwrap_or_default();
    Some((browse_id, params, page_type_label(page_type)))
}

fn parse_responsive_item(r: &Value) -> Option<YtEntry> {
    if let Some((browse_id, params, kind)) = parse_browse_endpoint(&r["navigationEndpoint"]) {
        let cols = r["flexColumns"].as_array()?;
        let title = runs_text(&cols[0]["musicResponsiveListItemFlexColumnRenderer"]["text"]);
        if title.trim().is_empty() {
            return None;
        }
        let subtitle = cols
            .get(1)
            .map(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
            .unwrap_or_default();
        return Some(YtEntry::Browse(YtBrowse {
            browse_id,
            params,
            title,
            subtitle,
            kind: kind.into(),
            thumbnail_url: renderer_thumbnail(r),
        }));
    }

    let video_id = r["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| {
            r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
                ["playNavigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
        })
        .or_else(|| {
            r["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0]
                ["navigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
        })?;
    if !valid_id(video_id) {
        return None;
    }

    let cols = r["flexColumns"].as_array()?;
    let title = runs_text(&cols.first()?["musicResponsiveListItemFlexColumnRenderer"]["text"]);
    if title.trim().is_empty() {
        return None;
    }

    let mut artist = String::new();
    let mut artist_browse_id: Option<String> = None;
    let mut album = String::new();
    let mut album_browse_id: Option<String> = None;
    let mut duration_text = String::new();
    let mut is_video = false;

    if let Some(col1) = cols.get(1)
        && let Some(runs) =
            col1["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array()
    {
        for run in runs {
            let text = run["text"].as_str().unwrap_or_default().trim();
            if text.is_empty() || text == "•" || text == "·" || text == "," || text == "&" {
                continue;
            }
            if text.eq_ignore_ascii_case("Video") {
                is_video = true;
                continue;
            }
            let browse = &run["navigationEndpoint"]["browseEndpoint"];
            let browse_id = browse["browseId"].as_str().unwrap_or_default();
            let page_type =
                browse["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]
                    ["pageType"]
                    .as_str()
                    .unwrap_or_default();
            if page_type.contains("ALBUM") {
                album = text.to_string();
                if !browse_id.is_empty() && album_browse_id.is_none() {
                    album_browse_id = Some(browse_id.to_string());
                }
            } else if page_type.contains("ARTIST") {
                if artist.is_empty() {
                    artist = text.to_string();
                } else {
                    artist.push_str(", ");
                    artist.push_str(text);
                }
                if !browse_id.is_empty() && artist_browse_id.is_none() {
                    artist_browse_id = Some(browse_id.to_string());
                }
            } else if parse_duration_text(text) > 0. {
                duration_text = text.to_string();
            } else if artist.is_empty()
                && !text.eq_ignore_ascii_case("Song")
                && !text.contains("views")
                && !text.contains("plays")
            {
                artist = text.to_string();
            }
        }
    }
    if duration_text.is_empty()
        && let Some(fixed) = r["fixedColumns"].as_array()
        && let Some(col0) = fixed.first()
    {
        let txt = runs_text(&col0["musicResponsiveListItemFixedColumnRenderer"]["text"]);
        if parse_duration_text(&txt) > 0. {
            duration_text = txt;
        }
    }

    Some(YtEntry::Track(YtTrack {
        video_id: video_id.to_string(),
        title,
        artist,
        artist_browse_id,
        album,
        album_browse_id,
        duration_secs: parse_duration_text(&duration_text),
        duration_text,
        thumbnail_url: renderer_thumbnail(r),
        is_video,
    }))
}

fn parse_two_row_item(r: &Value) -> Option<YtEntry> {
    let title = runs_text(&r["title"]);
    if title.trim().is_empty() {
        return None;
    }
    let subtitle = runs_text(&r["subtitle"]);
    let thumb = renderer_thumbnail(r);

    if let Some((browse_id, params, kind)) = parse_browse_endpoint(&r["navigationEndpoint"]) {
        return Some(YtEntry::Browse(YtBrowse {
            browse_id,
            params,
            title,
            subtitle,
            kind: kind.into(),
            thumbnail_url: thumb,
        }));
    }

    let video_id = r["navigationEndpoint"]["watchEndpoint"]["videoId"]
        .as_str()
        .filter(|s| valid_id(s))?;
    let mut artist_browse_id = None;
    if let Some(runs) = r["subtitle"]["runs"].as_array() {
        for run in runs {
            if let Some((bid, _, kind)) = parse_browse_endpoint(&run["navigationEndpoint"])
                && kind == "Artist"
            {
                artist_browse_id = Some(bid);
                break;
            }
        }
    }
    Some(YtEntry::Track(YtTrack {
        video_id: video_id.to_string(),
        title,
        artist: subtitle,
        artist_browse_id,
        album: String::new(),
        album_browse_id: None,
        duration_secs: 0.,
        duration_text: String::new(),
        thumbnail_url: thumb,
        is_video: false,
    }))
}

fn infer_page_kind(browse_id: &str) -> &'static str {
    if browse_id.starts_with("UC") {
        "Artist"
    } else if browse_id.starts_with("MPREb_") || browse_id.starts_with("OLAK") {
        "Album"
    } else if browse_id.starts_with("VL")
        || browse_id.starts_with("PL")
        || browse_id.starts_with("RDCLAK")
    {
        "Playlist"
    } else if browse_id.contains("moods") {
        "Moods & Genres"
    } else {
        "Browse"
    }
}

pub fn parse_browse_page(root: &Value) -> YtPage {
    let mut page = YtPage::default();

    for key in [
        "musicImmersiveHeaderRenderer",
        "musicResponsiveHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicHeaderRenderer",
    ] {
        let mut headers = Vec::new();
        collect_renderers(root, key, &mut headers);
        if let Some(h) = headers.first() {
            if key == "musicImmersiveHeaderRenderer" {
                page.kind = "Artist".into();
            }
            let t = runs_text(&h["title"]);
            if !t.is_empty() {
                page.title = t;
            }
            let sub = runs_text(&h["subtitle"]);
            if !sub.is_empty() {
                page.subtitle = sub;
            }
            let sec = runs_text(&h["secondSubtitle"]);
            if !sec.is_empty() {
                page.meta = sec;
            }
            let thumb = renderer_thumbnail(h);
            if !thumb.is_empty() {
                page.thumbnail_url = thumb;
            }
            let desc = runs_text(&h["description"]["musicDescriptionShelfRenderer"]["description"]);
            if !desc.is_empty() {
                page.description = desc;
            } else {
                let plain_desc = runs_text(&h["description"]);
                if !plain_desc.is_empty() {
                    page.description = plain_desc;
                }
            }
            // Extract strapline Artist link (Album & Playlist headers).
            if let Some(runs) = h["straplineTextOne"]["runs"].as_array() {
                let s = runs_text(&h["straplineTextOne"]);
                if !s.is_empty() {
                    page.artist_name = s;
                }
                for run in runs {
                    if let Some((bid, params, _)) =
                        parse_browse_endpoint(&run["navigationEndpoint"])
                    {
                        page.artist_browse_id = Some(bid);
                        page.artist_params = params;
                        break;
                    }
                }
            } else if let Some(runs) = h["subtitle"]["runs"].as_array() {
                for run in runs {
                    if let Some((bid, params, kind)) =
                        parse_browse_endpoint(&run["navigationEndpoint"])
                        && kind == "Artist"
                    {
                        page.artist_name =
                            run["text"].as_str().unwrap_or_default().trim().to_string();
                        page.artist_browse_id = Some(bid);
                        page.artist_params = params;
                        break;
                    }
                }
            }
            // Extract Start Radio / Shuffle playlist IDs when available in header controls.
            let mut nav_endpoints = Vec::new();
            collect_renderers(h, "watchPlaylistEndpoint", &mut nav_endpoints);
            for ep in nav_endpoints {
                if let Some(pid) = ep["playlistId"].as_str().filter(|s| !s.is_empty()) {
                    if pid.starts_with("RD") && page.radio_playlist_id.is_none() {
                        page.radio_playlist_id = Some(pid.to_string());
                    } else if page.shuffle_playlist_id.is_none() {
                        page.shuffle_playlist_id = Some(pid.to_string());
                    }
                }
            }
            if page.kind.is_empty() {
                let sub_low = page.subtitle.to_ascii_lowercase();
                if sub_low.contains("album") || sub_low.contains("single") || sub_low.contains("ep")
                {
                    page.kind = "Album".into();
                } else if sub_low.contains("playlist") {
                    page.kind = "Playlist".into();
                } else if !page.artist_browse_id.is_none() && page.artist_name.is_empty() {
                    page.kind = "Artist".into();
                }
            }
            break;
        }
    }

    if page.description.is_empty() {
        let mut descs = Vec::new();
        collect_renderers(root, "musicDescriptionShelfRenderer", &mut descs);
        if let Some(d) = descs.first() {
            let txt = runs_text(&d["description"]);
            if !txt.is_empty() {
                page.description = txt;
            }
        }
    }

    let mut seen_tracks = HashSet::new();
    let is_album_page = page.kind == "Album";

    let mut carousels = Vec::new();
    collect_renderers(root, "musicCarouselShelfRenderer", &mut carousels);
    for c in carousels {
        let hdr = &c["header"]["musicCarouselShelfBasicHeaderRenderer"];
        let title = runs_text(&hdr["title"]);
        let more = parse_browse_endpoint(
            &hdr["moreContentButton"]["buttonRenderer"]["navigationEndpoint"],
        );
        let mut items = Vec::new();
        if let Some(contents) = c["contents"].as_array() {
            for item in contents {
                let parsed = item
                    .get("musicTwoRowItemRenderer")
                    .and_then(parse_two_row_item)
                    .or_else(|| {
                        item.get("musicResponsiveListItemRenderer")
                            .and_then(parse_responsive_item)
                    })
                    .or_else(|| {
                        item.get("musicNavigationButtonRenderer").and_then(|btn| {
                            let label = runs_text(&btn["buttonText"]);
                            let (browse_id, params, kind) =
                                parse_browse_endpoint(&btn["clickCommand"])?;
                            Some(YtEntry::Browse(YtBrowse {
                                browse_id,
                                params,
                                title: label,
                                subtitle: "Mood / Genre".into(),
                                kind: kind.into(),
                                thumbnail_url: String::new(),
                            }))
                        })
                    });
                if let Some(entry) = parsed {
                    if let YtEntry::Track(t) = &entry
                        && seen_tracks.insert(t.video_id.clone())
                    {
                        page.tracks.push(t.clone());
                    }
                    items.push(entry);
                }
            }
        }
        if !items.is_empty() {
            page.shelves.push(YtShelf {
                title,
                items,
                is_grid: false,
                more_browse_id: more.as_ref().map(|m| m.0.clone()),
                more_params: more.and_then(|m| m.1),
            });
        }
    }

    for shelf_key in ["musicShelfRenderer", "musicPlaylistShelfRenderer"] {
        let mut shelves = Vec::new();
        collect_renderers(root, shelf_key, &mut shelves);
        for s in shelves {
            let title = runs_text(&s["title"]);
            let more = parse_browse_endpoint(&s["bottomEndpoint"]);
            let mut items = Vec::new();
            if let Some(contents) = s["contents"].as_array() {
                for item in contents {
                    if let Some(r) = item.get("musicResponsiveListItemRenderer")
                        && let Some(mut entry) = parse_responsive_item(r)
                    {
                        if let YtEntry::Track(ref mut t) = entry {
                            if t.thumbnail_url.is_empty() && !page.thumbnail_url.is_empty() {
                                t.thumbnail_url = page.thumbnail_url.clone();
                            }
                            if t.artist.is_empty() && !page.artist_name.is_empty() {
                                t.artist = page.artist_name.clone();
                            }
                            if t.artist_browse_id.is_none() {
                                t.artist_browse_id = page.artist_browse_id.clone();
                            }
                            if is_album_page && t.album.is_empty() && !page.title.is_empty() {
                                t.album = page.title.clone();
                            }
                            if seen_tracks.insert(t.video_id.clone()) {
                                page.tracks.push(t.clone());
                            }
                        }
                        items.push(entry);
                    }
                }
            }
            if !items.is_empty() {
                page.shelves.push(YtShelf {
                    title,
                    items,
                    is_grid: false,
                    more_browse_id: more.as_ref().map(|m| m.0.clone()),
                    more_params: more.and_then(|m| m.1),
                });
            }
        }
    }

    // Parse Grid renderers ("See All" discographies, New Releases, Mood Category playlists).
    let mut grids = Vec::new();
    collect_renderers(root, "musicGridRenderer", &mut grids);
    for g in grids {
        let title = runs_text(&g["header"]["gridHeaderRenderer"]["title"]);
        let mut items = Vec::new();
        if let Some(arr) = g["items"].as_array() {
            for item in arr {
                let parsed = item
                    .get("musicTwoRowItemRenderer")
                    .and_then(parse_two_row_item)
                    .or_else(|| {
                        item.get("musicNavigationButtonRenderer").and_then(|btn| {
                            let label = runs_text(&btn["buttonText"]);
                            let (browse_id, params, kind) =
                                parse_browse_endpoint(&btn["clickCommand"])?;
                            Some(YtEntry::Browse(YtBrowse {
                                browse_id,
                                params,
                                title: label,
                                subtitle: "Mood / Genre".into(),
                                kind: kind.into(),
                                thumbnail_url: String::new(),
                            }))
                        })
                    });
                if let Some(entry) = parsed {
                    if let YtEntry::Track(t) = &entry
                        && seen_tracks.insert(t.video_id.clone())
                    {
                        page.tracks.push(t.clone());
                    }
                    items.push(entry);
                }
            }
        }
        if !items.is_empty() {
            page.shelves.push(YtShelf {
                title,
                items,
                is_grid: true,
                more_browse_id: None,
                more_params: None,
            });
        }
    }

    if page.shelves.is_empty() {
        let mut buttons = Vec::new();
        collect_renderers(root, "musicNavigationButtonRenderer", &mut buttons);
        let mut items = Vec::new();
        for btn in buttons {
            let title = runs_text(&btn["buttonText"]);
            if let Some((browse_id, params, kind)) = parse_browse_endpoint(&btn["clickCommand"])
                && !title.is_empty()
            {
                items.push(YtEntry::Browse(YtBrowse {
                    browse_id,
                    params,
                    title,
                    subtitle: "Mood / Genre".into(),
                    kind: kind.into(),
                    thumbnail_url: String::new(),
                }));
            }
        }
        if !items.is_empty() {
            page.shelves.push(YtShelf {
                title: "Moods & Genres".into(),
                items,
                is_grid: true,
                more_browse_id: None,
                more_params: None,
            });
        }
    }

    page.continuation = continuation_token(root);
    page
}

pub fn parse_search_page(root: &Value, include_videos: bool) -> YtPage {
    let mut page = YtPage::default();
    let mut seen_tracks = HashSet::new();
    let mut seen_browse = HashSet::new();
    let mut items = Vec::new();

    let mut cards = Vec::new();
    collect_renderers(root, "musicCardShelfRenderer", &mut cards);
    for card in cards {
        if let Some((browse_id, params, kind)) =
            parse_browse_endpoint(&card["title"]["runs"][0]["navigationEndpoint"])
        {
            let title = runs_text(&card["title"]);
            let subtitle = runs_text(&card["subtitle"]);
            if seen_browse.insert(browse_id.clone()) {
                items.push(YtEntry::Browse(YtBrowse {
                    browse_id,
                    params,
                    title,
                    subtitle,
                    kind: kind.into(),
                    thumbnail_url: renderer_thumbnail(card),
                }));
            }
        } else if let Some(video_id) =
            card["title"]["runs"][0]["navigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
                .filter(|s| valid_id(s))
        {
            let title = runs_text(&card["title"]);
            let subtitle = runs_text(&card["subtitle"]);
            let t = YtTrack {
                video_id: video_id.to_string(),
                title,
                artist: subtitle,
                thumbnail_url: renderer_thumbnail(card),
                ..Default::default()
            };
            if seen_tracks.insert(t.video_id.clone()) {
                page.tracks.push(t.clone());
                items.push(YtEntry::Track(t));
            }
        }
    }

    let mut rows = Vec::new();
    collect_renderers(root, "musicResponsiveListItemRenderer", &mut rows);
    for r in rows {
        if let Some(entry) = parse_responsive_item(r) {
            match &entry {
                YtEntry::Browse(b) => {
                    if seen_browse.insert(b.browse_id.clone()) {
                        items.push(entry);
                    }
                }
                YtEntry::Track(t) => {
                    if (t.is_video == include_videos || include_videos)
                        && seen_tracks.insert(t.video_id.clone())
                    {
                        page.tracks.push(t.clone());
                        items.push(entry);
                    }
                }
            }
        }
    }

    if !items.is_empty() {
        page.shelves.push(YtShelf {
            title: "Results".into(),
            items,
            ..Default::default()
        });
    }
    page.continuation = continuation_token(root);
    page
}

pub fn parse_search_suggestions(root: &Value) -> Vec<String> {
    let mut suggestions = Vec::new();
    let mut renderers = Vec::new();
    collect_renderers(root, "searchSuggestionRenderer", &mut renderers);
    for r in renderers {
        let q = r["navigationEndpoint"]["searchEndpoint"]["query"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| runs_text(&r["suggestion"]));
        if !q.trim().is_empty() && !suggestions.contains(&q) {
            suggestions.push(q);
        }
    }
    suggestions
}

pub fn parse_next_tracks(root: &Value) -> Vec<YtTrack> {
    let mut items = Vec::new();
    collect_renderers(root, "playlistPanelVideoRenderer", &mut items);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for r in items {
        if r["isPlayable"].as_bool() == Some(false) {
            continue;
        }
        let Some(video_id) = r["videoId"]
            .as_str()
            .or_else(|| {
                r.pointer("/navigationEndpoint/watchEndpoint/videoId")
                    .and_then(Value::as_str)
            })
            .filter(|s| valid_id(s))
        else {
            continue;
        };
        let title = runs_text(&r["title"]);
        if title.trim().is_empty() || !seen.insert(video_id.to_string()) {
            continue;
        }
        let mut artist = runs_text(&r["shortBylineText"]);
        if artist.is_empty() {
            artist = runs_text(&r["longBylineText"]);
        }
        let duration_text = runs_text(&r["lengthText"]);
        out.push(YtTrack {
            video_id: video_id.to_string(),
            title,
            artist,
            duration_secs: parse_duration_text(&duration_text),
            duration_text,
            thumbnail_url: renderer_thumbnail(r),
            ..Default::default()
        });
    }
    out
}

pub fn extract_lyrics_browse_id(root: &Value) -> Option<String> {
    let mut tabs = Vec::new();
    collect_renderers(root, "tabRenderer", &mut tabs);
    for t in tabs {
        let title = t["title"].as_str().unwrap_or_default();
        let browse_id = t["endpoint"]["browseEndpoint"]["browseId"]
            .as_str()
            .unwrap_or_default();
        if (title.eq_ignore_ascii_case("Lyrics") || browse_id.starts_with("MPLYt"))
            && !browse_id.is_empty()
        {
            return Some(browse_id.to_string());
        }
    }
    None
}

pub fn parse_lyrics(root: &Value) -> Vec<Line> {
    let mut timed = Vec::new();
    collect_renderers(root, "timedLyricsData", &mut timed);
    if !timed.is_empty() {
        let mut lines = Vec::new();
        let mut plain = vec![];
        for entry in timed
            .into_iter()
            .flat_map(|v| v.as_array().into_iter().flatten())
        {
            let Some(text) = entry["lyricLine"].as_str().map(str::trim) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            let Some(ms) = entry["cueRange"]["startTimeMilliseconds"]
                .as_str()
                .and_then(|s| s.parse::<f32>().ok())
                .or_else(|| {
                    entry["cueRange"]["startTimeMilliseconds"]
                        .as_f64()
                        .map(|n| n as f32)
                })
                .filter(|t| t.is_finite() && *t >= 0.)
            else {
                plain.push(Line {
                    time: -1.,
                    words: vec![(-1., text.into())],
                });
                continue;
            };
            let t = (ms / 1000.).max(0.);
            lines.push(Line {
                time: t,
                words: vec![(t, text.to_string())],
            });
        }
        if !lines.is_empty() {
            lines.sort_by(|a, b| a.time.total_cmp(&b.time));
            return lines;
        } else if !plain.is_empty() {
            return plain;
        }
    }
    let mut shelves = Vec::new();
    collect_renderers(root, "musicDescriptionShelfRenderer", &mut shelves);
    for s in shelves {
        let text = runs_text(&s["description"]);
        if !text.trim().is_empty() {
            return lrc(&text);
        }
    }
    vec![]
}

pub fn lyrics_are_synced(lines: &[Line]) -> bool {
    lines.iter().any(|l| l.time >= 0.)
}

fn clean_lyric_query_title(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for cut in [
        " (feat.",
        " (ft.",
        " [Official",
        " (Official",
        " (Lyrics",
        " [Lyrics",
        " (Lyric",
        " [Lyric",
        " (Audio",
        " [Audio",
        " (Music Video",
        " [Music Video",
        " (Remix",
        " (Slowed",
        " (Reverb",
        " (Live",
        " (Acoustic",
        " - Topic",
        " | ",
    ] {
        if let Some(idx) = s.to_ascii_lowercase().find(&cut.to_ascii_lowercase()) {
            s.truncate(idx);
        }
    }
    s.trim().to_string()
}

fn clean_lyric_artist(raw: &str) -> String {
    for part in raw.split(['·', '•', ',', ';']) {
        let cleaned = part.replace(" - Topic", "").trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "song" | "video" | "single" | "ep" | "album" | "playlist" | "podcast" | "episode"
        ) {
            continue;
        }
        if lower.contains("views")
            || lower.contains("plays")
            || lower.starts_with('@')
            || cleaned.chars().all(|c| c.is_ascii_digit() || c == ':')
        {
            continue;
        }
        let primary = cleaned
            .split(['&', '/'])
            .next()
            .unwrap_or(&cleaned)
            .trim()
            .to_string();
        if !primary.is_empty() {
            return primary;
        }
    }
    String::new()
}

fn lyric_match(item: &Value, title: &str, artist: &str, duration: f32) -> bool {
    let compact = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
            .collect::<String>()
    };
    let track = item["trackName"]
        .as_str()
        .or_else(|| item["name"].as_str())
        .unwrap_or_default();
    if track.is_empty() || compact(&clean_lyric_query_title(track)) != compact(title) {
        return false;
    }
    if !artist.is_empty()
        && compact(&clean_lyric_artist(
            item["artistName"].as_str().unwrap_or_default(),
        )) != compact(artist)
    {
        return false;
    }
    let secs = item["duration"].as_f64().unwrap_or(0.) as f32;
    if artist.is_empty() && (duration <= 0. || secs <= 0.) {
        return false;
    }
    duration <= 0. || secs <= 0. || (duration - secs).abs() <= 6.
}
pub fn fetch_lrclib_lyrics(title: &str, artist: &str, duration_secs: f32) -> Vec<Line> {
    let clean_title = clean_lyric_query_title(title);
    let core_title = crate::model::normalized_core_title(&clean_title);
    if clean_title.is_empty() && core_title.is_empty() {
        return vec![];
    }
    let lookup_title = if clean_title.is_empty() {
        core_title.clone()
    } else {
        clean_title.clone()
    };
    let clean_artist = clean_lyric_artist(artist);
    let Ok(client) = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(std::time::Duration::from_secs(7))
        .build()
    else {
        return vec![];
    };
    let parse_synced = |v: &Value| -> Option<Vec<Line>> {
        let synced = v["syncedLyrics"]
            .as_str()
            .filter(|s| !s.trim().is_empty())?;
        let parsed = lrc(synced);
        if lyrics_are_synced(&parsed) {
            Some(parsed)
        } else {
            None
        }
    };
    let parse_plain = |v: &Value| -> Option<Vec<Line>> {
        let plain = v["plainLyrics"].as_str().filter(|s| !s.trim().is_empty())?;
        let parsed = lrc(plain);
        (!parsed.is_empty()).then_some(parsed)
    };
    let pick_best = |items: &[Value]| -> (Option<Vec<Line>>, Option<Vec<Line>>) {
        let mut best_synced: Option<(f64, Vec<Line>)> = None;
        let mut fallback_plain: Option<Vec<Line>> = None;
        for item in items.iter().take(12) {
            if !lyric_match(item, &lookup_title, &clean_artist, duration_secs) {
                continue;
            }
            if let Some(synced) = parse_synced(item) {
                let dur = item["duration"].as_f64().unwrap_or(0.);
                let diff = if duration_secs > 10. && dur > 10. {
                    (dur - duration_secs as f64).abs()
                } else {
                    0.
                };
                if best_synced.as_ref().is_none_or(|(b, _)| diff < *b) {
                    best_synced = Some((diff, synced));
                }
            } else if fallback_plain.is_none() {
                fallback_plain = parse_plain(item);
            }
        }
        (best_synced.map(|(_, l)| l), fallback_plain)
    };

    let mut plain_backup: Option<Vec<Line>> = None;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);

    if !clean_artist.is_empty()
        && let Ok(mut u) = url::Url::parse("https://lrclib.net/api/get")
    {
        {
            let mut q = u.query_pairs_mut();
            q.append_pair("track_name", &lookup_title);
            q.append_pair("artist_name", &clean_artist);
            if duration_secs > 10. {
                q.append_pair("duration", &(duration_secs.round() as u32).to_string());
            }
        }
        if let Ok(resp) = client
            .get(u)
            .header(reqwest::header::USER_AGENT, "Sonus/0.4")
            .send()
            && resp.status().is_success()
            && let Ok(json) = resp.json::<Value>()
        {
            if lyric_match(&json, &lookup_title, &clean_artist, duration_secs) {
                if let Some(synced) = parse_synced(&json) {
                    return synced;
                }
                plain_backup = parse_plain(&json);
            }
        }
    }

    let mut queries: Vec<String> = Vec::new();
    if !clean_artist.is_empty() {
        queries.push(format!("{lookup_title} {clean_artist}"));
    }
    queries.push(lookup_title.clone());
    if !core_title.is_empty() && !core_title.eq_ignore_ascii_case(&lookup_title) {
        if !clean_artist.is_empty() {
            queries.push(format!("{core_title} {clean_artist}"));
        }
        queries.push(core_title);
    }
    for query in queries {
        let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) else {
            break;
        };
        if let Ok(mut u) = url::Url::parse("https://lrclib.net/api/search") {
            u.query_pairs_mut().append_pair("q", &query);
            if let Ok(resp) = client
                .get(u)
                .timeout(remaining.min(std::time::Duration::from_secs(5)))
                .header(reqwest::header::USER_AGENT, "Sonus/0.4")
                .send()
                && resp.status().is_success()
                && let Ok(Value::Array(items)) = resp.json::<Value>()
            {
                let (synced, plain) = pick_best(&items);
                if let Some(lines) = synced {
                    return lines;
                }
                if plain_backup.is_none() {
                    plain_backup = plain;
                }
            }
        }
    }
    plain_backup.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    #[test]
    fn access_denial_stops_resolution() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut req = [0; 8192];
            let n = s.read(&mut req).unwrap();
            assert!(String::from_utf8_lossy(&req[..n]).contains("/player"));
            s.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        });
        let mut session = InnertubeSession {
            visitor_data: Some("test".into()),
            base_url: format!("http://{addr}"),
            ..Default::default()
        };
        let err = session
            .resolve_stream("abc12345678", None)
            .err()
            .unwrap()
            .to_string();
        worker.join().unwrap();
        assert!(err.contains("403") && !err.contains("ANDROID_VR") && !err.contains("http://"));
    }
    #[test]
    fn missing_cues_are_static() {
        let lines = parse_lyrics(
            &json!({"timedLyricsData":[{"lyricLine":"File start"},{"lyricLine":"File end","cueRange":{"startTimeMilliseconds":"NaN"}}]}),
        );
        assert_eq!(lines.len(), 2);
        assert!(!lyrics_are_synced(&lines));
    }
    #[test]
    fn reject_other_recordings() {
        let item = json!({"artistName":"A","trackName":"File","duration":123});
        assert!(lyric_match(&item, "File", "A", 124.));
        assert!(!lyric_match(&item, "File", "B", 124.));
        assert!(!lyric_match(&item, "File", "A", 240.));
        assert!(!lyric_match(&item, "Another", "A", 124.));
    }
    #[test]
    fn next_skips_invalid_tracks_and_uses_short_byline() {
        let result = parse_next_tracks(
            &json!([{"playlistPanelVideoRenderer":{"videoId":"abc12345678","isPlayable":false}},{"playlistPanelVideoRenderer":{"videoId":"abc12345678","title":{"simpleText":"File"},"shortBylineText":{"simpleText":"Artist"}}}]),
        );
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].artist, "Artist");
    }
    #[test]
    fn cleans_yt_artist_badges_before_lyrics_lookup() {
        assert_eq!(
            clean_lyric_artist("Video · Yabesh Thapa · 6M views · 3:13"),
            "Yabesh Thapa"
        );
        assert_eq!(
            clean_lyric_artist("Song · Pritam & Mohit Chauhan · 4:32"),
            "Pritam"
        );
        assert_eq!(clean_lyric_artist("M83 - Topic"), "M83");
    }

    #[test]
    fn sha1_and_sapisid_hash() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        let auth =
            sapisid_hash("foo=1; SAPISID=secret123; bar=2", MUSIC_ORIGIN, 1700000000).unwrap();
        assert_eq!(
            auth,
            format!(
                "SAPISIDHASH 1700000000_{}",
                sha1_hex(b"1700000000 secret123 https://music.youtube.com")
            )
        );
        assert!(sapisid_hash("foo=1", MUSIC_ORIGIN, 1).is_none());
    }

    #[test]
    fn stream_selection_prefers_symphonia_compatible_m4a() {
        let payload = json!({
            "playabilityStatus": { "status": "OK" },
            "playerConfig": { "audioConfig": { "loudnessDb": -4.2 } },
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 251,
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "url": "https://rr1.googlevideo.com/videoplayback?itag=251"
                    },
                    {
                        "itag": 140,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "averageBitrate": 128000,
                        "url": "https://rr1.googlevideo.com/videoplayback?itag=140"
                    },
                    {
                        "itag": 139,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.5\"",
                        "averageBitrate": 48000,
                        "url": "https://rr1.googlevideo.com/videoplayback?itag=139"
                    }
                ]
            }
        });
        let picked = pick_playable_audio(&payload, player_profiles()[0], None).unwrap();
        assert_eq!(picked.format_label, "M4A");
        assert_eq!(picked.kbps, 128);
        assert!(picked.url.contains("itag=140"));
        assert_eq!(picked.loudness_db, Some(-4.2));

        let capped = pick_playable_audio(&payload, player_profiles()[0], Some(64)).unwrap();
        assert_eq!(capped.kbps, 48);
        assert!(capped.url.contains("itag=139"));
    }

    #[test]
    fn parses_search_shelves_next_and_timed_lyrics() {
        let search_json = json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "playlistItemData": { "videoId": "dQw4w9WgXcQ" },
                                                    "flexColumns": [
                                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Never Gonna Give You Up" }] } } },
                                                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                                                            { "text": "Rick Astley", "navigationEndpoint": { "browseEndpoint": { "browseId": "UC123", "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" } } } } },
                                                            { "text": " • " },
                                                            { "text": "3:33" }
                                                        ] } } }
                                                    ]
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let page = parse_search_page(&search_json, false);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(page.tracks[0].artist, "Rick Astley");
        assert_eq!(page.tracks[0].duration_secs, 213.);

        let next_json = json!({
            "contents": {
                "singleColumnMusicWatchNextResultsRenderer": {
                    "tabbedRenderer": {
                        "watchNextTabbedResultsRenderer": {
                            "tabs": [
                                { "tabRenderer": { "title": "Up next", "content": { "musicQueueRenderer": { "content": { "playlistPanelRenderer": { "contents": [
                                    { "playlistPanelVideoRenderer": { "videoId": "abc12345678", "title": { "runs": [{ "text": "Next Track" }] }, "longBylineText": { "runs": [{ "text": "Artist" }] }, "lengthText": { "runs": [{ "text": "2:00" }] } } }
                                ] } } } } } },
                                { "tabRenderer": { "title": "Lyrics", "endpoint": { "browseEndpoint": { "browseId": "MPLYt_test123" } } } }
                            ]
                        }
                    }
                }
            }
        });
        assert_eq!(parse_next_tracks(&next_json).len(), 1);
        assert_eq!(
            extract_lyrics_browse_id(&next_json).as_deref(),
            Some("MPLYt_test123")
        );

        let lyrics_json = json!({
            "contents": {
                "elementRenderer": {
                    "timedLyricsModel": {
                        "lyricsData": {
                            "timedLyricsData": [
                                { "lyricLine": "Line one", "cueRange": { "startTimeMilliseconds": "1500" } },
                                { "lyricLine": "Line two", "cueRange": { "startTimeMilliseconds": "4000" } }
                            ]
                        }
                    }
                }
            }
        });
        let lines = parse_lyrics(&lyrics_json);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time, 1.5);
        assert_eq!(lines[1].words[0].1, "Line two");
    }

    #[test]
    fn innertube_loopback_browse_search_and_player() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for step in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut raw = Vec::new();
                loop {
                    let mut buf = [0u8; 2048];
                    let n = stream.read(&mut buf).unwrap();
                    assert!(n > 0);
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(end) = raw.windows(4).position(|x| x == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
                        let len = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        if raw.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                let req = String::from_utf8_lossy(&raw);
                if step == 2 {
                    assert!(req.contains("/audio.m4a"));
                    assert!(req.to_ascii_lowercase().contains("range: bytes=0-1048575"));
                    let probe = b"ftypdash";
                    let resp = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 0-7/1000\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        probe.len()
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                    stream.write_all(probe).unwrap();
                    continue;
                }
                let body = if step == 0 {
                    assert!(req.contains("/search"));
                    assert!(req.contains("WEB_REMIX"));
                    json!({
                        "contents": {
                            "musicShelfRenderer": {
                                "contents": [{
                                    "musicResponsiveListItemRenderer": {
                                        "playlistItemData": { "videoId": "testVid0001" },
                                        "flexColumns": [
                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Mock Song" }] } } },
                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Mock Artist" }] } } }
                                        ]
                                    }
                                }]
                            }
                        }
                    })
                    .to_string()
                } else {
                    assert!(req.contains("/player"));
                    assert!(req.contains("VISIONOS"));
                    json!({
                        "playabilityStatus": { "status": "OK" },
                        "streamingData": {
                            "adaptiveFormats": [{
                                "itag": 140,
                                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                                "averageBitrate": 128000,
                                "url": format!("http://{addr}/audio.m4a")
                            }]
                        }
                    })
                    .to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });
        let mut session = InnertubeSession {
            base_url: format!("http://{addr}"),
            ..Default::default()
        };
        let page = session.search("Mock", SearchFilter::Songs).unwrap();
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].title, "Mock Song");
        let stream = session.resolve_stream("testVid0001", None).unwrap();
        assert_eq!(stream.format_label, "M4A");
        assert_eq!(stream.client_name, "VISIONOS");
        server.join().unwrap();
    }

    #[test]
    fn parses_artist_album_hero_grid_and_see_all() {
        let artist_json = json!({
            "header": {
                "musicImmersiveHeaderRenderer": {
                    "title": { "runs": [{ "text": "Midnight Pilot" }] },
                    "subtitle": { "runs": [{ "text": "2.4M monthly audience" }] },
                    "description": { "runs": [{ "text": "Synthwave duo from Seattle." }] },
                    "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                        { "url": "https://lh3.googleusercontent.com/artist=w544-h544" }
                    ] } } }
                }
            },
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicCarouselShelfRenderer": {
                                            "header": {
                                                "musicCarouselShelfBasicHeaderRenderer": {
                                                    "title": { "runs": [{ "text": "Albums" }] },
                                                    "moreContentButton": {
                                                        "buttonRenderer": {
                                                            "navigationEndpoint": {
                                                                "browseEndpoint": {
                                                                    "browseId": "MPADUC12345",
                                                                    "params": "ggMI"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            },
                                            "contents": [{
                                                "musicTwoRowItemRenderer": {
                                                    "title": { "runs": [{ "text": "Night Drive" }] },
                                                    "subtitle": { "runs": [{ "text": "Album • 2024" }] },
                                                    "navigationEndpoint": {
                                                        "browseEndpoint": {
                                                            "browseId": "MPREb_night01",
                                                            "browseEndpointContextSupportedConfigs": {
                                                                "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ALBUM" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let artist_page = parse_browse_page(&artist_json);
        assert_eq!(artist_page.kind, "Artist");
        assert_eq!(artist_page.title, "Midnight Pilot");
        assert_eq!(artist_page.description, "Synthwave duo from Seattle.");
        assert_eq!(
            artist_page.thumbnail_url,
            "https://lh3.googleusercontent.com/artist=w544-h544"
        );
        assert_eq!(artist_page.shelves.len(), 1);
        assert_eq!(
            artist_page.shelves[0].more_browse_id.as_deref(),
            Some("MPADUC12345")
        );
        assert_eq!(artist_page.shelves[0].more_params.as_deref(), Some("ggMI"));

        let album_json = json!({
            "header": {
                "musicResponsiveHeaderRenderer": {
                    "title": { "runs": [{ "text": "Night Drive" }] },
                    "subtitle": { "runs": [{ "text": "Album • 2024" }] },
                    "secondSubtitle": { "runs": [{ "text": "1 song • 4 minutes" }] },
                    "straplineTextOne": {
                        "runs": [{
                            "text": "Midnight Pilot",
                            "navigationEndpoint": {
                                "browseEndpoint": {
                                    "browseId": "UC12345",
                                    "browseEndpointContextSupportedConfigs": {
                                        "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" }
                                    }
                                }
                            }
                        }]
                    },
                    "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                        { "url": "https://lh3.googleusercontent.com/album=w544-h544" }
                    ] } } }
                }
            },
            "contents": {
                "musicShelfRenderer": {
                    "contents": [{
                        "musicResponsiveListItemRenderer": {
                            "playlistItemData": { "videoId": "albTrack001" },
                            "flexColumns": [
                                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Highway Lights" }] } } },
                                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "4:02" }] } } }
                            ]
                        }
                    }]
                }
            }
        });
        let album_page = parse_browse_page(&album_json);
        assert_eq!(album_page.kind, "Album");
        assert_eq!(album_page.artist_name, "Midnight Pilot");
        assert_eq!(album_page.artist_browse_id.as_deref(), Some("UC12345"));
        assert_eq!(album_page.meta, "1 song • 4 minutes");
        assert_eq!(album_page.tracks.len(), 1);
        assert_eq!(album_page.tracks[0].artist, "Midnight Pilot");
        assert_eq!(album_page.tracks[0].album, "Night Drive");
        assert_eq!(
            album_page.tracks[0].thumbnail_url,
            "https://lh3.googleusercontent.com/album=w544-h544"
        );
        assert_eq!(
            album_page.tracks[0].artist_browse_id.as_deref(),
            Some("UC12345")
        );

        let grid_json = json!({
            "contents": {
                "musicGridRenderer": {
                    "header": { "gridHeaderRenderer": { "title": { "runs": [{ "text": "All Albums" }] } } },
                    "items": [{
                        "musicTwoRowItemRenderer": {
                            "title": { "runs": [{ "text": "Starlight EP" }] },
                            "subtitle": { "runs": [{ "text": "EP • 2023" }] },
                            "navigationEndpoint": {
                                "browseEndpoint": { "browseId": "MPREb_ep01" }
                            }
                        }
                    }]
                }
            }
        });
        let grid_page = parse_browse_page(&grid_json);
        assert_eq!(grid_page.shelves.len(), 1);
        assert!(grid_page.shelves[0].is_grid);
        assert_eq!(grid_page.shelves[0].title, "All Albums");
        assert_eq!(grid_page.shelves[0].items.len(), 1);
    }
}

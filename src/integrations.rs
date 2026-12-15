use crate::{
    Event, Events,
    model::{Library, Track},
};
use anyhow::{Context, Result, ensure};
use discord_rich_presence::{
    DiscordIpc, DiscordIpcClient,
    activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps},
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

pub const DEFAULT_DISCORD_APP_ID: &str = "1582281872787116188";
pub const PROJECT_URL: &str = "https://github.com/justcodeyourself-ui/Sonus-";
pub const RELEASES_URL: &str = "https://github.com/justcodeyourself-ui/Sonus-/releases";
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/justcodeyourself-ui/Sonus-/releases/latest";
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/justcodeyourself-ui/Sonus-/releases?per_page=1";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_BUTTON_1: &str = "Listen on YouTube Music";
pub const DEFAULT_BUTTON_2: &str = "Sonus on GitHub";
pub const DEFAULT_LASTFM_ENDPOINT: &str = "https://ws.audioscrobbler.com/2.0/";
pub const LIBREFM_API_ENDPOINT: &str = "https://libre.fm/2.0/";
const USER_AGENT: &str = "Sonus (https://github.com/justcodeyourself-ui/Sonus-)";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub title: String,
    pub url: String,
    pub notes: String,
    pub is_newer: bool,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn valid_release_url(url: &str) -> bool {
    url == PROJECT_URL || url.starts_with(RELEASES_URL)
}

pub fn check_latest_release() -> Result<ReleaseInfo> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(8))
        .user_agent(USER_AGENT)
        .build()?;
    let mut resp = client.get(LATEST_RELEASE_API_URL).send()?;
    if resp.status().as_u16() == 404 {
        resp = client.get(RELEASES_API_URL).send()?;
        let arr: Value = resp.error_for_status()?.json()?;
        let first = arr
            .as_array()
            .and_then(|a| a.first())
            .cloned()
            .context("No GitHub releases published yet")?;
        return release_from_value(&first);
    }
    let val: Value = resp.error_for_status()?.json()?;
    release_from_value(&val)
}

fn release_from_value(v: &Value) -> Result<ReleaseInfo> {
    let tag = v["tag_name"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    ensure!(!tag.is_empty(), "Release tag missing in GitHub response");
    let raw_url = v["html_url"].as_str().unwrap_or(RELEASES_URL).trim();
    let url = if valid_release_url(raw_url) {
        raw_url.to_string()
    } else {
        RELEASES_URL.to_string()
    };
    let title = v["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&tag)
        .trim()
        .to_string();
    let notes = v["body"].as_str().unwrap_or_default().trim().to_string();
    let is_newer = is_newer_version(&tag, APP_VERSION);
    Ok(ReleaseInfo {
        version: tag,
        title,
        url,
        notes,
        is_newer,
    })
}

pub enum IntegrationEvent {
    Discord(u64, String),
    DiscordGateway(u64, String),
    DiscordProfile(u64, Result<DiscordProfile, String>),
    ListenBrainz(u64, String),
    LastFm(u64, String),
    LastFmToken(u64, Result<(String, String), String>),
    LastFmSession(u64, Result<(String, String), String>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscordProfile {
    pub id: String,
    pub username: String,
    pub global_name: String,
    pub avatar_url: String,
}

fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn primary_artist(artist: &str) -> String {
    let trimmed = artist.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut split_at = None;
    let bytes = trimmed.as_bytes();
    for (idx, ch) in trimmed.char_indices() {
        if ch == ',' {
            split_at = Some(idx);
            break;
        }
        if (ch == '&' || ch == '＆')
            && idx > 0
            && bytes[..idx].ends_with(b" ")
            && trimmed[idx + ch.len_utf8()..].starts_with(' ')
        {
            split_at = Some(idx);
            break;
        }
    }
    let head = match split_at {
        Some(idx) => trimmed[..idx].trim(),
        None => trimmed,
    };
    if head.is_empty() {
        trimmed.to_string()
    } else {
        head.to_string()
    }
}

pub fn audio_quality_line(t: &Track) -> Option<String> {
    let fmt = t.format.trim().to_ascii_uppercase();
    let lossless = matches!(fmt.as_str(), "FLAC" | "WAV" | "AIFF" | "AIF" | "ALAC");
    if !lossless {
        return None;
    }
    let tier = if t.bits >= 24 || t.rate > 48_000 {
        "Hi-Res Lossless"
    } else {
        "Lossless"
    };
    let mut parts = vec![tier.to_string()];
    if !fmt.is_empty() {
        parts.push(fmt);
    }
    if t.kbps > 0 {
        parts.push(format!("{} kbps", t.kbps));
    }
    if t.bits > 0 {
        parts.push(format!("{}-bit", t.bits));
    }
    if t.rate > 0 {
        let khz = format!("{:.1}", t.rate as f32 / 1000.0);
        let khz = khz.strip_suffix(".0").unwrap_or(&khz);
        parts.push(format!("{khz} kHz"));
    }
    Some(parts.join(" · ").chars().take(128).collect())
}

pub fn resolve_template(text: &str, t: &Track) -> String {
    text.replace("{song_name}", &t.title)
        .replace("{artist_name}", &t.artist)
        .replace("{album_name}", &t.album)
}

pub fn youtube_music_search_url(t: &Track) -> String {
    let query = if t.artist.trim().is_empty() {
        t.title.trim().to_string()
    } else {
        format!("{} {}", t.title.trim(), t.artist.trim())
    };
    let encoded = utf8_percent_encode(&query, NON_ALPHANUMERIC).to_string();
    format!("https://music.youtube.com/search?q={encoded}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub title: String,
    pub details: String,
    pub artist: String,
    pub album: String,
    pub watch_url: String,
    pub cover_url: Option<String>,
    pub quality: Option<String>,
    pub activity_type: String,
    pub activity_name: String,
    pub use_details: bool,
    pub button1: Option<(String, String)>,
    pub button2: Option<(String, String)>,
    pub duration_secs: u64,
    pub start: i64,
    pub end: i64,
}

impl Now {
    pub fn new(t: &Track, db: &Library, pos: f32) -> Self {
        Self::new_with_links(t, db, pos, None)
    }

    pub fn new_with_links(
        t: &Track,
        db: &Library,
        pos: f32,
        watch_override: Option<String>,
    ) -> Self {
        let now = epoch() as i64;
        let speed = db.speed.max(0.25);
        let raw_title = if (speed - 1.0).abs() > 0.01 {
            format!("{} [{speed:.2}x]", t.title)
        } else {
            t.title.clone()
        };
        let watch_url = watch_override
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_else(|| youtube_music_search_url(t));
        let cover_url = t
            .cover
            .as_ref()
            .filter(|c| c.starts_with("https://"))
            .cloned();
        let button1 = if db.discord_button1_visible {
            let text = if db.discord_button1_text.trim().is_empty() {
                DEFAULT_BUTTON_1
            } else {
                db.discord_button1_text.trim()
            };
            let label: String = resolve_template(text, t).trim().chars().take(32).collect();
            (!label.is_empty()).then(|| (label, watch_url.clone()))
        } else {
            None
        };
        let button2 = if db.discord_button2_visible {
            let text = if matches!(db.discord_button2_text.trim(),""|"Original project"|"Visit BitChord") {
                DEFAULT_BUTTON_2
            } else {
                db.discord_button2_text.trim()
            };
            let label: String = resolve_template(text, t).trim().chars().take(32).collect();
            (!label.is_empty()).then(|| (label, PROJECT_URL.to_string()))
        } else {
            None
        };
        Self {
            title: t.title.chars().take(125).collect(),
            details: raw_title.chars().take(128).collect(),
            artist: t.artist.chars().take(125).collect(),
            album: t.album.chars().take(125).collect(),
            watch_url,
            cover_url,
            quality: db
                .discord_show_audio_quality
                .then(|| audio_quality_line(t))
                .flatten(),
            activity_type: db.discord_activity_type.clone(),
            activity_name: match db.discord_activity_name.trim() {
                "" => "Sonus".to_owned(),
                name if name.eq_ignore_ascii_case("BitChord") => "Sonus".to_owned(),
                name => name.chars().take(128).collect(),
            },
            use_details: db.discord_use_details,
            button1,
            button2,
            duration_secs: t.seconds.round().max(0.) as u64,
            start: now - (pos / speed) as i64,
            end: now + ((t.seconds - pos) / speed).max(0.) as i64,
        }
    }

    fn listenbrainz_body(&self, primary_only: bool, played: Option<u64>) -> Value {
        let artist = if primary_only {
            primary_artist(&self.artist)
        } else {
            self.artist.clone()
        };
        let mut track = json!({
            "artist_name": artist,
            "track_name": self.title,
            "additional_info": {
                "media_player": "Sonus Native",
                "media_player_version": env!("CARGO_PKG_VERSION")
            }
        });
        if !self.album.is_empty() {
            track["release_name"] = json!(self.album);
        }
        let mut entry = json!({"track_metadata": track});
        if let Some(time) = played {
            entry["listened_at"] = json!(time);
        }
        json!({
            "listen_type": if played.is_some() { "single" } else { "playing_now" },
            "payload": [entry]
        })
    }
}

pub fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            let off = i * 4;
            *w = u32::from_le_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

pub fn normalize_lastfm_endpoint(endpoint: &str) -> Result<String> {
    let u = Url::parse(endpoint.trim()).context("Enter a valid Last.fm or Libre.fm endpoint URL")?;
    let host = u.host_str().context("Endpoint URL needs a host")?;
    let is_loopback = matches!(host, "127.0.0.1" | "localhost");
    ensure!(
        u.scheme() == "https" || (u.scheme() == "http" && is_loopback),
        "Last.fm endpoint must use HTTPS"
    );
    ensure!(
        u.query().is_none() && u.fragment().is_none(),
        "Endpoint URL cannot include query parameters"
    );
    let path = u.path().trim_end_matches('/');
    let path = if path.is_empty() {
        "/2.0/".to_string()
    } else {
        format!("{path}/")
    };
    let mut normalized = u.clone();
    normalized.set_path(&path);
    Ok(normalized.to_string())
}

pub fn lastfm_api_sig(params: &BTreeMap<&str, &str>, secret: &str) -> String {
    let mut raw = String::new();
    for (k, v) in params {
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(secret);
    md5_hex(raw.as_bytes())
}

pub fn lastfm_auth_url(endpoint: &str, api_key: &str, token: &str) -> String {
    let base = if endpoint.starts_with(LIBREFM_API_ENDPOINT) {
        "https://libre.fm/api/auth"
    } else {
        "https://www.last.fm/api/auth/"
    };
    let mut u = Url::parse(base).unwrap();
    u.query_pairs_mut()
        .append_pair("api_key", api_key)
        .append_pair("token", token);
    u.to_string()
}

fn lastfm_post(
    endpoint: &str,
    api_key: &str,
    secret: &str,
    method: &str,
    session_key: Option<&str>,
    extra: &[(&str, &str)],
) -> Result<Value> {
    let endpoint = normalize_lastfm_endpoint(endpoint)?;
    let https_only = !endpoint.starts_with("http://");
    let mut builder = reqwest::blocking::Client::builder()
        .https_only(https_only)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12));
    if !https_only {
        builder = builder.no_proxy();
    }
    let client = builder.build()?;
    let mut signed = BTreeMap::new();
    signed.insert("method", method);
    signed.insert("api_key", api_key);
    if let Some(sk) = session_key {
        signed.insert("sk", sk);
    }
    for (k, v) in extra {
        signed.insert(*k, *v);
    }
    let sig = lastfm_api_sig(&signed, secret);
    let mut form: Vec<(&str, &str)> = signed.into_iter().collect();
    form.push(("api_sig", &sig));
    form.push(("format", "json"));

    let response = client
        .post(&endpoint)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .form(&form)
        .send()?;
    let status = response.status();
    let body = response.text()?;
    if let Ok(json) = serde_json::from_str::<Value>(&body)
        && let Some(err) = json.get("error").and_then(Value::as_i64)
    {
        let msg = json["message"]
            .as_str()
            .unwrap_or("Last.fm rejected the request");
        anyhow::bail!("Last.fm error {err}: {msg}");
    }
    ensure!(status.is_success(), "Last.fm request failed ({status})");
    Ok(serde_json::from_str(&body)?)
}

pub fn lastfm_get_token(endpoint: &str, api_key: &str, secret: &str) -> Result<(String, String)> {
    let data = lastfm_post(endpoint, api_key, secret, "auth.getToken", None, &[])?;
    let token = data["token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing Last.fm token")?
        .to_string();
    let url = lastfm_auth_url(endpoint, api_key, &token);
    Ok((token, url))
}

pub fn lastfm_get_session(
    endpoint: &str,
    api_key: &str,
    secret: &str,
    token: &str,
) -> Result<(String, String)> {
    let data = lastfm_post(
        endpoint,
        api_key,
        secret,
        "auth.getSession",
        None,
        &[("token", token)],
    )?;
    let session = &data["session"];
    let name = session["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing session username")?
        .to_string();
    let key = session["key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing session key")?
        .to_string();
    Ok((name, key))
}

pub fn lastfm_get_mobile_session(
    endpoint: &str,
    api_key: &str,
    secret: &str,
    username: &str,
    password: &str,
) -> Result<(String, String)> {
    let data = lastfm_post(
        endpoint,
        api_key,
        secret,
        "auth.getMobileSession",
        None,
        &[("username", username), ("password", password)],
    )?;
    let session = &data["session"];
    let name = session["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing session username")?
        .to_string();
    let key = session["key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing session key")?
        .to_string();
    Ok((name, key))
}

fn submit_listenbrainz(token: String, data: Value, ev: Events, session: u64) {
    thread::spawn(move || {
        let result = (|| -> Result<()> {
            let client = reqwest::blocking::Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(12))
                .build()?;
            let response = client
                .post("https://api.listenbrainz.org/1/submit-listens")
                .header("Authorization", format!("Token {token}"))
                .json(&data)
                .send()?;
            ensure!(response.status().is_success(), "Submission rejected");
            Ok(())
        })();
        ev.send(Event::Integration(IntegrationEvent::ListenBrainz(
            session,
            if result.is_ok() {
                "ListenBrainz accepted the update"
            } else {
                "ListenBrainz submission failed. Check the token or connection."
            }
            .into(),
        )));
    });
}

#[derive(Clone)]
struct LastFmCreds {
    endpoint: String,
    api_key: String,
    secret: String,
    session_key: String,
}

fn submit_lastfm(
    creds: LastFmCreds,
    now: Now,
    primary_only: bool,
    played_at: Option<u64>,
    ev: Events,
    session: u64,
) {
    thread::spawn(move || {
        let artist = if primary_only {
            primary_artist(&now.artist)
        } else {
            now.artist.clone()
        };
        let duration = now.duration_secs.to_string();
        let result = if let Some(ts) = played_at {
            let ts_str = ts.to_string();
            let mut extra = vec![
                ("artist[0]", artist.as_str()),
                ("track[0]", now.title.as_str()),
                ("timestamp[0]", ts_str.as_str()),
            ];
            if !now.album.is_empty() {
                extra.push(("album[0]", now.album.as_str()));
            }
            if now.duration_secs > 0 {
                extra.push(("duration[0]", duration.as_str()));
            }
            lastfm_post(
                &creds.endpoint,
                &creds.api_key,
                &creds.secret,
                "track.scrobble",
                Some(&creds.session_key),
                &extra,
            )
        } else {
            let mut extra = vec![("artist", artist.as_str()), ("track", now.title.as_str())];
            if !now.album.is_empty() {
                extra.push(("album", now.album.as_str()));
            }
            if now.duration_secs > 0 {
                extra.push(("duration", duration.as_str()));
            }
            lastfm_post(
                &creds.endpoint,
                &creds.api_key,
                &creds.secret,
                "track.updateNowPlaying",
                Some(&creds.session_key),
                &extra,
            )
        };
        let msg = match result {
            Ok(_) => {
                if played_at.is_some() {
                    "Last.fm scrobbled the track"
                } else {
                    "Last.fm updated now playing"
                }
                .to_string()
            }
            Err(e) => e.to_string(),
        };
        ev.send(Event::Integration(IntegrationEvent::LastFm(session, msg)));
    });
}

pub fn scrobble_threshold(duration: f32, min_duration: u32, delay_percent: f32, delay_seconds: u32) -> Option<f32> {
    if duration > min_duration as f32 {
        Some((duration * delay_percent.clamp(0.05, 1.0)).min(delay_seconds.max(1) as f32))
    } else {
        None
    }
}

pub struct Sharing {
    pub id: String,
    pub token: String,
    pub listen: bool,
    pub lb_status: String,
    pub rpc_status: String,
    pub rpc_generation: u64,
    pub lb_generation: u64,
    pub lastfm_api_key: String,
    pub lastfm_secret: String,
    pub lastfm_username: String,
    pub lastfm_session_key: String,
    pub lastfm_pending_token: String,
    pub lastfm_auth_url: String,
    pub lastfm_login_user: String,
    pub lastfm_login_pass: String,
    pub lastfm_status: String,
    pub lastfm_busy: bool,
    pub lastfm_generation: u64,
    pub discord_user_token: String,
    pub discord_username: String,
    pub discord_global_name: String,
    pub discord_avatar_url: String,
    pub discord_gateway_status: String,
    pub discord_busy: bool,
    pub gw_generation: u64,
    rpc: Option<Sender<Option<Now>>>,
    gw: Option<Sender<Option<(Now, String)>>>,
    last: Option<Now>,
    last_token: u64,
    origin: u64,
    played: f32,
    last_tick: Option<Instant>,
    lb_submitted: bool,
    lb_announced: bool,
    lfm_submitted: bool,
    lfm_announced: bool,
}

impl Default for Sharing {
    fn default() -> Self {
        Self {
            id: DEFAULT_DISCORD_APP_ID.into(),
            token: String::new(),
            listen: false,
            lb_status: String::new(),
            rpc_status: String::new(),
            rpc_generation: 0,
            lb_generation: 0,
            lastfm_api_key: String::new(),
            lastfm_secret: String::new(),
            lastfm_username: String::new(),
            lastfm_session_key: String::new(),
            lastfm_pending_token: String::new(),
            lastfm_auth_url: String::new(),
            lastfm_login_user: String::new(),
            lastfm_login_pass: String::new(),
            lastfm_status: String::new(),
            lastfm_busy: false,
            lastfm_generation: 0,
            discord_user_token: String::new(),
            discord_username: String::new(),
            discord_global_name: String::new(),
            discord_avatar_url: String::new(),
            discord_gateway_status: String::new(),
            discord_busy: false,
            gw_generation: 0,
            rpc: None,
            gw: None,
            last: None,
            last_token: 0,
            origin: 0,
            played: 0.,
            last_tick: None,
            lb_submitted: false,
            lb_announced: false,
            lfm_submitted: false,
            lfm_announced: false,
        }
    }
}

impl Sharing {
    pub fn discord(&self) -> bool {
        self.rpc.is_some()
    }

    pub fn discord_gateway_active(&self) -> bool {
        self.gw.is_some()
    }

    pub fn discord_any(&self) -> bool {
        self.rpc.is_some() || self.gw.is_some()
    }

    pub fn lastfm_connected(&self) -> bool {
        !self.lastfm_session_key.is_empty()
            && !self.lastfm_api_key.is_empty()
            && !self.lastfm_secret.is_empty()
    }

    pub fn stop_rpc(&mut self) {
        self.rpc_generation += 1;
        self.rpc = None;
        if self.gw.is_none() {
            self.last = None;
        }
        self.rpc_status.clear();
    }

    pub fn stop_gateway_rpc(&mut self) {
        self.gw_generation += 1;
        self.gw = None;
        self.discord_busy = false;
        self.discord_username.clear();
        self.discord_global_name.clear();
        self.discord_avatar_url.clear();
        self.discord_gateway_status.clear();
        if self.rpc.is_none() {
            self.last = None;
        }
    }

    pub fn stop_lb(&mut self) {
        self.lb_generation += 1;
        self.listen = false;
        self.token.clear();
        self.lb_status.clear();
        self.lb_announced = false;
        self.lb_submitted = false;
    }

    pub fn disconnect_lastfm(&mut self) {
        self.lastfm_generation += 1;
        self.lastfm_username.clear();
        self.lastfm_session_key.clear();
        self.lastfm_pending_token.clear();
        self.lastfm_auth_url.clear();
        self.lastfm_login_pass.clear();
        self.lastfm_busy = false;
        self.lastfm_status.clear();
        self.lfm_announced = false;
        self.lfm_submitted = false;
    }

    pub fn start_lastfm_browser(&mut self, endpoint: &str, ev: Events) {
        let api_key = self.lastfm_api_key.trim().to_string();
        let secret = self.lastfm_secret.trim().to_string();
        if api_key.is_empty() || secret.is_empty() {
            self.lastfm_status = "Enter your Last.fm API key and secret first.".into();
            return;
        }
        let endpoint = match normalize_lastfm_endpoint(endpoint) {
            Ok(e) => e,
            Err(e) => {
                self.lastfm_status = e.to_string();
                return;
            }
        };
        self.lastfm_api_key = api_key.clone();
        self.lastfm_secret = secret.clone();
        self.lastfm_generation += 1;
        let generation = self.lastfm_generation;
        self.lastfm_busy = true;
        self.lastfm_status = "Requesting Last.fm authorization token…".into();
        thread::spawn(move || {
            let res = lastfm_get_token(&endpoint, &api_key, &secret).map_err(|e| e.to_string());
            ev.send(Event::Integration(IntegrationEvent::LastFmToken(
                generation, res,
            )));
        });
    }

    pub fn complete_lastfm_browser(&mut self, endpoint: &str, ev: Events) {
        let token = self.lastfm_pending_token.trim().to_string();
        if token.is_empty() {
            self.lastfm_status = "Start browser sign-in first.".into();
            return;
        }
        let api_key = self.lastfm_api_key.trim().to_string();
        let secret = self.lastfm_secret.trim().to_string();
        let endpoint = match normalize_lastfm_endpoint(endpoint) {
            Ok(e) => e,
            Err(e) => {
                self.lastfm_status = e.to_string();
                return;
            }
        };
        self.lastfm_generation += 1;
        let generation = self.lastfm_generation;
        self.lastfm_busy = true;
        self.lastfm_status = "Completing Last.fm session…".into();
        thread::spawn(move || {
            let res =
                lastfm_get_session(&endpoint, &api_key, &secret, &token).map_err(|e| e.to_string());
            ev.send(Event::Integration(IntegrationEvent::LastFmSession(
                generation, res,
            )));
        });
    }

    pub fn start_lastfm_password(&mut self, endpoint: &str, ev: Events) {
        let api_key = self.lastfm_api_key.trim().to_string();
        let secret = self.lastfm_secret.trim().to_string();
        let username = self.lastfm_login_user.trim().to_string();
        let password = std::mem::take(&mut self.lastfm_login_pass);
        if api_key.is_empty() || secret.is_empty() || username.is_empty() || password.is_empty() {
            self.lastfm_status = "Enter API key, secret, username and password.".into();
            return;
        }
        let endpoint = match normalize_lastfm_endpoint(endpoint) {
            Ok(e) => e,
            Err(e) => {
                self.lastfm_status = e.to_string();
                return;
            }
        };
        self.lastfm_api_key = api_key.clone();
        self.lastfm_secret = secret.clone();
        self.lastfm_generation += 1;
        let generation = self.lastfm_generation;
        self.lastfm_busy = true;
        self.lastfm_status = "Signing in to Last.fm…".into();
        thread::spawn(move || {
            let res = lastfm_get_mobile_session(&endpoint, &api_key, &secret, &username, &password)
                .map_err(|e| e.to_string());
            ev.send(Event::Integration(IntegrationEvent::LastFmSession(
                generation, res,
            )));
        });
    }

    pub fn start_rpc(&mut self, ev: Events) {
        self.stop_rpc();
        let raw = self.id.trim();
        let id = if raw.is_empty() {
            DEFAULT_DISCORD_APP_ID.to_string()
        } else {
            raw.to_string()
        };
        if !(15..=21).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
            self.rpc_status = "Enter a Discord application ID.".into();
            return;
        }
        self.id = id.clone();
        let (tx, rx) = mpsc::channel::<Option<Now>>();
        self.rpc = Some(tx);
        self.rpc_status = "Waiting for Discord desktop (no login needed)…".into();
        let generation = self.rpc_generation;
        thread::spawn(move || {
            let mut latest_now: Option<Now> = None;
            let mut reported_waiting = false;
            loop {
                while let Ok(msg) = rx.try_recv() {
                    latest_now = msg;
                }
                let mut client = DiscordIpcClient::new(id.clone());
                if client.connect().is_err() {
                    if !reported_waiting {
                        ev.send(Event::Integration(IntegrationEvent::Discord(
                            generation,
                            "Waiting for Discord desktop (no login needed)…".into(),
                        )));
                        reported_waiting = true;
                    }
                    let mut disconnected = false;
                    for _ in 0..20 {
                        thread::sleep(Duration::from_millis(250));
                        loop {
                            match rx.try_recv() {
                                Ok(msg) => latest_now = msg,
                                Err(mpsc::TryRecvError::Empty) => break,
                                Err(mpsc::TryRecvError::Disconnected) => {
                                    disconnected = true;
                                    break;
                                }
                            }
                        }
                        if disconnected {
                            return;
                        }
                    }
                    continue;
                }
                reported_waiting = false;
                ev.send(Event::Integration(IntegrationEvent::Discord(
                    generation,
                    "Discord Rich Presence active (No login needed)".into(),
                )));
                let send_now = |client: &mut DiscordIpcClient, msg: &Option<Now>| {
                    if let Some(now) = msg {
                        let act_type = match now.activity_type.as_str() {
                            "playing" => ActivityType::Playing,
                            "watching" => ActivityType::Watching,
                            "competing" => ActivityType::Competing,
                            _ => ActivityType::Listening,
                        };
                        let display_type = if now.use_details {
                            StatusDisplayType::Details
                        } else {
                            StatusDisplayType::Name
                        };
                        let mut a = Activity::new()
                            .activity_type(act_type)
                            .status_display_type(display_type)
                            .details(now.details.as_str());
                        if !now.activity_name.is_empty() {
                            a = a.name(now.activity_name.as_str());
                        }
                        if !now.artist.is_empty() {
                            a = a.state(now.artist.as_str());
                        }
                        if now.end > now.start {
                            a = a.timestamps(Timestamps::new().start(now.start).end(now.end));
                        }
                        if now.quality.is_some() || now.cover_url.is_some() {
                            let mut assets = Assets::new();
                            if let Some(q) = &now.quality {
                                assets = assets.large_text(q.as_str());
                            }
                            if let Some(c) = &now.cover_url {
                                assets = assets.large_image(c.as_str());
                            }
                            a = a.assets(assets);
                        }
                        let mut buttons = Vec::new();
                        if let Some((label, url)) = &now.button1 {
                            buttons.push(Button::new(label.as_str(), url.as_str()));
                        }
                        if let Some((label, url)) = &now.button2 {
                            buttons.push(Button::new(label.as_str(), url.as_str()));
                        }
                        if !buttons.is_empty() {
                            a = a.buttons(buttons);
                        }
                        client.set_activity(a)
                    } else {
                        client.clear_activity()
                    }
                };
                if latest_now.is_some() && send_now(&mut client, &latest_now).is_err() {
                    let _ = client.close();
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
                while let Ok(mut msg) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        msg = newer;
                    }
                    latest_now = msg;
                    if send_now(&mut client, &latest_now).is_err() {
                        break;
                    }
                }
                let _ = client.clear_activity();
                let _ = client.close();
                if let Err(mpsc::TryRecvError::Disconnected) = rx.try_recv() {
                    return;
                }
                thread::sleep(Duration::from_secs(3));
            }
        });
    }

    #[cfg(windows)]
    pub fn start_gateway_rpc(&mut self, ev: Events) {
        self.stop_gateway_rpc();
        let token = self.discord_user_token.trim().to_string();
        if token.is_empty() {
            self.discord_gateway_status = "Paste your Discord token in memory first.".into();
            return;
        }
        let raw_id = self.id.trim();
        let app_id = if raw_id.is_empty() {
            DEFAULT_DISCORD_APP_ID.to_string()
        } else {
            raw_id.to_string()
        };
        self.discord_busy = true;
        self.discord_gateway_status = "Verifying Discord account…".into();
        let (tx, rx) = mpsc::channel::<Option<(Now, String)>>();
        self.gw = Some(tx);
        let generation = self.gw_generation;
        thread::spawn(move || {
            let profile = match discord_fetch_me(&token) {
                Ok(p) => {
                    ev.send(Event::Integration(IntegrationEvent::DiscordProfile(
                        generation,
                        Ok(p.clone()),
                    )));
                    p
                }
                Err(e) => {
                    ev.send(Event::Integration(IntegrationEvent::DiscordProfile(
                        generation,
                        Err(e.to_string()),
                    )));
                    return;
                }
            };
            ev.send(Event::Integration(IntegrationEvent::DiscordGateway(
                generation,
                format!("Gateway connected as @{}", profile.username),
            )));
            run_discord_gateway_loop(token, app_id, rx, generation, ev);
        });
    }

    pub fn tick(
        &mut self,
        db: &Library,
        track: Option<&Track>,
        serial: u64,
        pos: f32,
        ev: &Events,
    ) {
        self.tick_with_link(db, track, None, serial, pos, ev);
    }

    pub fn tick_with_link(
        &mut self,
        db: &Library,
        track: Option<&Track>,
        watch_url: Option<String>,
        serial: u64,
        pos: f32,
        ev: &Events,
    ) {
        let lastfm_active = self.lastfm_connected()
            && (db.lastfm_now_playing || db.lastfm_scrobble_enabled);
        if self.rpc.is_none() && self.gw.is_none() && !self.listen && !lastfm_active {
            return;
        }
        if serial != self.last_token {
            self.last_token = serial;
            self.origin = epoch();
            self.played = 0.;
            self.lb_submitted = false;
            self.lb_announced = false;
            self.lfm_submitted = false;
            self.lfm_announced = false;
            self.last_tick = None;
        }
        let Some(t) = track else {
            self.last_tick = None;
            if self.last.take().is_some() {
                if let Some(tx) = &self.rpc {
                    let _ = tx.send(None);
                }
                if let Some(tx) = &self.gw {
                    let _ = tx.send(None);
                }
            }
            return;
        };
        let now = Now::new_with_links(t, db, pos, watch_url);
        let changed = self.last.as_ref().is_none_or(|l| {
            l.title != now.title
                || l.details != now.details
                || l.artist != now.artist
                || l.album != now.album
                || l.watch_url != now.watch_url
                || l.cover_url != now.cover_url
                || l.quality != now.quality
                || l.activity_type != now.activity_type
                || l.activity_name != now.activity_name
                || l.use_details != now.use_details
                || l.button1 != now.button1
                || l.button2 != now.button2
                || (l.start - now.start).abs() > 2
                || (l.end - now.end).abs() > 2
        });
        if changed && (self.rpc.is_some() || self.gw.is_some()) {
            if let Some(tx) = &self.rpc {
                let _ = tx.send(Some(now.clone()));
            }
            if let Some(tx) = &self.gw {
                let _ = tx.send(Some((now.clone(), db.discord_status.clone())));
            }
            self.last = Some(now.clone());
        }

        if !self.listen && !lastfm_active {
            return;
        }
        if now.artist.is_empty() || now.title.is_empty() {
            if self.listen {
                self.lb_status = "Waiting for a track with artist and title tags.".into();
            }
            if lastfm_active {
                self.lastfm_status = "Waiting for a track with artist and title tags.".into();
            }
            return;
        }

        let stamp = Instant::now();
        if let Some(last) = self.last_tick.replace(stamp) {
            self.played += stamp.duration_since(last).as_secs_f32().min(1.2);
        }
        let threshold = scrobble_threshold(
            t.seconds,
            db.scrobble_min_duration,
            db.scrobble_delay_percent,
            db.scrobble_delay_seconds,
        );

        if self.listen {
            if !self.lb_announced {
                self.lb_announced = true;
                submit_listenbrainz(
                    self.token.clone(),
                    now.listenbrainz_body(db.listenbrainz_primary_artist_only, None),
                    ev.clone(),
                    self.lb_generation,
                );
            }
            if !self.lb_submitted && threshold.is_some_and(|n| self.played >= n) {
                self.lb_submitted = true;
                submit_listenbrainz(
                    self.token.clone(),
                    now.listenbrainz_body(db.listenbrainz_primary_artist_only, Some(self.origin)),
                    ev.clone(),
                    self.lb_generation,
                );
            }
        }

        if lastfm_active {
            let creds = LastFmCreds {
                endpoint: db.lastfm_endpoint.clone(),
                api_key: self.lastfm_api_key.clone(),
                secret: self.lastfm_secret.clone(),
                session_key: self.lastfm_session_key.clone(),
            };
            if db.lastfm_now_playing && !self.lfm_announced {
                self.lfm_announced = true;
                submit_lastfm(
                    creds.clone(),
                    now.clone(),
                    db.lastfm_primary_artist_only,
                    None,
                    ev.clone(),
                    self.lastfm_generation,
                );
            }
            if db.lastfm_scrobble_enabled
                && !self.lfm_submitted
                && threshold.is_some_and(|n| self.played >= n)
            {
                self.lfm_submitted = true;
                submit_lastfm(
                    creds,
                    now,
                    db.lastfm_primary_artist_only,
                    Some(self.origin),
                    ev.clone(),
                    self.lastfm_generation,
                );
            }
        }
    }
}

pub fn discord_fetch_me(token: &str) -> Result<DiscordProfile> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()?;
    let val: Value = client
        .get("https://discord.com/api/v9/users/@me")
        .header(reqwest::header::AUTHORIZATION, token.trim())
        .header(reqwest::header::USER_AGENT, "Discord-Android/262014;RNA")
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .json()?;
    let id = val["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing Discord user id")?
        .to_string();
    let username = val["username"]
        .as_str()
        .unwrap_or("discord")
        .to_string();
    let global_name = val["global_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_string();
    let avatar_url = val["avatar"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|h| format!("https://cdn.discordapp.com/avatars/{id}/{h}.png?size=128"))
        .unwrap_or_default();
    Ok(DiscordProfile {
        id,
        username,
        global_name,
        avatar_url,
    })
}

pub fn discord_gateway_presence_json(now: Option<&Now>, status: &str, app_id: &str) -> Value {
    let status = match status {
        "idle" | "dnd" | "invisible" => status,
        _ => "online",
    };
    let Some(now) = now else {
        return json!({
            "op": 3,
            "d": {
                "since": Value::Null,
                "activities": [],
                "status": status,
                "afk": false
            }
        });
    };
    let act_type = match now.activity_type.as_str() {
        "playing" => 0,
        "watching" => 3,
        "competing" => 5,
        _ => 2,
    };
    let mut act = serde_json::Map::new();
    act.insert(
        "name".into(),
        json!(if now.activity_name.is_empty() {
            "Sonus"
        } else {
            now.activity_name.as_str()
        }),
    );
    act.insert("type".into(), json!(act_type));
    act.insert("application_id".into(), json!(app_id));
    act.insert("details".into(), json!(now.details));
    act.insert("details_url".into(), json!(now.watch_url));
    if !now.artist.is_empty() {
        act.insert("state".into(), json!(now.artist));
    }
    act.insert(
        "status_display_type".into(),
        json!(if now.use_details { 2 } else { 0 }),
    );
    if now.end > now.start {
        act.insert(
            "timestamps".into(),
            json!({
                "start": now.start.saturating_mul(1000),
                "end": now.end.saturating_mul(1000),
            }),
        );
    }
    let mut assets = serde_json::Map::new();
    if let Some(q) = &now.quality {
        assets.insert("large_text".into(), json!(q));
    }
    if let Some(c) = &now.cover_url {
        assets.insert("large_image".into(), json!(c));
    }
    if !assets.is_empty() {
        act.insert("assets".into(), Value::Object(assets));
    }
    let mut btn_labels = Vec::new();
    let mut btn_urls = Vec::new();
    for btn in [&now.button1, &now.button2].into_iter().flatten() {
        btn_labels.push(json!(btn.0));
        btn_urls.push(json!(btn.1));
    }
    if !btn_labels.is_empty() {
        act.insert("buttons".into(), Value::Array(btn_labels));
        act.insert("metadata".into(), json!({ "button_urls": btn_urls }));
    }
    json!({
        "op": 3,
        "d": {
            "since": Value::Null,
            "activities": [Value::Object(act)],
            "status": status,
            "afk": false
        }
    })
}

#[cfg(windows)]
use gateway::run_discord_gateway_loop;
#[cfg(windows)]
mod gateway{
use super::*;
struct WinHttpHandle(*mut std::ffi::c_void);
unsafe impl Send for WinHttpHandle {}
unsafe impl Sync for WinHttpHandle {}
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = windows::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn winhttp_connect_gateway() -> Result<(
    WinHttpHandle,
    WinHttpHandle,
    std::sync::Arc<WinHttpHandle>,
)> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR};

    unsafe {
        let h_session = WinHttpOpen(
            &HSTRING::from("Sonus/0.4"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        ensure!(!h_session.is_null(), "WinHttpOpen failed");
        let sess = WinHttpHandle(h_session);
        let _ = WinHttpSetTimeouts(sess.0, 5000, 10000, 10000, 15000);

        let h_conn = WinHttpConnect(
            sess.0,
            &HSTRING::from("gateway.discord.gg"),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        );
        ensure!(!h_conn.is_null(), "WinHttpConnect failed");
        let conn = WinHttpHandle(h_conn);

        let h_req = WinHttpOpenRequest(
            conn.0,
            &HSTRING::from("GET"),
            &HSTRING::from("/?v=9&encoding=json"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        ensure!(!h_req.is_null(), "WinHttpOpenRequest failed");
        let req = WinHttpHandle(h_req);

        WinHttpSetOption(Some(req.0), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)
            .context("WebSocket upgrade option failed")?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0)
            .context("Gateway handshake send failed")?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut())
            .context("Gateway handshake response failed")?;

        let h_ws = WinHttpWebSocketCompleteUpgrade(req.0, None);
        ensure!(!h_ws.is_null(), "WinHttpWebSocketCompleteUpgrade failed");
        drop(req);
        Ok((sess, conn, std::sync::Arc::new(WinHttpHandle(h_ws))))
    }
}

fn ws_send_json(ws: &WinHttpHandle, val: &Value) -> bool {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, WinHttpWebSocketSend,
    };
    let text = val.to_string();
    let code = unsafe {
        WinHttpWebSocketSend(
            ws.0,
            WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE,
            Some(text.as_bytes()),
        )
    };
    code == 0
}

pub(super) fn run_discord_gateway_loop(
    token: String,
    app_id: String,
    rx: mpsc::Receiver<Option<(Now, String)>>,
    generation: u64,
    ev: Events,
) {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_WEB_SOCKET_BUFFER_TYPE, WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE,
        WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE,
        WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, WinHttpWebSocketReceive,
    };

    let mut latest: Option<(Now, String)> = None;
    let mut backoff_secs = 2u64;

    loop {
        while let Ok(item) = rx.try_recv() {
            latest = item;
        }
        let Ok((_sess, _conn, ws)) = winhttp_connect_gateway() else {
            ev.send(Event::Integration(IntegrationEvent::DiscordGateway(
                generation,
                format!("Gateway unreachable; retrying in {backoff_secs}s…"),
            )));
            match rx.recv_timeout(Duration::from_secs(backoff_secs)) {
                Ok(item) => latest = item,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            backoff_secs = (backoff_secs * 2).min(30);
            continue;
        };
        backoff_secs = 2;

        let (frame_tx, frame_rx) = mpsc::channel::<Option<Value>>();
        let ws_reader = ws.clone();
        thread::spawn(move || {
            let mut acc = Vec::with_capacity(4096);
            let mut chunk = vec![0u8; 8192];
            loop {
                let mut read = 0u32;
                let mut kind = WINHTTP_WEB_SOCKET_BUFFER_TYPE(0);
                let err = unsafe {
                    WinHttpWebSocketReceive(
                        ws_reader.0,
                        chunk.as_mut_ptr().cast(),
                        chunk.len() as u32,
                        &mut read,
                        &mut kind,
                    )
                };
                if err != 0 || kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
                    let _ = frame_tx.send(None);
                    break;
                }
                acc.extend_from_slice(&chunk[..read as usize]);
                if kind == WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE {
                    if let Ok(val) = serde_json::from_slice::<Value>(&acc)
                        && frame_tx.send(Some(val)).is_err()
                    {
                        break;
                    }
                    acc.clear();
                } else if kind != WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE || acc.len() > 512_000 {
                    acc.clear();
                }
            }
        });

        let mut hb_interval = Duration::from_millis(41_250);
        let mut last_hb = Instant::now();
        let mut awaiting_ack = false;
        let mut seq: Option<u64> = None;
        let mut ready = false;

        'conn: loop {
            while let Ok(msg) = frame_rx.try_recv() {
                let Some(val) = msg else {
                    break 'conn;
                };
                if let Some(s) = val["s"].as_u64() {
                    seq = Some(s);
                }
                match val["op"].as_u64().unwrap_or(99) {
                    10 => {
                        let ms = val["d"]["heartbeat_interval"]
                            .as_u64()
                            .unwrap_or(41_250)
                            .clamp(5_000, 120_000);
                        hb_interval = Duration::from_millis(ms);
                        last_hb = Instant::now();
                        awaiting_ack = false;
                        let status = latest
                            .as_ref()
                            .map(|(_, s)| s.as_str())
                            .unwrap_or("online");
                        let identify = json!({
                            "op": 2,
                            "d": {
                                "token": token,
                                "intents": 0,
                                "properties": {
                                    "os": "Windows",
                                    "browser": "Sonus Desktop",
                                    "device": "Sonus"
                                },
                                "presence": {
                                    "status": status,
                                    "afk": false
                                }
                            }
                        });
                        if !ws_send_json(&ws, &identify) {
                            break 'conn;
                        }
                    }
                    11 => {
                        awaiting_ack = false;
                    }
                    1 => {
                        if !ws_send_json(&ws, &json!({ "op": 1, "d": seq })) {
                            break 'conn;
                        }
                    }
                    7 | 9 => break 'conn,
                    0 if val["t"].as_str() == Some("READY") => {
                        ready = true;
                        ev.send(Event::Integration(IntegrationEvent::DiscordGateway(
                            generation,
                            "Gateway session active".into(),
                        )));
                        if let Some((now, st)) = &latest {
                            let _ = ws_send_json(
                                &ws,
                                &discord_gateway_presence_json(Some(now), st, &app_id),
                            );
                        }
                    }
                    _ => {}
                }
            }

            if last_hb.elapsed() >= hb_interval {
                if awaiting_ack {
                    break 'conn;
                }
                awaiting_ack = true;
                last_hb = Instant::now();
                if !ws_send_json(&ws, &json!({ "op": 1, "d": seq })) {
                    break 'conn;
                }
            }

            match rx.recv_timeout(Duration::from_millis(220)) {
                Ok(item) => {
                    latest = item;
                    if ready {
                        let pkt = match &latest {
                            Some((now, st)) => discord_gateway_presence_json(Some(now), st, &app_id),
                            None => discord_gateway_presence_json(None, "online", &app_id),
                        };
                        if !ws_send_json(&ws, &pkt) {
                            break 'conn;
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if ready {
                        let _ = ws_send_json(&ws, &discord_gateway_presence_json(None, "online", &app_id));
                    }
                    return;
                }
            }
        }
    }
}

}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn submission_limits() {
        assert_eq!(scrobble_threshold(30., 30, 0.5, 180), None);
        assert_eq!(scrobble_threshold(120., 30, 0.5, 180), Some(60.));
        assert_eq!(scrobble_threshold(1200., 30, 0.5, 180), Some(180.));
        assert_eq!(scrobble_threshold(1200., 30, 0.5, 240), Some(240.));
    }

    #[test]
    fn primary_artist_splitting() {
        assert_eq!(primary_artist("Anitta & Shakira"), "Anitta");
        assert_eq!(primary_artist("Anitta, Shakira"), "Anitta");
        assert_eq!(primary_artist("AC/DC"), "AC/DC");
        assert_eq!(
            primary_artist("Florence and the Machine"),
            "Florence and the Machine"
        );
    }

    #[test]
    fn md5_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    #[test]
    fn lastfm_signature_and_endpoints() {
        let mut params = BTreeMap::new();
        params.insert("method", "auth.getSession");
        params.insert("api_key", "key123");
        params.insert("token", "tok456");
        let sig = lastfm_api_sig(&params, "sec789");
        assert_eq!(
            sig,
            md5_hex(b"api_keykey123methodauth.getSessiontokentok456sec789")
        );
        assert_eq!(
            normalize_lastfm_endpoint("https://ws.audioscrobbler.com").unwrap(),
            "https://ws.audioscrobbler.com/2.0/"
        );
        assert_eq!(
            normalize_lastfm_endpoint("https://libre.fm/2.0").unwrap(),
            "https://libre.fm/2.0/"
        );
        assert!(normalize_lastfm_endpoint("https://ws.audioscrobbler.com/2.0/?x=1").is_err());
        assert!(normalize_lastfm_endpoint("http://ws.audioscrobbler.com/2.0/").is_err());
    }

    #[test]
    fn discord_quality_and_templates() {
        let flac_hi = Track {
            title: "Track".into(),
            artist: "Artist".into(),
            album: "Record".into(),
            format: "FLAC".into(),
            rate: 96_000,
            bits: 24,
            kbps: 4608,
            ..Default::default()
        };
        assert_eq!(
            audio_quality_line(&flac_hi).as_deref(),
            Some("Hi-Res Lossless · FLAC · 4608 kbps · 24-bit · 96 kHz")
        );
        let mp3 = Track {
            format: "MP3".into(),
            kbps: 320,
            ..Default::default()
        };
        assert_eq!(audio_quality_line(&mp3), None);
        assert_eq!(
            resolve_template("{song_name} - {artist_name} ({album_name})", &flac_hi),
            "Track - Artist (Record)"
        );
    }

    #[test]
    fn metadata_only() {
        let t = Track {
            path: "C:/private/item.mp3".into(),
            title: "Test".into(),
            artist: "Label & Guest".into(),
            ..Default::default()
        };
        let db = Library::default();
        let now = Now::new(&t, &db, 0.);
        let body = now.listenbrainz_body(true, Some(45));
        assert_eq!(body["listen_type"], "single");
        assert_eq!(body["payload"][0]["listened_at"], 45);
        assert_eq!(body["payload"][0]["track_metadata"]["artist_name"], "Label");
        assert!(!body.to_string().contains("private"));
        assert!(now.listenbrainz_body(false, None)["payload"][0].get("listened_at").is_none());
    }

    #[test]
    fn lastfm_loopback_protocol() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for i in 0..2 {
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
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        if raw.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let req = String::from_utf8_lossy(&raw);
                assert!(req.contains("api_sig="));
                assert!(req.contains("format=json"));
                let body = if i == 0 {
                    assert!(req.contains("method=auth.getSession"));
                    r#"{"session":{"name":"alice","key":"sk_test","subscriber":0}}"#
                } else {
                    assert!(req.contains("method=track.scrobble"));
                    assert!(req.contains("sk=sk_test"));
                    r#"{"scrobbles":{"@attr":{"accepted":1,"ignored":0}}}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });
        let ep = format!("http://{addr}/2.0/");
        let (name, sk) = lastfm_get_session(&ep, "k1", "s1", "t1").unwrap();
        assert_eq!(name, "alice");
        assert_eq!(sk, "sk_test");
        let res = lastfm_post(
            &ep,
            "k1",
            "s1",
            "track.scrobble",
            Some(&sk),
            &[("artist[0]", "Alice"), ("track[0]", "Song"), ("timestamp[0]", "100")],
        )
        .unwrap();
        assert_eq!(res["scrobbles"]["@attr"]["accepted"], 1);
        server.join().unwrap();
    }

    #[test]
    fn discord_gateway_payload_and_remote_links() {
        let t = Track {
            title: "Midnight City".into(),
            artist: "M83".into(),
            album: "Hurry Up, We're Dreaming".into(),
            format: "FLAC".into(),
            seconds: 243.,
            rate: 96_000,
            bits: 24,
            kbps: 3024,
            cover: Some("https://i.scdn.co/image/cover.jpg".into()),
            ..Default::default()
        };
        let db = Library::default();
        let now = Now::new_with_links(
            &t,
            &db,
            12.,
            Some("https://music.youtube.com/watch?v=testVid01".into()),
        );
        assert_eq!(now.watch_url, "https://music.youtube.com/watch?v=testVid01");
        assert_eq!(
            now.cover_url.as_deref(),
            Some("https://i.scdn.co/image/cover.jpg")
        );
        let pkt = discord_gateway_presence_json(Some(&now), "dnd", DEFAULT_DISCORD_APP_ID);
        assert_eq!(Sharing::default().id, "1582281872787116188");
        assert_eq!(now.activity_name, "Sonus");
        assert_eq!(pkt["d"]["activities"][0]["status_display_type"], 0);
        assert_eq!(pkt["d"]["activities"][0]["name"], "Sonus");
        assert_eq!(pkt["d"]["activities"][0]["application_id"], "1582281872787116188");
        assert_eq!(pkt["d"]["activities"][0]["metadata"]["button_urls"][1],"https://github.com/justcodeyourself-ui/Sonus-");
        assert_eq!(now.button2.as_ref().unwrap().0,"Sonus on GitHub");
        assert_eq!(pkt["op"], 3);
        assert_eq!(pkt["d"]["status"], "dnd");
        assert_eq!(pkt["d"]["activities"][0]["details"], "Midnight City");
        assert_eq!(
            pkt["d"]["activities"][0]["assets"]["large_image"],
            "https://i.scdn.co/image/cover.jpg"
        );
        assert_eq!(
            pkt["d"]["activities"][0]["metadata"]["button_urls"][0],
            "https://music.youtube.com/watch?v=testVid01"
        );
        let cleared = discord_gateway_presence_json(None, "online", DEFAULT_DISCORD_APP_ID);
        assert_eq!(cleared["d"]["activities"], json!([]));
    }

    #[test]
    fn semver_comparison_and_release_url_validation() {
        assert_eq!(parse_semver("v0.5.0"), Some((0, 5, 0)));
        assert_eq!(parse_semver("0.5.1-preview"), Some((0, 5, 1)));
        assert!(is_newer_version("v0.5.1", "0.5.0"));
        assert!(is_newer_version("1.0.0", "0.5.0"));
        assert!(!is_newer_version("v0.5.0", "0.5.0"));
        assert!(!is_newer_version("v0.4.9", "0.5.0"));
        assert!(valid_release_url(
            "https://github.com/justcodeyourself-ui/Sonus-/releases/tag/v0.5.0"
        ));
        assert!(!valid_release_url("https://example.com/malicious.exe"));
    }
}

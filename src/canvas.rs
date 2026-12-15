use anyhow::{Context, Result, ensure};
use eframe::egui::ColorImage;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const TIDAL_TOKEN: &str = "vNVdglQOjFJJGG2U";
const COMMUNITY_URL: &str = "https://vivimusicanvas.mkmdevilmi.workers.dev/canvas.json";
const SPOTIFY_CANVAS_HASH: &str =
    "575138ab27cd5c1b3e54da54d0a7cc8d85485402de26340c2145f0f6bb5e7a9f";
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

#[derive(Clone, Debug)]
pub struct CanvasLookup {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub spotify_track_id: Option<String>,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct CanvasConfig {
    pub enabled: bool,
    pub prioritize_spotify: bool,
    pub disable_spotify: bool,
    pub sp_dc: String,
    pub spotify_oauth_token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasHit {
    pub video_url: String,
    pub provider: String,
    pub album_name: Option<String>,
    pub artist_name: Option<String>,
}

#[derive(Clone)]
pub struct AnimatedCanvas {
    pub provider: String,
    pub frames: Vec<ColorImage>,
    pub fps: f32,
}

#[derive(Clone, Debug)]
struct CommunityItem {
    song: String,
    artist: String,
    album: String,
    url: String,
}

static COMMUNITY_CACHE: OnceLock<Mutex<Option<(Instant, Vec<CommunityItem>)>>> = OnceLock::new();
static APPLE_TOKEN_CACHE: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
static SPOTIFY_WEB_TOKEN_CACHE: OnceLock<Mutex<Option<(Instant, String, String)>>> = OnceLock::new();
static CANVAS_MISS_CACHE: OnceLock<Mutex<HashMap<String, Option<CanvasHit>>>> = OnceLock::new();

fn http_client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(16))
        .build()?)
}

pub fn clean_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth_paren = 0usize;
    let mut depth_brack = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '[' => depth_brack += 1,
            ']' => depth_brack = depth_brack.saturating_sub(1),
            _ if depth_paren == 0 && depth_brack == 0 => out.push(ch),
            _ => {}
        }
    }
    let before_dash = out.split(" - ").next().unwrap_or(&out);
    before_dash
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn norm_text(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn matches_metadata(
    q_title: &str,
    q_artist: &str,
    c_title: &str,
    c_artist: &str,
) -> bool {
    let qt = clean_title(q_title);
    let ct = clean_title(c_title);
    if qt.is_empty() || ct.is_empty() {
        return false;
    }
    let title_ok = qt == ct
        || ct.contains(&qt)
        || qt.contains(&ct)
        || {
            let qw: Vec<_> = qt.split_whitespace().collect();
            let cw: Vec<_> = ct.split_whitespace().collect();
            let hit = qw.iter().filter(|w| cw.contains(w)).count();
            hit > 0 && (hit * 100 / qw.len().max(1)) >= 75
        };
    if !title_ok {
        return false;
    }
    let qa = norm_text(q_artist);
    let ca = norm_text(c_artist);
    if qa.is_empty() {
        return true;
    }
    if ca.is_empty() {
        return false;
    }
    ca == qa
        || ca.contains(&qa)
        || qa.contains(&ca)
        || qa
            .split_whitespace()
            .filter(|w| w.len() > 2)
            .any(|w| ca.split_whitespace().any(|cw| cw == w))
}

fn tidal_uuid_to_url(uuid: &str) -> Option<String> {
    let clean = uuid.trim();
    if clean.len() < 12 || !clean.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let parts: Vec<_> = clean.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    Some(format!(
        "https://resources.tidal.com/videos/{}/1280x1280.mp4",
        parts.join("/")
    ))
}

pub fn parse_tidal_response(root: &Value, title: &str, artist: &str) -> Option<CanvasHit> {
    if let Some(items) = root["tracks"]["items"].as_array() {
        for item in items {
            let ct = item["title"].as_str().unwrap_or_default();
            let ca = item["artist"]["name"]
                .as_str()
                .or_else(|| {
                    item["artists"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|x| x["name"].as_str())
                })
                .unwrap_or_default();
            if !matches_metadata(title, artist, ct, ca) {
                continue;
            }
            if let Some(vc) = item["album"]["videoCover"].as_str()
                && let Some(url) = tidal_uuid_to_url(vc)
            {
                return Some(CanvasHit {
                    video_url: url,
                    provider: "Tidal".into(),
                    album_name: item["album"]["title"].as_str().map(str::to_string),
                    artist_name: (!ca.is_empty()).then(|| ca.to_string()),
                });
            }
        }
    }
    if let Some(items) = root["albums"]["items"].as_array() {
        for item in items {
            let ct = item["title"].as_str().unwrap_or_default();
            let ca = item["artist"]["name"].as_str().unwrap_or_default();
            if !matches_metadata(title, artist, ct, ca) {
                continue;
            }
            if let Some(vc) = item["videoCover"].as_str()
                && let Some(url) = tidal_uuid_to_url(vc)
            {
                return Some(CanvasHit {
                    video_url: url,
                    provider: "Tidal".into(),
                    album_name: Some(ct.to_string()),
                    artist_name: (!ca.is_empty()).then(|| ca.to_string()),
                });
            }
        }
    }
    None
}

fn fetch_tidal(client: &Client, q: &CanvasLookup) -> Option<CanvasHit> {
    let query = if q.artist.is_empty() {
        q.title.clone()
    } else {
        format!("{} {}", q.title, q.artist)
    };
    let enc = utf8_percent_encode(&query, NON_ALPHANUMERIC).to_string();
    let url = format!(
        "https://api.tidal.com/v1/search?query={enc}&limit=15&countryCode=US&types=TRACKS,ALBUMS"
    );
    let root: Value = client
        .get(&url)
        .header("X-Tidal-Token", TIDAL_TOKEN)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    parse_tidal_response(&root, &q.title, &q.artist)
}

pub fn parse_community_catalog(root: &Value) -> Vec<CommunityItem> {
    let Some(arr) = root["items"].as_array() else {
        return vec![];
    };
    arr.iter()
        .filter_map(|v| {
            let song = v["song"].as_str()?.trim().to_string();
            let artist = v["artist"].as_str().unwrap_or_default().trim().to_string();
            let album = v["album"].as_str().unwrap_or_default().trim().to_string();
            let url = v["url"].as_str()?.trim().to_string();
            url.starts_with("https://").then_some(CommunityItem {
                song,
                artist,
                album,
                url,
            })
        })
        .collect()
}

fn match_community(items: &[CommunityItem], q: &CanvasLookup) -> Option<CanvasHit> {
    let found = items.iter().find(|it| {
        matches_metadata(&q.title, &q.artist, &it.song, &it.artist)
            || (!q.album.is_empty()
                && !it.album.is_empty()
                && clean_title(&q.album) == clean_title(&it.album)
                && matches_metadata(&q.album, &q.artist, &it.album, &it.artist))
    })?;
    Some(CanvasHit {
        video_url: found.url.clone(),
        provider: "Community".into(),
        album_name: (!found.album.is_empty()).then(|| found.album.clone()),
        artist_name: (!found.artist.is_empty()).then(|| found.artist.clone()),
    })
}

fn fetch_community(client: &Client, q: &CanvasLookup) -> Option<CanvasHit> {
    let cell = COMMUNITY_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cell.lock().unwrap();
        if let Some((ts, items)) = &*guard
            && ts.elapsed() < Duration::from_secs(30 * 60)
        {
            return match_community(items, q);
        }
    }
    let root: Value = client
        .get(COMMUNITY_URL)
        .header(reqwest::header::USER_AGENT, BROWSER_UA)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    let items = parse_community_catalog(&root);
    let hit = match_community(&items, q);
    *cell.lock().unwrap() = Some((Instant::now(), items));
    hit
}

fn apple_bearer_token(client: &Client) -> Option<String> {
    let cell = APPLE_TOKEN_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cell.lock().unwrap();
        if let Some((ts, tok)) = &*guard
            && ts.elapsed() < Duration::from_secs(6 * 3600)
        {
            return Some(tok.clone());
        }
    }
    let html = client
        .get("https://music.apple.com/us/browse")
        .header(reqwest::header::USER_AGENT, BROWSER_UA)
        .send()
        .ok()?
        .text()
        .ok()?;
    for seg in html.split("/assets/index").skip(1).take(6) {
        let Some(end) = seg.find(".js") else {
            continue;
        };
        let js_url = format!("https://music.apple.com/assets/index{}.js", &seg[..end]);
        let Ok(js) = client.get(&js_url).send().and_then(|r| r.text()) else {
            continue;
        };
        if let Some(pos) = js.find("eyJhbGciOiJFUzI1Ni") {
            let tok: String = js[pos..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                .collect();
            if tok.len() > 40 {
                *cell.lock().unwrap() = Some((Instant::now(), tok.clone()));
                return Some(tok);
            }
        }
    }
    None
}

fn find_motion_url(val: &Value) -> Option<String> {
    let ev = &val["attributes"]["editorialVideo"];
    for key in [
        "motionSquareVideo1x1",
        "motionDetailSquare",
        "motionDetailTall",
    ] {
        if let Some(u) = ev[key]["video"].as_str()
            && u.starts_with("https://")
        {
            return Some(u.to_string());
        }
    }
    None
}

fn fetch_apple_music(client: &Client, q: &CanvasLookup) -> Option<CanvasHit> {
    let tok = apple_bearer_token(client)?;
    let query = if q.artist.is_empty() {
        q.title.clone()
    } else {
        format!("{} {}", q.title, q.artist)
    };
    let enc = utf8_percent_encode(&query, NON_ALPHANUMERIC).to_string();
    let url = format!(
        "https://amp-api.music.apple.com/v1/catalog/us/search?term={enc}&types=songs,albums&limit=10&extend=editorialVideo"
    );
    let root: Value = client
        .get(&url)
        .bearer_auth(&tok)
        .header("Origin", "https://music.apple.com")
        .header("Referer", "https://music.apple.com/")
        .header(reqwest::header::USER_AGENT, BROWSER_UA)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    for bucket in ["songs", "albums"] {
        if let Some(arr) = root["results"][bucket]["data"].as_array() {
            for item in arr {
                let ct = item["attributes"]["name"].as_str().unwrap_or_default();
                let ca = item["attributes"]["artistName"].as_str().unwrap_or_default();
                if !matches_metadata(&q.title, &q.artist, ct, ca) {
                    continue;
                }
                if let Some(video_url) = find_motion_url(item) {
                    return Some(CanvasHit {
                        video_url,
                        provider: "Apple Music".into(),
                        album_name: Some(
                            item["attributes"]["albumName"]
                                .as_str()
                                .unwrap_or(ct)
                                .to_string(),
                        ),
                        artist_name: (!ca.is_empty()).then(|| ca.to_string()),
                    });
                }
            }
        }
    }
    None
}

fn spotify_web_token(client: &Client, sp_dc: &str) -> Option<String> {
    let sp_dc = sp_dc.trim();
    if sp_dc.is_empty() {
        return None;
    }
    let cell = SPOTIFY_WEB_TOKEN_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cell.lock().unwrap();
        if let Some((ts, cached_dc, tok)) = &*guard
            && cached_dc == sp_dc
            && ts.elapsed() < Duration::from_secs(45 * 60)
        {
            return Some(tok.clone());
        }
    }
    let val: Value = client
        .get("https://open.spotify.com/get_access_token?reason=transport&productType=web_player")
        .header("Cookie", format!("sp_dc={sp_dc}"))
        .header(reqwest::header::USER_AGENT, BROWSER_UA)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    let tok = val["accessToken"].as_str()?.to_string();
    *cell.lock().unwrap() = Some((Instant::now(), sp_dc.to_string(), tok.clone()));
    Some(tok)
}

pub fn parse_spotify_canvas_response(root: &Value) -> Option<CanvasHit> {
    let url = root["data"]["trackUnion"]["canvas"]["url"]
        .as_str()
        .filter(|u| u.starts_with("https://"))?
        .to_string();
    Some(CanvasHit {
        video_url: url,
        provider: "Spotify Canvas".into(),
        album_name: None,
        artist_name: None,
    })
}

fn fetch_spotify_canvas(
    client: &Client,
    q: &CanvasLookup,
    cfg: &CanvasConfig,
) -> Option<CanvasHit> {
    let token = spotify_web_token(client, &cfg.sp_dc)
        .or_else(|| cfg.spotify_oauth_token.clone())?;
    let mut track_id = q.spotify_track_id.clone();
    if track_id.is_none() {
        let query = if q.artist.is_empty() {
            q.title.clone()
        } else {
            format!("{} {}", q.title, q.artist)
        };
        let mut search_u = url::Url::parse("https://api.spotify.com/v1/search").ok()?;
        search_u
            .query_pairs_mut()
            .append_pair("q", &query)
            .append_pair("type", "track")
            .append_pair("limit", "5");
        let sr: Value = client
            .get(search_u)
            .bearer_auth(&token)
            .send()
            .ok()?
            .json()
            .ok()?;
        if let Some(items) = sr["tracks"]["items"].as_array() {
            for item in items {
                let ct = item["name"].as_str().unwrap_or_default();
                let ca = item["artists"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|x| x["name"].as_str())
                    .unwrap_or_default();
                if matches_metadata(&q.title, &q.artist, ct, ca) {
                    track_id = item["id"].as_str().map(str::to_string);
                    break;
                }
            }
        }
    }
    let tid = track_id?;
    let body = json!({
        "variables": { "trackUri": format!("spotify:track:{tid}") },
        "operationName": "canvas",
        "extensions": {
            "persistedQuery": {
                "version": 1,
                "sha256Hash": SPOTIFY_CANVAS_HASH
            }
        }
    });
    let resp: Value = client
        .post("https://api-partner.spotify.com/pathfinder/v2/query")
        .bearer_auth(&token)
        .header("app-platform", "WebPlayer")
        .header(reqwest::header::USER_AGENT, BROWSER_UA)
        .json(&body)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    parse_spotify_canvas_response(&resp)
}

pub fn lookup_canvas(q: &CanvasLookup, cfg: &CanvasConfig) -> Option<CanvasHit> {
    if !cfg.enabled || q.title.trim().is_empty() {
        return None;
    }
    let cache = CANVAS_MISS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cache_key = format!(
        "{}|{}|{}|{}",
        clean_title(&q.title),
        norm_text(&q.artist),
        cfg.prioritize_spotify,
        cfg.disable_spotify
    );
    if let Some(cached) = cache.lock().unwrap().get(&cache_key) {
        return cached.clone();
    }
    let client = http_client().ok()?;
    let hit = if cfg.prioritize_spotify && !cfg.disable_spotify {
        fetch_spotify_canvas(&client, q, cfg)
            .or_else(|| fetch_apple_music(&client, q))
            .or_else(|| fetch_tidal(&client, q))
            .or_else(|| fetch_community(&client, q))
    } else {
        fetch_apple_music(&client, q)
            .or_else(|| fetch_tidal(&client, q))
            .or_else(|| fetch_community(&client, q))
            .or_else(|| {
                (!cfg.disable_spotify)
                    .then(|| fetch_spotify_canvas(&client, q, cfg))
                    .flatten()
            })
    };
    let mut guard = cache.lock().unwrap();
    if guard.len() >= 128 {
        guard.clear();
    }
    guard.insert(cache_key, hit.clone());
    hit
}

fn resolve_hls_or_mp4(client: &Client, url: &str) -> Result<(String, Option<tempfile::NamedTempFile>)> {
    let lower = url.to_ascii_lowercase();
    if lower.contains(".m3u8") {
        // Check if playlist points directly to a nested media playlist or fMP4 segment URL;
        // Windows Media Foundation also accepts HTTPS HLS URLs directly.
        return Ok((url.to_string(), None));
    }
    let resp = client
        .get(url)
        .header(reqwest::header::USER_AGENT, BROWSER_UA)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ct.contains("mpegurl") {
        return Ok((url.to_string(), None));
    }
    let mut tmp = tempfile::Builder::new().suffix(".mp4").tempfile()?;
    let bytes = resp.bytes()?;
    ensure!(bytes.len() <= 24 * 1024 * 1024, "Canvas video too large");
    tmp.write_all(&bytes)?;
    tmp.flush()?;
    let path_str = tmp.path().to_string_lossy().into_owned();
    Ok((path_str, Some(tmp)))
}

#[cfg(windows)]mod foundation{ use super::*;
pub(super) struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

pub(super) struct MfGuard;
impl Drop for MfGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Media::MediaFoundation::MFShutdown();
        }
    }
}

}
#[cfg(windows)]use decoding::decode_video_frames;
pub fn fetch_and_decode_canvas(q: &CanvasLookup, cfg: &CanvasConfig) -> Result<Option<AnimatedCanvas>> {
    let Some(hit) = lookup_canvas(q, cfg) else {
        return Ok(None);
    };
    let client = http_client()?;
    let (source_target, _tmp_guard) = resolve_hls_or_mp4(&client, &hit.video_url)?;
    let frames = decode_video_frames(&source_target, 72, 260)?;
    if frames.is_empty() {
        return Ok(None);
    }
    Ok(Some(AnimatedCanvas {
        provider: hit.provider,
        frames,
        fps: 15.0,
    }))
}

#[cfg(windows)]mod decoding{use super::*;use super::foundation::*;
pub fn decode_video_frames(
    source_url_or_path: &str,
    max_frames: usize,
    max_dim: usize,
) -> Result<Vec<ColorImage>> {
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::*;
    use windows::core::HSTRING;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _com = ComGuard;
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
        let _mf = MfGuard;

        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.context("Missing MF attributes")?;
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;

        let url_h = HSTRING::from(source_url_or_path);
        let reader: IMFSourceReader = MFCreateSourceReaderFromURL(&url_h, &attrs)?;
        let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

        let out_type: IMFMediaType = MFCreateMediaType()?;
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(stream_idx, None, &out_type)?;

        let current_type: IMFMediaType = reader.GetCurrentMediaType(stream_idx)?;
        let frame_size = current_type.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let src_w = ((frame_size >> 32) & 0xFFFF_FFFF) as usize;
        let src_h = (frame_size & 0xFFFF_FFFF) as usize;
        ensure!(src_w > 0 && src_h > 0, "Invalid video frame dimensions");

        let scale = (max_dim as f32 / src_w.max(src_h) as f32).min(1.0);
        let dst_w = ((src_w as f32 * scale).round() as usize).max(16);
        let dst_h = ((src_h as f32 * scale).round() as usize).max(16);

        let mut frames = Vec::new();
        let mut last_kept_ts: i64 = -1;
        // Sample at ~15 fps (666_667 * 100ns units) so we capture ~5s inside <= 72 frames
        let step_hns: i64 = 666_667;

        for _ in 0..400 {
            if frames.len() >= max_frames {
                break;
            }
            let mut flags = 0u32;
            let mut ts = 0i64;
            let mut sample: Option<IMFSample> = None;
            reader.ReadSample(
                stream_idx,
                0,
                None,
                Some(&mut flags),
                Some(&mut ts),
                Some(&mut sample),
            )?;
            if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                break;
            }
            let Some(sample) = sample else {
                continue;
            };
            if last_kept_ts >= 0 && ts - last_kept_ts < step_hns {
                continue;
            }
            last_kept_ts = ts;

            let buf: IMFMediaBuffer = sample.ConvertToContiguousBuffer()?;
            let mut ptr = std::ptr::null_mut();
            let mut cur_len = 0u32;
            buf.Lock(&mut ptr, None, Some(&mut cur_len))?;
            let byte_slice = std::slice::from_raw_parts(ptr, cur_len as usize);
            let stride = (cur_len as usize / src_h).max(src_w * 4);
            let mut rgba = vec![255u8; dst_w * dst_h * 4];
            for dy in 0..dst_h {
                let sy = (dy * src_h) / dst_h;
                let row_off = sy * stride;
                if row_off + src_w * 4 > byte_slice.len() {
                    break;
                }
                for dx in 0..dst_w {
                    let sx = (dx * src_w) / dst_w;
                    let si = row_off + sx * 4;
                    let di = (dy * dst_w + dx) * 4;
                    // MFVideoFormat_RGB32 memory layout is BGRX
                    rgba[di] = byte_slice[si + 2];
                    rgba[di + 1] = byte_slice[si + 1];
                    rgba[di + 2] = byte_slice[si];
                    rgba[di + 3] = 255;
                }
            }
            let _ = buf.Unlock();
            frames.push(ColorImage::from_rgba_unmultiplied([dst_w, dst_h], &rgba));
        }
        Ok(frames)
    }
}

}
#[cfg(unix)]fn decode_video_frames(_: &str,_:usize,_:usize)->Result<Vec<ColorImage>>{anyhow::bail!("Video artwork requires Windows Media Foundation")} 
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_title_and_metadata_matching() {
        assert_eq!(clean_title("Midnight City (feat. M83) - Remastered 2022"), "midnight city");
        assert!(matches_metadata(
            "Midnight City (Radio Edit)",
            "M83",
            "Midnight City",
            "M83, Guest"
        ));
        assert!(!matches_metadata("Midnight City", "M83", "Other Song", "M83"));
    }

    #[test]
    fn parses_tidal_community_and_spotify_canvas_payloads() {
        let tidal = json!({
            "tracks": {
                "items": [{
                    "title": "Sunset BLVD",
                    "artist": { "name": "Test Band" },
                    "album": {
                        "title": "Neon Night",
                        "videoCover": "12345678-1234-1234-1234-1234567890ab"
                    }
                }]
            }
        });
        let hit = parse_tidal_response(&tidal, "Sunset BLVD", "Test Band").unwrap();
        assert_eq!(
            hit.video_url,
            "https://resources.tidal.com/videos/12345678/1234/1234/1234/1234567890ab/1280x1280.mp4"
        );
        assert_eq!(hit.provider, "Tidal");

        let community = json!({
            "items": [{
                "song": "Sunset BLVD",
                "artist": "Test Band",
                "album": "Neon Night",
                "url": "https://cdn.example.com/motion.mp4"
            }]
        });
        let c_items = parse_community_catalog(&community);
        assert_eq!(c_items.len(), 1);
        let q = CanvasLookup {
            key: "k".into(),
            title: "Sunset BLVD".into(),
            artist: "Test Band".into(),
            album: "Neon Night".into(),
            spotify_track_id: None,
            duration_ms: 0,
        };
        assert_eq!(
            match_community(&c_items, &q).unwrap().video_url,
            "https://cdn.example.com/motion.mp4"
        );

        let sp = json!({
            "data": { "trackUnion": { "canvas": { "url": "https://canvaz.scdn.co/upload/x.mp4" } } }
        });
        assert_eq!(
            parse_spotify_canvas_response(&sp).unwrap().provider,
            "Spotify Canvas"
        );
    }
}

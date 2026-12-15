use crate::innertube::{self, InnertubeSession, SearchFilter, YtTrack};
use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde_json::Value;
use std::time::Duration;
use url::Url;

const EMBED_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyTrack {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artists: Vec<String>,
    pub album: String,
    pub duration_ms: u64,
    pub artwork_url: Option<String>,
    pub spotify_uri: String,
    pub external_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyPlaylist {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub total: usize,
    pub artwork_url: Option<String>,
    pub external_url: String,
    pub is_liked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyArtist {
    pub id: String,
    pub name: String,
    pub artwork_url: Option<String>,
    pub external_url: String,
    pub genres: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyAlbum {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub year: String,
    pub artwork_url: Option<String>,
    pub external_url: String,
}

#[derive(Clone, Debug, Default)]
pub struct SpotifyLibraryView {
    pub user_name: String,
    pub playlists: Vec<SpotifyPlaylist>,
    pub liked_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SpotifySearchResult {
    pub tracks: Vec<SpotifyTrack>,
    pub artists: Vec<SpotifyArtist>,
    pub albums: Vec<SpotifyAlbum>,
    pub playlists: Vec<SpotifyPlaylist>,
}

fn spotify_client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()?)
}

pub fn valid_spotify_id(id: &str) -> bool {
    id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())
        || (!id.is_empty()
            && id.len() <= 64
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
}

pub fn extract_playlist_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("spotify:playlist:") {
        let id = rest.split([':', '?', '&', '#']).next()?.trim();
        return valid_spotify_id(id).then(|| id.to_string());
    }
    if trimmed.len() == 22 && trimmed.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Some(trimmed.to_string());
    }
    let parsed = Url::parse(trimmed).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "open.spotify.com" && !host.ends_with(".spotify.com") {
        return None;
    }
    let segs: Vec<_> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
    for pair in segs.windows(2) {
        if pair[0] == "playlist" && valid_spotify_id(pair[1]) {
            return Some(pair[1].to_string());
        }
    }
    None
}

fn best_image(images: Option<&Vec<Value>>) -> Option<String> {
    images?
        .iter()
        .max_by_key(|im| im["width"].as_u64().unwrap_or(0))
        .and_then(|im| im["url"].as_str())
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
}

fn parse_track_value(item: &Value) -> Option<SpotifyTrack> {
    let raw = item.get("track").unwrap_or(item);
    let id = raw["id"].as_str().filter(|s| !s.is_empty())?.to_string();
    let name = raw["name"].as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let artists: Vec<String> = raw["artists"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["name"].as_str().map(str::trim))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let artist = if artists.is_empty() {
        raw["subtitle"].as_str().unwrap_or_default().to_string()
    } else {
        artists.join(", ")
    };
    let album = raw["album"]["name"].as_str().unwrap_or_default().to_string();
    let artwork_url = best_image(raw["album"]["images"].as_array());
    let duration_ms = raw["duration_ms"]
        .as_u64()
        .or_else(|| raw["duration"].as_u64())
        .unwrap_or(0);
    let spotify_uri = raw["uri"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| format!("spotify:track:{id}"));
    let external_url = raw["external_urls"]["spotify"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://open.spotify.com/track/{id}"));
    Some(SpotifyTrack {
        id,
        name,
        artist,
        artists,
        album,
        duration_ms,
        artwork_url,
        spotify_uri,
        external_url,
    })
}

fn parse_playlist_value(v: &Value) -> Option<SpotifyPlaylist> {
    let id = v["id"].as_str().filter(|s| !s.is_empty())?.to_string();
    let name = v["name"].as_str()?.trim().to_string();
    let owner = v["owner"]["display_name"]
        .as_str()
        .or_else(|| v["owner"]["id"].as_str())
        .unwrap_or("Spotify")
        .to_string();
    let description = v["description"].as_str().unwrap_or_default().to_string();
    let total = v["tracks"]["total"].as_u64().unwrap_or(0) as usize;
    let artwork_url = best_image(v["images"].as_array());
    let external_url = v["external_urls"]["spotify"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://open.spotify.com/playlist/{id}"));
    Some(SpotifyPlaylist {
        id,
        name,
        owner,
        description,
        total,
        artwork_url,
        external_url,
        is_liked: false,
    })
}

pub fn parse_embed_html(html: &str, playlist_id: &str) -> Result<(SpotifyPlaylist, Vec<SpotifyTrack>, Option<String>)> {
    let marker = "<script id=\"__NEXT_DATA__\"";
    let pos = html
        .find(marker)
        .context("Could not find embedded Spotify playlist data")?;
    let after_open = html[pos..]
        .find('>')
        .map(|i| pos + i + 1)
        .context("Malformed embed script tag")?;
    let end = html[after_open..]
        .find("</script>")
        .map(|i| after_open + i)
        .context("Unterminated embed JSON script")?;
    let root: Value = serde_json::from_str(&html[after_open..end])?;

    let anon_token = root["props"]["pageProps"]["state"]["settings"]["session"]["accessToken"]
        .as_str()
        .map(str::to_string);
    let entity = &root["props"]["pageProps"]["state"]["data"]["entity"];
    let title = entity["name"]
        .as_str()
        .or_else(|| entity["title"].as_str())
        .unwrap_or("Spotify Playlist")
        .to_string();
    let owner = entity["subtitle"]
        .as_str()
        .or_else(|| entity["ownerV2"]["data"]["name"].as_str())
        .unwrap_or("Spotify")
        .to_string();
    let cover = entity["visualIdentity"]["image"]
        .as_array()
        .and_then(|arr| arr.last())
        .and_then(|im| im["url"].as_str())
        .or_else(|| {
            entity["coverArt"]["sources"]
                .as_array()
                .and_then(|arr| arr.last())
                .and_then(|im| im["url"].as_str())
        })
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string);

    let mut tracks = Vec::new();
    if let Some(list) = entity["trackList"].as_array() {
        for item in list {
            let name = item["title"].as_str().unwrap_or_default().trim().to_string();
            if name.is_empty() {
                continue;
            }
            let artist = item["subtitle"]
                .as_str()
                .unwrap_or_default()
                .replace('\u{00a0}', " ");
            let artists: Vec<String> = artist
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let uri = item["uri"].as_str().unwrap_or_default().to_string();
            let id = uri
                .rsplit(':')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or_default()
                .to_string();
            let duration_ms = item["duration"].as_u64().unwrap_or(0);
            tracks.push(SpotifyTrack {
                external_url: if id.is_empty() {
                    format!("https://open.spotify.com/playlist/{playlist_id}")
                } else {
                    format!("https://open.spotify.com/track/{id}")
                },
                id,
                name,
                artist,
                artists,
                album: String::new(),
                duration_ms,
                artwork_url: None,
                spotify_uri: uri,
            });
        }
    } else if let Some(items) = entity["tracks"]["items"].as_array() {
        for item in items {
            if let Some(t) = parse_track_value(item) {
                tracks.push(t);
            }
        }
    }

    let total = entity["tracks"]["total"]
        .as_u64()
        .map(|n| n as usize)
        .unwrap_or(tracks.len());
    let meta = SpotifyPlaylist {
        id: playlist_id.to_string(),
        name: title,
        owner,
        description: String::new(),
        total: total.max(tracks.len()),
        artwork_url: cover,
        external_url: format!("https://open.spotify.com/playlist/{playlist_id}"),
        is_liked: false,
    };
    Ok((meta, tracks, anon_token))
}

pub fn fetch_public_playlist_cover_urls(playlist_id: &str) -> Result<Vec<String>> {
    ensure!(valid_spotify_id(playlist_id), "Invalid Spotify playlist identifier");
    let client = spotify_client()?;
    let url = format!("https://open.spotify.com/embed/playlist/{playlist_id}");
    let html = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, EMBED_USER_AGENT)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .text()?;
    let (meta, tracks, _) = parse_embed_html(&html, playlist_id)?;
    let mut urls = Vec::new();
    if let Some(u) = meta.artwork_url.filter(|s| !s.is_empty()) {
        urls.push(u);
    }
    for t in tracks {
        if let Some(u) = t.artwork_url.filter(|s| !s.is_empty())
            && !urls.contains(&u)
        {
            urls.push(u);
            if urls.len() >= 2 {
                break;
            }
        }
    }
    Ok(urls)
}

pub fn fetch_public_playlist_embed(playlist_id: &str) -> Result<(SpotifyPlaylist, Vec<SpotifyTrack>)> {
    ensure!(valid_spotify_id(playlist_id), "Invalid Spotify playlist identifier");
    let client = spotify_client()?;
    let url = format!("https://open.spotify.com/embed/playlist/{playlist_id}");
    let html = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, EMBED_USER_AGENT)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .text()?;

    let (mut meta, mut tracks, anon_token) = parse_embed_html(&html, playlist_id)?;
    if let Some(tok) = anon_token
        && tracks.len() < meta.total
        && tracks.len() == 100
    {
        let mut offset = tracks.len();
        while offset < 1000 {
            let page_url = format!(
                "https://api.spotify.com/v1/playlists/{playlist_id}/tracks?limit=100&offset={offset}"
            );
            let Ok(resp) = client.get(&page_url).bearer_auth(&tok).send() else {
                break;
            };
            if !resp.status().is_success() {
                break;
            }
            let Ok(val) = resp.json::<Value>() else {
                break;
            };
            let Some(items) = val["items"].as_array() else {
                break;
            };
            if items.is_empty() {
                break;
            }
            let added = items.len();
            for item in items {
                if let Some(t) = parse_track_value(item) {
                    tracks.push(t);
                }
            }
            if val["next"].is_null() {
                break;
            }
            offset += added;
        }
    }
    if tracks.is_empty() {
        bail!("Spotify playlist appears empty or private");
    }
    meta.total = meta.total.max(tracks.len());
    Ok((meta, tracks))
}

pub fn fetch_library_overview(token: &str) -> Result<SpotifyLibraryView> {
    let client = spotify_client()?;
    let me: Value = client
        .get("https://api.spotify.com/v1/me")
        .bearer_auth(token)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .json()?;
    let user_name = me["display_name"]
        .as_str()
        .or_else(|| me["id"].as_str())
        .unwrap_or("Spotify account")
        .to_string();

    let mut playlists = Vec::new();
    let liked_resp: Value = client
        .get("https://api.spotify.com/v1/me/tracks?limit=1")
        .bearer_auth(token)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .json()?;
    let liked_count = liked_resp["total"].as_u64().unwrap_or(0) as usize;
    playlists.push(SpotifyPlaylist {
        id: "liked".into(),
        name: "Liked Songs".into(),
        owner: user_name.clone(),
        description: "Your saved Spotify library".into(),
        total: liked_count,
        artwork_url: None,
        external_url: "https://open.spotify.com/collection/tracks".into(),
        is_liked: true,
    });

    let mut next_url = Some("https://api.spotify.com/v1/me/playlists?limit=50".to_string());
    for _ in 0..20 {
        let Some(url) = next_url.take() else {
            break;
        };
        let data: Value = client
            .get(&url)
            .bearer_auth(token)
            .send()?
            .error_for_status()
            .map_err(|e| e.without_url())?
            .json()?;
        if let Some(items) = data["items"].as_array() {
            for item in items {
                if let Some(pl) = parse_playlist_value(item) {
                    playlists.push(pl);
                }
            }
        }
        next_url = data["next"].as_str().map(str::to_string);
    }

    Ok(SpotifyLibraryView {
        user_name,
        playlists,
        liked_count,
    })
}

pub fn fetch_playlist_tracks(token: &str, playlist_id: &str) -> Result<(SpotifyPlaylist, Vec<SpotifyTrack>)> {
    let client = spotify_client()?;
    if playlist_id == "liked" {
        let mut tracks = Vec::new();
        let mut total = 0usize;
        let mut next_url = Some("https://api.spotify.com/v1/me/tracks?limit=50".to_string());
        for _ in 0..20 {
            let Some(url) = next_url.take() else {
                break;
            };
            let data: Value = client
                .get(&url)
                .bearer_auth(token)
                .send()?
                .error_for_status()
                .map_err(|e| e.without_url())?
                .json()?;
            total = data["total"].as_u64().unwrap_or(total as u64) as usize;
            if let Some(items) = data["items"].as_array() {
                for item in items {
                    if let Some(t) = parse_track_value(item) {
                        tracks.push(t);
                    }
                }
            }
            next_url = data["next"].as_str().map(str::to_string);
        }
        let meta = SpotifyPlaylist {
            id: "liked".into(),
            name: "Liked Songs".into(),
            owner: "Your library".into(),
            description: String::new(),
            total: total.max(tracks.len()),
            artwork_url: tracks.first().and_then(|t| t.artwork_url.clone()),
            external_url: "https://open.spotify.com/collection/tracks".into(),
            is_liked: true,
        };
        return Ok((meta, tracks));
    }

    ensure!(valid_spotify_id(playlist_id), "Invalid Spotify playlist identifier");
    let info: Value = client
        .get(format!("https://api.spotify.com/v1/playlists/{playlist_id}"))
        .bearer_auth(token)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .json()?;
    let mut meta = parse_playlist_value(&info).context("Could not read Spotify playlist")?;
    let mut tracks = Vec::new();
    let mut page_val = info["tracks"].clone();
    for step in 0..20 {
        if let Some(items) = page_val["items"].as_array() {
            for item in items {
                if let Some(t) = parse_track_value(item) {
                    tracks.push(t);
                }
            }
        }
        let Some(next) = page_val["next"].as_str() else {
            break;
        };
        if step == 19 {
            break;
        }
        page_val = client
            .get(next)
            .bearer_auth(token)
            .send()?
            .error_for_status()
            .map_err(|e| e.without_url())?
            .json()?;
    }
    meta.total = meta.total.max(tracks.len());
    Ok((meta, tracks))
}

pub fn search_catalog(token: &str, query: &str) -> Result<SpotifySearchResult> {
    let trimmed = query.trim();
    ensure!(!trimmed.is_empty(), "Enter something to search Spotify");
    let client = spotify_client()?;
    let mut u = Url::parse("https://api.spotify.com/v1/search")?;
    u.query_pairs_mut()
        .append_pair("q", trimmed)
        .append_pair("type", "track,artist,album,playlist")
        .append_pair("limit", "12");
    let root: Value = client
        .get(u)
        .bearer_auth(token)
        .send()?
        .error_for_status()
        .map_err(|e| e.without_url())?
        .json()?;

    let tracks = root["tracks"]["items"]
        .as_array()
        .map(|arr| arr.iter().filter_map(parse_track_value).collect())
        .unwrap_or_default();
    let playlists = root["playlists"]["items"]
        .as_array()
        .map(|arr| arr.iter().filter_map(parse_playlist_value).collect())
        .unwrap_or_default();
    let artists = root["artists"]["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    let id = v["id"].as_str()?.to_string();
                    let name = v["name"].as_str()?.to_string();
                    let genres = v["genres"]
                        .as_array()
                        .map(|g| {
                            g.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    Some(SpotifyArtist {
                        external_url: v["external_urls"]["spotify"]
                            .as_str()
                            .unwrap_or(&format!("https://open.spotify.com/artist/{id}"))
                            .to_string(),
                        artwork_url: best_image(v["images"].as_array()),
                        id,
                        name,
                        genres,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let albums = root["albums"]["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    let id = v["id"].as_str()?.to_string();
                    let name = v["name"].as_str()?.to_string();
                    let artist = v["artists"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|x| x["name"].as_str())
                        .unwrap_or_default()
                        .to_string();
                    let year = v["release_date"]
                        .as_str()
                        .and_then(|d| d.split('-').next())
                        .unwrap_or_default()
                        .to_string();
                    Some(SpotifyAlbum {
                        external_url: v["external_urls"]["spotify"]
                            .as_str()
                            .unwrap_or(&format!("https://open.spotify.com/album/{id}"))
                            .to_string(),
                        artwork_url: best_image(v["images"].as_array()),
                        id,
                        name,
                        artist,
                        year,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(SpotifySearchResult {
        tracks,
        artists,
        albums,
        playlists,
    })
}

fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn match_score(target: &SpotifyTrack, candidate: &YtTrack) -> i32 {
    let t_title = norm(&target.name);
    let c_title = norm(&candidate.title);
    let mut score = 0i32;

    if !t_title.is_empty() && t_title == c_title {
        score += 65;
    } else if !t_title.is_empty() && (c_title.contains(&t_title) || t_title.contains(&c_title)) {
        score += 38;
    }

    let primary_artist = target
        .artists
        .first()
        .map(String::as_str)
        .unwrap_or(&target.artist);
    let t_artist = norm(primary_artist);
    let c_artist = norm(&candidate.artist);
    if !t_artist.is_empty() && !c_artist.is_empty() {
        if c_artist == t_artist || c_artist.contains(&t_artist) || t_artist.contains(&c_artist) {
            score += 40;
        } else {
            let shared = t_artist
                .split_whitespace()
                .filter(|w| w.len() > 2 && c_artist.split_whitespace().any(|cw| cw == *w))
                .count();
            score += (shared as i32 * 12).min(30);
        }
    }

    if !target.album.is_empty() && !candidate.album.is_empty() {
        let t_alb = norm(&target.album);
        let c_alb = norm(&candidate.album);
        if t_alb == c_alb || c_alb.contains(&t_alb) {
            score += 12;
        }
    }

    if target.duration_ms > 0 && candidate.duration_secs > 0.0 {
        let target_sec = (target.duration_ms / 1000) as i32;
        let diff = (target_sec - candidate.duration_secs.round() as i32).abs();
        if diff <= 3 {
            score += 25;
        } else if diff <= 8 {
            score += 15;
        } else if diff <= 20 {
            score += 5;
        } else if diff > 60 {
            score -= 20;
        }
    }
    score
}

pub fn match_to_youtube(session: &mut InnertubeSession, track: &SpotifyTrack) -> Result<YtTrack> {
    let artist_hint = track
        .artists
        .first()
        .map(String::as_str)
        .unwrap_or(&track.artist);
    let q = if artist_hint.is_empty() {
        track.name.clone()
    } else {
        format!("{} {}", track.name, artist_hint)
    };
    let page = session.search(&q, SearchFilter::Songs)?;
    let mut ranked = page.tracks;
    if ranked.is_empty() {
        let fallback = session.search(&q, SearchFilter::All)?;
        ranked = fallback.tracks;
    }
    let best = ranked
        .into_iter()
        .max_by_key(|cand| match_score(track, cand))
        .context("No matching YouTube Music stream found")?;
    let mut matched = best;
    if matched.thumbnail_url.is_empty()
        && let Some(art) = &track.artwork_url
    {
        matched.thumbnail_url = art.clone();
    }
    if matched.album.is_empty() && !track.album.is_empty() {
        matched.album = track.album.clone();
    }
    let _ = innertube::valid_id(&matched.video_id);
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_playlist_id_handles_urls_uris_and_ids() {
        assert_eq!(
            extract_playlist_id("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc")
                .as_deref(),
            Some("37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(
            extract_playlist_id("https://open.spotify.com/embed/playlist/37i9dQZF1DXcBWIGoYBM5M")
                .as_deref(),
            Some("37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(
            extract_playlist_id("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M").as_deref(),
            Some("37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(
            extract_playlist_id("37i9dQZF1DXcBWIGoYBM5M").as_deref(),
            Some("37i9dQZF1DXcBWIGoYBM5M")
        );
        assert!(extract_playlist_id("https://example.com/playlist/37i9dQZF1DXcBWIGoYBM5M").is_none());
    }

    #[test]
    fn parse_embed_extracts_playlist_and_tracks() {
        let html = r#"<!doctype html><html><body><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"settings":{"session":{"accessToken":"anon_tok_1"}},"data":{"entity":{"name":"Late Night Test","subtitle":"Curator","visualIdentity":{"image":[{"url":"https://i.scdn.co/image/cover.jpg"}]},"trackList":[{"title":"Midnight Drive","subtitle":"Signal Runner, Guest","uri":"spotify:track:4uLU6hMCjMI75M1A2tKUQC","duration":204000}]}}}}}}</script></body></html>"#;
        let (pl, tracks, tok) = parse_embed_html(html, "37i9dQZF1DXcBWIGoYBM5M").unwrap();
        assert_eq!(pl.name, "Late Night Test");
        assert_eq!(pl.owner, "Curator");
        assert_eq!(tok.as_deref(), Some("anon_tok_1"));
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "Midnight Drive");
        assert_eq!(tracks[0].artists, vec!["Signal Runner", "Guest"]);
        assert_eq!(tracks[0].duration_ms, 204000);
    }

    #[test]
    fn match_score_prefers_exact_artist_and_duration() {
        let sp = SpotifyTrack {
            id: "sp1".into(),
            name: "Midnight Drive".into(),
            artist: "Signal Runner".into(),
            artists: vec!["Signal Runner".into()],
            album: "City Lights".into(),
            duration_ms: 204_000,
            artwork_url: None,
            spotify_uri: "spotify:track:sp1".into(),
            external_url: "https://open.spotify.com/track/sp1".into(),
        };
        let exact = YtTrack {
            video_id: "vid1".into(),
            title: "Midnight Drive".into(),
            artist: "Signal Runner".into(),
            album: "City Lights".into(),
            duration_text: "3:24".into(),
            duration_secs: 204.0,
            ..Default::default()
        };
        let remix = YtTrack {
            video_id: "vid2".into(),
            title: "Midnight Drive (Slowed Cover)".into(),
            artist: "Unknown Cover".into(),
            duration_text: "5:40".into(),
            duration_secs: 340.0,
            ..Default::default()
        };
        assert!(match_score(&sp, &exact) > match_score(&sp, &remix) + 50);
    }
}

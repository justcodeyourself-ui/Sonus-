use anyhow::{Context, Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use rand::Rng;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

pub const INVITE_ORIGIN: &str = "https://bitchord.kushagrasingh.in";
pub const CODE_LENGTH: usize = 6;
const CLOCK_WINDOW: usize = 12;
const CLOCK_SAMPLE_TTL_MS: u64 = 120_000;
const ACTIVITY_LIMIT: usize = 100;
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartyConnection {
    #[default]
    Offline,
    Connecting,
    Live,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail_url: Option<String>,
    pub duration_ms: Option<u64>,
    pub from_autoplay: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyMember {
    pub member_id: String,
    pub user_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_host: bool,
    pub connected: bool,
    pub joined_at_ms: u64,
    pub last_seen_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyPlayback {
    pub seq: u64,
    pub track: Option<PartyTrack>,
    pub queue_seq: u64,
    pub queue_length: usize,
    pub queue_index: i32,
    pub is_playing: bool,
    pub position_ms: u64,
    pub anchor_ms: u64,
    pub effective_position_ms: u64,
    pub updated_by: Option<String>,
    pub started_by: Option<String>,
    pub started_by_name: Option<String>,
    pub autoplay_enabled: bool,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyQueue {
    pub seq: u64,
    pub index: i32,
    pub items: Vec<PartyTrack>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartySnapshot {
    pub code: String,
    pub created_at_ms: u64,
    pub max_members: usize,
    pub host_only_control: bool,
    pub members: Vec<PartyMember>,
    pub playback: PartyPlayback,
    pub queue: PartyQueue,
    pub server_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyPreview {
    pub code: String,
    pub host_name: String,
    pub member_count: usize,
    pub max_members: usize,
    pub is_full: bool,
    pub members: Vec<PartyMember>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartyMembership {
    pub code: String,
    pub token: String,
    pub you: PartyMember,
    pub party: PartySnapshot,
    pub server_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PartyActivity {
    pub action: String,
    pub by: String,
    pub at_ms: u64,
    pub detail: String,
}

#[derive(Clone, Debug)]
struct ClockSample {
    offset_ms: i64,
    round_trip_ms: u64,
    taken_at_ms: u64,
}

#[derive(Clone, Debug)]
pub struct ServerClock {
    origin: Instant,
    samples: VecDeque<ClockSample>,
    pub offset_ms: Option<i64>,
    pub round_trip_ms: u64,
}

impl Default for ServerClock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            samples: VecDeque::new(),
            offset_ms: None,
            round_trip_ms: 0,
        }
    }
}

impl ServerClock {
    pub fn local_now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis() as u64
    }

    pub fn synced(&self) -> bool {
        self.offset_ms.is_some()
    }

    pub fn record(&mut self, sent_local_ms: u64, server_ms: u64, received_local_ms: u64) {
        let rtt = received_local_ms.saturating_sub(sent_local_ms);
        let midpoint = sent_local_ms + rtt / 2;
        let offset = server_ms as i64 - midpoint as i64;
        self.samples.push_back(ClockSample {
            offset_ms: offset,
            round_trip_ms: rtt,
            taken_at_ms: received_local_ms,
        });
        while self.samples.len() > CLOCK_WINDOW {
            self.samples.pop_front();
        }
        let cutoff = received_local_ms.saturating_sub(CLOCK_SAMPLE_TTL_MS);
        let best = self
            .samples
            .iter()
            .filter(|s| s.taken_at_ms >= cutoff)
            .min_by_key(|s| s.round_trip_ms)
            .or_else(|| self.samples.iter().min_by_key(|s| s.round_trip_ms))
            .cloned();
        if let Some(best) = best {
            self.offset_ms = Some(best.offset_ms);
            self.round_trip_ms = best.round_trip_ms;
        }
    }

    pub fn server_now_ms(&self) -> Option<u64> {
        let off = self.offset_ms?;
        Some((self.local_now_ms() as i64 + off).max(0) as u64)
    }

    pub fn reset(&mut self) {
        self.samples.clear();
        self.offset_ms = None;
        self.round_trip_ms = 0;
    }
}

pub fn clean_code(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (cleaned.len() == CODE_LENGTH).then_some(cleaned)
}

pub fn sanitize_server_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme).ok()?;
    let host = parsed.host_str()?;
    (!host.is_empty()).then(|| with_scheme.trim_end_matches('/').to_string())
}

pub fn parse_invite(value: &str) -> Option<(String, Option<String>)> {
    let trimmed = value.trim();
    if let Some(code) = clean_code(trimmed)
        && trimmed.len() <= 8
    {
        return Some((code, None));
    }
    let url = Url::parse(trimmed).ok()?;
    let server = url
        .query_pairs()
        .find(|(k, _)| k == "server")
        .and_then(|(_, v)| sanitize_server_url(&v));
    if url.scheme().eq_ignore_ascii_case("bitchord")
        && url.host_str().is_some_and(|h| h.eq_ignore_ascii_case("party"))
    {
        let raw_code = url
            .path_segments()
            .and_then(|mut p| p.next())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                url.query_pairs()
                    .find(|(k, _)| k == "code")
                    .map(|(_, v)| v.into_owned())
            })?;
        return clean_code(&raw_code).map(|c| (c, server));
    }
    if matches!(url.scheme(), "https" | "http") {
        let segs: Vec<_> = url
            .path_segments()?
            .filter(|s| !s.is_empty())
            .collect();
        if segs.len() == 2 && segs[0] == "invite" {
            return clean_code(segs[1]).map(|c| (c, server));
        }
    }
    None
}

pub fn invite_url(code: &str, custom_server: Option<&str>) -> String {
    let base = custom_server.and_then(sanitize_server_url);
    let code = code.to_ascii_uppercase();
    match base {
        Some(s) if !s.eq_ignore_ascii_case(INVITE_ORIGIN) => {
            format!("{s}/invite/{code}")
        }
        _ => format!("{INVITE_ORIGIN}/invite/{code}"),
    }
}

pub enum PartyEvent {
    Preview(u64, Result<PartyPreview, String>),
    Joined(u64, String, PartyMembership),
    Failed(u64, String),
    Left(u64, Option<String>),
    Connection(u64, PartyConnection),
    Welcome(u64, PartySnapshot, Option<PartyMember>),
    Pong(u64, u64, u64, u64), // gen, client_ms, server_ms, recv_local_ms
    State(u64, PartyPlayback),
    Queue(u64, PartyQueue),
    Members(u64, Vec<PartyMember>, usize, Option<bool>),
    Activity(u64, PartyActivity),
    Error(u64, String, Option<String>),
    Bye(u64, String),
    LocalHostReady(Result<String, String>),
}

pub struct PartyState {
    pub generation: u64,
    pub server_input: String,
    pub active_server: String,
    pub join_input: String,
    pub nickname: String,
    pub code: Option<String>,
    pub you: Option<PartyMember>,
    pub members: Vec<PartyMember>,
    pub max_members: usize,
    pub host_only_control: bool,
    pub playback: PartyPlayback,
    pub queue: PartyQueue,
    pub connection: PartyConnection,
    pub clock: ServerClock,
    pub activity: Vec<PartyActivity>,
    pub preview: Option<PartyPreview>,
    pub error: String,
    pub busy: bool,
    pub local_server_url: Option<String>,
    pub local_stop: Option<Arc<AtomicBool>>,
    pub synced_video_id: String,
    pub synced_seq: u64,
    token: Option<String>,
    device_id: String,
    user_id: String,
    ws_tx: Option<Sender<Value>>,
}

impl Default for PartyState {
    fn default() -> Self {
        let mut rng = rand::thread_rng();
        let device_id: String = (0..16)
            .map(|_| format!("{:02x}", rng.r#gen::<u8>()))
            .collect();
        let user_id: String = (0..16)
            .map(|_| format!("{:02x}", rng.r#gen::<u8>()))
            .collect();
        Self {
            generation: 0,
            server_input: String::new(),
            active_server: String::new(),
            join_input: String::new(),
            nickname: "Desktop Listener".into(),
            code: None,
            you: None,
            members: vec![],
            max_members: 5,
            host_only_control: false,
            playback: PartyPlayback::default(),
            queue: PartyQueue::default(),
            connection: PartyConnection::Offline,
            clock: ServerClock::default(),
            activity: vec![],
            preview: None,
            error: String::new(),
            busy: false,
            local_server_url: None,
            local_stop: None,
            synced_video_id: String::new(),
            synced_seq: 0,
            token: None,
            device_id,
            user_id,
            ws_tx: None,
        }
    }
}

impl PartyState {
    pub fn in_party(&self) -> bool {
        self.code.is_some()
    }

    pub fn is_host(&self) -> bool {
        self.you.as_ref().is_some_and(|m| m.is_host)
    }

    pub fn controls_locked(&self) -> bool {
        self.in_party() && self.host_only_control && !self.is_host()
    }

    pub fn resolved_server(&self) -> Option<String> {
        sanitize_server_url(&self.server_input).or_else(|| self.local_server_url.clone())
    }

    pub fn target_position_ms(&self) -> Option<u64> {
        let track = self.playback.track.as_ref()?;
        if !self.playback.is_playing {
            return Some(self.playback.position_ms);
        }
        let server_now = self.clock.server_now_ms();
        let pos = match server_now {
            Some(now) => self.playback.position_ms + now.saturating_sub(self.playback.anchor_ms),
            None => self.playback.effective_position_ms,
        };
        Some(match track.duration_ms {
            Some(dur) if dur > 0 => pos.min(dur),
            _ => pos,
        })
    }

    fn identity_body(&self) -> Value {
        let name = if self.nickname.trim().is_empty() {
            "Sonus Listener"
        } else {
            self.nickname.trim()
        };
        json!({
            "userId": self.user_id,
            "deviceId": self.device_id,
            "displayName": name,
            "avatarUrl": Value::Null,
        })
    }

    pub fn send_control(&self, action: &str, extra: Value) {
        let Some(tx) = &self.ws_tx else {
            return;
        };
        let mut obj = serde_json::Map::new();
        obj.insert("type".into(), json!("control"));
        obj.insert("action".into(), json!(action));
        if let Value::Object(map) = extra {
            for (k, v) in map {
                obj.insert(k, v);
            }
        }
        let _ = tx.send(Value::Object(obj));
    }

    pub fn play(&self, pos_ms: Option<u64>) {
        self.send_control(
            "play",
            match pos_ms {
                Some(p) => json!({ "positionMs": p }),
                None => json!({}),
            },
        );
    }

    pub fn pause(&self, pos_ms: Option<u64>) {
        self.send_control(
            "pause",
            match pos_ms {
                Some(p) => json!({ "positionMs": p }),
                None => json!({}),
            },
        );
    }

    pub fn seek(&self, pos_ms: u64) {
        self.send_control("seek", json!({ "positionMs": pos_ms }));
    }

    pub fn set_track(&self, track: PartyTrack, pos_ms: u64, is_playing: bool) {
        self.send_control(
            "setTrack",
            json!({ "track": track, "positionMs": pos_ms, "isPlaying": is_playing }),
        );
    }

    pub fn queue_add(&self, tracks: Vec<PartyTrack>, play_next: bool) {
        self.send_control("queueAdd", json!({ "tracks": tracks, "playNext": play_next }));
    }

    pub fn set_host_only_control(&self, enabled: bool) {
        self.send_control("setHostOnlyControl", json!({ "enabled": enabled }));
    }

    pub fn set_autoplay(&self, enabled: bool) {
        self.send_control("setAutoplay", json!({ "enabled": enabled }));
    }

    pub fn set_max_members(&self, max_members: usize) {
        self.send_control("setMaxMembers", json!({ "maxMembers": max_members }));
    }

    pub fn kick(&self, member_id: &str) {
        self.send_control("kick", json!({ "memberId": member_id }));
    }

    pub fn next(&self) {
        self.send_control("next", json!({}));
    }

    pub fn previous(&self) {
        self.send_control("previous", json!({}));
    }

    pub fn sync_queue(&self) {
        if let Some(tx) = &self.ws_tx {
            let _ = tx.send(json!({ "type": "syncQueue" }));
        }
    }

    pub fn push_activity(&mut self, act: PartyActivity) {
        self.activity.insert(0, act);
        self.activity.truncate(ACTIVITY_LIMIT);
    }

    pub fn clear_session(&mut self) {
        self.ws_tx = None;
        self.token = None;
        self.code = None;
        self.you = None;
        self.members.clear();
        self.playback = PartyPlayback::default();
        self.queue = PartyQueue::default();
        self.connection = PartyConnection::Offline;
        self.clock.reset();
        self.synced_video_id.clear();
        self.synced_seq = 0;
        self.busy = false;
    }

    pub fn apply_membership(&mut self, server_base: String, m: PartyMembership) {
        self.active_server = server_base;
        self.token = Some(m.token);
        self.code = Some(m.code.clone());
        self.you = Some(m.you);
        self.members = m.party.members;
        self.max_members = m.party.max_members.max(2);
        self.host_only_control = m.party.host_only_control;
        self.playback = m.party.playback;
        self.queue = m.party.queue;
        self.connection = PartyConnection::Connecting;
        self.clock.reset();
        self.error.clear();
        self.busy = false;
    }

    pub fn spawn_create(&mut self, max_members: usize, autoplay: bool, ev: crate::Events) {
        let Some(base) = self.resolved_server() else {
            self.error = "Enter a Sonus party server URL or start the built-in local host first.".into();
            return;
        };
        self.leave(ev.clone());
        self.generation += 1;
        let generation = self.generation;
        self.busy = true;
        self.error.clear();
        let mut body = self.identity_body();
        body["maxMembers"] = json!(max_members.clamp(2, 16));
        body["autoplayEnabled"] = json!(autoplay);
        thread::spawn(move || {
            let res = (|| -> Result<PartyMembership> {
                let c = party_http_client(&base)?;
                let resp = c
                    .post(format!("{base}/api/parties"))
                    .json(&body)
                    .send()
                    .map_err(|e| e.without_url())?;
                parse_json_or_err(resp)
            })();
            match res {
                Ok(m) => ev.send(crate::Event::Party(PartyEvent::Joined(generation, base, m))),
                Err(e) => ev.send(crate::Event::Party(PartyEvent::Failed(
                    generation,
                    e.to_string(),
                ))),
            }
        });
    }

    pub fn spawn_preview(&mut self, raw_code: &str, ev: crate::Events) {
        let parsed = parse_invite(raw_code);
        let Some((code, server_opt)) = parsed else {
            self.error = format!("A party code is {CODE_LENGTH} letters or digits (or full invite link).");
            return;
        };
        let Some(base) = server_opt.or_else(|| self.resolved_server()) else {
            self.error = "Enter a Sonus party server URL or start the built-in local host first.".into();
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.busy = true;
        self.error.clear();
        thread::spawn(move || {
            let res = (|| -> Result<PartyPreview> {
                let c = party_http_client(&base)?;
                let resp = c
                    .get(format!("{base}/api/parties/{code}/preview"))
                    .send()
                    .map_err(|e| e.without_url())?;
                parse_json_or_err(resp)
            })()
            .map_err(|e| e.to_string());
            ev.send(crate::Event::Party(PartyEvent::Preview(generation, res)));
        });
    }

    pub fn spawn_join(&mut self, raw_code: &str, ev: crate::Events) {
        let Some((code, server_opt)) = parse_invite(raw_code) else {
            self.error = format!("A party code is {CODE_LENGTH} letters or digits (or full invite link).");
            return;
        };
        let Some(base) = server_opt.or_else(|| self.resolved_server()) else {
            self.error = "Enter a Sonus party server URL or start the built-in local host first.".into();
            return;
        };
        self.leave(ev.clone());
        self.generation += 1;
        let generation = self.generation;
        self.busy = true;
        self.error.clear();
        let body = self.identity_body();
        thread::spawn(move || {
            let res = (|| -> Result<PartyMembership> {
                let c = party_http_client(&base)?;
                let resp = c
                    .post(format!("{base}/api/parties/{code}/join"))
                    .json(&body)
                    .send()
                    .map_err(|e| e.without_url())?;
                parse_json_or_err(resp)
            })();
            match res {
                Ok(m) => ev.send(crate::Event::Party(PartyEvent::Joined(generation, base, m))),
                Err(e) => ev.send(crate::Event::Party(PartyEvent::Failed(
                    generation,
                    e.to_string(),
                ))),
            }
        });
    }

    pub fn leave(&mut self, ev: crate::Events) {
        let code = self.code.take();
        let token = self.token.take();
        let base = if self.active_server.is_empty() {
            None
        } else {
            Some(self.active_server.clone())
        };
        self.generation += 1;
        let generation = self.generation;
        self.clear_session();
        if let (Some(c), Some(t), Some(b)) = (code, token, base) {
            thread::spawn(move || {
                if let Ok(cli) = party_http_client(&b) {
                    let _ = cli
                        .post(format!("{b}/api/parties/{c}/leave"))
                        .bearer_auth(&t)
                        .send();
                }
                ev.send(crate::Event::Party(PartyEvent::Left(generation, None)));
            });
        }
    }

    pub fn connect_ws(&mut self, ev: crate::Events) {
        let Some(code) = self.code.clone() else {
            return;
        };
        let Some(token) = self.token.clone() else {
            return;
        };
        let base = self.active_server.clone();
        if base.is_empty() {
            return;
        }
        let generation = self.generation;
        let (tx, rx) = mpsc::channel::<Value>();
        self.ws_tx = Some(tx);
        self.connection = PartyConnection::Connecting;
        let clock_origin = self.clock.origin;
        thread::spawn(move || {
            run_party_ws_loop(base, code, token, generation, clock_origin, rx, ev);
        });
    }

    pub fn start_local_server(&mut self, ev: crate::Events) {
        self.stop_local_server();
        let stop = Arc::new(AtomicBool::new(false));
        self.local_stop = Some(stop.clone());
        self.error.clear();
        thread::spawn(move || match LocalPartyServer::start(stop) {
            Ok(url) => ev.send(crate::Event::Party(PartyEvent::LocalHostReady(Ok(url)))),
            Err(e) => ev.send(crate::Event::Party(PartyEvent::LocalHostReady(Err(
                e.to_string(),
            )))),
        });
    }

    pub fn stop_local_server(&mut self) {
        if let Some(flag) = self.local_stop.take() {
            flag.store(true, Ordering::Release);
        }
        self.local_server_url = None;
    }
}

fn is_private_or_loopback_host(host: &str) -> bool {
    if host == "localhost" || host == "::1" {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local();
    }
    false
}

fn party_http_client(base: &str) -> Result<Client> {
    let mut builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(12));
    let is_local = Url::parse(base)
        .ok()
        .and_then(|u| u.host_str().map(is_private_or_loopback_host))
        .unwrap_or(false);
    if base.starts_with("https://") {
        builder = builder.https_only(true);
    } else if is_local {
        builder = builder.no_proxy();
    }
    Ok(builder.build()?)
}

fn parse_json_or_err<T: for<'de> Deserialize<'de>>(resp: reqwest::blocking::Response) -> Result<T> {
    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        if let Ok(v) = serde_json::from_str::<Value>(&text)
            && let Some(msg) = v["message"].as_str().or_else(|| v["error"].as_str())
        {
            bail!("{msg}");
        }
        bail!("Party server returned HTTP {}", status);
    }
    Ok(serde_json::from_str(&text)?)
}

#[cfg(windows)]use win_ws::*;
#[cfg(windows)]mod win_ws{use super::*;
pub(super) fn winhttp_connect_party(
    base: &str,
    code: &str,
    token: &str,
) -> Result<(
    WinHttpHandle,
    WinHttpHandle,
    Arc<WinHttpHandle>,
)> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR};

    let u = Url::parse(base)?;
    let secure = u.scheme().eq_ignore_ascii_case("https");
    let host = u.host_str().context("Missing party server host")?;
    let port = u.port_or_known_default().unwrap_or(if secure { 443 } else { 80 });
    let prefix = u.path().trim_end_matches('/');
    let path = format!("{prefix}/ws/parties/{code}");
    let is_local = is_private_or_loopback_host(host);

    unsafe {
        let h_session = WinHttpOpen(
            &HSTRING::from("Sonus/0.4"),
            if is_local {
                WINHTTP_ACCESS_TYPE_NO_PROXY
            } else {
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
            },
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        ensure!(!h_session.is_null(), "WinHttpOpen failed");
        let sess = WinHttpHandle(h_session);
        let _ = WinHttpSetTimeouts(sess.0, 5000, 10000, 10000, 20000);

        let h_conn = WinHttpConnect(sess.0, &HSTRING::from(host), port, 0);
        ensure!(!h_conn.is_null(), "WinHttpConnect failed");
        let conn = WinHttpHandle(h_conn);

        let flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let h_req = WinHttpOpenRequest(
            conn.0,
            &HSTRING::from("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        ensure!(!h_req.is_null(), "WinHttpOpenRequest failed");
        let req = WinHttpHandle(h_req);

        WinHttpSetOption(Some(req.0), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)
            .context("WebSocket upgrade option failed")?;
        let proto_hdr: Vec<u16> =
            format!("Sec-WebSocket-Protocol: bitchord.v1, bitchord.token.{token}\r\n")
                .encode_utf16()
                .collect();
        WinHttpSendRequest(req.0, Some(&proto_hdr), None, 0, 0, 0)
            .context("Party WebSocket handshake failed")?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut())
            .context("Party WebSocket handshake response failed")?;

        let h_ws = WinHttpWebSocketCompleteUpgrade(req.0, None);
        ensure!(!h_ws.is_null(), "Party WebSocket upgrade rejected");
        drop(req);
        Ok((sess, conn, Arc::new(WinHttpHandle(h_ws))))
    }
}

pub(super) struct WinHttpHandle(pub(super) *mut std::ffi::c_void);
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

pub(super) fn party_ws_send(ws: &WinHttpHandle, val: &Value) -> bool {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, WinHttpWebSocketSend,
    };
    let text = val.to_string();
    unsafe {
        WinHttpWebSocketSend(
            ws.0,
            WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE,
            Some(text.as_bytes()),
        ) == 0
    }
}

pub(super) fn run_party_ws_loop(
    base: String,
    code: String,
    token: String,
    generation: u64,
    clock_origin: Instant,
    rx: Receiver<Value>,
    ev: crate::Events,
) {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_WEB_SOCKET_BUFFER_TYPE, WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE,
        WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE,
        WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, WinHttpWebSocketReceive,
    };

    let mut backoff_secs = 1u64;
    loop {
        let Ok((_sess, _conn, ws)) = winhttp_connect_party(&base, &code, &token) else {
            ev.send(crate::Event::Party(PartyEvent::Connection(
                generation,
                PartyConnection::Connecting,
            )));
            match rx.recv_timeout(Duration::from_secs(backoff_secs)) {
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            backoff_secs = (backoff_secs * 2).min(20);
            continue;
        };
        backoff_secs = 1;
        ev.send(crate::Event::Party(PartyEvent::Connection(
            generation,
            PartyConnection::Live,
        )));
        let now_ms = clock_origin.elapsed().as_millis() as u64;
        let _ = party_ws_send(&ws, &json!({ "type": "ping", "clientMs": now_ms }));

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

        let mut last_ping = Instant::now();
        let mut init_burst = 1u8;

        'conn: loop {
            while let Ok(msg) = frame_rx.try_recv() {
                let Some(val) = msg else {
                    break 'conn;
                };
                let recv_ms = clock_origin.elapsed().as_millis() as u64;
                dispatch_party_frame(generation, recv_ms, &val, &ev);
            }

            let ping_due = if init_burst < 4 {
                last_ping.elapsed() >= Duration::from_millis(300)
            } else {
                last_ping.elapsed() >= Duration::from_secs(15)
            };
            if ping_due {
                init_burst = init_burst.saturating_add(1).min(4);
                last_ping = Instant::now();
                let ms = clock_origin.elapsed().as_millis() as u64;
                if !party_ws_send(&ws, &json!({ "type": "ping", "clientMs": ms })) {
                    break 'conn;
                }
            }

            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(out) => {
                    if !party_ws_send(&ws, &out) {
                        break 'conn;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        ev.send(crate::Event::Party(PartyEvent::Connection(
            generation,
            PartyConnection::Connecting,
        )));
    }
}

}
#[cfg(unix)]include!("party_unix.rs");
fn dispatch_party_frame(generation: u64, recv_ms: u64, frame: &Value, ev: &crate::Events) {
    match frame["type"].as_str().unwrap_or_default() {
        "welcome" => {
            if let Ok(party) = serde_json::from_value::<PartySnapshot>(frame["party"].clone()) {
                let you = serde_json::from_value::<PartyMember>(frame["you"].clone()).ok();
                ev.send(crate::Event::Party(PartyEvent::Welcome(
                    generation, party, you,
                )));
            }
        }
        "pong" => {
            if let (Some(c), Some(s)) = (frame["clientMs"].as_u64(), frame["serverMs"].as_u64()) {
                ev.send(crate::Event::Party(PartyEvent::Pong(
                    generation, c, s, recv_ms,
                )));
            }
        }
        "state" => {
            if let Ok(pb) = serde_json::from_value::<PartyPlayback>(frame["playback"].clone()) {
                ev.send(crate::Event::Party(PartyEvent::State(generation, pb)));
            }
        }
        "queue" => {
            if let Ok(q) = serde_json::from_value::<PartyQueue>(frame["queue"].clone()) {
                ev.send(crate::Event::Party(PartyEvent::Queue(generation, q)));
            }
        }
        "members" => {
            let members =
                serde_json::from_value::<Vec<PartyMember>>(frame["members"].clone())
                    .unwrap_or_default();
            let max_members = frame["maxMembers"].as_u64().unwrap_or(5) as usize;
            let host_only = frame["hostOnlyControl"].as_bool();
            ev.send(crate::Event::Party(PartyEvent::Members(
                generation,
                members,
                max_members,
                host_only,
            )));
        }
        "activity" => {
            if let (Some(action), Some(by)) = (frame["action"].as_str(), frame["by"].as_str()) {
                ev.send(crate::Event::Party(PartyEvent::Activity(
                    generation,
                    PartyActivity {
                        action: action.to_string(),
                        by: by.to_string(),
                        at_ms: frame["atMs"].as_u64().unwrap_or_else(epoch_ms),
                        detail: frame["detail"].as_str().unwrap_or_default().to_string(),
                    },
                )));
            }
        }
        "error" => {
            let code = frame["error"].as_str().unwrap_or("error").to_string();
            let msg = frame["message"]
                .as_str()
                .map(str::to_string);
            ev.send(crate::Event::Party(PartyEvent::Error(generation, code, msg)));
        }
        "bye" => {
            let reason = frame["reason"].as_str().unwrap_or("left").to_string();
            ev.send(crate::Event::Party(PartyEvent::Bye(generation, reason)));
        }
        _ => {}
    }
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// ---- Embedded Local / LAN Party Host implementing Sonus's Wire Contract ----

#[derive(Default)]
struct Room {
    snapshot: PartySnapshot,
    tokens: HashMap<String, String>, // token -> member_id
    peers: Vec<(String, Sender<Value>)>,
}

#[derive(Default)]
struct Hub {
    rooms: HashMap<String, Room>,
}

fn sha1_raw(input: &[u8]) -> [u8; 20] {
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let (mut h0, mut h1, mut h2, mut h3, mut h4) = (
        0x67452301u32,
        0xEFCDAB89u32,
        0x98BADCFEu32,
        0x10325476u32,
        0xC3D2E1F0u32,
    );
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            let o = i * 4;
            w[i] = u32::from_be_bytes([chunk[o], chunk[o + 1], chunk[o + 2], chunk[o + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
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
                .wrapping_add(wi);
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
    let mut out = [0u8; 20];
    for (i, v) in [h0, h1, h2, h3, h4].into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn ws_encode_text(text: &str) -> Vec<u8> {
    let payload = text.as_bytes();
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push(0x81);
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else if payload.len() <= u16::MAX as usize {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    frame
}

fn ws_read_frame(stream: &mut TcpStream) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let mut hdr = [0u8; 2];
    match stream.read_exact(&mut hdr) {
        Ok(()) => {}
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            return Err(e);
        }
        Err(e) => return Err(e),
    }
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7F) as u64;
    if len == 126 {
        let mut b = [0u8; 2];
        stream.read_exact(&mut b)?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        stream.read_exact(&mut b)?;
        len = u64::from_be_bytes(b);
    }
    if len > 512_000 {
        return Ok(None);
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }
    let mut data = vec![0u8; len as usize];
    stream.read_exact(&mut data)?;
    if masked {
        for (i, byte) in data.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
    }
    Ok(Some((opcode, data)))
}

struct LocalPartyServer;

impl LocalPartyServer {
    fn start(stop: Arc<AtomicBool>) -> Result<String> {
        let listener = TcpListener::bind(("0.0.0.0", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let hub = Arc::new(Mutex::new(Hub::default()));
        let host_ip = detect_lan_ip().unwrap_or_else(|| "127.0.0.1".into());
        let url = format!("http://{host_ip}:{port}");

        thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let hub = hub.clone();
                        let stop2 = stop.clone();
                        thread::spawn(move || handle_party_conn(stream, hub, stop2));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(40));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(url)
    }
}

fn detect_lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn gen_code_and_token() -> (String, String) {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let code: String = (0..CODE_LENGTH)
        .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
        .collect();
    let tok: String = (0..24)
        .map(|_| format!("{:02x}", rng.r#gen::<u8>()))
        .collect();
    (code, tok)
}

fn http_reply(stream: &mut TcpStream, status: &str, body: &Value) {
    let raw = body.to_string();
    let msg = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        raw.len(),
        raw
    );
    let _ = stream.write_all(msg.as_bytes());
}

fn broadcast_room(room: &mut Room, frame: &Value) {
    room.peers.retain(|(_, tx)| tx.send(frame.clone()).is_ok());
}

fn handle_party_conn(mut stream: TcpStream, hub: Arc<Mutex<Hub>>, stop: Arc<AtomicBool>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut raw = Vec::new();
    let head_end;
    let body_len;
    loop {
        let mut buf = [0u8; 4096];
        let Ok(n) = stream.read(&mut buf) else {
            return;
        };
        if n == 0 {
            return;
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let head_lower = String::from_utf8_lossy(&raw[..pos]).to_ascii_lowercase();
            let clen = head_lower
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            head_end = pos + 4;
            body_len = clen;
            break;
        }
        if raw.len() > 65536 {
            return;
        }
    }
    while raw.len() < head_end + body_len {
        let mut buf = [0u8; 4096];
        let Ok(n) = stream.read(&mut buf) else {
            return;
        };
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
    }

    let head = String::from_utf8_lossy(&raw[..head_end - 4]);
    let mut lines = head.lines();
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default().split('?').next().unwrap_or_default();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let body: Value = if body_len > 0 {
        serde_json::from_slice(&raw[head_end..head_end + body_len]).unwrap_or(Value::Null)
    } else {
        Value::Null
    };

    if method == "POST" && path == "/api/parties" {
        let now = epoch_ms();
        let (mut code, tok) = gen_code_and_token();
        let mut g = hub.lock().unwrap();
        while g.rooms.contains_key(&code) {
            code = gen_code_and_token().0;
        }
        let max_members = body["maxMembers"].as_u64().unwrap_or(5).clamp(2, 16) as usize;
        let host = PartyMember {
            member_id: format!("m_{}", &tok[..8]),
            user_id: body["userId"].as_str().unwrap_or("host").into(),
            display_name: body["displayName"].as_str().unwrap_or("Host").into(),
            avatar_url: body["avatarUrl"].as_str().map(str::to_string),
            is_host: true,
            connected: true,
            joined_at_ms: now,
            last_seen_ms: now,
        };
        let snap = PartySnapshot {
            code: code.clone(),
            created_at_ms: now,
            max_members,
            host_only_control: false,
            members: vec![host.clone()],
            playback: PartyPlayback {
                seq: 1,
                autoplay_enabled: body["autoplayEnabled"].as_bool().unwrap_or(false),
                updated_at_ms: now,
                ..Default::default()
            },
            queue: PartyQueue::default(),
            server_ms: now,
        };
        let mut room = Room {
            snapshot: snap.clone(),
            tokens: HashMap::new(),
            peers: Vec::new(),
        };
        room.tokens.insert(tok.clone(), host.member_id.clone());
        g.rooms.insert(code.clone(), room);
        let membership = PartyMembership {
            code,
            token: tok,
            you: host,
            party: snap,
            server_ms: now,
        };
        http_reply(&mut stream, "200 OK", &json!(membership));
        return;
    }

    if let Some(rest) = path.strip_prefix("/api/parties/") {
        let segs: Vec<_> = rest.split('/').filter(|s| !s.is_empty()).collect();
        if let Some(code) = segs.first().and_then(|c| clean_code(c)) {
            if method == "GET" && segs.get(1) == Some(&"preview") {
                let g = hub.lock().unwrap();
                let Some(room) = g.rooms.get(&code) else {
                    http_reply(
                        &mut stream,
                        "404 Not Found",
                        &json!({ "error": "no_such_party", "message": "Party not found" }),
                    );
                    return;
                };
                let host_name = room
                    .snapshot
                    .members
                    .iter()
                    .find(|m| m.is_host)
                    .map(|m| m.display_name.clone())
                    .unwrap_or_else(|| "Host".into());
                let prev = PartyPreview {
                    code,
                    host_name,
                    member_count: room.snapshot.members.len(),
                    max_members: room.snapshot.max_members,
                    is_full: room.snapshot.members.len() >= room.snapshot.max_members,
                    members: room.snapshot.members.clone(),
                };
                http_reply(&mut stream, "200 OK", &json!(prev));
                return;
            }
            if method == "POST" && segs.get(1) == Some(&"join") {
                let now = epoch_ms();
                let tok = gen_code_and_token().1;
                let mut g = hub.lock().unwrap();
                let Some(room) = g.rooms.get_mut(&code) else {
                    http_reply(
                        &mut stream,
                        "404 Not Found",
                        &json!({ "error": "no_such_party", "message": "Party not found" }),
                    );
                    return;
                };
                if room.snapshot.members.len() >= room.snapshot.max_members {
                    http_reply(
                        &mut stream,
                        "409 Conflict",
                        &json!({ "error": "party_full", "message": "That party is full." }),
                    );
                    return;
                }
                let member = PartyMember {
                    member_id: format!("m_{}", &tok[..8]),
                    user_id: body["userId"].as_str().unwrap_or("guest").into(),
                    display_name: body["displayName"].as_str().unwrap_or("Guest").into(),
                    avatar_url: body["avatarUrl"].as_str().map(str::to_string),
                    is_host: false,
                    connected: true,
                    joined_at_ms: now,
                    last_seen_ms: now,
                };
                room.snapshot.members.push(member.clone());
                room.snapshot.server_ms = now;
                room.tokens.insert(tok.clone(), member.member_id.clone());
                let members_msg = json!({
                    "type": "members",
                    "members": room.snapshot.members,
                    "maxMembers": room.snapshot.max_members,
                    "hostOnlyControl": room.snapshot.host_only_control,
                });
                broadcast_room(room, &members_msg);
                let act_msg = json!({
                    "type": "activity",
                    "action": "joined",
                    "by": member.display_name,
                    "atMs": now,
                    "detail": "",
                });
                broadcast_room(room, &act_msg);
                let membership = PartyMembership {
                    code,
                    token: tok,
                    you: member,
                    party: room.snapshot.clone(),
                    server_ms: now,
                };
                http_reply(&mut stream, "200 OK", &json!(membership));
                return;
            }
            if method == "POST" && segs.get(1) == Some(&"leave") {
                let auth = headers
                    .get("authorization")
                    .and_then(|v| v.strip_prefix("Bearer "))
                    .unwrap_or_default()
                    .to_string();
                let mut g = hub.lock().unwrap();
                if let Some(room) = g.rooms.get_mut(&code)
                    && let Some(mid) = room.tokens.remove(&auth)
                {
                    let who = room
                        .snapshot
                        .members
                        .iter()
                        .find(|m| m.member_id == mid)
                        .map(|m| m.display_name.clone())
                        .unwrap_or_default();
                    room.snapshot.members.retain(|m| m.member_id != mid);
                    room.peers.retain(|(id, _)| id != &mid);
                    if let Some(first) = room.snapshot.members.first_mut() {
                        first.is_host = true;
                    }
                    let msg = json!({
                        "type": "members",
                        "members": room.snapshot.members,
                        "maxMembers": room.snapshot.max_members,
                        "hostOnlyControl": room.snapshot.host_only_control,
                    });
                    broadcast_room(room, &msg);
                    if !who.is_empty() {
                        broadcast_room(
                            room,
                            &json!({ "type": "activity", "action": "left", "by": who, "atMs": epoch_ms(), "detail": "" }),
                        );
                    }
                    if room.snapshot.members.is_empty() {
                        g.rooms.remove(&code);
                    }
                }
                http_reply(&mut stream, "200 OK", &json!({ "ok": true }));
                return;
            }
        }
    }

    if let Some(rest) = path.strip_prefix("/ws/parties/")
        && let Some(code) = clean_code(rest)
        && let Some(ws_key) = headers.get("sec-websocket-key")
    {
        let proto_hdr = headers.get("sec-websocket-protocol").cloned().unwrap_or_default();
        let token = proto_hdr
            .split(',')
            .map(str::trim)
            .find_map(|p| p.strip_prefix("bitchord.token."))
            .unwrap_or_default()
            .to_string();
        let accept = B64.encode(sha1_raw(format!("{ws_key}{WS_GUID}").as_bytes()));
        let mut resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n"
        );
        if proto_hdr.contains("bitchord.v1") {
            resp.push_str("Sec-WebSocket-Protocol: bitchord.v1\r\n");
        }
        resp.push_str("\r\n");
        if stream.write_all(resp.as_bytes()).is_err() {
            return;
        }

        let (peer_tx, peer_rx) = mpsc::channel::<Value>();
        let mid = {
            let mut g = hub.lock().unwrap();
            let Some(room) = g.rooms.get_mut(&code) else {
                let _ = stream.write_all(&ws_encode_text(
                    &json!({ "type": "error", "error": "no_such_party", "message": "Party ended" }).to_string(),
                ));
                return;
            };
            let Some(mid) = room.tokens.get(&token).cloned() else {
                let _ = stream.write_all(&ws_encode_text(
                    &json!({ "type": "error", "error": "bad_token", "message": "Invalid party token" }).to_string(),
                ));
                return;
            };
            room.peers.push((mid.clone(), peer_tx.clone()));
            let mut snap = room.snapshot.clone();
            snap.server_ms = epoch_ms();
            let you = snap.members.iter().find(|m| m.member_id == mid).cloned();
            let _ = peer_tx.send(json!({ "type": "welcome", "party": snap, "you": you }));
            mid
        };

        let _ = stream.set_read_timeout(Some(Duration::from_millis(60)));
        while !stop.load(Ordering::Acquire) {
            while let Ok(out) = peer_rx.try_recv() {
                if stream.write_all(&ws_encode_text(&out.to_string())).is_err() {
                    return;
                }
            }
            match ws_read_frame(&mut stream) {
                Ok(Some((0x8, _))) => break,
                Ok(Some((0x9, d))) => {
                    let _ = d;
                }
                Ok(Some((0x1, data))) => {
                    if let Ok(msg) = serde_json::from_slice::<Value>(&data) {
                        handle_ws_msg(&hub, &code, &mid, &peer_tx, &msg);
                    }
                }
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
        }
        return;
    }

    http_reply(&mut stream, "404 Not Found", &json!({ "error": "not_found" }));
}

fn handle_ws_msg(
    hub: &Arc<Mutex<Hub>>,
    code: &str,
    mid: &str,
    peer_tx: &Sender<Value>,
    msg: &Value,
) {
    match msg["type"].as_str().unwrap_or_default() {
        "ping" => {
            let _ = peer_tx.send(json!({
                "type": "pong",
                "clientMs": msg["clientMs"],
                "serverMs": epoch_ms(),
            }));
        }
        "syncQueue" => {
            let g = hub.lock().unwrap();
            if let Some(room) = g.rooms.get(code) {
                let _ = peer_tx.send(json!({ "type": "queue", "queue": room.snapshot.queue }));
            }
        }
        "control" => {
            let mut g = hub.lock().unwrap();
            let Some(room) = g.rooms.get_mut(code) else {
                return;
            };
            let is_host = room
                .snapshot
                .members
                .iter()
                .any(|m| m.member_id == mid && m.is_host);
            let sender_name = room
                .snapshot
                .members
                .iter()
                .find(|m| m.member_id == mid)
                .map(|m| m.display_name.clone())
                .unwrap_or_else(|| "Member".into());
            let action = msg["action"].as_str().unwrap_or_default();
            if room.snapshot.host_only_control && !is_host {
                let _ = peer_tx.send(json!({
                    "type": "error",
                    "error": "host_only",
                    "message": "The host has locked playback controls."
                }));
                return;
            }
            let now = epoch_ms();
            room.snapshot.playback.seq += 1;
            room.snapshot.playback.updated_by = Some(sender_name.clone());
            room.snapshot.playback.updated_at_ms = now;
            let mut detail = String::new();
            let mut send_state = true;
            let mut send_queue = false;
            let mut send_members = false;

            match action {
                "play" => {
                    room.snapshot.playback.is_playing = true;
                    if let Some(p) = msg["positionMs"].as_u64() {
                        room.snapshot.playback.position_ms = p;
                        room.snapshot.playback.effective_position_ms = p;
                    }
                    room.snapshot.playback.anchor_ms = now;
                }
                "pause" => {
                    if let Some(p) = msg["positionMs"].as_u64() {
                        room.snapshot.playback.position_ms = p;
                        room.snapshot.playback.effective_position_ms = p;
                    } else if room.snapshot.playback.is_playing {
                        room.snapshot.playback.position_ms +=
                            now.saturating_sub(room.snapshot.playback.anchor_ms);
                        room.snapshot.playback.effective_position_ms =
                            room.snapshot.playback.position_ms;
                    }
                    room.snapshot.playback.is_playing = false;
                    room.snapshot.playback.anchor_ms = now;
                }
                "seek" => {
                    let p = msg["positionMs"].as_u64().unwrap_or(0);
                    room.snapshot.playback.position_ms = p;
                    room.snapshot.playback.effective_position_ms = p;
                    room.snapshot.playback.anchor_ms = now;
                    detail = format!("{}s", p / 1000);
                }
                "setTrack" => {
                    if let Ok(t) = serde_json::from_value::<PartyTrack>(msg["track"].clone()) {
                        detail = t.title.clone();
                        room.snapshot.playback.track = Some(t);
                        let p = msg["positionMs"].as_u64().unwrap_or(0);
                        room.snapshot.playback.position_ms = p;
                        room.snapshot.playback.effective_position_ms = p;
                        room.snapshot.playback.is_playing =
                            msg["isPlaying"].as_bool().unwrap_or(true);
                        room.snapshot.playback.anchor_ms = now;
                        room.snapshot.playback.started_by = Some(mid.to_string());
                        room.snapshot.playback.started_by_name = Some(sender_name.clone());
                    }
                }
                "queueAdd" => {
                    if let Ok(mut tracks) =
                        serde_json::from_value::<Vec<PartyTrack>>(msg["tracks"].clone())
                    {
                        let play_next = msg["playNext"].as_bool().unwrap_or(false);
                        detail = tracks
                            .first()
                            .map(|t| t.title.clone())
                            .unwrap_or_default();
                        if play_next && room.snapshot.queue.index >= 0 {
                            let at = (room.snapshot.queue.index as usize + 1)
                                .min(room.snapshot.queue.items.len());
                            for (o, tr) in tracks.into_iter().enumerate() {
                                room.snapshot.queue.items.insert(at + o, tr);
                            }
                        } else {
                            room.snapshot.queue.items.append(&mut tracks);
                        }
                        room.snapshot.queue.seq += 1;
                        room.snapshot.playback.queue_seq = room.snapshot.queue.seq;
                        room.snapshot.playback.queue_length = room.snapshot.queue.items.len();
                        send_queue = true;
                    }
                }
                "queueClear" => {
                    room.snapshot.queue.items.clear();
                    room.snapshot.queue.index = -1;
                    room.snapshot.queue.seq += 1;
                    room.snapshot.playback.queue_seq = room.snapshot.queue.seq;
                    room.snapshot.playback.queue_length = 0;
                    room.snapshot.playback.queue_index = -1;
                    send_queue = true;
                }
                "next" => {
                    let next_idx = room.snapshot.queue.index + 1;
                    if (next_idx as usize) < room.snapshot.queue.items.len() {
                        room.snapshot.queue.index = next_idx;
                        let tr = room.snapshot.queue.items[next_idx as usize].clone();
                        detail = tr.title.clone();
                        room.snapshot.playback.track = Some(tr);
                        room.snapshot.playback.queue_index = next_idx;
                        room.snapshot.playback.position_ms = 0;
                        room.snapshot.playback.effective_position_ms = 0;
                        room.snapshot.playback.is_playing = true;
                        room.snapshot.playback.anchor_ms = now;
                    }
                }
                "previous" => {
                    if room.snapshot.queue.index > 0 {
                        let prev_idx = room.snapshot.queue.index - 1;
                        room.snapshot.queue.index = prev_idx;
                        let tr = room.snapshot.queue.items[prev_idx as usize].clone();
                        detail = tr.title.clone();
                        room.snapshot.playback.track = Some(tr);
                        room.snapshot.playback.queue_index = prev_idx;
                        room.snapshot.playback.position_ms = 0;
                        room.snapshot.playback.effective_position_ms = 0;
                        room.snapshot.playback.is_playing = true;
                        room.snapshot.playback.anchor_ms = now;
                    }
                }
                "setHostOnlyControl" if is_host => {
                    room.snapshot.host_only_control =
                        msg["enabled"].as_bool().unwrap_or(false);
                    send_state = false;
                    send_members = true;
                }
                "setAutoplay" if is_host => {
                    room.snapshot.playback.autoplay_enabled =
                        msg["enabled"].as_bool().unwrap_or(false);
                }
                "setMaxMembers" if is_host => {
                    room.snapshot.max_members =
                        msg["maxMembers"].as_u64().unwrap_or(5).clamp(2, 16) as usize;
                    send_state = false;
                    send_members = true;
                }
                "kick" if is_host => {
                    if let Some(target_id) = msg["memberId"].as_str()
                        && target_id != mid
                    {
                        room.snapshot.members.retain(|m| m.member_id != target_id);
                        room.tokens.retain(|_, v| v != target_id);
                        for (pid, tx) in &room.peers {
                            if pid == target_id {
                                let _ = tx.send(json!({ "type": "bye", "reason": "kicked" }));
                            }
                        }
                        room.peers.retain(|(pid, _)| pid != target_id);
                        send_state = false;
                        send_members = true;
                    }
                }
                _ => {
                    send_state = false;
                }
            }

            if send_state {
                let frame = json!({ "type": "state", "playback": room.snapshot.playback });
                broadcast_room(room, &frame);
            }
            if send_queue {
                let frame = json!({ "type": "queue", "queue": room.snapshot.queue });
                broadcast_room(room, &frame);
            }
            if send_members {
                let frame = json!({
                    "type": "members",
                    "members": room.snapshot.members,
                    "maxMembers": room.snapshot.max_members,
                    "hostOnlyControl": room.snapshot.host_only_control,
                });
                broadcast_room(room, &frame);
            }
            broadcast_room(
                room,
                &json!({
                    "type": "activity",
                    "action": action,
                    "by": sender_name,
                    "atMs": now,
                    "detail": detail,
                }),
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_codes_and_links() {
        assert_eq!(clean_code("ab-12 c9"), Some("AB12C9".into()));
        assert_eq!(clean_code("short"), None);
        assert_eq!(
            parse_invite("https://bitchord.kushagrasingh.in/invite/xy98za?server=http%3A%2F%2F192.168.1.20%3A8080"),
            Some(("XY98ZA".into(), Some("http://192.168.1.20:8080".into())))
        );
        assert_eq!(
            parse_invite("bitchord://party/q1w2e3"),
            Some(("Q1W2E3".into(), None))
        );
        assert_eq!(
            invite_url("ab12cd", Some("http://10.0.0.5:9000")),
            "http://10.0.0.5:9000/invite/AB12CD"
        );
    }

    #[test]
    fn clock_sync_and_position_interpolation() {
        let mut clock = ServerClock::default();
        clock.record(100, 10_200, 200); // rtt 100, offset +10050
        clock.record(300, 10_360, 320); // rtt 20, offset +10050 (wins min RTT)
        assert!(clock.synced());
        assert_eq!(clock.round_trip_ms, 20);
        assert!(clock.server_now_ms().is_some());
    }

#[cfg(windows)]
    #[test]
    fn local_party_server_roundtrip_over_http_and_ws() {
        let stop = Arc::new(AtomicBool::new(false));
        let url = LocalPartyServer::start(stop.clone()).unwrap();
        let client = party_http_client(&url).unwrap();

        let host_resp: PartyMembership = parse_json_or_err(
            client
                .post(format!("{url}/api/parties"))
                .json(&json!({ "userId": "u1", "deviceId": "d1", "displayName": "Host", "maxMembers": 4 }))
                .send()
                .unwrap(),
        )
        .unwrap();
        let code = host_resp.code.clone();
        assert_eq!(code.len(), CODE_LENGTH);
        assert!(host_resp.you.is_host);

        let prev: PartyPreview = parse_json_or_err(
            client
                .get(format!("{url}/api/parties/{code}/preview"))
                .send()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(prev.host_name, "Host");
        assert_eq!(prev.member_count, 1);

        let guest_resp: PartyMembership = parse_json_or_err(
            client
                .post(format!("{url}/api/parties/{code}/join"))
                .json(&json!({ "userId": "u2", "deviceId": "d2", "displayName": "Guest" }))
                .send()
                .unwrap(),
        )
        .unwrap();
        assert!(!guest_resp.you.is_host);
        assert_eq!(guest_resp.party.members.len(), 2);

        // Connect WebSocket via WinHTTP client to our embedded loopback party server
        let (_s, _c, ws) = winhttp_connect_party(&url, &code, &host_resp.token).unwrap();
        assert!(party_ws_send(&ws, &json!({ "type": "ping", "clientMs": 123 })));
        assert!(party_ws_send(
            &ws,
            &json!({
                "type": "control",
                "action": "setTrack",
                "track": { "videoId": "vid99", "title": "Synced Song", "artist": "Artist", "durationMs": 180000 },
                "positionMs": 5000,
                "isPlaying": true
            })
        ));
        assert!(party_ws_send(
            &ws,
            &json!({ "type": "control", "action": "setHostOnlyControl", "enabled": true })
        ));
        // Read frames back cleanly from WinHTTP WebSocket
        use windows::Win32::Networking::WinHttp::*;
        let mut got_welcome = false;
        let mut got_pong = false;
        let mut got_state = false;
        let mut got_members = false;
        let mut buf = vec![0u8; 8192];
        for _ in 0..8 {
            let mut n = 0u32;
            let mut kind = WINHTTP_WEB_SOCKET_BUFFER_TYPE(0);
            let err = unsafe {
                WinHttpWebSocketReceive(ws.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n, &mut kind)
            };
            if err != 0 {
                break;
            }
            if let Ok(v) = serde_json::from_slice::<Value>(&buf[..n as usize]) {
                match v["type"].as_str().unwrap_or_default() {
                    "welcome" => got_welcome = true,
                    "pong" => got_pong = true,
                    "state" if v["playback"]["track"]["videoId"] == "vid99" => got_state = true,
                    "members" if v["hostOnlyControl"] == true => got_members = true,
                    _ => {}
                }
            }
            if got_welcome && got_pong && got_state && got_members {
                break;
            }
        }
        assert!(got_welcome && got_pong && got_state && got_members);
        stop.store(true, Ordering::Release);
    }
}

use crate::model::Library;
use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const DEFAULT_DRIVE_API: &str = "https://www.googleapis.com/drive/v3";
pub const DEFAULT_DRIVE_UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3";
const DRIVE_FIELDS: &str = "id,name,md5Checksum,modifiedTime,size,appProperties";
const MAX_DOWNLOAD_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BackupFrequency {
    Off = 0,
    #[default]
    Daily = 1,
    Weekly = 7,
    Monthly = 30,
}

impl BackupFrequency {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
        }
    }
    pub fn days(self) -> u64 {
        match self {
            Self::Off => 0,
            Self::Daily => 1,
            Self::Weekly => 7,
            Self::Monthly => 30,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DeviceIdentity {
    pub install_id: String,
    pub device_id: Option<String>,
    pub device_name: String,
    pub adopted_manifest_at: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DrivePrefs {
    pub account_email: Option<String>,
    pub account_name: Option<String>,
    pub frequency: BackupFrequency,
    pub last_sync_epoch: u64,
    pub last_error: Option<String>,
    pub needs_sign_in: bool,
    pub identity: DeviceIdentity,
    pub forked_to: Option<String>,
}

impl DrivePrefs {
    pub fn load(home: &Path) -> Self {
        let p = home.join("drive_sync.json");
        let mut prefs: Self = fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if prefs.identity.install_id.is_empty() {
            prefs.identity.install_id = random_hex(8);
        }
        if prefs.identity.device_name.trim().is_empty() {
            prefs.identity.device_name = default_device_name();
        }
        prefs
    }
    pub fn save(&self, home: &Path) -> Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(home)?;
        serde_json::to_writer_pretty(&mut f, self)?;
        f.as_file().sync_all()?;
        f.persist(home.join("drive_sync.json"))?;
        Ok(())
    }
    pub fn needs_device(&self) -> bool {
        self.account_email.is_some() && self.identity.device_id.is_none()
    }
}

pub fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Windows PC".into())
}

fn random_hex(bytes: usize) -> String {
    let mut out = String::with_capacity(bytes * 2);
    for _ in 0..bytes {
        let b: u8 = rand::random();
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveProfile {
    pub email: Option<String>,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    pub md5: Option<String>,
    pub modified_at: String,
    pub size_bytes: u64,
    pub properties: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceManifest {
    pub schema: u32,
    pub device_id: String,
    pub name: String,
    pub owner_install: String,
    pub updated_at: u64,
    pub version_name: String,
    pub snapshot_file_id: Option<String>,
    pub content_sha256: String,
    pub track_count: usize,
    pub playlist_count: usize,
    pub plays_total: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudSnapshot {
    pub format: String,
    pub version: u32,
    pub device_id: String,
    pub device_name: String,
    pub created_at: u64,
    pub library: Library,
}

impl Default for CloudSnapshot {
    fn default() -> Self {
        Self {
            format: "BitChord Drive Snapshot".into(),
            version: 1,
            device_id: String::new(),
            device_name: String::new(),
            created_at: 0,
            library: Library::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RemoteDevice {
    pub device_id: String,
    pub name: String,
    pub updated_at: u64,
    pub track_count: usize,
    pub playlist_count: usize,
    pub plays_total: u64,
    pub size_bytes: u64,
    pub manifest_file_id: String,
    pub modified_at: String,
    pub manifest: DeviceManifest,
}

#[derive(Clone, Debug, Default)]
pub struct SyncOutcome {
    pub device_id: String,
    pub uploaded_bytes: usize,
    pub remote_devices: usize,
    pub peer_plays: u64,
    pub forked_to: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DriveClient {
    pub api_base: String,
    pub upload_base: String,
    https_only: bool,
}

impl Default for DriveClient {
    fn default() -> Self {
        Self {
            api_base: DEFAULT_DRIVE_API.into(),
            upload_base: DEFAULT_DRIVE_UPLOAD.into(),
            https_only: true,
        }
    }
}

impl DriveClient {
    #[cfg(test)]
    pub fn with_loopback_base(base: String) -> Self {
        Self {
            api_base: base.clone(),
            upload_base: base,
            https_only: false,
        }
    }

    fn http(&self) -> Result<Client> {
        let mut b = Client::builder()
            .https_only(self.https_only)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(60));
        if !self.https_only {
            b = b.no_proxy();
        }
        Ok(b.build()?)
    }

    fn check_status(resp: reqwest::blocking::Response) -> Result<reqwest::blocking::Response> {
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        if status.as_u16() == 401 {
            anyhow::bail!("Unauthorized: Google Drive session expired — sign in again");
        }
        let text = resp.text().unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Google Drive HTTP {}", status.as_u16()));
        anyhow::bail!(msg)
    }

    pub fn fetch_profile(&self, token: &str) -> Result<DriveProfile> {
        let url = format!("{}/about?fields=user(emailAddress,displayName)", self.api_base);
        let resp = self.http()?.get(url).bearer_auth(token).send()?;
        let body: Value = Self::check_status(resp)?.json()?;
        let user = &body["user"];
        Ok(DriveProfile {
            email: user["emailAddress"].as_str().map(str::to_string),
            name: user["displayName"].as_str().map(str::to_string),
        })
    }

    pub fn list_files(&self, token: &str) -> Result<Vec<DriveFile>> {
        let mut all = Vec::new();
        let mut page_token: Option<String> = None;
        let client = self.http()?;
        loop {
            let mut url = reqwest::Url::parse(&format!("{}/files", self.api_base))?;
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("spaces", "appDataFolder");
                q.append_pair("q", "trashed = false");
                q.append_pair("fields", &format!("nextPageToken,files({DRIVE_FIELDS})"));
                q.append_pair("pageSize", "1000");
                if let Some(pt) = &page_token {
                    q.append_pair("pageToken", pt);
                }
            }
            let resp = client.get(url).bearer_auth(token).send()?;
            let body: Value = Self::check_status(resp)?.json()?;
            if let Some(arr) = body["files"].as_array() {
                for obj in arr {
                    if let Some(f) = parse_drive_file(obj) {
                        all.push(f);
                    }
                }
            }
            match body["nextPageToken"].as_str().filter(|s| !s.is_empty()) {
                Some(next) => page_token = Some(next.to_string()),
                None => break,
            }
        }
        Ok(all)
    }

    pub fn put_json_file(
        &self,
        token: &str,
        name: &str,
        json_bytes: &[u8],
        props: &[(&str, &str)],
        existing_id: Option<&str>,
    ) -> Result<DriveFile> {
        let mut app_props = serde_json::Map::new();
        for (k, v) in props {
            app_props.insert((*k).to_string(), json!(*v));
        }
        let mut meta = serde_json::Map::new();
        meta.insert("name".into(), json!(name));
        meta.insert("mimeType".into(), json!("application/json"));
        meta.insert("appProperties".into(), Value::Object(app_props));
        if existing_id.is_none() {
            meta.insert("parents".into(), json!(["appDataFolder"]));
        }
        let meta_bytes = serde_json::to_vec(&Value::Object(meta))?;

        let boundary = format!("bitchord_drive_{}", random_hex(8));
        let mut body = Vec::with_capacity(meta_bytes.len() + json_bytes.len() + 256);
        write!(
            body,
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n"
        )?;
        body.extend_from_slice(&meta_bytes);
        write!(
            body,
            "\r\n--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n"
        )?;
        body.extend_from_slice(json_bytes);
        write!(body, "\r\n--{boundary}--\r\n")?;

        let endpoint = match existing_id {
            Some(id) => format!(
                "{}/files/{}?uploadType=multipart&fields={DRIVE_FIELDS}",
                self.upload_base, id
            ),
            None => format!(
                "{}/files?uploadType=multipart&fields={DRIVE_FIELDS}",
                self.upload_base
            ),
        };
        let client = self.http()?;
        let builder = if existing_id.is_some() {
            client.patch(endpoint)
        } else {
            client.post(endpoint)
        };
        let resp = builder
            .bearer_auth(token)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()?;
        let val: Value = Self::check_status(resp)?.json()?;
        parse_drive_file(&val).context("Drive upload reply missing file record")
    }

    pub fn download_bytes(&self, token: &str, file_id: &str) -> Result<Vec<u8>> {
        let url = format!("{}/files/{}?alt=media", self.api_base, file_id);
        let resp = self.http()?.get(url).bearer_auth(token).send()?;
        let resp = Self::check_status(resp)?;
        if let Some(len) = resp.content_length() {
            ensure!(len <= MAX_DOWNLOAD_BYTES, "Drive file exceeds 32 MiB limit");
        }
        let bytes = resp.bytes()?;
        ensure!(
            bytes.len() as u64 <= MAX_DOWNLOAD_BYTES,
            "Drive file exceeds 32 MiB limit"
        );
        Ok(bytes.to_vec())
    }

    pub fn delete_file(&self, token: &str, file_id: &str) -> Result<()> {
        let url = format!("{}/files/{}", self.api_base, file_id);
        let resp = self.http()?.delete(url).bearer_auth(token).send()?;
        if resp.status().as_u16() == 404 {
            return Ok(());
        }
        Self::check_status(resp)?;
        Ok(())
    }

    pub fn refresh_devices(&self, token: &str) -> Result<Vec<RemoteDevice>> {
        let files = self.list_files(token)?;
        let mut out = Vec::new();
        for f in &files {
            let is_manifest = f.properties.get("kind").map(String::as_str) == Some("device")
                || (f.name.starts_with("device-") && f.name.ends_with(".json"));
            if !is_manifest {
                continue;
            }
            let Ok(raw) = self.download_bytes(token, &f.id) else {
                continue;
            };
            let Ok(m) = serde_json::from_slice::<DeviceManifest>(&raw) else {
                continue;
            };
            let snap_size = m
                .snapshot_file_id
                .as_ref()
                .and_then(|sid| files.iter().find(|sf| &sf.id == sid))
                .map_or(f.size_bytes, |sf| sf.size_bytes.saturating_add(f.size_bytes));
            out.push(RemoteDevice {
                device_id: m.device_id.clone(),
                name: if m.name.trim().is_empty() {
                    m.device_id.clone()
                } else {
                    m.name.clone()
                },
                updated_at: m.updated_at,
                track_count: m.track_count,
                playlist_count: m.playlist_count,
                plays_total: m.plays_total,
                size_bytes: snap_size,
                manifest_file_id: f.id.clone(),
                modified_at: f.modified_at.clone(),
                manifest: m,
            });
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    pub fn sync_now(
        &self,
        token: &str,
        db: &Library,
        prefs: &mut DrivePrefs,
    ) -> Result<(SyncOutcome, Vec<RemoteDevice>)> {
        let files = self.list_files(token)?;
        if prefs.identity.device_id.is_none() {
            prefs.identity.device_id = Some(random_hex(8));
        }
        let mut dev_id = prefs.identity.device_id.clone().unwrap_or_default();
        let manifest_name = format!("device-{dev_id}.json");
        let existing_manifest = files.iter().find(|f| f.name == manifest_name);

        // Guard against another install adopting this device_id (ReplaySync parity).
        let mut forked_to = None;
        if let Some(mf) = existing_manifest
            && let Ok(raw) = self.download_bytes(token, &mf.id)
            && let Ok(remote_m) = serde_json::from_slice::<DeviceManifest>(&raw)
            && !remote_m.owner_install.is_empty()
            && remote_m.owner_install != prefs.identity.install_id
            && Some(&mf.modified_at) != prefs.identity.adopted_manifest_at.as_ref()
        {
            dev_id = random_hex(8);
            prefs.identity.device_id = Some(dev_id.clone());
            prefs.identity.adopted_manifest_at = None;
            let new_name = format!("{} (2)", prefs.identity.device_name);
            prefs.identity.device_name = new_name.clone();
            prefs.forked_to = Some(new_name.clone());
            forked_to = Some(new_name);
        }

        let snap_name = format!("snapshot-{dev_id}.json");
        let manifest_name = format!("device-{dev_id}.json");
        let existing_snap_id = files
            .iter()
            .find(|f| f.name == snap_name)
            .map(|f| f.id.as_str());
        let existing_manifest_id = files
            .iter()
            .find(|f| f.name == manifest_name)
            .map(|f| f.id.as_str());

        let now = now_epoch_secs();
        let snap = CloudSnapshot {
            format: "BitChord Drive Snapshot".into(),
            version: 1,
            device_id: dev_id.clone(),
            device_name: prefs.identity.device_name.clone(),
            created_at: now,
            library: db.clone(),
        };
        let snap_bytes = serde_json::to_vec(&snap)?;
        let content_sha256 = format!("{:x}", Sha256::digest(&snap_bytes));
        let snap_file = self.put_json_file(
            token,
            &snap_name,
            &snap_bytes,
            &[("kind", "snapshot"), ("deviceId", &dev_id)],
            existing_snap_id,
        )?;

        let plays_total: u64 = db.tracks.iter().map(|t| u64::from(t.plays)).sum();
        let manifest = DeviceManifest {
            schema: 1,
            device_id: dev_id.clone(),
            name: prefs.identity.device_name.clone(),
            owner_install: prefs.identity.install_id.clone(),
            updated_at: now,
            version_name: env!("CARGO_PKG_VERSION").into(),
            snapshot_file_id: Some(snap_file.id),
            content_sha256,
            track_count: db.tracks.len(),
            playlist_count: db.lists.len(),
            plays_total,
        };
        let manifest_bytes = serde_json::to_vec(&manifest)?;
        let saved_manifest = self.put_json_file(
            token,
            &manifest_name,
            &manifest_bytes,
            &[("kind", "device"), ("deviceId", &dev_id)],
            existing_manifest_id,
        )?;
        prefs.identity.adopted_manifest_at = Some(saved_manifest.modified_at);
        prefs.last_sync_epoch = now;
        prefs.last_error = None;
        prefs.needs_sign_in = false;

        let devices = self.refresh_devices(token)?;
        let peer_plays: u64 = devices
            .iter()
            .filter(|d| d.device_id != dev_id)
            .map(|d| d.plays_total)
            .sum();
        let outcome = SyncOutcome {
            device_id: dev_id,
            uploaded_bytes: snap_bytes.len() + manifest_bytes.len(),
            remote_devices: devices.len(),
            peer_plays,
            forked_to,
        };
        Ok((outcome, devices))
    }

    pub fn restore_device(
        &self,
        token: &str,
        device: &RemoteDevice,
        current: &Library,
        preserve_local_files: bool,
        prefs: &mut DrivePrefs,
    ) -> Result<Library> {
        let snap_id = device
            .manifest
            .snapshot_file_id
            .as_deref()
            .context("Selected device snapshot is missing")?;
        let raw = self.download_bytes(token, snap_id)?;
        let snap: CloudSnapshot = serde_json::from_slice(&raw)?;
        ensure!(
            snap.version == 1 && snap.format == "BitChord Drive Snapshot",
            "Unsupported cloud snapshot format"
        );
        let remote_lib = snap.library.validated();

        let restored = if preserve_local_files {
            // Merge cloud preferences, EQ, theme, social settings, and pins onto existing Windows tracks.
            let mut merged = current.clone();
            merged.volume = remote_lib.volume;
            merged.speed = remote_lib.speed;
            merged.fade = remote_lib.fade;
            merged.smart_fade = remote_lib.smart_fade;
            merged.automix_advanced = remote_lib.automix_advanced;
            merged.automix_phrase_bars = remote_lib.automix_phrase_bars;
            merged.automix_artwork = remote_lib.automix_artwork;
            merged.eq = remote_lib.eq;
            merged.eq10 = remote_lib.eq10;
            merged.equalizer_enabled = remote_lib.equalizer_enabled;
            merged.equalizer_mode = remote_lib.equalizer_mode;
            merged.equalizer_tone_x = remote_lib.equalizer_tone_x;
            merged.equalizer_tone_y = remote_lib.equalizer_tone_y;
            merged.equalizer_focused = remote_lib.equalizer_focused;
            merged.equalizer_preset = remote_lib.equalizer_preset;
            merged.loudness_normalization = remote_lib.loudness_normalization;
            merged.light = remote_lib.light;
            merged.reduce = remote_lib.reduce;
            merged.motion = remote_lib.motion;
            merged.language = remote_lib.language;
            merged.prefer_music_only = remote_lib.prefer_music_only;
            merged.filter_non_music_audio = remote_lib.filter_non_music_audio;
            merged.dont_repeat_suggestions = remote_lib.dont_repeat_suggestions;
            merged.lyrics_offset = remote_lib.lyrics_offset;
            merged.animated_canvas = remote_lib.animated_canvas;
            merged.prioritize_spotify_canvas = remote_lib.prioritize_spotify_canvas;
            merged.validated()
        } else {
            remote_lib
        };

        prefs.identity.device_id = Some(device.device_id.clone());
        prefs.identity.device_name = device.name.clone();
        prefs.identity.adopted_manifest_at = Some(device.modified_at.clone());
        prefs.forked_to = None;

        // Re-claim ownership on the manifest so peers see this install took over.
        let mut updated_m = device.manifest.clone();
        updated_m.owner_install = prefs.identity.install_id.clone();
        updated_m.updated_at = now_epoch_secs();
        let bytes = serde_json::to_vec(&updated_m)?;
        let saved = self.put_json_file(
            token,
            &format!("device-{}.json", device.device_id),
            &bytes,
            &[("kind", "device"), ("deviceId", &device.device_id)],
            Some(&device.manifest_file_id),
        )?;
        prefs.identity.adopted_manifest_at = Some(saved.modified_at);
        Ok(restored)
    }

    pub fn rename_device(
        &self,
        token: &str,
        prefs: &mut DrivePrefs,
        new_name: &str,
        devices: &[RemoteDevice],
    ) -> Result<()> {
        let trimmed = new_name.trim();
        ensure!(!trimmed.is_empty(), "Enter a device name");
        prefs.identity.device_name = trimmed.to_string();
        if let Some(dev_id) = &prefs.identity.device_id
            && let Some(remote) = devices.iter().find(|d| &d.device_id == dev_id)
        {
            let mut m = remote.manifest.clone();
            m.name = trimmed.to_string();
            m.updated_at = now_epoch_secs();
            let bytes = serde_json::to_vec(&m)?;
            let saved = self.put_json_file(
                token,
                &format!("device-{dev_id}.json"),
                &bytes,
                &[("kind", "device"), ("deviceId", dev_id)],
                Some(&remote.manifest_file_id),
            )?;
            prefs.identity.adopted_manifest_at = Some(saved.modified_at);
        }
        Ok(())
    }

    pub fn remove_device(&self, token: &str, device: &RemoteDevice) -> Result<()> {
        if let Some(sid) = &device.manifest.snapshot_file_id {
            self.delete_file(token, sid)?;
        }
        self.delete_file(token, &device.manifest_file_id)?;
        Ok(())
    }
}

fn parse_drive_file(v: &Value) -> Option<DriveFile> {
    let id = v["id"].as_str()?.to_string();
    let mut properties = BTreeMap::new();
    if let Some(obj) = v["appProperties"].as_object() {
        for (k, val) in obj {
            if let Some(s) = val.as_str() {
                properties.insert(k.clone(), s.to_string());
            }
        }
    }
    let size_bytes = v["size"]
        .as_u64()
        .or_else(|| v["size"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0);
    Some(DriveFile {
        id,
        name: v["name"].as_str().unwrap_or_default().to_string(),
        md5: v["md5Checksum"].as_str().map(str::to_string),
        modified_at: v["modifiedTime"].as_str().unwrap_or_default().to_string(),
        size_bytes,
        properties,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;
    use std::{
        collections::HashMap,
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, Mutex},
        thread,
    };

    #[test]
    fn loopback_drive_sync_device_listing_and_merge_restore() {
        let store: Arc<Mutex<HashMap<String, (Value, Vec<u8>)>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let seq: Arc<Mutex<u32>> = Arc::new(Mutex::new(1));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_srv = stop.clone();
        let store_srv = store.clone();
        let seq_srv = seq.clone();

        let server = thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            while !stop_srv.load(std::sync::atomic::Ordering::Acquire) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                // On Windows an accepted stream can inherit the listener's nonblocking mode.
                // Wait for the entire request, including multipart bytes sent after the headers.
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut raw = Vec::new();
                loop {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = stream.read(&mut buf) else { break };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(end) = raw.windows(4).position(|x| x == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
                        let len = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if raw.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                let Some(end) = raw.windows(4).position(|x| x == b"\r\n\r\n") else {
                    continue;
                };
                let head = String::from_utf8_lossy(&raw[..end]).to_string();
                let body_bytes = &raw[end + 4..];
                let first_line = head.lines().next().unwrap_or_default();
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or_default();
                let path = parts.next().unwrap_or_default();
                assert!(head.to_ascii_lowercase().contains("authorization: bearer drive-test-token"));

                let (status, ctype, out_bytes): (&str, &str, Vec<u8>) = if path.starts_with("/about")
                {
                    (
                        "200 OK",
                        "application/json",
                        br#"{"user":{"emailAddress":"user@example.com","displayName":"BitChord Tester"}}"#.to_vec(),
                    )
                } else if method == "POST" || method == "PATCH" {
                    let body_str = String::from_utf8_lossy(body_bytes);
                    let meta_start = body_str.find('{').unwrap();
                    let meta_end = body_str[meta_start..].find("\r\n--").unwrap() + meta_start;
                    let meta: Value = serde_json::from_str(&body_str[meta_start..meta_end]).unwrap();
                    let payload_split = body_str[meta_end..].find("\r\n\r\n").unwrap() + meta_end + 4;
                    let payload_end = body_str[payload_split..].rfind("\r\n--").unwrap() + payload_split;
                    let file_bytes = body_str[payload_split..payload_end].as_bytes().to_vec();

                    let id = if method == "PATCH" {
                        path.trim_start_matches("/files/")
                            .split('?')
                            .next()
                            .unwrap()
                            .to_string()
                    } else {
                        let mut g = seq_srv.lock().unwrap();
                        let id = format!("file_{}", *g);
                        *g += 1;
                        id
                    };
                    let rec = json!({
                        "id": id,
                        "name": meta["name"],
                        "modifiedTime": "2026-12-14T18:30:00Z",
                        "size": file_bytes.len().to_string(),
                        "appProperties": meta["appProperties"]
                    });
                    let out = serde_json::to_vec(&rec).unwrap();
                    store_srv.lock().unwrap().insert(id, (rec, file_bytes));
                    ("200 OK", "application/json", out)
                } else if method == "GET" && path.contains("alt=media") {
                    let id = path.trim_start_matches("/files/").split('?').next().unwrap();
                    let guard = store_srv.lock().unwrap();
                    let bytes = guard.get(id).map(|x| x.1.clone()).unwrap_or_default();
                    ("200 OK", "application/json", bytes)
                } else if method == "GET" && path.starts_with("/files") {
                    let guard = store_srv.lock().unwrap();
                    let list: Vec<Value> = guard.values().map(|x| x.0.clone()).collect();
                    let out = serde_json::to_vec(&json!({ "files": list })).unwrap();
                    ("200 OK", "application/json", out)
                } else if method == "DELETE" && path.starts_with("/files/") {
                    let id = path.trim_start_matches("/files/").split('?').next().unwrap();
                    store_srv.lock().unwrap().remove(id);
                    ("204 No Content", "text/plain", Vec::new())
                } else {
                    ("404 Not Found", "text/plain", Vec::new())
                };
                let resp_head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    out_bytes.len()
                );
                let _ = stream.write_all(resp_head.as_bytes());
                let _ = stream.write_all(&out_bytes);
            }
        });

        let client = DriveClient::with_loopback_base(format!("http://{addr}"));
        let profile = client.fetch_profile("drive-test-token").unwrap();
        assert_eq!(profile.email.as_deref(), Some("user@example.com"));

        // Device A backs up its preferences & listening history.
        let mut db_a = Library::default();
        db_a.tracks.push(Track {
            title: "Cloud Song".into(),
            plays: 5,
            ..Default::default()
        });
        db_a.eq10[0] = 4.5;
        db_a.language = "ja".into();
        let mut prefs_a = DrivePrefs::default();
        prefs_a.identity.install_id = "install-a".into();
        prefs_a.identity.device_name = "Studio Desktop".into();
        let (outcome, devices) = client.sync_now("drive-test-token", &db_a, &mut prefs_a).unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(outcome.remote_devices, 1);
        assert_eq!(devices[0].name, "Studio Desktop");
        assert_eq!(devices[0].plays_total, 5);

        // Device B restores preferences while preserving its own local Windows tracks.
        let mut db_b = Library::default();
        db_b.tracks.push(Track {
            path: std::path::PathBuf::from(r"C:\Music\LocalTrack.flac"),
            title: "Local Track".into(),
            ..Default::default()
        });
        let mut prefs_b = DrivePrefs::default();
        prefs_b.identity.install_id = "install-b".into();
        let merged = client
            .restore_device("drive-test-token", &devices[0], &db_b, true, &mut prefs_b)
            .unwrap();
        assert_eq!(merged.tracks[0].title, "Local Track");
        assert_eq!(merged.eq10[0], 4.5);
        assert_eq!(merged.language, "ja");

        // Remove remote device cleanly removes both manifest and snapshot files.
        client.remove_device("drive-test-token", &devices[0]).unwrap();
        assert!(client.refresh_devices("drive-test-token").unwrap().is_empty());

        stop.store(true, std::sync::atomic::Ordering::Release);
        server.join().unwrap();
    }
}

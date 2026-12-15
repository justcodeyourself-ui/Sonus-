use anyhow::{Context, Result, ensure};
use percent_encoding::percent_decode_str;
use reqwest::blocking::Client;
use std::{
    io::Read,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use url::Url;

#[derive(Default)]
pub struct Progress {
    pub written: AtomicU64,
    pub total: AtomicU64,
    pub cancelled: AtomicBool,
}
impl Progress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release)
    }
    pub fn active(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
    }
}
pub struct Job {
    pub name: String,
    pub progress: Arc<Progress>,
    pub saved: bool,
}
#[derive(Clone)]
pub struct Access {
    pub root: Url,
    user: String,
    password: String,
}
#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub link: Url,
    pub folder: bool,
    pub bytes: Option<u64>,
}
#[derive(Default)]
pub struct Browser {
    pub address: String,
    pub username: String,
    pub password: String,
    pub access: Option<Access>,
    pub current: Option<Url>,
    pub entries: Vec<Item>,
    pub query: String,
    pub busy: bool,
    pub generation: u64,
    pub error: String,
}
fn safe_path(url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.query().is_none()
        && url.path().split('/').all(|segment| {
            percent_decode_str(segment)
                .decode_utf8()
                .is_ok_and(|s| s != ".." && s != "." && !s.contains(['\\', '/', '\0', '%']))
        })
}
impl Access {
    pub fn new(raw: &str, user: String, password: String) -> Result<Self> {
        let mut root = crate::audio::direct_url(raw)?;
        ensure!(
            safe_path(&root) && !user.contains(':'),
            "Use an HTTPS folder URL with no login, query or fragment"
        );
        if !root.path().ends_with('/') {
            root.path_segments_mut()
                .map_err(|_| anyhow::anyhow!("Expected a folder"))?
                .push("");
        }
        Ok(Self {
            root,
            user,
            password,
        })
    }
    pub fn allows(&self, target: &Url) -> bool {
        self.root.origin() == target.origin()
            && target.path().starts_with(self.root.path())
            && safe_path(target)
    }
    pub fn request(
        &self,
        client: &Client,
        method: reqwest::Method,
        url: Url,
    ) -> Result<reqwest::blocking::RequestBuilder> {
        ensure!(
            self.allows(&url),
            "The resource is outside the connected folder"
        );
        let req = client.request(method, url);
        Ok(if self.user.is_empty() {
            req
        } else {
            req.basic_auth(&self.user, Some(&self.password))
        })
    }
    pub fn list(&self, dir: Url) -> Result<Vec<Item>> {
        let client = Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(25))
            .build()?;
        self.list_with(dir, &client)
    }
    fn list_with(&self, dir: Url, client: &Client) -> Result<Vec<Item>> {
        let resp=self.request(client,reqwest::Method::from_bytes(b"PROPFIND")?,dir.clone())?.header("Depth","1")
       .header("Content-Type","application/xml; charset=utf-8")
       .body(r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:getcontentlength/></d:prop></d:propfind>"#)
       .send().map_err(|e|e.without_url())?;
        ensure!(
            resp.status().is_success(),
            "WebDAV returned HTTP {}. Check the folder address and sign-in.",
            resp.status().as_u16()
        );
        let mut xml = String::new();
        resp.take(8_388_609).read_to_string(&mut xml)?;
        ensure!(xml.len() <= 8_388_608, "Folder listing exceeds 8 MiB");
        self.parse(&dir, &xml)
    }
    fn parse(&self, dir: &Url, xml: &str) -> Result<Vec<Item>> {
        let doc = roxmltree::Document::parse_with_options(
            xml,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: 160000,
                ..Default::default()
            },
        )
        .context("Invalid WebDAV XML")?;
        ensure!(
            doc.root_element().has_tag_name(("DAV:", "multistatus")),
            "Expected a WebDAV multistatus response"
        );
        let mut out = vec![];
        let mut seen = std::collections::HashSet::new();
        for response in doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name(("DAV:", "response")))
        {
            let Some(href) = response
                .children()
                .find(|n| n.has_tag_name(("DAV:", "href")))
                .and_then(|n| n.text())
            else {
                continue;
            };
            let Ok(mut link) = dir.join(href.trim()) else {
                continue;
            };
            if !self.allows(&link) {
                continue;
            }
            let Some(rel) = link.path().strip_prefix(dir.path()) else {
                continue;
            };
            let rel = rel.trim_end_matches('/');
            if rel.is_empty() || rel.contains('/') {
                continue;
            }
            let name = percent_decode_str(rel).decode_utf8_lossy().to_string();
            let folder = response
                .descendants()
                .any(|n| n.has_tag_name(("DAV:", "collection")));
            if !folder && !crate::model::supported(Path::new(&name)) {
                continue;
            }
            if folder && !link.path().ends_with('/') {
                link.path_segments_mut().unwrap().push("");
            }
            if !seen.insert(link.clone()) {
                continue;
            }
            let bytes = response
                .descendants()
                .find(|n| n.has_tag_name(("DAV:", "getcontentlength")))
                .and_then(|n| n.text())
                .and_then(|s| s.parse().ok());
            out.push(Item {
                name,
                link,
                folder,
                bytes,
            })
        }
        out.sort_by_cached_key(|item| (!item.folder, item.name.to_lowercase()));
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn server() -> Access {
        Access::new("https://example.org/music", "account".into(), "".into()).unwrap()
    }
    #[test]
    fn boundary() {
        let a = server();
        assert_eq!(a.root.as_str(), "https://example.org/music/");
        for s in [
            "../outside",
            "/music2/a",
            "//elsewhere.test/a",
            "//example.org:9000/music/a",
            "/music/%2e%2e/out",
            "/music/a%2fb",
            "/music/a%5cb",
            "https://a@example.org/music/a",
            "/music/%252e%252e",
        ] {
            assert!(!a.allows(&a.root.join(s).unwrap()), "{s}")
        }
    }
    #[test]
    fn listing() {
        let a = server();
        let xml = r#"<d:multistatus xmlns:d="DAV:">
 <d:response><d:href>/music/</d:href></d:response>
 <d:response><d:href>/music/B%20A.flac</d:href><d:getcontentlength>345</d:getcontentlength></d:response>
 <d:response><d:href>Folder</d:href><d:collection/></d:response>
 <d:response><d:href>https://other.test/music/a.mp3</d:href></d:response>
 <d:response><d:href>data.zip</d:href></d:response></d:multistatus>"#;
        let list = a.parse(&a.root, xml).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].link.path(), "/music/Folder/");
        assert_eq!(list[1].name, "B A.flac");
        assert_eq!(list[1].bytes, Some(345))
    }
    #[test]
    fn disallow_dtd() {
        let a = server();
        assert!(a.parse(&a.root,r#"<!DOCTYPE d:multistatus [<!ENTITY label "data">]><d:multistatus xmlns:d="DAV:">&label;</d:multistatus>"#).is_err());
    }
}
#[cfg(test)]
mod local_https {
    use super::*;
    use std::{fs, io::Write, net::TcpListener, thread};
    // Key material is unique per test and deleted with the temporary folder.
    // The certificate is trusted only by this test client.
    #[test]
    #[ignore = "requires local silent codec fixtures"]
    fn library_stream_download() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let key = rcgen::KeyPair::generate()?;
        let cert = rcgen::CertificateParams::new(vec!["localhost".into(), "127.0.0.1".into()])?
            .self_signed(&key)?;
        let tls = Arc::new(
            rustls::ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )?,
        );
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .https_only(true)
            .add_root_certificate(reqwest::Certificate::from_der(cert.der())?)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let socket = TcpListener::bind(("127.0.0.1", 0))?;
        let server = Access::new(
            &format!("https://{}/music/", socket.local_addr()?),
            "test".into(),
            "test".into(),
        )?;
        let audio = fs::read("qa-output/codecs/silent.wav")?;
        let source = audio.clone();
        let handle = thread::spawn(move || -> Result<()> {
            for step in 0..3 {
                let (stream, _) = socket.accept()?;
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                let mut channel =
                    rustls::StreamOwned::new(rustls::ServerConnection::new(tls.clone())?, stream);
                let mut request = vec![];
                loop {
                    let mut block = [0; 2048];
                    let read = channel.read(&mut block)?;
                    ensure!(read > 0);
                    request.extend(&block[..read]);
                    if let Some(end) = request.windows(4).position(|x| x == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let head = String::from_utf8_lossy(&request).to_ascii_lowercase();
                ensure!(head.contains("authorization: basic dgvzddp0zxn0"));
                let (status, kind, bytes) = if step == 0 {
                    ensure!(head.starts_with("propfind /music/") && head.contains("depth: 1"));
                    ("207 Multi-Status","application/xml",format!(r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/music/silent.wav</d:href><d:getcontentlength>{}</d:getcontentlength></d:response></d:multistatus>"#,source.len()).into_bytes())
                } else {
                    ensure!(head.starts_with("get /music/silent.wav"));
                    ("200 OK", "audio/wav", source.clone())
                };
                write!(
                    channel,
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                )?;
                for chunk in bytes.chunks(4096) {
                    channel.write_all(chunk)?;
                }
                channel.flush()?;
            }
            Ok(())
        });
        let list = server.list_with(server.root.clone(), &client)?;
        assert_eq!(list.len(), 1);
        let p = root.join("saved.wav");
        let mut source = None;
        crate::audio::transfer_with(
            client.clone(),
            list[0].link.clone(),
            Some(server.clone()),
            Default::default(),
            None,
            |s| source = Some(s),
        )?;
        assert_eq!(source.unwrap().filter(|s| *s == 0.).count(), 176400);
        crate::audio::transfer_with(
            client,
            list[0].link.clone(),
            Some(server),
            Default::default(),
            Some(p.clone()),
            |_| panic!(),
        )?;
        assert_eq!(audio, fs::read(p)?);
        handle.join().unwrap()?;
        Ok(())
    }
}

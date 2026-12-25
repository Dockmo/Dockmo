//! Photo albums for the photo frame widget.
//!
//! An album is a list of folders on this PC and links the owner added. The
//! phone sends an album id and a number, never a path or an address, so it
//! can only see what the owner chose. Links are off by default; when on, this
//! PC (never the phone) loads them, only while a phone shows that album.
//! Pictures from links are kept in memory only. See docs/PRIVACY.md.

use crate::http::error;
use crate::state::{AppState, Shared};
use axum::extract::{Path, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use dockmo_core::permissions::{decide, Ability, Decision};
use dockmo_core::photos::{self as core, PhotoAlbum, Source, MAX_PHOTOS};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ureq::config::Config;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

const MAX_BYTES: u64 = 40 * 1024 * 1024;
const MAX_PAGE: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 6;
/// Pictures from links kept in memory, so several phones share one download.
const CACHE_BYTES: usize = 64 * 1024 * 1024;
const CACHE_FOR: Duration = Duration::from_secs(600);
const FOLDER_TTL: Duration = Duration::from_secs(30);
const LINK_TTL: Duration = Duration::from_secs(1800);
const RETRY_AFTER: Duration = Duration::from_secs(120);
/// Smaller pictures on a web page are icons, not photos.
const MIN_PAGE_PICTURE: usize = 5 * 1024;
const MAX_LOADS: usize = 4;
pub const DRIVE_HOST: &str = "www.googleapis.com";
/// Name of the Google Drive API key in secrets.toml.
pub const DRIVE_SECRET: &str = "photos_drive";

#[derive(Clone, Debug, PartialEq)]
enum Item {
    File(PathBuf),
    Url {
        url: String,
        /// Found on a page or in an answer rather than typed by the owner.
        found: bool,
        /// The host the owner typed. Only that one may be on the home network.
        own: Option<String>,
    },
    Drive {
        id: String,
        resource_key: String,
    },
    ICloud {
        host: String,
        token: String,
        guid: String,
        checksum: String,
    },
}

impl Item {
    fn key(&self) -> String {
        match self {
            Item::File(p) => p.display().to_string(),
            Item::Url { url, .. } => url.clone(),
            Item::Drive { id, .. } => format!("drive:{id}"),
            Item::ICloud { checksum, .. } => format!("icloud:{checksum}"),
        }
    }
}

struct Listing {
    album: PhotoAlbum,
    at: Instant,
    ttl: Duration,
    items: Arc<Vec<Item>>,
    /// One result per source: how many pictures, or why none.
    sources: Vec<(usize, &'static str)>,
}

impl Listing {
    /// "ok", or the first reason an empty album is empty.
    fn state(&self) -> &'static str {
        if !self.items.is_empty() {
            return "ok";
        }
        self.sources
            .iter()
            .map(|(_, s)| *s)
            .find(|s| *s != "ok")
            .unwrap_or("empty")
    }
}

struct Cached {
    key: String,
    at: Instant,
    mime: &'static str,
    bytes: Arc<Vec<u8>>,
}

#[derive(Default)]
pub struct Photos {
    listings: Mutex<HashMap<String, Listing>>,
    busy: Mutex<HashSet<String>>,
    cache: Mutex<VecDeque<Cached>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------- downloads ----------------

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_documentation()
                || v.is_multicast()
                || o[0] == 0
                || o[0] >= 240
                || dockmo_core::netpolicy::is_cgnat(v)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] & 0xFE) == 18))
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4() {
                return is_public(IpAddr::V4(v4));
            }
            // Global unicast only, without NAT64 and 6to4 (they can carry a
            // private IPv4 address).
            let s = v.segments();
            (s[0] & 0xE000) == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && s[1] < 0x0200)
        }
    }
}

/// Looks names up as usual but refuses local addresses, so a web page can't
/// make this PC open things on the home network.
#[derive(Debug)]
struct PublicOnly(DefaultResolver);

impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        if all.iter().any(|a| !is_public(a.ip())) {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(all)
    }
}

struct Got {
    status: u16,
    url: String,
    bytes: Vec<u8>,
}

/// One request, following up to 5 redirects by hand. `own_host` is the host
/// the owner typed: it may be on the home network. Every other host must be
/// a public address.
fn fetch(
    url: &str,
    own_host: Option<&str>,
    headers: &[(&str, &str)],
    body: Option<&Value>,
    limit: u64,
) -> Result<Got, &'static str> {
    crate::online::init_tls();
    let mut url = url.to_string();
    let first_host = core::host_of(&url).ok_or("unreachable")?;
    for _ in 0..6 {
        let host = core::host_of(&url).ok_or("unreachable")?;
        let own = own_host == Some(host.as_str());
        let mut b = Config::builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .timeout_connect(Some(Duration::from_secs(8)))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent("Mozilla/5.0 (compatible; Dockmo photo frame)");
        if !own {
            // A proxy would do the lookup itself, past the check above.
            if host.parse::<IpAddr>().is_ok_and(|ip| !is_public(ip)) || host == "localhost" {
                return Err("unreachable");
            }
        } else if host.parse::<IpAddr>().is_ok_and(|ip| !is_public(ip)) {
            b = b.proxy(None);
        }
        let cfg = b.build();
        let agent = if own {
            ureq::Agent::new_with_config(cfg)
        } else {
            ureq::Agent::with_parts(
                cfg,
                DefaultConnector::default(),
                PublicOnly(DefaultResolver::default()),
            )
        };
        // Keys go only to the host they are for.
        let send: &[(&str, &str)] = if host == first_host { headers } else { &[] };
        let result = match body {
            Some(v) => {
                let mut r = agent.post(&url).header("content-type", "text/plain");
                for (k, v) in send {
                    r = r.header(*k, *v);
                }
                r.send(v.to_string())
            }
            None => {
                let mut r = agent.get(&url);
                for (k, v) in send {
                    r = r.header(*k, *v);
                }
                r.call()
            }
        };
        let resp = result.map_err(|e| {
            tracing::debug!("photos: {host}: {e}");
            "unreachable"
        })?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let to = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .and_then(|l| core::join(&url, l))
                .ok_or("unreachable")?;
            if url.starts_with("https://") && !to.starts_with("https://") {
                return Err("unreachable");
            }
            url = to;
            continue;
        }
        let mut bytes = Vec::new();
        resp.into_body()
            .into_reader()
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "unreachable")?;
        if bytes.len() as u64 > limit {
            return Err("too_big");
        }
        return Ok(Got { status, url, bytes });
    }
    Err("unreachable")
}

fn ok(g: Got) -> Result<Got, &'static str> {
    match g.status {
        200..=299 => Ok(g),
        401 | 403 => Err("private"),
        404 | 410 => Err("not_found"),
        _ => Err("unreachable"),
    }
}

// ---------------- listing ----------------

fn scan(dir: &FsPath, deep: bool, depth: usize, out: &mut Vec<PathBuf>) {
    let mut subs = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if out.len() >= MAX_PHOTOS {
            return;
        }
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        // Hidden files, and app libraries that look like folders on a Mac.
        if name.starts_with('.') || name.ends_with(".photoslibrary") {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if m.is_dir() {
            subs.push(p);
        } else if m.is_file() && m.len() <= MAX_BYTES && is_picture_name(&name) {
            out.push(p);
        }
    }
    if deep && depth < MAX_DEPTH {
        subs.sort();
        for s in subs {
            scan(&s, deep, depth + 1, out);
        }
    }
}

fn is_picture_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| {
        matches!(
            e,
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "heic" | "heif"
        )
    })
}

fn urls(list: Vec<String>, own: Option<String>) -> Vec<Item> {
    list.into_iter()
        .map(|url| Item::Url {
            url,
            found: true,
            own: own.clone(),
        })
        .collect()
}

fn list_icloud(token: &str) -> Result<Vec<Item>, &'static str> {
    let mut host = core::icloud_host(token).ok_or("not_found")?;
    for _ in 0..3 {
        let g = fetch(
            &format!("https://{host}/{token}/sharedstreams/webstream"),
            None,
            &[],
            Some(&json!({ "streamCtag": null })),
            MAX_PAGE,
        )?;
        // 330 = "ask this other server".
        let moved = g.status == 330;
        let g = if moved { g } else { ok(g)? };
        let v: Value = serde_json::from_slice(&g.bytes).map_err(|_| "unreachable")?;
        if moved {
            let h = v["X-Apple-MMe-Host"].as_str().unwrap_or("");
            if !core::icloud_host_ok(h) {
                return Err("unreachable");
            }
            host = h.to_string();
            continue;
        }
        return Ok(core::icloud_photos(&v)
            .into_iter()
            .map(|(guid, checksum)| Item::ICloud {
                host: host.clone(),
                token: token.to_string(),
                guid,
                checksum,
            })
            .collect());
    }
    Err("unreachable")
}

fn drive_get(path: &str, key: &str, id: &str, rk: &str, limit: u64) -> Result<Got, &'static str> {
    let rk = format!("{id}/{rk}");
    let mut h = vec![("x-goog-api-key", key)];
    if !rk.ends_with('/') {
        h.push(("x-goog-drive-resource-keys", rk.as_str()));
    }
    let g = fetch(
        &format!("https://{DRIVE_HOST}/drive/v3/files{path}"),
        None,
        &h,
        None,
        limit,
    )?;
    // Google answers 400 to a key it doesn't know.
    if g.status == 400 {
        return Err("drive_key_bad");
    }
    ok(g)
}

fn list_drive(id: &str, folder: bool, rk: &str, key: &str) -> Result<Vec<Item>, &'static str> {
    if key.is_empty() {
        return Err("drive_key");
    }
    let item = |id: &str, resource_key: &str| Item::Drive {
        id: id.to_string(),
        resource_key: resource_key.to_string(),
    };
    if !folder {
        return Ok(vec![item(id, rk)]);
    }
    let mut out = Vec::new();
    let mut page = String::new();
    loop {
        let q = format!(
            "?q=%27{id}%27+in+parents+and+mimeType+contains+%27image%2F%27+and+trashed%3Dfalse\
             &orderBy=name_natural&pageSize=1000\
             &fields=nextPageToken,files(id,resourceKey)&supportsAllDrives=true\
             &includeItemsFromAllDrives=true{page}"
        );
        let g = drive_get(&q, key, id, rk, MAX_PAGE)?;
        let v: Value = serde_json::from_slice(&g.bytes).map_err(|_| "unreachable")?;
        for f in v["files"].as_array().into_iter().flatten() {
            if let Some(fid) = f["id"].as_str().filter(|s| {
                s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            }) {
                out.push(item(fid, f["resourceKey"].as_str().unwrap_or("")));
            }
        }
        match v["nextPageToken"].as_str() {
            Some(t) if out.len() < MAX_PHOTOS => {
                let t: String = t.bytes().map(|b| format!("%{b:02X}")).collect();
                page = format!("&pageToken={t}");
            }
            _ => return Ok(out),
        }
    }
}

fn list_web(url: &str) -> Result<Vec<Item>, &'static str> {
    let own = core::host_of(url);
    let g = ok(fetch(url, own.as_deref(), &[], None, MAX_BYTES)?)?;
    if core::sniff(&g.bytes).is_some() {
        return Ok(vec![Item::Url {
            url: url.to_string(),
            found: false,
            own,
        }]);
    }
    let text = String::from_utf8_lossy(&g.bytes);
    Ok(urls(core::page_pictures(&g.url, &text), own))
}

fn list_source(
    line: &str,
    deep: bool,
    online: bool,
    drive_key: &str,
) -> Result<Vec<Item>, &'static str> {
    let src = core::classify(line);
    if let Source::Folder(dir) = &src {
        if !FsPath::new(dir).is_dir() {
            return Err("folder");
        }
        let mut v = Vec::new();
        scan(FsPath::new(dir), deep, 0, &mut v);
        v.sort();
        return Ok(v.into_iter().map(Item::File).collect());
    }
    if !online {
        return Err("off");
    }
    match src {
        Source::Google(u) => {
            let g = ok(fetch(&u, None, &[], None, MAX_PAGE)?)?;
            let page = String::from_utf8_lossy(&g.bytes);
            Ok(urls(core::google_photos(&page), None))
        }
        Source::ICloud(t) => list_icloud(&t),
        Source::ICloudNew => Err("icloud_new"),
        Source::Drive {
            id,
            folder,
            resource_key,
        } => list_drive(&id, folder, &resource_key, drive_key),
        Source::Web(u) => list_web(&u),
        Source::Folder(_) | Source::Bad => Err("folder"),
    }
}

fn build(album: &PhotoAlbum, online: bool, drive_key: &str) -> Listing {
    let mut items: Vec<Item> = Vec::new();
    let mut sources = Vec::new();
    let mut ttl = FOLDER_TTL;
    for s in &album.sources {
        let link = !matches!(core::classify(s), Source::Folder(_));
        match list_source(s, album.subfolders, online, drive_key) {
            Ok(v) => {
                sources.push((v.len(), if v.is_empty() { "empty" } else { "ok" }));
                items.extend(v);
                if link {
                    ttl = LINK_TTL;
                }
            }
            Err(e) => sources.push((0, e)),
        }
    }
    // Something failed: look again soon, but don't hammer a link.
    if sources.iter().any(|(_, s)| *s != "ok") && ttl == LINK_TTL
        || sources.iter().any(|(_, s)| *s == "unreachable")
    {
        ttl = RETRY_AFTER;
    }
    items.truncate(MAX_PHOTOS);
    Listing {
        album: album.clone(),
        at: Instant::now(),
        ttl,
        items: Arc::new(items),
        sources,
    }
}

impl Photos {
    /// Forgets everything (settings changed).
    pub fn reset(&self) {
        lock(&self.listings).clear();
        lock(&self.cache).clear();
    }

    /// Loads the album if it is new or old. Blocking.
    fn refresh(&self, st: &AppState, album: &PhotoAlbum) {
        let fresh = |l: &Listing| l.album == *album && l.at.elapsed() < l.ttl;
        if lock(&self.listings).get(&album.id).is_some_and(fresh) {
            return;
        }
        if !lock(&self.busy).insert(album.id.clone()) {
            return; // Another phone is loading it.
        }
        struct Done<'a>(&'a Photos, &'a str);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                lock(&self.0.busy).remove(self.1);
            }
        }
        let _done = Done(self, &album.id);
        let online = st.lock().config.everyday.online.photos;
        let mut new = build(album, online, &st.integrations.secret(DRIVE_SECRET));
        // Settings changed while loading: the answer may be for the old ones.
        {
            let g = st.lock();
            let e = &g.config.everyday;
            if e.online.photos != online || !e.photo_albums.contains(album) {
                return;
            }
        }
        let mut g = lock(&self.listings);
        if let Some(old) = g.get(&album.id).filter(|l| l.album == *album) {
            // The internet is away: keep showing what we had.
            if new.items.is_empty() && new.state() == "unreachable" && !old.items.is_empty() {
                new.items = old.items.clone();
            }
        }
        g.insert(album.id.clone(), new);
    }

    fn info(&self, album: &PhotoAlbum) -> Value {
        match lock(&self.listings).get(&album.id) {
            Some(l) if l.album == *album => json!({
                "id": album.id, "name": album.name, "count": l.items.len(), "state": l.state(),
            }),
            _ => json!({ "id": album.id, "name": album.name, "count": 0, "state": "loading" }),
        }
    }

    /// Result per source, for the settings page.
    fn sources(&self, album: &PhotoAlbum) -> Value {
        match lock(&self.listings).get(&album.id) {
            Some(l) if l.album == *album => l
                .sources
                .iter()
                .map(|(n, s)| json!({ "count": n, "state": s }))
                .collect(),
            _ => json!([]),
        }
    }

    fn cached(&self, key: &str) -> Option<(&'static str, Arc<Vec<u8>>)> {
        let mut c = lock(&self.cache);
        c.retain(|e| e.at.elapsed() < CACHE_FOR);
        c.iter()
            .find(|e| e.key == key)
            .map(|e| (e.mime, e.bytes.clone()))
    }

    fn keep(&self, key: String, mime: &'static str, bytes: Arc<Vec<u8>>) {
        let mut c = lock(&self.cache);
        c.retain(|e| e.key != key);
        c.push_back(Cached {
            key,
            at: Instant::now(),
            mime,
            bytes,
        });
        while c.iter().map(|e| e.bytes.len()).sum::<usize>() > CACHE_BYTES {
            c.pop_front();
        }
    }
}

/// Topic value: what is known about each album, without loading anything.
pub fn topic_value(st: &AppState) -> Value {
    let albums = st.lock().config.everyday.photo_albums.clone();
    json!({ "albums": albums.iter().map(|a| st.ed.photos.info(a)).collect::<Vec<_>>() })
}

/// The album with this id; "" is the first one.
fn album(st: &AppState, id: &str) -> Option<PhotoAlbum> {
    let g = st.lock();
    let all = &g.config.everyday.photo_albums;
    if id.is_empty() {
        all.first().cloned()
    } else {
        all.iter().find(|a| a.id == id).cloned()
    }
}

/// A phone shows this album: load it and say how many pictures it has.
pub fn open(st: &AppState, a: &Value) -> Result<Value, String> {
    let id = a.get("album").and_then(Value::as_str).unwrap_or("");
    let Some(al) = album(st, id) else {
        return Ok(json!({ "id": id, "name": "", "count": 0, "state": "none" }));
    };
    st.ed.photos.refresh(st, &al);
    Ok(st.ed.photos.info(&al))
}

/// For the settings page: loads the album and reports on every source.
pub async fn check(st: Shared, id: String) -> Value {
    tokio::task::spawn_blocking(move || {
        let Some(al) = album(&st, &id) else {
            return json!({ "error": "no_album" });
        };
        st.ed.photos.refresh(&st, &al);
        let mut v = st.ed.photos.info(&al);
        v["sources"] = st.ed.photos.sources(&al);
        v
    })
    .await
    .unwrap_or_else(|_| json!({ "error": "failed" }))
}

// ---------------- pictures ----------------

fn load(st: &AppState, item: &Item) -> Result<(&'static str, Arc<Vec<u8>>), &'static str> {
    if let Item::File(p) = item {
        let m = std::fs::symlink_metadata(p).map_err(|_| "not_found")?;
        if !m.is_file() || m.len() > MAX_BYTES {
            return Err("not_found");
        }
        let b = std::fs::read(p).map_err(|_| "not_found")?;
        return Ok((core::sniff(&b).ok_or("not_a_picture")?, Arc::new(b)));
    }
    let key = item.key();
    if let Some(hit) = st.ed.photos.cached(&key) {
        return Ok(hit);
    }
    let bytes = match item {
        Item::Url { url, found, own } => {
            let b = ok(fetch(url, own.as_deref(), &[], None, MAX_BYTES)?)?.bytes;
            if *found && b.len() < MIN_PAGE_PICTURE {
                return Err("not_a_picture");
            }
            b
        }
        Item::Drive { id, resource_key } => {
            let key = st.integrations.secret(DRIVE_SECRET);
            drive_get(
                &format!("/{id}?alt=media&supportsAllDrives=true"),
                &key,
                id,
                resource_key,
                MAX_BYTES,
            )?
            .bytes
        }
        Item::ICloud {
            host,
            token,
            guid,
            checksum,
        } => {
            let g = ok(fetch(
                &format!("https://{host}/{token}/sharedstreams/webasseturls"),
                None,
                &[],
                Some(&json!({ "photoGuids": [guid] })),
                MAX_PAGE,
            )?)?;
            let v: Value = serde_json::from_slice(&g.bytes).map_err(|_| "unreachable")?;
            let url = core::icloud_asset(&v, checksum).ok_or("not_found")?;
            ok(fetch(&url, None, &[], None, MAX_BYTES)?)?.bytes
        }
        Item::File(_) => return Err("not_found"),
    };
    let mime = core::sniff(&bytes).ok_or("not_a_picture")?;
    let bytes = Arc::new(bytes);
    st.ed.photos.keep(key, mime, bytes.clone());
    Ok((mime, bytes))
}

static LOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(MAX_LOADS);

pub(crate) async fn respond(st: Shared, device_id: String, id: String, n: usize) -> Response {
    let allowed = {
        let g = st.lock();
        !g.config.paused
            && g.devices
                .get(&device_id)
                .is_some_and(|d| decide(&d.grants, Ability::Everyday) == Decision::Allow)
    };
    if !allowed {
        return error(StatusCode::FORBIDDEN, "not_allowed");
    }
    let Ok(_slot) = LOADS.acquire().await else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "busy");
    };
    let got = tokio::task::spawn_blocking(move || {
        let al = album(&st, &id).ok_or("not_found")?;
        let find = || {
            lock(&st.ed.photos.listings)
                .get(&al.id)
                .filter(|l| l.album == al)
                .map(|l| l.items.clone())
        };
        let items = find().or_else(|| {
            st.ed.photos.refresh(&st, &al);
            find()
        });
        let items = items.ok_or("not_found")?;
        load(&st, items.get(n).ok_or("not_found")?)
    })
    .await
    .unwrap_or(Err("failed"));
    match got {
        Ok((mime, bytes)) => {
            let mut r = Response::new(axum::body::Body::from(bytes.as_ref().clone()));
            r.headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static(mime));
            r
        }
        Err("not_found") => error(StatusCode::NOT_FOUND, "not_found"),
        Err("not_a_picture") => error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_a_picture"),
        Err(e) => error(StatusCode::BAD_GATEWAY, e),
    }
}

/// `/api/photo/{album}/{n}` for paired phones. The first album is "-".
pub async fn lan_photo(
    State(st): State<Shared>,
    Path((id, n)): Path<(String, usize)>,
    headers: HeaderMap,
) -> Response {
    let Some((device, _)) = crate::lan::device_of(&st, &headers) else {
        return error(StatusCode::UNAUTHORIZED, "not_paired");
    };
    respond(st, device, album_arg(id), n).await
}

/// The same for Desk View, which rides on the settings login.
pub async fn desk_photo(
    State(st): State<Shared>,
    Path((id, n)): Path<(String, usize)>,
) -> Response {
    let Some(device) = crate::desk::device_id(&st) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "too_many_devices").into_response();
    };
    respond(st, device, album_arg(id), n).await
}

fn album_arg(id: String) -> String {
    if id == "-" {
        String::new()
    } else {
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];

    fn state() -> (Shared, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        let st = AppState::load(d.path().into(), "pc".into(), 0).unwrap();
        (st, d)
    }

    fn set(st: &AppState, sources: Vec<String>, online: bool) -> PhotoAlbum {
        let al = PhotoAlbum {
            id: "a".into(),
            name: "A".into(),
            sources,
            subfolders: true,
        };
        let mut g = st.lock();
        g.config.everyday.photo_albums = vec![al.clone()];
        g.config.everyday.online.photos = online;
        al
    }

    /// A tiny web server on loopback: path -> (status line extras, body).
    fn serve(pages: Vec<(&'static str, String, Vec<u8>)>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut s = s;
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split(' ').nth(1).unwrap_or("").to_string();
                let (head, body) = pages
                    .iter()
                    .find(|(p, _, _)| *p == path)
                    .map(|(_, h, b)| (h.clone(), b.clone()))
                    .unwrap_or(("404 Not Found".into(), vec![]));
                let _ = write!(
                    s,
                    "HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        port
    }

    #[test]
    fn folders_and_subfolders() {
        let (st, d) = state();
        let pics = d.path().join("pics");
        std::fs::create_dir_all(pics.join("2025")).unwrap();
        std::fs::create_dir_all(pics.join(".hidden")).unwrap();
        std::fs::write(pics.join("b.JPG"), JPG).unwrap();
        std::fs::write(pics.join("a.png"), b"not a picture").unwrap();
        std::fs::write(pics.join("notes.txt"), "x").unwrap();
        std::fs::write(pics.join("2025/c.jpg"), JPG).unwrap();
        std::fs::write(pics.join(".hidden/d.jpg"), JPG).unwrap();
        let al = set(&st, vec![pics.display().to_string()], false);
        let v = open(&st, &json!({})).unwrap();
        assert_eq!(
            (v["count"].as_u64(), v["state"].as_str()),
            (Some(3), Some("ok"))
        );
        assert!(!v.to_string().contains("pics"), "paths stay on the PC");
        let items = lock(&st.ed.photos.listings)["a"].items.clone();
        // Sorted: 2025/c.jpg, a.png, b.JPG. The fake picture is refused.
        assert!(load(&st, &items[0]).is_ok());
        assert_eq!(load(&st, &items[1]).unwrap_err(), "not_a_picture");
        assert_eq!(load(&st, &items[2]).unwrap().0, "image/jpeg");
        let mut flat = al;
        flat.subfolders = false;
        assert_eq!(build(&flat, false, "").items.len(), 2);
    }

    #[test]
    fn links_need_the_switch_and_a_key() {
        let (st, _d) = state();
        set(&st, vec!["http://127.0.0.1:1/x.jpg".into()], false);
        assert_eq!(open(&st, &json!({ "album": "a" })).unwrap()["state"], "off");
        assert_eq!(
            open(&st, &json!({ "album": "zz" })).unwrap()["state"],
            "none"
        );
        set(
            &st,
            vec!["https://drive.google.com/drive/folders/abc".into()],
            true,
        );
        st.ed.photos.reset();
        assert_eq!(open(&st, &json!({})).unwrap()["state"], "drive_key");
        set(
            &st,
            vec!["https://photos.icloud.com/shared/album/x".into()],
            true,
        );
        assert_eq!(open(&st, &json!({})).unwrap()["state"], "icloud_new");
    }

    #[test]
    fn own_server_works_but_pages_cannot_reach_the_home_network() {
        let big: Vec<u8> = JPG.iter().copied().cycle().take(9000).collect();
        let page = b"<img src='/one.jpg'><img src='http://localhost:9/two.jpg'>\
            <img src='http://192.168.0.1/three.jpg'>"
            .to_vec();
        let port = serve(vec![
            ("/", "200 OK".into(), page),
            ("/one.jpg", "200 OK".into(), big.clone()),
            ("/pic", "200 OK".into(), big),
            (
                "/jump",
                "302 Found\r\nlocation: http://localhost:9/x.jpg".into(),
                vec![],
            ),
        ]);
        let (st, _d) = state();
        let base = format!("http://127.0.0.1:{port}");
        set(&st, vec![format!("{base}/"), format!("{base}/pic")], true);
        let v = open(&st, &json!({})).unwrap();
        assert_eq!(v["count"], 4);
        let items = lock(&st.ed.photos.listings)["a"].items.clone();
        assert!(load(&st, &items[0]).is_ok());
        assert_eq!(load(&st, &items[1]).unwrap_err(), "unreachable");
        assert_eq!(load(&st, &items[2]).unwrap_err(), "unreachable");
        assert!(load(&st, &items[3]).is_ok());
        let own = Some("127.0.0.1");
        assert!(fetch(&format!("{base}/jump"), own, &[], None, 1000).is_err());
        assert!(fetch(&format!("{base}/pic"), None, &[], None, 10_000).is_err());
        assert_eq!(
            fetch(&format!("{base}/pic"), own, &[], None, 100).err(),
            Some("too_big")
        );
    }

    #[test]
    fn public_addresses() {
        for bad in [
            "10.0.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:192.168.1.1",
            "64:ff9b::a00:1",
            "2002:a00:1::",
        ] {
            assert!(!is_public(bad.parse().unwrap()), "{bad}");
        }
        for good in ["1.1.1.1", "142.250.1.1", "2606:4700::1111"] {
            assert!(is_public(good.parse().unwrap()), "{good}");
        }
    }
}

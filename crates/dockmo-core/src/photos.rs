//! Photo albums for the photo frame widget: what a source line means, and
//! the parsers for shared-album pages. No network code here.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_ALBUMS: usize = 24;
pub const MAX_SOURCES: usize = 20;
/// Pictures kept per album.
pub const MAX_PHOTOS: usize = 5000;

/// A named album: folders on this PC and links, in order. The phone learns
/// only the id and name.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PhotoAlbum {
    pub id: String,
    pub name: String,
    /// One folder path or http(s) link each.
    pub sources: Vec<String>,
    /// Also look in sub-folders.
    pub subfolders: bool,
}

impl PhotoAlbum {
    pub fn valid(&self) -> bool {
        !self.id.is_empty()
            && self.id.len() <= 32
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && !self.name.trim().is_empty()
            && self.name.chars().count() <= 40
            && self.sources.len() <= MAX_SOURCES
            && self
                .sources
                .iter()
                .all(|s| s.len() <= 2048 && classify(s) != Source::Bad)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Folder(String),
    /// A Google Photos shared-album link.
    Google(String),
    /// An iCloud Shared Album with its public website turned on.
    ICloud(String),
    /// The newer iCloud link format, which has no public way to read it.
    ICloudNew,
    /// A Google Drive folder or file shared with "anyone with the link".
    Drive {
        id: String,
        folder: bool,
        resource_key: String,
    },
    /// Any other link: a picture, or a page with pictures.
    Web(String),
    Bad,
}

/// Lower-case host of an http(s) URL, without user info or port.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let auth = rest.split(['/', '?', '#']).next()?;
    if auth.is_empty() || auth.contains('@') {
        return None;
    }
    let host = if auth.starts_with('[') {
        auth.split(']').next()?.trim_start_matches('[')
    } else {
        auth.split(':').next()?
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn token_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn query<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let q = url.split('#').next()?.split_once('?')?.1;
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}

/// The path segment after `name`.
fn after<'a>(path: &'a str, name: &str) -> Option<&'a str> {
    let mut it = path.split('/');
    it.find(|s| *s == name)?;
    it.next()
}

pub fn classify(line: &str) -> Source {
    let s = line.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return Source::Bad;
    }
    let lower = s.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return if s.contains("://") {
            Source::Bad
        } else {
            Source::Folder(s.to_string())
        };
    }
    // Scheme in lower case, the rest as typed.
    let cut = s.find("://").unwrap_or(0);
    let url = format!("{}{}", lower[..cut].to_owned(), &s[cut..]);
    let Some(host) = host_of(&url).filter(|_| !url.contains(char::is_whitespace)) else {
        return Source::Bad;
    };
    let path = url.split(['?', '#']).next().unwrap_or("");
    match host.as_str() {
        "photos.app.goo.gl" => Source::Google(url),
        "photos.google.com" if path.contains("/share/") => Source::Google(url),
        // The owner's own library page needs a sign-in.
        "photos.google.com" => Source::Bad,
        "photos.icloud.com" => Source::ICloudNew,
        "www.icloud.com" | "icloud.com" | "share.icloud.com" => {
            let token = url
                .split_once('#')
                .map(|(_, t)| t.split(';').next().unwrap_or(""))
                .unwrap_or("");
            if path.contains("/sharedalbum") && token_ok(token) && token.len() > 3 {
                Source::ICloud(token.to_string())
            } else {
                Source::ICloudNew
            }
        }
        "drive.google.com" => {
            let resource_key = query(&url, "resourcekey")
                .filter(|k| token_ok(k))
                .unwrap_or("")
                .to_string();
            let (id, folder) = if let Some(id) = after(path, "folders") {
                (id, true)
            } else if let Some(id) = after(path, "d").or_else(|| query(&url, "id")) {
                (id, false)
            } else {
                return Source::Bad;
            };
            if !token_ok(id) {
                return Source::Bad;
            }
            Source::Drive {
                id: id.to_string(),
                folder,
                resource_key,
            }
        }
        _ => Source::Web(url),
    }
}

// ---------------- Google Photos ----------------

/// Picture addresses in a shared-album page, in album order.
pub fn google_photos(page: &str) -> Vec<String> {
    const START: &str = "https://lh3.googleusercontent.com/pw/";
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for part in page.split(START).skip(1) {
        let id: String = part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        if id.len() >= 20 && seen.insert(id.clone()) && out.len() < MAX_PHOTOS {
            // Fits the picture into 2048 px, enough for a phone or tablet.
            out.push(format!("{START}{id}=w2048-h2048"));
        }
    }
    out
}

// ---------------- iCloud Shared Albums ----------------

/// The server that holds a shared album, from its link token.
pub fn icloud_host(token: &str) -> Option<String> {
    let digit = |c: u8| -> Option<u32> {
        Some(match c {
            b'0'..=b'9' => (c - b'0') as u32,
            b'A'..=b'Z' => (c - b'A') as u32 + 10,
            b'a'..=b'z' => (c - b'a') as u32 + 36,
            _ => return None,
        })
    };
    let b = token.as_bytes();
    let n = if *b.first()? == b'A' {
        digit(*b.get(1)?)?
    } else {
        digit(*b.get(1)?)? * 62 + digit(*b.get(2)?)?
    };
    Some(format!("p{n:02}-sharedstreams.icloud.com"))
}

/// Accepts a server name from an iCloud answer only if it is one of Apple's.
pub fn icloud_host_ok(h: &str) -> bool {
    h.strip_suffix("-sharedstreams.icloud.com")
        .is_some_and(token_ok)
}

/// (photo id, checksum of the size to show) for every picture.
pub fn icloud_photos(v: &Value) -> Vec<(String, String)> {
    let num = |v: &Value| -> u64 {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(0)
    };
    v["photos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["mediaAssetType"].as_str() != Some("video"))
        .filter_map(|p| {
            let best = p["derivatives"]
                .as_object()?
                .values()
                .max_by_key(|d| num(&d["width"]) * num(&d["height"]))?;
            Some((
                p["photoGuid"].as_str()?.to_string(),
                best["checksum"].as_str()?.to_string(),
            ))
        })
        .take(MAX_PHOTOS)
        .collect()
}

/// The download address of one picture from a `webasseturls` answer.
pub fn icloud_asset(v: &Value, checksum: &str) -> Option<String> {
    let it = &v["items"][checksum];
    let host = it["url_location"].as_str()?;
    let path = it["url_path"].as_str()?;
    let ok = host
        .strip_suffix(".icloud-content.com")
        .or_else(|| host.strip_suffix(".icloud.com"))
        .is_some_and(|h| {
            h.chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
        });
    (ok && path.starts_with('/')).then(|| format!("https://{host}{path}"))
}

// ---------------- any page ----------------

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name).map(|i| i + from) {
        from = i + name.len();
        let rest = lower[from..].trim_start();
        if !(i > 0 && b[i - 1].is_ascii_whitespace() && rest.starts_with('=')) {
            continue;
        }
        let at = lower.len() - rest.len() + 1;
        let v = tag[at..].trim_start();
        let val = match v.chars().next()? {
            q @ ('"' | '\'') => v[1..].split(q).next()?,
            _ => v.split(|c: char| c.is_whitespace() || c == '>').next()?,
        };
        return Some(
            val.trim()
                .replace("&amp;", "&")
                .replace("&#38;", "&")
                .replace("&#x26;", "&"),
        );
    }
    None
}

/// Makes an address from a page absolute. Only http(s) results.
pub fn join(base: &str, link: &str) -> Option<String> {
    let link = link.split('#').next()?.trim();
    if link.is_empty() || link.contains(|c: char| c.is_control()) {
        return None;
    }
    let link = link.replace(' ', "%20");
    let lower = link.to_ascii_lowercase();
    let out = if lower.starts_with("http://") || lower.starts_with("https://") {
        link
    } else if link
        .split(['/', '?'])
        .next()
        .is_some_and(|s| s.contains(':'))
    {
        return None; // data:, javascript:, ...
    } else {
        let scheme_end = base.find("://")? + 3;
        let host_end = base[scheme_end..]
            .find(['/', '?', '#'])
            .map_or(base.len(), |i| i + scheme_end);
        let path = base[host_end..].split(['?', '#']).next().unwrap_or("");
        if link.starts_with("//") {
            format!("{}{link}", &base[..scheme_end - 2])
        } else if link.starts_with('/') {
            format!("{}{link}", &base[..host_end])
        } else {
            let dir = path.rfind('/').map_or("/", |i| &path[..=i]);
            format!("{}{dir}{link}", &base[..host_end])
        }
    };
    host_of(&out).map(|_| out)
}

fn looks_like_picture(url: &str) -> bool {
    let p = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".avif", ".heic"]
        .iter()
        .any(|e| p.ends_with(e))
}

/// The widest address in a `srcset`.
fn widest(srcset: &str) -> Option<String> {
    srcset
        .split(", ")
        .filter_map(|c| {
            let mut it = c.split_whitespace();
            let u = it.next()?.trim_end_matches(',');
            let w: f64 = it
                .next()
                .and_then(|d| d.trim_end_matches(['w', 'x', ',']).parse().ok())
                .unwrap_or(1.0);
            Some((u, w))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(u, _)| u.to_string())
}

/// Pictures on a web page or in a feed: linked full-size pictures if there
/// are several, else the pictures shown, else the page's preview picture.
pub fn page_pictures(base: &str, html: &str) -> Vec<String> {
    let (mut linked, mut shown, mut preview) = (Vec::new(), Vec::new(), Vec::new());
    for tag in html.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let (list, found) = match name.as_str() {
            "a" => (
                &mut linked,
                attr(tag, "href").filter(|u| looks_like_picture(u)),
            ),
            "enclosure" | "media:content" => (
                &mut linked,
                attr(tag, "url").filter(|u| {
                    looks_like_picture(u)
                        || attr(tag, "type").is_some_and(|t| t.starts_with("image/"))
                }),
            ),
            "img" => (
                &mut shown,
                attr(tag, "srcset")
                    .or_else(|| attr(tag, "data-srcset"))
                    .and_then(|s| widest(&s))
                    .or_else(|| attr(tag, "data-src"))
                    .or_else(|| attr(tag, "src")),
            ),
            "meta" if attr(tag, "property").is_some_and(|p| p.eq_ignore_ascii_case("og:image")) => {
                (&mut preview, attr(tag, "content"))
            }
            _ => continue,
        };
        if let Some(u) = found.and_then(|u| join(base, &u)) {
            let path = u.split('?').next().unwrap_or("").to_ascii_lowercase();
            if !path.ends_with(".svg") && list.len() < MAX_PHOTOS && !list.contains(&u) {
                list.push(u);
            }
        }
    }
    if linked.len() > 1 {
        linked
    } else if !shown.is_empty() {
        shown
    } else if !linked.is_empty() {
        linked
    } else {
        preview
    }
}

/// The picture type from its first bytes; anything else is refused, so a
/// page or script can never be passed to the phone as a picture.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.len() > 12 && &b[4..8] == b"ftyp" {
        match &b[8..12] {
            b"avif" | b"avis" => Some("image/avif"),
            b"heic" | b"heix" | b"heim" | b"heis" | b"mif1" | b"msf1" => Some("image/heic"),
            _ => None,
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sources_are_recognised() {
        assert_eq!(
            classify(" C:\\Pictures\\Trip "),
            Source::Folder("C:\\Pictures\\Trip".into())
        );
        assert!(matches!(
            classify("https://photos.app.goo.gl/AbC123"),
            Source::Google(_)
        ));
        assert!(matches!(
            classify("HTTPS://photos.google.com/share/AF1Q?key=x"),
            Source::Google(_)
        ));
        assert_eq!(classify("https://photos.google.com/u/0/"), Source::Bad);
        assert_eq!(
            classify("https://www.icloud.com/sharedalbum/#B0aBcDeFgHiJk"),
            Source::ICloud("B0aBcDeFgHiJk".into())
        );
        assert_eq!(
            classify("https://photos.icloud.com/shared/album/xyz"),
            Source::ICloudNew
        );
        assert_eq!(
            classify(
                "https://drive.google.com/drive/u/0/folders/1a-B_c?resourcekey=0-k&usp=sharing"
            ),
            Source::Drive {
                id: "1a-B_c".into(),
                folder: true,
                resource_key: "0-k".into()
            }
        );
        assert_eq!(
            classify("https://drive.google.com/file/d/1abc/view?usp=sharing"),
            Source::Drive {
                id: "1abc".into(),
                folder: false,
                resource_key: String::new()
            }
        );
        assert!(matches!(
            classify("http://cam.test/now.jpg"),
            Source::Web(_)
        ));
        for bad in [
            "",
            "file:///etc/passwd",
            "ftp://x.test/a",
            "https://u:p@x.test/a",
            "https://x.test/a b",
            "https://drive.google.com/drive/my-drive",
        ] {
            assert_eq!(classify(bad), Source::Bad, "{bad}");
        }
    }

    #[test]
    fn google_page() {
        let a = "AP1GczAAAAAAAAAAAAAAAAAAAAAA";
        let b = "AP1GczBBBBBBBBBBBBBBBBBBBBBB";
        let p = format!(
            r#"["x",["https://lh3.googleusercontent.com/pw/{a}",4000,3000]],["https://lh3.googleusercontent.com/pw/{a}=w600"],["https://lh3.googleusercontent.com/a/avatar"],["https://lh3.googleusercontent.com/pw/{b}\u003d"]"#
        );
        let v = google_photos(&p);
        assert_eq!(v.len(), 2);
        assert!(v[0].ends_with(&format!("{a}=w2048-h2048")));
        assert!(google_photos("<html>sign in</html>").is_empty());
    }

    #[test]
    fn icloud_answers() {
        assert_eq!(
            icloud_host("A5xyz").unwrap(),
            "p05-sharedstreams.icloud.com"
        );
        assert_eq!(
            icloud_host("B0Kxyz").unwrap(),
            "p20-sharedstreams.icloud.com"
        );
        assert!(icloud_host("").is_none());
        assert!(icloud_host_ok("p42-sharedstreams.icloud.com"));
        assert!(!icloud_host_ok("evil.test/-sharedstreams.icloud.com"));
        let v = json!({ "photos": [
            { "photoGuid": "g1", "derivatives": {
                "342": { "checksum": "small", "width": "342", "height": "256" },
                "2049": { "checksum": "big", "width": "2049", "height": "1536" } } },
            { "photoGuid": "g2", "mediaAssetType": "video", "derivatives": { "720p": { "checksum": "v" } } }
        ]});
        assert_eq!(icloud_photos(&v), vec![("g1".into(), "big".into())]);
        let a = json!({ "items": {
            "big": { "url_location": "cvws.icloud-content.com", "url_path": "/S/x?o=1" },
            "bad": { "url_location": "10.0.0.1/.icloud.com", "url_path": "/x" } } });
        assert_eq!(
            icloud_asset(&a, "big").unwrap(),
            "https://cvws.icloud-content.com/S/x?o=1"
        );
        assert!(icloud_asset(&a, "bad").is_none());
        assert!(icloud_asset(&a, "none").is_none());
    }

    #[test]
    fn pages() {
        let base = "https://x.test/a/b.html?q=1";
        let j = |l| join(base, l);
        assert_eq!(j("c.jpg").unwrap(), "https://x.test/a/c.jpg");
        assert_eq!(j("/c.jpg").unwrap(), "https://x.test/c.jpg");
        assert_eq!(j("//y.test/c.jpg").unwrap(), "https://y.test/c.jpg");
        assert_eq!(
            join("https://x.test", "c.jpg").unwrap(),
            "https://x.test/c.jpg"
        );
        assert!(j("data:image/png;base64,AA").is_none());
        assert!(j("javascript:alert(1)").is_none());

        let shown = r#"<meta property="og:image" content="/og.jpg"><img alt="é" src="small.jpg" srcset="m.jpg 800w, l.jpg?a=1&amp;b=2 1600w"><img src='logo.svg'><IMG data-src=lazy.webp>"#;
        assert_eq!(
            page_pictures(base, shown),
            [
                "https://x.test/a/l.jpg?a=1&b=2",
                "https://x.test/a/lazy.webp"
            ]
        );
        let listing = r#"<a href="1.JPG">1</a><a href="2.png">2</a><a href="x.txt">x</a><img src="icon.png">"#;
        assert_eq!(
            page_pictures("http://nas.test/p/", listing),
            ["http://nas.test/p/1.JPG", "http://nas.test/p/2.png"]
        );
        assert_eq!(
            page_pictures(base, r#"<meta property="og:image" content="/og.jpg">"#),
            ["https://x.test/og.jpg"]
        );
        assert!(page_pictures(base, "<img src=\"").is_empty());
    }

    #[test]
    fn only_pictures_pass() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(
            sniff(b"\x00\x00\x00\x18ftypheic\x00\x00"),
            Some("image/heic")
        );
        assert_eq!(sniff(b"<html>"), None);
        assert_eq!(sniff(b"<svg xmlns="), None);
        assert_eq!(sniff(b""), None);
    }
}

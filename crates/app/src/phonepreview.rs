//! A web page's preview for the phone's Add a link sheet: what the page itself says it is — its
//! title, description, site name, canonical address, preview picture and icon — read from its
//! `<title>`, Open Graph, description, canonical and icon tags, together with the answer's own
//! `Content-Type`, `Content-Length` and `Content-Disposition` headers.
//!
//! Nothing here makes a value up: a field the page doesn't state stays empty, and a page that
//! states nothing has no preview. The page is read with MDM's own engine (its TLS, proxies and
//! options), bounded in bytes and time, and only when its address is a site on the internet —
//! never this phone's own network (loopback, private or link-local addresses, local names). The
//! page's scripts are never run, and a non-HTML answer (a file) is never downloaded: its headers
//! alone describe it.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use url::Url;

/// The most of a page read for its preview: its head is in the first kilobytes, and a longer
/// page is previewed from what came.
pub const MAX_BYTES: u64 = 256 * 1024;

/// How long the page may take to answer before the preview is given up (the request cancelled).
pub const TIMEOUT: Duration = Duration::from_secs(8);

/// The most bytes a preview picture (og:image or favicon) may be: a thumbnail, never the file.
pub const MAX_IMAGE_BYTES: u64 = 2 * 1024 * 1024;

/// How long a preview picture may take before its fetch is given up.
pub const IMAGE_TIMEOUT: Duration = Duration::from_secs(8);

/// The most characters a preview's title, description and site name show.
const TITLE_CHARS: usize = 120;
const DESCRIPTION_CHARS: usize = 240;
const SITE_CHARS: usize = 60;

/// The most characters kept for a canonical/image/icon address and for a header file name.
const URL_MAX_CHARS: usize = 1024;
const FILE_NAME_CHARS: usize = 160;

/// With no Content-Type, the first bytes read to tell HTML from a file (the head's start).
const SNIFF_PREFIX: u64 = 8 * 1024;

/// A decoded preview picture is shrunk to this many pixels on its longest side.
const THUMB_PX: u32 = 480;

/// What a page says about itself ([`parse`], [`parse_at`]) and what its answer's headers say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    /// Its title: `og:title`, else `twitter:title`, else `<title>`.
    pub title: Option<String>,
    /// Its description: `og:description`, else `description`, else `twitter:description`.
    pub description: Option<String>,
    /// Its site's name: `og:site_name`, else `application-name`.
    pub site: Option<String>,
    /// `<link rel="canonical">` resolved against the page's final URL; absolute http/https, no
    /// credentials/fragment.
    pub canonical: Option<String>,
    /// og:image / og:image:url / og:image:secure_url / twitter:image resolved absolute
    /// http/https URL.
    pub image: Option<String>,
    /// `<link rel="icon">` / shortcut icon / apple-touch-icon href resolved absolute
    /// http/https URL.
    pub favicon: Option<String>,
    /// MIME essence from the response's Content-Type header, lowercase, without parameters
    /// (e.g. "text/html", "application/pdf").
    pub content_type: Option<String>,
    /// Content-Length response header when present and a valid u64 (raw header value, never
    /// invented).
    pub content_length: Option<u64>,
    /// Sanitized file name from Content-Disposition (filename / filename*), when present.
    pub file_name: Option<String>,
}

impl Preview {
    /// Whether the page and its answer stated nothing at all.
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.description.is_none()
            && self.site.is_none()
            && self.canonical.is_none()
            && self.image.is_none()
            && self.favicon.is_none()
            && self.content_type.is_none()
            && self.content_length.is_none()
            && self.file_name.is_none()
    }
}

/// How long a preview read once is kept before its page is asked again.
pub const CACHE_TTL: Duration = Duration::from_secs(10 * 60);

/// The most previews kept at once: adding another drops the oldest.
const CACHE_MAX: usize = 16;

/// Previews read before, by address and time, so opening the sheet again or coming back to an
/// address doesn't ask the page a second time. The sheet's Reload forgets one at once.
#[derive(Default)]
pub struct Cache {
    entries: Vec<Entry>,
}

struct Entry {
    url: String,
    preview: Preview,
    at: Instant,
}

impl Cache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The preview read for `url` less than [`CACHE_TTL`] before `now`.
    pub fn get(&self, url: &Url, now: Instant) -> Option<Preview> {
        let key = url.as_str();
        self.entries
            .iter()
            .rev()
            .find(|e| e.url == key && now.saturating_duration_since(e.at) < CACHE_TTL)
            .map(|e| e.preview.clone())
    }

    /// Keep `preview` for `url`, replacing any entry for it; expired entries are dropped, and
    /// the oldest once [`CACHE_MAX`] are held.
    pub fn put(&mut self, url: &Url, preview: Preview, now: Instant) {
        let key = url.as_str();
        self.entries
            .retain(|e| e.url != key && now.saturating_duration_since(e.at) < CACHE_TTL);
        while self.entries.len() >= CACHE_MAX {
            self.entries.remove(0);
        }
        self.entries.push(Entry {
            url: key.to_owned(),
            preview,
            at: now,
        });
    }

    /// Forget `url`'s preview, so its page is asked again.
    pub fn forget(&mut self, url: &Url) {
        self.entries.retain(|e| e.url != url.as_str());
    }
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::new()))
}

/// The preview read for `url` within [`CACHE_TTL`], when there is one.
pub fn cached(url: &Url) -> Option<Preview> {
    cache().lock().ok()?.get(url, Instant::now())
}

/// Remember `preview` for `url`.
pub fn remember(url: &Url, preview: &Preview) {
    if let Ok(mut c) = cache().lock() {
        c.put(url, preview.clone(), Instant::now());
    }
}

/// Forget the preview read for `url`: its page is asked again (the sheet's Reload).
pub fn forget(url: &Url) {
    if let Ok(mut c) = cache().lock() {
        c.forget(url);
    }
}

/// Whether `url` may be asked for a preview: a web address to a site on the internet. Loopback,
/// private, link-local, carrier-grade NAT and reserved addresses, single-label names (a router,
/// this phone) and local names (`localhost`, `.local`, `.internal`, `.lan`, `.home.arpa`) are
/// refused: those are this phone's network, not the web.
pub fn allowed(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return public_ip(ip);
    }
    // A single name resolves on this phone's own network (a router, a printer, localhost).
    if !host.contains('.') {
        return false;
    }
    !host.ends_with(".local")
        && !host.ends_with(".internal")
        && !host.ends_with(".lan")
        && !host.ends_with(".localdomain")
        && !host.ends_with(".home.arpa")
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_v4(v4);
            }
            if v6 == Ipv6Addr::LOCALHOST || v6 == Ipv6Addr::UNSPECIFIED {
                return false;
            }
            let s = v6.segments();
            // fc00::/7 unique local, fe80::/10 link-local, ff00::/8 multicast.
            let reserved =
                (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 || (s[0] & 0xff00) == 0xff00;
            !reserved
        }
    }
}

fn public_v4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    let reserved = v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
        // 0.0.0.0/8 "this network".
        || o[0] == 0
        // 100.64.0.0/10 carrier-grade NAT (many carriers' own network).
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        // 198.18.0.0/15 benchmarking.
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        // 192.0.0.0/24 IETF protocol assignments.
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        // 240.0.0.0/4 reserved, including 255.255.255.255.
        || o[0] >= 240;
    !reserved
}

/// Read what the page says about itself. Only its own tags count: scripts aren't executed and a
/// `<meta>`, `<link>` or `<title>` inside one is ignored. Relative addresses (canonical, image,
/// icon) stay empty because no base address is known; use [`parse_at`] for a fetched page.
#[cfg(test)]
pub fn parse(page: &str) -> Preview {
    parse_with(page, None)
}

/// Read what the page says about itself, resolving relative canonical/image/icon addresses
/// against `base` (the page's final URL after redirects).
pub fn parse_at(page: &str, base: &Url) -> Preview {
    parse_with(page, Some(base))
}

fn parse_with(page: &str, base: Option<&Url>) -> Preview {
    let mut metas: Vec<(String, String)> = Vec::new();
    let mut links: Vec<(String, String)> = Vec::new();
    let mut title_tag: Option<String> = None;
    let bytes = page.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(rel) = page[i..].find('<') else {
            break;
        };
        let start = i + rel;
        let rest = &page[start..];
        if let Some(after) = rest.strip_prefix("<!--") {
            match after.find("-->") {
                Some(end) => {
                    i = start + 4 + end + 3;
                    continue;
                }
                None => break,
            }
        }
        let Some(end) = tag_end(page, start) else {
            break;
        };
        let tag = &page[start + 1..end];
        i = end + 1;
        let (closing, body) = match tag.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, tag),
        };
        let name_len = body
            .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            .unwrap_or(body.len());
        let name = body[..name_len].to_ascii_lowercase();
        if closing {
            if name == "head" {
                break;
            }
            continue;
        }
        match name.as_str() {
            "meta" => {
                let attrs = attributes(&body[name_len..]);
                let get = |key: &str| {
                    attrs
                        .iter()
                        .find(|(k, v)| k == key && !v.is_empty())
                        .map(|(_, v)| v.clone())
                };
                if let Some(content) = get("content") {
                    for key in ["property", "name", "itemprop"] {
                        if let Some(key) = get(key) {
                            metas.push((key.to_ascii_lowercase(), content.clone()));
                        }
                    }
                }
            }
            "link" => {
                let attrs = attributes(&body[name_len..]);
                let rel = attrs
                    .iter()
                    .find(|(k, _)| k == "rel")
                    .map(|(_, v)| v.as_str());
                let href = attrs
                    .iter()
                    .find(|(k, _)| k == "href")
                    .map(|(_, v)| v.as_str());
                if let (Some(rel), Some(href)) = (rel, href) {
                    links.push((rel.to_owned(), href.to_owned()));
                }
            }
            "title" => {
                if title_tag.is_none() {
                    let from = end + 1;
                    match find_ci(&page[from..], "</title") {
                        Some(at) => {
                            let close = from + at;
                            title_tag = clean(&page[from..close], TITLE_CHARS);
                            // Skip past the closing tag.
                            i = match tag_end(page, close) {
                                Some(e) => e + 1,
                                None => bytes.len(),
                            };
                        }
                        None => {
                            title_tag = clean(&page[from..], TITLE_CHARS);
                            i = bytes.len();
                        }
                    }
                }
            }
            "script" | "style" | "noscript" | "template" => {
                let close = format!("</{name}");
                i = match find_ci(&page[i..], &close) {
                    Some(at) => match tag_end(page, i + at) {
                        Some(e) => e + 1,
                        None => bytes.len(),
                    },
                    None => bytes.len(),
                };
            }
            _ => {}
        }
    }
    let meta = |key: &str| {
        metas
            .iter()
            .find(|(k, v)| k == key && !v.is_empty())
            .map(|(_, v)| v.as_str())
    };
    let title = meta("og:title")
        .or_else(|| meta("twitter:title"))
        .and_then(|v| clean(v, TITLE_CHARS))
        .or(title_tag);
    let description = meta("og:description")
        .or_else(|| meta("description"))
        .or_else(|| meta("twitter:description"))
        .and_then(|v| clean(v, DESCRIPTION_CHARS));
    let site = meta("og:site_name")
        .or_else(|| meta("application-name"))
        .and_then(|v| clean(v, SITE_CHARS));
    let canonical = links
        .iter()
        .filter(|(rel, _)| rel_has_token(rel, "canonical"))
        .find_map(|(_, href)| resolve_ref(href, base));
    let image = [
        "og:image",
        "og:image:url",
        "og:image:secure_url",
        "twitter:image",
        "twitter:image:src",
    ]
    .iter()
    .find_map(|key| {
        metas
            .iter()
            .filter(|(k, _)| k == key)
            .find_map(|(_, v)| resolve_ref(v, base))
    });
    let favicon = favicon_url(&links, base);
    Preview {
        title,
        description,
        site,
        canonical,
        image,
        favicon,
        ..Preview::default()
    }
}

/// Whether a link's whitespace-separated `rel` tokens contain `token` (ASCII case-insensitive).
/// Tokens match whole: `apple-touch-icon` is not the token `icon`.
fn rel_has_token(rel: &str, token: &str) -> bool {
    rel.split_whitespace()
        .any(|t| t.eq_ignore_ascii_case(token))
}

/// The page's icon address: a plain `icon` / `shortcut icon` first (document order), then an
/// Apple touch icon; each group's first address that resolves to a safe http(s) URL wins.
fn favicon_url(links: &[(String, String)], base: Option<&Url>) -> Option<String> {
    let plain = links
        .iter()
        .filter(|(rel, _)| rel_has_token(rel, "icon"))
        .find_map(|(_, href)| resolve_ref(href, base));
    plain.or_else(|| {
        links
            .iter()
            .filter(|(rel, _)| {
                rel_has_token(rel, "apple-touch-icon")
                    || rel_has_token(rel, "apple-touch-icon-precomposed")
            })
            .find_map(|(_, href)| resolve_ref(href, base))
    })
}

/// Resolve a tag's URL value against `base` (when known), keeping only an absolute http(s)
/// address with a host. Entities are decoded first; the value is trimmed, rejected when it still
/// holds whitespace or control characters, resolved, stripped of credentials and fragment, and
/// capped. A relative value without a base, or a `javascript:`/`data:`/other scheme, is None.
fn resolve_ref(raw: &str, base: Option<&Url>) -> Option<String> {
    let decoded = decode_entities(raw);
    let value = decoded.trim();
    if value.is_empty() || value.chars().count() > URL_MAX_CHARS {
        return None;
    }
    if value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let joined = match base {
        Some(base) => base.join(value).ok()?,
        None => Url::parse(value).ok()?,
    };
    clean_web_url(joined)
}

/// The safe, canonical string form of a resolved tag URL: http/https with a host, no
/// credentials, no fragment, within [`URL_MAX_CHARS`].
fn clean_web_url(mut url: Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    match url.host_str() {
        Some(host) if !host.is_empty() => {}
        _ => return None,
    }
    // A page's own tag must not carry the reader's credentials into the preview card.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_fragment(None);
    let s = url.as_str();
    (s.chars().count() <= URL_MAX_CHARS).then(|| s.to_owned())
}

/// The MIME essence of a Content-Type value: lowercased `type/subtype` before any `;`
/// parameter, trimmed; None when empty or not a plausible media type.
fn mime_essence(raw: &str) -> Option<String> {
    let essence = raw.split(';').next().unwrap_or("").trim();
    if essence.is_empty() || essence.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let (typ, sub) = essence.split_once('/')?;
    if typ.is_empty() || sub.is_empty() || sub.contains('/') {
        return None;
    }
    let token = |c: char| {
        c.is_ascii_alphanumeric()
            || matches!(
                c,
                '!' | '#'
                    | '$'
                    | '%'
                    | '&'
                    | '\''
                    | '*'
                    | '+'
                    | '-'
                    | '.'
                    | '^'
                    | '_'
                    | '`'
                    | '|'
                    | '~'
            )
    };
    if !typ.chars().all(token) || !sub.chars().all(token) {
        return None;
    }
    Some(essence.to_ascii_lowercase())
}

/// Whether a (possibly parameter-bearing) Content-Type names HTML: `text/html` or XHTML.
fn is_html_mime(mime: &str) -> bool {
    let essence = mime.split(';').next().unwrap_or(mime).trim();
    essence.eq_ignore_ascii_case("text/html")
        || essence.eq_ignore_ascii_case("application/xhtml+xml")
}

/// A Content-Length header value as a valid u64; None when absent, negative, empty or not a
/// plain integer.
fn parse_content_length(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

/// The safe file name a Content-Disposition header suggests: the engine's RFC 6266/8187
/// decoding, its last path component, sanitized of control/bidi/illegal characters and capped;
/// None when the header names nothing usable. Never invents a name from the URL.
fn header_file_name(raw: &str) -> Option<String> {
    let named = mdm_engine::naming::disposition_name(raw)?;
    let tail = named.rsplit(['/', '\\']).next().unwrap_or("").trim();
    // A value of only dots, spaces and invisible format characters is not a file name.
    let meaningful = tail
        .chars()
        .any(|c| !c.is_whitespace() && c != '.' && !mdm_engine::naming::is_format_char(c));
    if !meaningful {
        return None;
    }
    let clean = mdm_engine::naming::sanitize(tail);
    if clean.is_empty() {
        return None;
    }
    let capped: String = clean.chars().take(FILE_NAME_CHARS).collect();
    let capped = capped.trim_end_matches(['.', ' ']).to_owned();
    (!capped.is_empty()).then_some(capped)
}

/// Whether the first bytes of an answer look like HTML (after a UTF-8 BOM and whitespace):
/// the doctype or one of the head's opening tags. Used only when the server sent no
/// Content-Type, so a file's bytes are never parsed as a page.
fn sniff_html(head: &[u8]) -> bool {
    let mut b = head;
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        b = rest;
    }
    while let Some((&c, rest)) = b.split_first() {
        if c.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    const NEEDLES: &[&[u8]] = &[b"<!doctype html", b"<html", b"<head", b"<title", b"<meta"];
    NEEDLES.iter().any(|needle| starts_with_ci(b, needle))
}

/// Whether `hay` starts with `needle`, ASCII case-insensitively.
fn starts_with_ci(hay: &[u8], needle: &[u8]) -> bool {
    hay.len() >= needle.len()
        && hay[..needle.len()]
            .iter()
            .zip(needle)
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
}

/// Read response chunks into `body` until it holds at least `limit` bytes or the answer ends.
/// A chunk crossing the limit is cut and the limit is reported reached: an HTML preview parses
/// the head it got, and the caller drops the response without reading the rest.
async fn read_capped(
    resp: &mut reqwest::Response,
    body: &mut Vec<u8>,
    limit: u64,
) -> Result<bool, String> {
    loop {
        if body.len() as u64 >= limit {
            return Ok(true);
        }
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let room = (limit - body.len() as u64) as usize;
                if chunk.len() >= room {
                    body.extend_from_slice(&chunk[..room]);
                    return Ok(true);
                }
                body.extend_from_slice(&chunk);
            }
            Ok(None) => return Ok(false),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// The index of the `>` that ends the tag opening at `start` (after `<`), quotes respected; None
/// when the page ends inside it.
fn tag_end(page: &str, start: usize) -> Option<usize> {
    let bytes = page.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            None => {}
        }
        i += 1;
    }
    None
}

/// The attributes of a tag's text after its name: `(name, value)` with names lowercased and
/// values as written (entities decoded where they are used).
fn attributes(text: &str) -> Vec<(String, String)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let Some(name) = text.get(name_start..i) else {
            break;
        };
        let name = name.to_ascii_lowercase();
        if name.is_empty() {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            out.push((name, String::new()));
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            out.push((name, String::new()));
            break;
        }
        let value = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let from = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let v = text.get(from..i).unwrap_or("").to_owned();
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let from = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                i += 1;
            }
            text.get(from..i).unwrap_or("").to_owned()
        };
        out.push((name, value));
    }
    out
}

/// `needle` (ASCII, already lowercase) in `hay`, ignoring ASCII case: its byte index.
fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let n = needle.as_bytes();
    if n.is_empty() {
        return Some(0);
    }
    let h = hay.as_bytes();
    if h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn is_bidi_control(c: char) -> bool {
    matches!(c as u32,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069)
}

/// A page's text cleaned for showing: entities decoded, whitespace collapsed, control and
/// bidirectional formatting characters dropped (a page can't reorder the sheet's own words),
/// capped at `max` characters; None when nothing is left.
fn clean(text: &str, max: usize) -> Option<String> {
    let decoded = decode_entities(text);
    let mut out = String::new();
    for c in decoded.chars() {
        if c.is_control() && !c.is_whitespace() {
            continue;
        }
        if c.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !is_bidi_control(c) {
            out.push(c);
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return None;
    }
    let capped: String = trimmed.chars().take(max).collect();
    let trimmed = capped.trim_end();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// HTML entities in `text` decoded (`&amp;`, `&#39;`, `&#x2019;` and a few named ones); an
/// entity that isn't known is left as it was written.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let entity = after
            .find(';')
            .filter(|&semi| semi > 0 && semi <= 10)
            .and_then(|semi| {
                let name = &after[..semi];
                let c = match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "ndash" => Some('\u{2013}'),
                    "mdash" => Some('\u{2014}'),
                    "hellip" => Some('\u{2026}'),
                    "lsquo" => Some('\u{2018}'),
                    "rsquo" => Some('\u{2019}'),
                    "ldquo" => Some('\u{201C}'),
                    "rdquo" => Some('\u{201D}'),
                    "laquo" => Some('\u{00AB}'),
                    "raquo" => Some('\u{00BB}'),
                    _ if name.len() > 2 && name.starts_with('#') => {
                        let number = if name.as_bytes()[1] == b'x' || name.as_bytes()[1] == b'X' {
                            u32::from_str_radix(&name[2..], 16).ok()
                        } else {
                            name[1..].parse::<u32>().ok()
                        };
                        number.and_then(char::from_u32).filter(|c| !c.is_control())
                    }
                    _ => None,
                };
                c.map(|c| (c, semi + 1))
            });
        match entity {
            Some((c, used)) => {
                out.push(c);
                rest = &after[used..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether `ips` is a non-empty set of addresses that all belong to the public internet: a name
/// that resolves to any private, loopback or reserved address is refused whole.
fn all_public(ips: &[IpAddr]) -> bool {
    !ips.is_empty() && ips.iter().all(|ip| public_ip(*ip))
}

/// The public addresses `host` resolves to, or None when it doesn't resolve or resolves to
/// anything this phone's own network holds.
async fn public_addresses(host: &str, port: u16) -> Option<Vec<IpAddr>> {
    let bare = host.trim_matches(['[', ']']);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return all_public(&[ip]).then_some(vec![ip]);
    }
    let ips: Vec<IpAddr> = tokio::net::lookup_host((host, port))
        .await
        .ok()?
        .map(|a| a.ip())
        .collect();
    all_public(&ips).then_some(ips)
}

/// Read a page's preview with MDM's own engine: at most `max` HTML bytes and `wait`, at `url`
/// with `parts` (the request's headers and options).
///
/// Answers:
/// - `Ok(None)` when the address isn't a public site, a redirect leads to one that isn't, a
///   redirect's Location is missing/bad, the server answers 401/403, or the answer yields no
///   usable metadata;
/// - `Err("HTTP <code>")` for another non-2xx status (the sheet shows Error with Retry);
/// - `Err("too many redirects")` after more than six redirect hops;
/// - `Err("timed out")` when `wait` elapses;
/// - `Err` for engine/network failures.
///
/// A non-HTML answer (its Content-Type says a file) is not downloaded: only its headers are
/// returned. With no Content-Type, the first [`SNIFF_PREFIX`] bytes are sniffed for HTML; a body
/// longer than `max` is cut at `max` and its partial head is parsed.
///
/// The address's name is resolved here, and only when every address is on the public internet;
/// the engine is then given those addresses for that name, so a second answer can't swap in a
/// local one. Redirects are followed one hop at a time with the same check, and the request's
/// headers are dropped when a hop changes host (same-host headers, including the session cookie,
/// are kept).
pub async fn fetch(
    url: Url,
    parts: crate::app::RequestParts,
    max: u64,
    wait: Duration,
) -> Result<Option<Preview>, String> {
    use mdm_engine::download::hop_client;
    use reqwest::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, LOCATION};
    /// Redirects followed at most (the first request plus this many hops).
    const MAX_HOPS: usize = 6;
    if !allowed(&url) {
        return Ok(None);
    }
    let work = async {
        let mut url = url;
        let mut headers = parts.headers;
        let mut opts = parts.opts;
        opts.mirrors.clear();
        for hop in 0..=MAX_HOPS {
            if !allowed(&url) {
                return Ok(None);
            }
            let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
                return Ok(None);
            };
            let Some(ips) = public_addresses(host, port).await else {
                return Ok(None);
            };
            opts.hosts = vec![(host.to_owned(), ips)];
            opts.family.clear();
            let client = hop_client(&opts, &url).map_err(|e| crate::errors::describe(&e))?;
            let mut resp = client
                .get(url.clone())
                .headers(headers.clone())
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            if status.is_redirection() {
                if hop == MAX_HOPS {
                    return Err("too many redirects".to_owned());
                }
                let next = resp
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|l| url.join(l).ok());
                let Some(next) = next else {
                    return Ok(None);
                };
                if next.host_str() != url.host_str() {
                    // Never send the page's headers/cookies to another host.
                    headers = reqwest::header::HeaderMap::new();
                }
                url = next;
                continue;
            }
            // 401/403: a login or a refusal — the sheet shows Unavailable, not a retryable error.
            if status == reqwest::StatusCode::UNAUTHORIZED
                || status == reqwest::StatusCode::FORBIDDEN
            {
                return Ok(None);
            }
            if !status.is_success() {
                return Err(format!("HTTP {}", status.as_u16()));
            }
            // Header metadata is read before any body, so a file answer needs no body at all.
            let content_type = resp
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(mime_essence);
            let content_length = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_length);
            let file_name = resp
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .and_then(header_file_name);
            let metadata = Preview {
                content_type,
                content_length,
                file_name,
                ..Preview::default()
            };
            let html = metadata.content_type.as_deref().is_some_and(is_html_mime);
            if metadata.content_type.is_some() && !html {
                // A declared file type (PDF, zip, video…): never download it for a preview.
                return Ok((!metadata.is_empty()).then_some(metadata));
            }
            let mut body = Vec::new();
            if metadata.content_type.is_none() {
                // No type: sniff a small prefix before deciding the bytes are a page.
                let prefix_limit = max.min(SNIFF_PREFIX);
                read_capped(&mut resp, &mut body, prefix_limit).await?;
                if !sniff_html(&body) {
                    // A file or anything not HTML: stop reading and report headers only.
                    return Ok((!metadata.is_empty()).then_some(metadata));
                }
                read_capped(&mut resp, &mut body, max).await?;
            } else {
                read_capped(&mut resp, &mut body, max).await?;
            }
            // `url` is the final hop's address: the base for relative canonical/image/icon URLs.
            let mut preview = parse_at(&String::from_utf8_lossy(&body), &url);
            preview.content_type = metadata.content_type;
            preview.content_length = metadata.content_length;
            preview.file_name = metadata.file_name;
            return Ok((!preview.is_empty()).then_some(preview));
        }
        Ok(None)
    };
    match tokio::time::timeout(wait, work).await {
        Ok(result) => result,
        Err(_) => Err("timed out".to_owned()),
    }
}

/// Fetch a picture a preview names (og:image or favicon) with the same per-hop SSRF guard as
/// [`fetch`], but with none of the page's session: a fresh empty header map and a cookie-less
/// client ([`hop_client`](mdm_engine::download::hop_client) strips the jar). `opts` carries MDM's
/// network settings (proxy, DNS, TLS roots, user agent); no page header, cookie or Referer is
/// sent to the picture's host.
///
/// At most `max` bytes (the caller passes [`MAX_IMAGE_BYTES`]) and `wait`. `Ok(None)` for a
/// refused/non-public target, a bad redirect, non-2xx, a non-image Content-Type, an oversized or
/// empty body; `Err("timed out")` on timeout and `Err` on network/engine failure.
pub async fn fetch_image(
    url: Url,
    opts: mdm_engine::download::Options,
    max: u64,
    wait: Duration,
) -> Result<Option<Vec<u8>>, String> {
    use mdm_engine::download::hop_client;
    use reqwest::header::{CONTENT_TYPE, LOCATION};
    /// Pictures may follow fewer hops than pages: a thumbnail never needs a long chain.
    const MAX_HOPS: usize = 4;
    if !allowed(&url) {
        return Ok(None);
    }
    let work = async {
        let mut url = url;
        let mut opts = opts;
        // A picture request is independent of the page's form, session and expectations.
        opts.post = None;
        opts.browser_final = None;
        opts.expected_type = None;
        opts.expected_size = None;
        opts.page = None;
        opts.page_title = None;
        opts.cookie_jar = None;
        opts.mirrors.clear();
        for hop in 0..=MAX_HOPS {
            if !allowed(&url) {
                return Ok(None);
            }
            let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
                return Ok(None);
            };
            let Some(ips) = public_addresses(host, port).await else {
                return Ok(None);
            };
            opts.hosts = vec![(host.to_owned(), ips)];
            opts.family.clear();
            let client = hop_client(&opts, &url).map_err(|e| crate::errors::describe(&e))?;
            let mut resp = client
                .get(url.clone())
                // Explicitly no headers: not even the page's User-Agent headers or Referer.
                .headers(reqwest::header::HeaderMap::new())
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            if status.is_redirection() {
                if hop == MAX_HOPS {
                    return Err("too many redirects".to_owned());
                }
                let next = resp
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|l| url.join(l).ok());
                let Some(next) = next else {
                    return Ok(None);
                };
                // No headers to scope: every hop is the same cookieless request.
                url = next;
                continue;
            }
            if !status.is_success() {
                return Ok(None);
            }
            let is_image = resp
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(mime_essence)
                .is_some_and(|mime| {
                    mime.starts_with("image/") && mime != "image/svg+xml" && mime != "image/svg"
                });
            if !is_image {
                return Ok(None);
            }
            let mut body = Vec::new();
            loop {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        // One byte over the cap discards the whole picture: never keep a partial.
                        if body.len() as u64 + chunk.len() as u64 > max {
                            return Ok(None);
                        }
                        body.extend_from_slice(&chunk);
                    }
                    Ok(None) => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            if body.is_empty() {
                return Ok(None);
            }
            return Ok(Some(body));
        }
        Ok(None)
    };
    match tokio::time::timeout(wait, work).await {
        Ok(result) => result,
        Err(_) => Err("timed out".to_owned()),
    }
}

/// Decode fetched picture bytes into a small egui image for the preview card: bytes over
/// [`MAX_IMAGE_BYTES`], SVG/XML and unknown formats are refused, decoder limits cap dimensions
/// and allocation, and the result is shrunk to at most [`THUMB_PX`] on either side.
pub fn decode_thumbnail(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("the picture is too large".to_owned());
    }
    if sniff_svg(bytes) {
        // SVG is vector XML, not a raster the image crate decodes; refuse it before guessing.
        return Err("SVG pictures are not supported".to_owned());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?;
    // Shrink only: a tiny favicon stays its own size (thumbnail would scale it up).
    let rgba = if image.width() > THUMB_PX || image.height() > THUMB_PX {
        image.thumbnail(THUMB_PX, THUMB_PX).to_rgba8()
    } else {
        image.to_rgba8()
    };
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

/// Whether picture bytes are SVG: an `<svg>`/SVG doctype start, or an XML declaration followed
/// by `<svg>` within the first 2 KiB.
fn sniff_svg(bytes: &[u8]) -> bool {
    let mut b = bytes;
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        b = rest;
    }
    while let Some((&c, rest)) = b.split_first() {
        if c.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    if starts_with_ci(b, b"<svg") || starts_with_ci(b, b"<!doctype svg") {
        return true;
    }
    if starts_with_ci(b, b"<?xml") {
        let window = &b[..b.len().min(2048)];
        return window
            .windows(b"<svg".len())
            .any(|w| starts_with_ci(w, b"<svg"));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn private_and_local_hosts_are_never_asked() {
        for bad in [
            "http://localhost/",
            "http://localhost:8080/admin",
            "http://127.0.0.1/",
            "https://127.0.0.1:8443/x",
            "http://192.168.1.1/",
            "http://10.0.0.5/",
            "http://172.16.4.4/",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://[::1]/",
            "http://[fe80::1]/",
            "http://[fd00::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://router/",
            "http://printer.local/",
            "http://nas.localdomain/",
            "http://box.home.arpa/",
            "http://svc.internal/",
            "ftp://example.com/a.zip",
            "file:///sdcard/a.html",
            "javascript:alert(1)",
            "data:text/html,<title>x</title>",
        ] {
            assert!(!allowed(&u(bad)), "{bad}");
        }
        for good in [
            "https://example.com/",
            "http://example.com:8080/a?b=c",
            "https://media.example.co.uk/x.mp4",
            "http://93.184.216.34/page",
            "https://[2606:2800:220:1:248:1893:25c8:1946]/",
        ] {
            assert!(allowed(&u(good)), "{good}");
        }
    }

    #[test]
    fn a_page_is_read_from_its_own_tags() {
        let page = r#"<!doctype html><html><head>
            <title>  Fish &amp; Chips — Home </title>
            <meta property="og:title" content="The Best Fish &amp; Chips">
            <meta name="description" content="Crispy fish, real chips.">
            <meta property="og:site_name" content="Fish &amp; Chips">
            <script>var x = "<title>Wrong</title><meta property='og:description' content='wrong'>";</script>
            <style>.x::after { content: "<title>Also wrong</title>"; }</style>
            <meta property="og:description" content="The one the page shares.">
            </head><body>...</body></html>"#;
        let p = parse(page);
        assert_eq!(p.title.as_deref(), Some("The Best Fish & Chips"));
        assert_eq!(p.description.as_deref(), Some("The one the page shares."));
        assert_eq!(p.site.as_deref(), Some("Fish & Chips"));
    }

    #[test]
    fn a_page_without_metadata_says_nothing() {
        let p = parse("<html><head><title>Plain page</title></head><body>x</body></html>");
        assert_eq!(p.title.as_deref(), Some("Plain page"));
        assert_eq!(p.description, None);
        assert_eq!(p.site, None);
        assert!(!p.is_empty());
        assert!(parse("<html><head></head><body>hi</body></html>").is_empty());
        assert!(parse("").is_empty());
        // An unclosed comment hides everything after it.
        assert!(parse("<!-- <title>Hidden</title>").is_empty());
    }

    #[test]
    fn twitter_and_application_names_are_fallbacks() {
        let page = r#"<meta name="twitter:title" content="Short &amp; sweet">
            <meta name="twitter:description" content="One line.">
            <meta name="application-name" content="Example"></head>"#;
        let p = parse(page);
        assert_eq!(p.title.as_deref(), Some("Short & sweet"));
        assert_eq!(p.description.as_deref(), Some("One line."));
        assert_eq!(p.site.as_deref(), Some("Example"));
    }

    #[test]
    fn entities_decode_and_long_values_are_capped() {
        let big = "x".repeat(500);
        let page = format!(
            r#"<meta name="description" content="A &#8217;quote&#x2019; &lt;tag&gt; &unknown; &amp;"><title>{big}</title>"#
        );
        let p = parse(&page);
        assert_eq!(
            p.description.as_deref(),
            Some("A ’quote’ <tag> &unknown; &")
        );
        assert_eq!(p.title.as_ref().unwrap().chars().count(), TITLE_CHARS);
    }

    #[test]
    fn a_name_resolving_to_any_private_address_is_refused() {
        assert!(all_public(&[
            "93.184.216.34".parse().unwrap(),
            "2606:2800:220:1:248:1893:25c8:1946".parse().unwrap(),
        ]));
        assert!(!all_public(&[]));
        assert!(!all_public(&[
            "93.184.216.34".parse().unwrap(),
            "127.0.0.1".parse().unwrap(),
        ]));
        assert!(!all_public(&["10.0.0.1".parse().unwrap()]));
        assert!(!all_public(&["::ffff:192.168.1.1".parse().unwrap()]));
    }

    #[test]
    fn bidi_and_control_characters_are_dropped() {
        let page = "<meta property=\"og:title\" content=\"Safe\u{202E}title\u{0007} here\">";
        assert_eq!(parse(page).title.as_deref(), Some("Safetitle here"));
    }

    #[test]
    fn quoted_and_unquoted_attributes_are_read() {
        let page = "<meta content='A \"quoted\" line' property=og:title>";
        assert_eq!(parse(page).title.as_deref(), Some("A \"quoted\" line"));
    }

    #[test]
    fn previews_are_cached_until_forgotten_or_expired() {
        let url = u("https://example.com/a");
        let other = u("https://example.com/b");
        let preview = Preview {
            title: Some("A".into()),
            ..Default::default()
        };
        let now = Instant::now();
        let mut cache = Cache::new();
        assert_eq!(cache.get(&url, now), None);
        cache.put(&url, preview.clone(), now);
        assert_eq!(cache.get(&url, now), Some(preview.clone()));
        assert_eq!(cache.get(&other, now), None);
        // Fresh just before the TTL, gone at it.
        assert_eq!(
            cache.get(&url, now + CACHE_TTL - Duration::from_secs(1)),
            Some(preview.clone())
        );
        assert_eq!(cache.get(&url, now + CACHE_TTL), None);
        cache.forget(&url);
        assert_eq!(cache.get(&url, now), None);
    }

    #[test]
    fn the_cache_keeps_a_few_and_drops_the_oldest() {
        let now = Instant::now();
        let mut cache = Cache::new();
        let mut last = None;
        for i in 0..CACHE_MAX + 2 {
            let url = u(&format!("https://example.com/{i}"));
            let preview = Preview {
                title: Some(format!("{i}")),
                ..Default::default()
            };
            cache.put(&url, preview, now);
            last = Some(url);
        }
        let first = u("https://example.com/0");
        assert_eq!(cache.get(&first, now), None);
        assert!(cache.get(&last.unwrap(), now).is_some());
    }

    #[test]
    fn canonical_is_resolved_against_the_final_url() {
        let base = u("https://example.com/news/today?ref=home");
        let p = parse_at(
            r#"<link rel="canonical" href="/article/42?utm=x#section">"#,
            &base,
        );
        assert_eq!(
            p.canonical.as_deref(),
            Some("https://example.com/article/42?utm=x")
        );
        // A protocol-relative address takes the base's scheme.
        let p = parse_at(
            r#"<link rel="canonical" href="//cdn.example.org/a">"#,
            &u("https://example.com/"),
        );
        assert_eq!(p.canonical.as_deref(), Some("https://cdn.example.org/a"));
        // A plain relative path resolves against the base's path.
        let p = parse_at(
            r#"<link rel="canonical" href="article/42">"#,
            &u("https://example.com/news/today"),
        );
        assert_eq!(
            p.canonical.as_deref(),
            Some("https://example.com/news/article/42")
        );
    }

    #[test]
    fn canonical_strips_credentials_and_fragment_and_rejects_bad_schemes() {
        let base = u("https://example.com/");
        let p = parse_at(
            r#"<link rel="canonical" href="https://user:secret@example.com/a#frag">"#,
            &base,
        );
        assert_eq!(p.canonical.as_deref(), Some("https://example.com/a"));
        for bad in [
            "javascript:alert(1)",
            "data:text/html,<title>x</title>",
            "mailto:a@example.com",
            "https://example.com/a b",
            "   ",
        ] {
            let page = format!(r#"<link rel="canonical" href="{bad}">"#);
            assert_eq!(parse_at(&page, &base).canonical, None, "{bad}");
        }
        // Without a base only already-absolute http(s) addresses are accepted.
        assert_eq!(
            parse(r#"<link rel="canonical" href="/article/42">"#).canonical,
            None
        );
        assert_eq!(
            parse(r#"<link rel="canonical" href="https://example.com/a">"#)
                .canonical
                .as_deref(),
            Some("https://example.com/a")
        );
        // A link with another rel is not the canonical one.
        assert_eq!(
            parse_at(
                r#"<link rel="alternate" href="https://example.com/a">"#,
                &base
            )
            .canonical,
            None
        );
    }

    #[test]
    fn canonical_href_entities_are_decoded() {
        let p = parse_at(
            r#"<link rel="canonical" href="/a?x=1&amp;y=2&#x2F;z">"#,
            &u("https://example.com/"),
        );
        assert_eq!(
            p.canonical.as_deref(),
            Some("https://example.com/a?x=1&y=2/z")
        );
    }

    #[test]
    fn image_meta_follows_preference_and_resolves() {
        let base = u("https://example.com/");
        // Every key present: og:image wins, regardless of document order.
        let page = r#"
            <meta name="twitter:image" content="https://img.example.com/tw.png">
            <meta property="og:image" content="https://img.example.com/og.png">
            <meta property="og:image:url" content="https://img.example.com/og-url.png">
            <meta property="og:image:secure_url" content="https://img.example.com/secure.png">
            <meta name="twitter:image:src" content="https://img.example.com/tw-src.png">"#;
        assert_eq!(
            parse_at(page, &base).image.as_deref(),
            Some("https://img.example.com/og.png")
        );
        // Each key is accepted on its own, in the stated preference order.
        let keys = [
            ("og:image", "https://cdn/og.png"),
            ("og:image:url", "https://cdn/og-url.png"),
            ("og:image:secure_url", "https://cdn/secure.png"),
            ("twitter:image", "https://cdn/tw.png"),
            ("twitter:image:src", "https://cdn/tw-src.png"),
        ];
        for (key, url) in keys {
            let attr = if key.starts_with("og:") {
                "property"
            } else {
                "name"
            };
            let page = format!(r#"<meta {attr}="{key}" content="{url}">"#);
            assert_eq!(parse_at(&page, &base).image.as_deref(), Some(url), "{key}");
        }
        // A relative image resolves; a bad scheme is dropped.
        let p = parse_at(r#"<meta property="og:image" content="/img/og.png">"#, &base);
        assert_eq!(p.image.as_deref(), Some("https://example.com/img/og.png"));
        let p = parse_at(
            r#"<meta property="og:image" content="javascript:x">"#,
            &base,
        );
        assert_eq!(p.image, None);
    }

    #[test]
    fn favicon_prefers_icon_then_apple_touch() {
        let base = u("https://example.com/");
        // The icon group wins even when an apple-touch-icon appears earlier.
        let page = r#"
            <link rel="apple-touch-icon" href="/apple.png">
            <link rel="icon" href="/icon.png">"#;
        assert_eq!(
            parse_at(page, &base).favicon.as_deref(),
            Some("https://example.com/icon.png")
        );
        // "shortcut icon" carries the icon token.
        let p = parse_at(r#"<link rel="shortcut icon" href="/short.ico">"#, &base);
        assert_eq!(p.favicon.as_deref(), Some("https://example.com/short.ico"));
        // Apple touch icons are the fallback, including the precomposed variant.
        let p = parse_at(
            r#"<link rel="apple-touch-icon-precomposed" href="/a.png">"#,
            &base,
        );
        assert_eq!(p.favicon.as_deref(), Some("https://example.com/a.png"));
        // An invalid icon falls through to the apple icon.
        let p = parse_at(
            r#"
            <link rel="icon" href="javascript:x">
            <link rel="apple-touch-icon" href="https://cdn/a.png">"#,
            &base,
        );
        assert_eq!(p.favicon.as_deref(), Some("https://cdn/a.png"));
        // An apple-touch-icon token is not the plain "icon" token.
        assert!(!rel_has_token("apple-touch-icon", "icon"));
        assert!(rel_has_token("shortcut icon", "icon"));
    }

    #[test]
    fn mime_essence_is_lowercase_without_parameters() {
        assert_eq!(
            mime_essence("text/html; charset=utf-8").as_deref(),
            Some("text/html")
        );
        assert_eq!(
            mime_essence("Application/PDF").as_deref(),
            Some("application/pdf")
        );
        assert_eq!(mime_essence("image/png").as_deref(), Some("image/png"));
        assert_eq!(
            mime_essence("text/html ; charset=x").as_deref(),
            Some("text/html")
        );
        for bad in [
            "",
            "   ",
            "garbage",
            "text",
            "text/",
            "/plain",
            "text /html",
            "a/b/c",
        ] {
            assert_eq!(mime_essence(bad), None, "{bad:?}");
        }
        assert!(is_html_mime("text/html; charset=utf-8"));
        assert!(is_html_mime("Application/XHTML+XML"));
        assert!(!is_html_mime("application/pdf"));
        assert!(!is_html_mime("text/plain"));
        assert!(!is_html_mime("image/png"));
    }

    #[test]
    fn content_length_only_accepts_plain_u64() {
        assert_eq!(parse_content_length("1234"), Some(1234));
        assert_eq!(parse_content_length(" 42 "), Some(42));
        assert_eq!(parse_content_length("0"), Some(0));
        assert_eq!(parse_content_length("18446744073709551615"), Some(u64::MAX));
        for bad in [
            "18446744073709551616",
            "-5",
            "abc",
            "",
            "12.5",
            "12abc",
            "1, 2",
        ] {
            assert_eq!(parse_content_length(bad), None, "{bad}");
        }
    }

    #[test]
    fn content_disposition_name_is_decoded_cleaned_and_capped() {
        assert_eq!(
            header_file_name("attachment; filename=\"report.pdf\"").as_deref(),
            Some("report.pdf")
        );
        // filename* (RFC 8187) wins and decodes UTF-8.
        assert_eq!(
            header_file_name(
                "attachment; filename=\"old.pdf\"; filename*=UTF-8''na%C3%AFve%20file.pdf"
            )
            .as_deref(),
            Some("naïve file.pdf")
        );
        // A path in the header is reduced to its last component.
        let name = header_file_name("attachment; filename=\"../../etc/secret.txt\"").unwrap();
        assert_eq!(name, "secret.txt");
        assert!(!name.contains('/') && !name.contains(".."));
        // In a quoted value a single backslash escapes the next character (RFC 6266): a
        // Windows path arrives with its separators escaped, and is reduced to its last part.
        let name = header_file_name(r#"attachment; filename="C:\\Users\\a\\report.docx""#).unwrap();
        assert_eq!(name, "report.docx");
        let name = header_file_name(r#"attachment; filename="C:\Users\a\report.docx""#).unwrap();
        assert_eq!(name, "C_Usersareport.docx");
        // A long name is capped around 160 characters.
        let long = format!("attachment; filename=\"{}.pdf\"", "a".repeat(400));
        let name = header_file_name(&long).unwrap();
        assert!(name.chars().count() <= FILE_NAME_CHARS);
        // Empty or dot-only names yield nothing rather than a fabricated name.
        assert_eq!(header_file_name("attachment; filename=\"\""), None);
        assert_eq!(header_file_name("attachment; filename=\"...\""), None);
        assert_eq!(header_file_name("attachment"), None);
    }

    #[test]
    fn is_empty_covers_every_field() {
        assert!(Preview::default().is_empty());
        let one: Vec<Preview> = vec![
            Preview {
                title: Some("t".into()),
                ..Default::default()
            },
            Preview {
                description: Some("d".into()),
                ..Default::default()
            },
            Preview {
                site: Some("s".into()),
                ..Default::default()
            },
            Preview {
                canonical: Some("https://e.com/".into()),
                ..Default::default()
            },
            Preview {
                image: Some("https://e.com/i.png".into()),
                ..Default::default()
            },
            Preview {
                favicon: Some("https://e.com/f.ico".into()),
                ..Default::default()
            },
            Preview {
                content_type: Some("text/html".into()),
                ..Default::default()
            },
            Preview {
                content_length: Some(10),
                ..Default::default()
            },
            Preview {
                file_name: Some("a.pdf".into()),
                ..Default::default()
            },
        ];
        for p in &one {
            assert!(!p.is_empty(), "{p:?}");
        }
    }

    #[test]
    fn html_prefix_sniffing() {
        for html in [
            b"<!DOCTYPE html><html>".as_slice(),
            b"<!doctype html>".as_slice(),
            b"\xEF\xBB\xBF  <HTML lang=\"en\">".as_slice(),
            b"\n\t<head>".as_slice(),
            b"<title>x</title>".as_slice(),
            b"<meta charset=\"utf-8\">".as_slice(),
        ] {
            assert!(sniff_html(html), "{html:?}");
        }
        for file in [
            b"%PDF-1.7".as_slice(),
            b"\x89PNG\r\n\x1a\n".as_slice(),
            b"{\"ok\":true}".as_slice(),
            b"".as_slice(),
            b"   ".as_slice(),
            b"GIF89a".as_slice(),
        ] {
            assert!(!sniff_html(file), "{file:?}");
        }
    }

    // A known-good 1x1 RGBA PNG (signature, IHDR, one IDAT, IEND).
    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    // A PNG whose IHDR claims 100000x100000 (correct chunk CRC, no image data): the decoder
    // limits must refuse it rather than allocate for it.
    const PNG_HUGE: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x01, 0x86, 0xa0, 0x00, 0x01, 0x86, 0xa0, 0x08, 0x06, 0x00, 0x00, 0x00, 0xa8,
        0x52, 0x0b, 0xc8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn thumbnail_decodes_a_tiny_png() {
        let image = decode_thumbnail(PNG_1X1).expect("the embedded PNG decodes");
        assert_eq!(image.size, [1, 1]);
        assert_eq!(image.pixels.len(), 1);
    }

    #[test]
    fn thumbnail_rejects_garbage_svg_and_oversize() {
        assert!(decode_thumbnail(b"not an image at all").is_err());
        assert!(decode_thumbnail(b"").is_err());
        assert!(decode_thumbnail(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").is_err());
        assert!(decode_thumbnail(b"<?xml version=\"1.0\"?><svg></svg>").is_err());
        assert!(sniff_svg(b"\xEF\xBB\xBF<svg xmlns=x></svg>"));
        // The dimension limits reject the huge IHDR (an error either way; never a huge image).
        assert!(decode_thumbnail(PNG_HUGE).is_err());
        // The byte cap is checked before decoding.
        let big = vec![0u8; MAX_IMAGE_BYTES as usize + 1];
        assert!(decode_thumbnail(&big).is_err());
    }
}

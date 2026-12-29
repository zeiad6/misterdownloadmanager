//! A web page's preview for the phone's Add a link sheet: what the page itself says it is — its
//! title, description and site name — read from its `<title>`, Open Graph and description tags.
//!
//! Nothing here makes a value up: a field the page doesn't state stays empty, and a page that
//! states nothing has no preview. The page is read with MDM's own engine (its TLS, proxies and
//! options), bounded in bytes and time, and only when its address is a site on the internet —
//! never this phone's own network (loopback, private or link-local addresses, local names). The
//! page's scripts are never run.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use url::Url;

/// The most of a page read for its preview: its head is in the first kilobytes, and a longer
/// page is previewed from what came.
pub const MAX_BYTES: u64 = 256 * 1024;

/// How long the page may take to answer before the preview is given up (the request cancelled).
pub const TIMEOUT: Duration = Duration::from_secs(8);

/// The most characters a preview's title, description and site name show.
const TITLE_CHARS: usize = 120;
const DESCRIPTION_CHARS: usize = 240;
const SITE_CHARS: usize = 60;

/// What a page says about itself ([`parse`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    /// Its title: `og:title`, else `twitter:title`, else `<title>`.
    pub title: Option<String>,
    /// Its description: `og:description`, else `description`, else `twitter:description`.
    pub description: Option<String>,
    /// Its site's name: `og:site_name`, else `application-name`.
    pub site: Option<String>,
}

impl Preview {
    /// Whether the page stated anything at all.
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.description.is_none() && self.site.is_none()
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
/// `<meta>` or `<title>` inside one is ignored.
pub fn parse(page: &str) -> Preview {
    let mut metas: Vec<(String, String)> = Vec::new();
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
    Preview {
        title,
        description,
        site,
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

/// Read a page's preview with MDM's own engine: at most `max` bytes and `wait`, at `url` with
/// `parts` (the request's headers and options); `Ok(None)` when the address isn't a public site,
/// a redirect leads to one that isn't, the page is bigger than `max`, or it states nothing usable;
/// `Err` when the engine couldn't read it.
///
/// The address's name is resolved here, and only when every address is on the public internet;
/// the engine is then given those addresses for that name, so a second answer can't swap in a
/// local one. Redirects are followed one hop at a time with the same check, and the request's
/// headers are dropped when a hop changes host.
pub async fn fetch(
    url: Url,
    parts: crate::app::RequestParts,
    max: u64,
    wait: Duration,
) -> Result<Option<Preview>, String> {
    use mdm_engine::download::hop_client;
    use reqwest::header::LOCATION;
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
            if resp.status().is_redirection() {
                if hop == MAX_HOPS {
                    return Ok(None);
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
                    headers = reqwest::header::HeaderMap::new();
                }
                url = next;
                continue;
            }
            if !resp.status().is_success() {
                return Ok(None);
            }
            let mut body = Vec::new();
            while body.len() as u64 <= max {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        body.extend_from_slice(&chunk);
                        if body.len() as u64 > max {
                            return Ok(None);
                        }
                    }
                    Ok(None) => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            let page = String::from_utf8_lossy(&body);
            let preview = parse(&page);
            return Ok((!preview.is_empty()).then_some(preview));
        }
        Ok(None)
    };
    match tokio::time::timeout(wait, work).await {
        Ok(r) => r,
        Err(_) => Ok(None),
    }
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
}

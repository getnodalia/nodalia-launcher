//! GitHub releases: reading the API's answer and `SHA256SUMS.txt`.
//!
//! Everything here is untrusted input. Sizes are bounded by the caller, download links must point
//! at the app's own release downloads, and checksums must look like checksums.

use serde::{Deserialize, Serialize};

use crate::version::{self, Version};

/// One downloadable file of a release.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    /// Bytes; 0 when unknown.
    pub size: u64,
    /// `https://github.com/<repo>/releases/download/<tag>/<name>`.
    pub url: String,
    /// Lowercase hex SHA-256, when GitHub or `SHA256SUMS.txt` told us.
    pub sha256: Option<String>,
}

/// A published release of one app.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    pub version: Option<Version>,
    /// `Lienzo v0.5.0`
    pub name: String,
    /// Unix seconds; `None` when only the tag is known.
    pub published_at: Option<i64>,
    pub html_url: String,
    /// Release notes (Markdown), capped.
    pub notes: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn version_label(&self) -> String {
        self.version.as_ref().map_or_else(|| self.tag.clone(), ToString::to_string)
    }

    /// Fills in checksums from a `SHA256SUMS.txt` for assets that don't have one.
    pub fn apply_sums(&mut self, sums: &[(String, String)]) {
        for asset in &mut self.assets {
            if asset.sha256.is_none() {
                asset.sha256 = sums.iter().find(|(_, n)| *n == asset.name).map(|(h, _)| h.clone());
            }
        }
    }

    pub fn sums_asset(&self) -> Option<&Asset> {
        self.sums_assets().next()
    }

    /// Every checksum list the release carries: `SHA256SUMS.txt`, or `SHA256SUMS` with the
    /// per-platform lists (`SHA256SUMS-macos`, `SHA256SUMS-windows`) the apps' release workflows
    /// attach, the plain names first.
    pub fn sums_assets(&self) -> impl Iterator<Item = &Asset> {
        let plain = ["SHA256SUMS.txt", "SHA256SUMS"].into_iter().filter_map(|n| self.assets.iter().find(|a| a.name == n));
        let platform = self.assets.iter().filter(|a| a.name.starts_with("SHA256SUMS-") && valid_file_name(&a.name));
        plain.chain(platform)
    }
}

const MAX_NOTES: usize = 64 * 1024;

/// Notes read from somewhere other than the API, held to the same cap.
pub fn cap_notes(text: &str) -> String {
    truncate(text, MAX_NOTES)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `url` is safe to hand to the system browser from untrusted text (release notes):
/// `https` only, a host, no user-info, no spaces or control characters, and no shell metacharacters.
///
/// The system opener is not always a direct `open`: the pinned `webbrowser` crate's WSL fallback
/// passes the URL to `cmd.exe /c start` while escaping only `^` and `&`, so a character like `|`
/// in an otherwise valid URL becomes a command separator (CWE-78). Because a legitimate
/// `https://` web link never needs these characters unescaped, we refuse any URL that contains a
/// shell/cmd metacharacter rather than rely on the opener to neutralise it.
pub fn safe_web_link(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    url.len() <= 2000
        && !authority.is_empty()
        && !authority.contains(['@', '\\'])
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
        && !url.chars().any(is_shell_meta)
}

/// Characters a command interpreter (POSIX shells or `cmd.exe`) may treat specially. A real
/// `https` URL never needs any of them unescaped in a browser-opened link. `%` matters because
/// `cmd.exe` expands `%NAME%` references, and an expanded value could itself carry metacharacters.
pub fn is_shell_meta(c: char) -> bool {
    matches!(c, '|' | '&' | ';' | '<' | '>' | '(' | ')' | '$' | '`' | '"' | '\'' | '^' | '!' | '*' | '%' | '{' | '}' | '[' | ']')
}

/// Whether `url` is a valid release page URL strictly for `repo` on GitHub:
/// starts with `https://github.com/<repo>/releases`, contains no dot-segments (`.` or `..`),
/// no percent-encoded path separators (`%2f`, `%5c`), no query/fragment/backslash, and
/// satisfies [`safe_web_link`] (no shell metacharacters or control bytes, CWE-78).
pub fn safe_release_html_url(repo: &str, url: &str) -> Option<String> {
    if !safe_web_link(url) {
        return None;
    }
    let releases = format!("https://github.com/{repo}/releases");
    if url == releases {
        return Some(url.to_string());
    }
    let rest = url.strip_prefix(&releases)?;
    let path = rest.strip_prefix('/')?;
    if path.is_empty() || path.contains(['?', '#', '\\']) {
        return None;
    }
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains("%2f") || seg.contains("%2F") || seg.contains("%5c") || seg.contains("%5C") {
            return None;
        }
    }
    Some(url.to_string())
}

/// The prefix every download of `repo` must start with.
pub fn download_prefix(repo: &str) -> String {
    format!("https://github.com/{repo}/releases/download/")
}

/// Whether `url` is a download that truly belongs to `repo`.
///
/// A raw `starts_with(prefix)` check is not enough: a value such as
/// `https://github.com/getnodalia/nodalia-launcher/releases/download/../../../ATTACKER/REPO/releases/download/v1/x`
/// shares the prefix textually, yet its interpreted path escapes the repository. The link is
/// accepted only when the text after the prefix is exactly `<tag>/<name>` — two non-empty path
/// segments with no traversal (`.`/`..`), no additional slashes, no query or fragment, and no
/// backslash or percent-encoded separators that a client could later re-interpret.
pub fn download_url_under(url: &str, prefix: &str) -> bool {
    let Some(rest) = url.strip_prefix(prefix) else { return false };
    download_suffix_ok(rest)
}

/// Whether `url` sits under a developer mirror `base` (ending in `/`) without escaping it.
pub fn download_url_under_mirror(url: &str, base: &str) -> bool {
    let Some(rest) = url.strip_prefix(base) else { return false };
    // A mirror serves `<tag>/<name>` just like GitHub, but we only require that it can't climb out
    // of its own folder; its layout is otherwise the developer's business.
    !rest.is_empty() && !url.contains(['?', '#', '\\']) && !contains_traversal(rest) && !contains_encoded_separator(rest)
}

/// `<tag>/<name>`: exactly two non-empty segments, no traversal, no re-interpretable separators.
fn download_suffix_ok(rest: &str) -> bool {
    if rest.contains(['?', '#', '\\']) || contains_encoded_separator(rest) {
        return false;
    }
    let mut parts = rest.split('/');
    let (Some(tag), Some(name), None) = (parts.next(), parts.next(), parts.next()) else { return false };
    valid_tag(tag) && valid_file_name(name)
}

/// Any `.` or `..` path segment that could climb out of the repository.
fn contains_traversal(rest: &str) -> bool {
    rest.split('/').any(|seg| seg == "." || seg == "..")
}

/// Percent-encoded slash or backslash (`%2f`, `%5c`): a client could decode these back into
/// separators after the check, so a confined URL must not contain them.
fn contains_encoded_separator(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    bytes.windows(3).any(|w| w[0] == b'%' && matches!(&w[1..].to_ascii_lowercase()[..], b"2f" | b"5c"))
}

/// Reads `GET /repos/<repo>/releases/latest` (or one element of `/releases`).
///
/// # Errors
///
/// Returns an error if the JSON is malformed or does not describe a usable release.
pub fn parse_github_release(json: &str, repo: &str) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("unreadable answer from GitHub ({e})"))?;
    release_from_value(&v, repo)
}

/// Published releases offered for manual selection, in GitHub's order.
/// Drafts and unparseable tags cannot be installed.
///
/// # Errors
///
/// Returns an error if the JSON is malformed or its top level is not an array.
pub fn parse_github_versions(json: &str, repo: &str) -> Result<Vec<Release>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("unreadable answer from GitHub ({e})"))?;
    let list = v.as_array().ok_or("unexpected answer from GitHub")?;
    Ok(list
        .iter()
        .filter(|item| !item["draft"].as_bool().unwrap_or(false))
        .filter_map(|item| release_from_value(item, repo).ok())
        .filter(|r| r.version.is_some())
        .take(100)
        .collect())
}

/// A published, explicitly marked nightly build, not merely a beta or release candidate.
pub fn is_nightly(release: &Release) -> bool {
    release.prerelease && release.version.as_ref().is_some_and(|v| v.pre.as_str().split('.').any(|part| part.eq_ignore_ascii_case("nightly")))
}

/// Selects a published release. A nightly must be explicitly marked; a pin never falls back.
pub fn has_published_checksum(r: &Release) -> bool {
    r.sums_asset().is_some() || r.assets.iter().any(|a| a.sha256.is_some())
}

pub fn choose_version(releases: &[Release], track: &crate::protocol::VersionTrack) -> Option<Release> {
    use crate::protocol::VersionTrack;
    match track {
        VersionTrack::Stable => releases
            .iter()
            .filter(|r| !r.prerelease && r.version.as_ref().is_some_and(version::is_stable))
            .max_by(|a, b| a.version.cmp(&b.version))
            .cloned(),
        VersionTrack::Nightly => releases.iter().filter(|r| is_nightly(r) && has_published_checksum(r)).max_by_key(|r| r.published_at).cloned(),
        VersionTrack::Pinned(tag) => releases.iter().find(|r| r.tag == *tag).cloned(),
    }
}

/// Reads `GET /repos/<repo>/releases` and returns the newest stable (or any, with
/// `allow_prerelease`) published release.
///
/// # Errors
///
/// Returns an error if the JSON is malformed or its top level is not an array.
pub fn parse_github_release_list(json: &str, repo: &str, allow_prerelease: bool) -> Result<Option<Release>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("unreadable answer from GitHub ({e})"))?;
    let list = v.as_array().ok_or("unexpected answer from GitHub")?;
    // A release with no files is one whose publishing has not finished (or failed): it is not
    // offered while an older release that has files exists. With none that has files, the newest
    // is returned as before, so the app still shows a release and its missing download.
    let mut best: Option<Release> = None;
    let mut best_with_files: Option<Release> = None;
    for item in list {
        if item["draft"].as_bool().unwrap_or(false) {
            continue;
        }
        let Ok(r) = release_from_value(item, repo) else { continue };
        let Some(ver) = r.version.as_ref() else { continue };
        if !allow_prerelease && (r.prerelease || !version::is_stable(ver)) {
            continue;
        }
        let newer_than = |slot: &Option<Release>| slot.as_ref().and_then(|b| b.version.as_ref()).is_none_or(|b| version::is_newer(ver, b));
        if !r.assets.is_empty() && newer_than(&best_with_files) {
            best_with_files = Some(r.clone());
        }
        if newer_than(&best) {
            best = Some(r);
        }
    }
    Ok(best_with_files.or(best))
}

fn release_from_value(v: &serde_json::Value, repo: &str) -> Result<Release, String> {
    if let Some(msg) = v["message"].as_str() {
        return Err(if msg == "Not Found" { "no releases yet".into() } else { format!("GitHub says: {}", truncate(msg, 200)) });
    }
    let tag = v["tag_name"].as_str().filter(|t| valid_tag(t)).ok_or("no release found")?.to_string();
    let releases = format!("https://github.com/{repo}/releases");
    let html_url = v["html_url"].as_str().and_then(|u| safe_release_html_url(repo, u)).unwrap_or_else(|| releases.clone());
    let prefix = download_prefix(repo);
    let assets = v["assets"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    let name = a["name"].as_str().filter(|n| valid_file_name(n))?.to_string();
                    let url = a["browser_download_url"]
                        .as_str()
                        .filter(|u| download_url_under(u, &prefix) && *u == format!("{prefix}{tag}/{name}"))?
                        .to_string();
                    let sha256 = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|h| is_hex64(h)).map(str::to_ascii_lowercase);
                    Some(Asset { name, size: a["size"].as_u64().unwrap_or(0), url, sha256 })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Release {
        version: version::parse(&tag),
        name: v["name"].as_str().map(|n| truncate(n, 120)).filter(|n| !n.is_empty()).unwrap_or_else(|| tag.clone()),
        tag,
        published_at: v["published_at"].as_str().and_then(crate::time::parse_rfc3339),
        html_url,
        notes: v["body"].as_str().map(|b| truncate(b, MAX_NOTES)).unwrap_or_default(),
        prerelease: v["prerelease"].as_bool().unwrap_or(false),
        assets,
    })
}

/// Adds to `release` the files `page` (from [`release_from_assets_page`]) lists that the checksum
/// lists left out, each with the digest GitHub shows beside it (and fills in a missing digest on
/// an existing asset). A release can publish a list per platform and skip one (Forja's and Luz's
/// have none for macOS), and without this a lookup that cannot use the API would find no download
/// for that platform. A file with no digest stays out: nothing would vouch for it.
pub fn add_listed_files(release: &mut Release, page: Release) {
    for asset in page.assets {
        let Some(hash) = asset.sha256.as_ref() else { continue };
        if let Some(existing) = release.assets.iter_mut().find(|a| a.name == asset.name) {
            if existing.sha256.is_none() {
                existing.sha256 = Some(hash.clone());
            }
        } else {
            release.assets.push(asset);
        }
    }
}

/// A release known only from its tag and `SHA256SUMS.txt` (the quota-free route: the
/// `releases/latest` redirect names the tag, and the sums list every file).
pub fn release_from_sums(repo: &str, tag: &str, sums: &[(String, String)]) -> Release {
    let prefix = download_prefix(repo);
    let mut assets: Vec<Asset> = sums
        .iter()
        .map(|(hash, name)| Asset { name: name.clone(), size: 0, url: format!("{prefix}{tag}/{name}"), sha256: Some(hash.clone()) })
        .collect();
    assets.push(Asset { name: "SHA256SUMS.txt".into(), size: 0, url: format!("{prefix}{tag}/SHA256SUMS.txt"), sha256: None });
    let version = version::parse(tag);
    // The pages do not say, so the tag does: a semver suffix (`-rc.1`, `-nightly.3`) is a pre-release.
    let prerelease = version.as_ref().is_some_and(|v| !v.pre.as_str().is_empty());
    Release {
        tag: tag.to_string(),
        version,
        name: tag.to_string(),
        published_at: None,
        html_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
        notes: String::new(),
        prerelease,
        assets,
    }
}

/// A release `releases.atom` names: its tag and when it was last updated (Unix seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedEntry {
    pub tag: String,
    pub updated: Option<i64>,
}

/// The releases `https://github.com/<repo>/releases.atom` lists, newest first, pre-releases
/// included (GitHub keeps the ten most recent). The feed costs no API quota. Entries that do not
/// link to this repository's own release pages, or whose tag we would not put in a URL, are
/// ignored, and so is a tag listed twice.
pub fn parse_release_feed(xml: &str, repo: &str) -> Vec<FeedEntry> {
    let needle = format!("href=\"https://github.com/{repo}/releases/tag/");
    let mut found: Vec<FeedEntry> = Vec::new();
    for entry in xml.split("<entry>").skip(1) {
        let entry = entry.split("</entry>").next().unwrap_or(entry);
        let Some(at) = entry.find(&needle) else { continue };
        let rest = &entry[at + needle.len()..];
        let Some(end) = rest.find('"') else { continue };
        let tag = rest[..end].replace("%2B", "+").replace("%2b", "+");
        if !valid_tag(&tag) || found.iter().any(|f| f.tag == tag) {
            continue;
        }
        let updated = entry
            .split_once("<updated>")
            .and_then(|(_, after)| after.split_once("</updated>"))
            .and_then(|(stamp, _)| crate::time::parse_rfc3339(stamp));
        found.push(FeedEntry { tag, updated });
    }
    found
}

/// The most files a release page is read for.
const MAX_PAGE_ASSETS: usize = 200;

/// A release from the page `https://github.com/<repo>/releases/expanded_assets/<tag>`: the list
/// of files a browser loads when the release page opens, with the SHA-256 digest GitHub shows
/// beside each. `None` when the page is not that list (GitHub changed it, or sent a sign-in or
/// error page), so the caller can ask the API instead. The notes and the date are not on this
/// page; the caller fills them in.
pub fn release_from_assets_page(html: &str, repo: &str, tag: &str) -> Option<Release> {
    if !valid_tag(tag) || !(html.contains("/releases/download/") || html.contains("/archive/refs/tags/")) {
        return None;
    }
    let prefix = download_prefix(repo);
    let needle = format!("href=\"/{repo}/releases/download/{tag}/");
    let starts: Vec<usize> = html.match_indices(&needle).map(|(at, _)| at).collect();
    let mut assets: Vec<Asset> = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        // Everything up to the next file's link is this file's row: its digest is in it.
        let end = starts.get(index + 1).copied().unwrap_or(html.len());
        let row = &html[start + needle.len()..end];
        let name = row.split('"').next().unwrap_or_default();
        if !valid_file_name(name) || assets.iter().any(|a| a.name == name) {
            continue;
        }
        let sha256 = row.match_indices("sha256:").find_map(|(at, _)| {
            let hex = row.get(at + 7..at + 71)?;
            is_hex64(hex).then(|| hex.to_ascii_lowercase())
        });
        assets.push(Asset { name: name.to_string(), size: 0, url: format!("{prefix}{tag}/{name}"), sha256 });
        if assets.len() >= MAX_PAGE_ASSETS {
            break;
        }
    }
    let version = version::parse(tag);
    let prerelease = version.as_ref().is_some_and(|v| !v.pre.as_str().is_empty());
    Some(Release {
        tag: tag.to_string(),
        version,
        name: tag.to_string(),
        published_at: None,
        html_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
        notes: String::new(),
        prerelease,
        assets,
    })
}

/// The tag in a `https://github.com/<repo>/releases/tag/<tag>` redirect target.
pub fn tag_from_redirect(location: &str, repo: &str) -> Option<String> {
    let rest = location.strip_prefix(&format!("https://github.com/{repo}/releases/tag/"))?;
    valid_tag(rest).then(|| rest.to_string())
}

/// A release tag we'd put in a URL, a file or the UI: up to 64 of `[A-Za-z0-9._+-]`, not
/// starting with a dot, so no separators, control or bidi characters and no `.`/`..`.
pub fn valid_tag(tag: &str) -> bool {
    tag.len() <= 64 && !tag.starts_with('.') && plain_name(tag)
}

/// Non-empty and only `[A-Za-z0-9._+-]`, the characters every Nodalia release tag and asset uses.
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

/// Reads `sha256sum` output: `<hex>  <name>` (or `<hex> *<name>`) per line.
pub fn parse_sha256sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (hash, rest) = line.trim().split_once(char::is_whitespace)?;
            let name = rest.trim_start().trim_start_matches('*');
            (is_hex64(hash) && valid_file_name(name)).then(|| (hash.to_ascii_lowercase(), name.to_string()))
        })
        .collect()
}

/// Reads several checksum lists (`SHA256SUMS`, `SHA256SUMS-macos`, ...) as one, a file named by
/// more than one list keeping the first hash it was given.
pub fn merge_sha256sums<'a>(lists: impl IntoIterator<Item = &'a str>) -> Vec<(String, String)> {
    let mut merged: Vec<(String, String)> = Vec::new();
    for list in lists {
        for (hash, name) in parse_sha256sums(list) {
            if !merged.iter().any(|(_, n)| *n == name) {
                merged.push((hash, name));
            }
        }
    }
    merged
}

/// A bare file name we'd be willing to save: only `[A-Za-z0-9._+-]`, no leading or trailing dot,
/// and not a name Windows reserves for a device (`CON`, `nul.txt`, `COM1.msi`).
pub fn valid_file_name(name: &str) -> bool {
    name.len() <= 200 && !name.starts_with('.') && !name.ends_with('.') && plain_name(name) && !windows_device(name)
}

fn windows_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(stem.as_bytes(), [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9'])
}

/// `s` cut to at most `max` bytes (on a char boundary) with an ellipsis, for text from a
/// release or the feed shown in the UI.
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

#[cfg(test)]
mod tests {

    #[test]
    fn checksum_lists_merge_keeping_the_first_hash_of_a_name() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let c = "c".repeat(64);
        let linux = format!("{a}  tool-1.0-linux-x86_64.deb\n{b}  tool-1.0-linux-x86_64.rpm\n");
        let mac = format!("{c}  tool-1.0-macos-universal.dmg\n{c}  tool-1.0-linux-x86_64.deb\nnot a checksum line\n");
        let merged = merge_sha256sums([linux.as_str(), mac.as_str()]);
        assert_eq!(
            merged,
            [
                (a.clone(), "tool-1.0-linux-x86_64.deb".to_string()),
                (b, "tool-1.0-linux-x86_64.rpm".to_string()),
                (c, "tool-1.0-macos-universal.dmg".to_string()),
            ]
        );
        assert!(merge_sha256sums([]).is_empty());
    }

    #[test]
    fn notes_from_a_file_are_capped_like_the_apis() {
        let long = "x".repeat(MAX_NOTES * 2);
        assert!(cap_notes(&long).len() <= MAX_NOTES + 8);
        assert_eq!(cap_notes("short"), "short");
    }
    use super::*;

    const REPO: &str = "getnodalia/lienzo";

    #[test]
    fn truncate_keeps_whole_characters() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("abcdef", 3), "abc…");
        // `é` is two bytes: cutting at 2 would split it, so the cut backs off to 1.
        assert_eq!(truncate("aé", 2), "a…");
    }

    #[test]
    fn only_plain_https_links_pass() {
        assert!(safe_web_link("https://github.com/getnodalia/lienzo/releases/tag/v1"));
        for bad in [
            "http://example.com/",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "ms-msdt:/id",
            "https://",
            "https://user@evil.example/",
            "https://example.com/a b",
            "https://example.com/\nx",
            "https:///path",
            // Shell/cmd metacharacters: the WSL opener fallback shells out, so these must be
            // refused even inside an otherwise valid https URL (CWE-78).
            "https://example.com/a|calc",
            "https://example.com/p?x=1&y=2",
            "https://example.com/`id`",
            "https://example.com/$(whoami)",
            "https://example.com/a;b",
            "https://example.com/a>b",
            "https://example.com/%COMSPEC%",
            "https://example.com/%PATH%",
        ] {
            assert!(!safe_web_link(bad), "{bad:?}");
        }
    }

    /// The apps' release workflows attach one checksum list per platform: all of them count, the
    /// plain names first, and no other file passes for one.
    #[test]
    fn every_platform_checksum_list_is_found() {
        let asset =
            |name: &str| Asset { name: name.into(), size: 1, url: format!("https://github.com/{REPO}/releases/download/v1/{name}"), sha256: None };
        let release = Release {
            tag: "v1".into(),
            version: None,
            name: String::new(),
            published_at: None,
            html_url: String::new(),
            notes: String::new(),
            prerelease: false,
            assets: ["a.dmg", "SHA256SUMS-windows", "SHA256SUMS-macos", "SHA256SUMS", "SHA256SUMS-../x", "notes-SHA256SUMS"].map(asset).to_vec(),
        };
        let names: Vec<_> = release.sums_assets().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["SHA256SUMS", "SHA256SUMS-windows", "SHA256SUMS-macos"]);
        assert_eq!(release.sums_asset().map(|a| a.name.as_str()), Some("SHA256SUMS"));
    }

    const HASH: &str = "8a5edab282632443219e051e4ade2d1d5bbc671c781051bf1437897cbdfea0f1";

    fn api_json(url: &str) -> String {
        format!(
            r#"{{"tag_name":"v0.5.0","name":"Lienzo v0.5.0","html_url":"https://github.com/getnodalia/lienzo/releases/tag/v0.5.0",
            "published_at":"2026-10-08T14:52:50Z","prerelease":false,"body":"Notes",
            "assets":[{{"name":"lienzo-0.5.0-macos-universal.dmg","size":123,"browser_download_url":"{url}","digest":"sha256:{HASH}"}}]}}"#
        )
    }

    #[test]
    fn reads_the_latest_release() {
        let r =
            parse_github_release(&api_json("https://github.com/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg"), REPO)
                .unwrap();
        assert_eq!(r.version, Some(Version::new(0, 5, 0)));
        assert_eq!(r.name, "Lienzo v0.5.0");
        assert_eq!(r.published_at, Some(1_791_471_170));
        assert_eq!(r.assets.len(), 1);
        assert_eq!(r.assets[0].sha256.as_deref(), Some(HASH));
        assert_eq!(r.assets[0].size, 123);
    }

    #[test]
    fn drops_downloads_that_point_elsewhere() {
        for url in ["https://evil.example/lienzo.dmg", "https://github.com/getnodalia/other/releases/download/v1/x.dmg", "javascript:alert(1)"] {
            let r = parse_github_release(&api_json(url), REPO).unwrap();
            assert!(r.assets.is_empty(), "{url}");
        }
        assert_eq!(parse_github_release(r#"{"message":"Not Found"}"#, REPO).unwrap_err(), "no releases yet");
        assert!(parse_github_release("<html>", REPO).is_err());
    }

    #[test]
    fn release_html_url_rejects_traversal_and_metacharacters() {
        let repo = "getnodalia/lienzo";
        assert_eq!(
            safe_release_html_url(repo, "https://github.com/getnodalia/lienzo/releases/tag/v1.0.0"),
            Some("https://github.com/getnodalia/lienzo/releases/tag/v1.0.0".to_string())
        );
        assert_eq!(
            safe_release_html_url(repo, "https://github.com/getnodalia/lienzo/releases"),
            Some("https://github.com/getnodalia/lienzo/releases".to_string())
        );
        for bad in [
            "https://github.com/getnodalia/lienzo/releases/../../attacker/repo/releases/tag/v1",
            "https://github.com/getnodalia/lienzo/releases/tag/v1/../../../attacker/repo",
            "https://github.com/getnodalia/lienzo/releases/tag/v1|calc.exe",
            "https://github.com/getnodalia/lienzo/releases/tag/v1%2f..%2f..",
            "https://github.com/getnodalia/lienzo/releases/tag/v1?x=1",
            "https://github.com/getnodalia/lienzo/releases/tag/v1#hash",
            "https://github.com/getnodalia/other/releases/tag/v1.0.0",
            "http://github.com/getnodalia/lienzo/releases/tag/v1",
        ] {
            assert!(safe_release_html_url(repo, bad).is_none(), "should reject: {bad}");
        }
    }

    #[test]
    fn selected_release_cannot_download_an_asset_from_a_different_tag() {
        let wrong_tag = "https://github.com/getnodalia/lienzo/releases/download/v9.0.0/lienzo-0.5.0-macos-universal.dmg";
        let r = parse_github_release(&api_json(wrong_tag), REPO).unwrap();
        assert!(r.assets.is_empty());
    }

    #[test]
    fn traversal_cannot_escape_the_repository() {
        // Raw-prefix matches but the interpreted path climbs into another repository (CWE-180).
        for url in [
            "https://github.com/getnodalia/lienzo/releases/download/../../../../attacker/repo/releases/download/v99/lienzo-99.0.0-linux-x86_64.AppImage",
            "https://github.com/getnodalia/lienzo/releases/download/v1/../../../attacker/repo/x.dmg",
            "https://github.com/getnodalia/lienzo/releases/download/./v1/x.dmg",
            "https://github.com/getnodalia/lienzo/releases/download/v1/sub/x.dmg",
            "https://github.com/getnodalia/lienzo/releases/download/v1%2f..%2f..%2fx.dmg",
            "https://github.com/getnodalia/lienzo/releases/download/v1/x%2fy.dmg",
        ] {
            let prefix = download_prefix(REPO);
            assert!(!download_url_under(url, &prefix), "{url}");
            let r = parse_github_release(&api_json(url), REPO).unwrap();
            assert!(r.assets.is_empty(), "{url}");
        }
        // A plain, confined download still passes.
        let prefix = download_prefix(REPO);
        assert!(download_url_under("https://github.com/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg", &prefix));
    }

    #[test]
    fn version_choices_exclude_drafts_and_distinguish_nightly_from_betas() {
        let json = r#"[
            {"tag_name":"v0.8.0-nightly.20261028","prerelease":true,"draft":false,"assets":[]},
            {"tag_name":"v0.8.0-beta.1","prerelease":true,"draft":false,"assets":[]},
            {"tag_name":"v0.7.0","prerelease":false,"draft":false,"assets":[]},
            {"tag_name":"v0.9.0-nightly.20261029","prerelease":true,"draft":true,"assets":[]},
            {"tag_name":"not-a-version","prerelease":false,"draft":false,"assets":[]}]"#;
        let choices = parse_github_versions(json, REPO).unwrap();
        assert_eq!(choices.iter().map(|r| r.tag.as_str()).collect::<Vec<_>>(), ["v0.8.0-nightly.20261028", "v0.8.0-beta.1", "v0.7.0"]);
        assert!(is_nightly(&choices[0]));
        assert!(!is_nightly(&choices[1]));
        assert!(!is_nightly(&choices[2]));
    }

    #[test]
    fn a_nightly_without_published_checksums_is_unavailable() {
        let mut nightly = Release {
            tag: "v1.1.0-nightly.20261028".into(),
            version: crate::version::parse("v1.1.0-nightly.20261028"),
            prerelease: true,
            ..Default::default()
        };
        nightly.assets.push(Asset { name: "app.zip".into(), size: 3, url: "https://example.invalid/app.zip".into(), sha256: None });
        assert!(choose_version(&[nightly], &crate::protocol::VersionTrack::Nightly).is_none());
    }

    #[test]
    fn selection_follows_nightly_or_pins_an_older_release_without_beta_fallback() {
        use crate::protocol::VersionTrack;
        let json = r#"[
            {"tag_name":"v0.8.0-nightly.20261028","prerelease":true,"published_at":"2026-10-28T10:00:00Z"},
            {"tag_name":"v0.8.0-beta.1","prerelease":true,"published_at":"2026-10-28T12:00:00Z"},
            {"tag_name":"v0.8.0-nightly.20261027","prerelease":true,"published_at":"2026-10-27T10:00:00Z"},
            {"tag_name":"v0.7.0","prerelease":false},
            {"tag_name":"v0.6.0","prerelease":false}]"#;
        let mut list = parse_github_versions(json, REPO).unwrap();
        for r in list.iter_mut().filter(|r| is_nightly(r)) {
            r.assets.push(Asset { name: "app.zip".into(), size: 3, url: "https://example.invalid/app.zip".into(), sha256: Some(HASH.into()) });
        }
        assert_eq!(choose_version(&list, &VersionTrack::Stable).unwrap().tag, "v0.7.0");
        assert_eq!(choose_version(&list, &VersionTrack::Nightly).unwrap().tag, "v0.8.0-nightly.20261028");
        assert_eq!(choose_version(&list, &VersionTrack::Pinned("v0.6.0".into())).unwrap().tag, "v0.6.0");
        assert!(choose_version(&list, &VersionTrack::Pinned("v9.0.0".into())).is_none());
        assert!(choose_version(&list[3..], &VersionTrack::Nightly).is_none());
    }

    #[test]
    fn list_picks_the_newest_stable_release() {
        let json = r#"[
            {"tag_name":"v0.6.0-rc.1","prerelease":false,"draft":false,"assets":[]},
            {"tag_name":"v0.5.1","prerelease":true,"draft":false,"assets":[]},
            {"tag_name":"v0.7.0","draft":true,"assets":[]},
            {"tag_name":"v0.5.0","prerelease":false,"draft":false,"assets":[]},
            {"tag_name":"v0.4.0","prerelease":false,"draft":false,"assets":[]}]"#;
        assert_eq!(parse_github_release_list(json, REPO, false).unwrap().unwrap().tag, "v0.5.0");
        assert_eq!(parse_github_release_list(json, REPO, true).unwrap().unwrap().tag, "v0.6.0-rc.1");
        assert_eq!(parse_github_release_list("[]", REPO, false).unwrap(), None);
    }

    #[test]
    fn a_newest_release_without_files_yields_to_the_last_one_that_has_some() {
        let file =
            |tag: &str| format!(r#"[{{"name":"a.zip","size":1,"browser_download_url":"https://github.com/{REPO}/releases/download/{tag}/a.zip"}}]"#);
        let json = format!(
            r#"[{{"tag_name":"v0.6.0","prerelease":false,"draft":false,"assets":[]}},
               {{"tag_name":"v0.5.0","prerelease":false,"draft":false,"assets":{}}}]"#,
            file("v0.5.0")
        );
        assert_eq!(parse_github_release_list(&json, REPO, false).unwrap().unwrap().tag, "v0.5.0");
        // With no release that has files, the newest still shows, so the app reports its missing download.
        let none = r#"[{"tag_name":"v0.6.0","prerelease":false,"draft":false,"assets":[]}]"#;
        assert_eq!(parse_github_release_list(none, REPO, false).unwrap().unwrap().tag, "v0.6.0");
    }

    #[test]
    fn reads_checksums_and_redirects() {
        let sums = parse_sha256sums(&format!("{HASH}  lienzo-0.5.0-macos-universal.dmg\n{HASH} *b.zip\nnot a line\n{HASH}  ../escape\n"));
        assert_eq!(sums, [(HASH.to_string(), "lienzo-0.5.0-macos-universal.dmg".to_string()), (HASH.to_string(), "b.zip".to_string())]);
        assert_eq!(tag_from_redirect("https://github.com/getnodalia/lienzo/releases/tag/v0.5.0", REPO).as_deref(), Some("v0.5.0"));
        assert_eq!(tag_from_redirect("https://github.com/getnodalia/lienzo/releases", REPO), None);
        assert_eq!(tag_from_redirect("https://evil/getnodalia/lienzo/releases/tag/v1", REPO), None);
        let r = release_from_sums(REPO, "v0.5.0", &sums);
        assert_eq!(r.assets[0].url, "https://github.com/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg");
        assert_eq!(r.version, Some(Version::new(0, 5, 0)));
    }

    #[test]
    fn file_names_cannot_escape() {
        for bad in [
            "",
            "..",
            "a/b",
            "a\\b",
            ".hidden",
            "c:x",
            "x\u{0}",
            "a b.dmg",
            "a%2e.msi",
            "a#b",
            "evil\u{202e}gpj.exe",
            "x.msi.",
            "CON",
            "nul.txt",
            "COM1.msi",
            "lpt9",
            "prn",
            "aux.log",
            "a".repeat(201).as_str(),
        ] {
            assert!(!valid_file_name(bad), "{bad:?}");
        }
        for good in ["lienzo-0.5.0-linux-x86_64.AppImage", "luz_0.9.0_amd64.deb", "x-1.0+git.tar.gz", "console.zip", "COM10.txt", "COM0.msi", "lpt0"]
        {
            assert!(valid_file_name(good), "{good:?}");
        }
    }

    #[test]
    fn tags_are_plain() {
        for good in ["v0.6.0", "v1.0.0-beta.2", "nightly-2026-10-29", "v1+build.7"] {
            assert!(valid_tag(good), "{good:?}");
        }
        for bad in ["", ".", "..", ".v1", "v1/x", "v1\\x", "v1\nx", "v1\u{0}x", "v1\u{202e}", "v 1", "v1?x", "v".repeat(65).as_str()] {
            assert!(!valid_tag(bad), "{bad:?}");
        }
        let api = r#"{"tag_name": "v1\u202egpj", "html_url": "", "assets": []}"#;
        assert!(parse_github_release(api, REPO).is_err());
        let prefix = download_prefix(REPO);
        assert!(download_url_under(&format!("{prefix}v1/a.dmg"), &prefix));
        assert!(!download_url_under(&format!("{prefix}v1\u{202e}/a.dmg"), &prefix), "an odd tag in a download link");
        assert!(!download_url_under(&format!("{prefix}v1/a\u{202e}.dmg"), &prefix), "an odd name in a download link");
        assert_eq!(tag_from_redirect(&format!("https://github.com/{REPO}/releases/tag/v1\u{202e}"), REPO), None);
    }

    const FEED: &str = r#"<feed><entry><id>tag:github.com,2008:Repository/1/v0.6.0-rc.1</id>
        <updated>2026-12-03T10:00:00Z</updated>
        <link rel="alternate" type="text/html" href="https://github.com/getnodalia/lienzo/releases/tag/v0.6.0-rc.1"/></entry>
        <entry><updated>2026-12-01T08:30:00Z</updated>
        <link rel="alternate" type="text/html" href="https://github.com/getnodalia/lienzo/releases/tag/v0.5.0"/></entry>
        <entry><updated>2026-11-01T08:30:00Z</updated>
        <link rel="alternate" type="text/html" href="https://github.com/getnodalia/lienzo/releases/tag/v0.5.0"/></entry>
        <entry><updated>2026-10-01T08:30:00Z</updated>
        <link rel="alternate" type="text/html" href="https://github.com/other/repo/releases/tag/v9.0.0"/></entry>
        <entry><updated>2026-10-01T08:30:00Z</updated>
        <link rel="alternate" type="text/html" href="https://github.com/getnodalia/lienzo/releases/tag/v1%2F..%2Fx"/></entry></feed>"#;

    #[test]
    fn the_release_feed_names_tags_newest_first_and_only_this_repositorys() {
        let entries = parse_release_feed(FEED, REPO);
        let tags: Vec<&str> = entries.iter().map(|e| e.tag.as_str()).collect();
        assert_eq!(tags, ["v0.6.0-rc.1", "v0.5.0"]);
        assert_eq!(entries[0].updated, crate::time::parse_rfc3339("2026-12-03T10:00:00Z"));
        assert!(parse_release_feed("not a feed", REPO).is_empty());
        assert!(parse_release_feed("", REPO).is_empty());
    }

    fn assets_page(extra: &str) -> String {
        let hash = "AB".repeat(32);
        format!(
            r#"<a href="/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-linux-x86_64.AppImage" rel="nofollow">x</a>
            <span>sha256:{hash}</span><clipboard-copy value="sha256:{hash}"></clipboard-copy>
            <a href="/getnodalia/lienzo/releases/download/v0.5.0/SHA256SUMS" rel="nofollow">y</a>
            <a href="/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-linux-x86_64.AppImage" rel="nofollow">again</a>
            <a href="/getnodalia/lienzo/releases/download/v0.5.0/a%2Fb.deb" rel="nofollow">slash</a>
            <a href="/getnodalia/lienzo/releases/download/v0.5.0/.hidden" rel="nofollow">dot</a>
            {extra}"#
        )
    }

    #[test]
    fn a_release_page_lists_its_files_with_their_digests() {
        let r = release_from_assets_page(&assets_page(""), REPO, "v0.5.0").unwrap();
        let names: Vec<&str> = r.assets.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["lienzo-0.5.0-linux-x86_64.AppImage", "SHA256SUMS"]);
        assert_eq!(r.assets[0].sha256.as_deref(), Some("ab".repeat(32).as_str()));
        assert_eq!(r.assets[1].sha256, None);
        assert_eq!(r.assets[0].url, "https://github.com/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-linux-x86_64.AppImage");
        assert!(!r.prerelease);
        assert!(has_published_checksum(&r));
        assert!(release_from_assets_page(&assets_page(""), REPO, "v0.6.0-rc.1").unwrap().prerelease);
    }

    #[test]
    fn files_the_checksum_lists_left_out_come_from_the_release_page() {
        let hash = "cd".repeat(32);
        let page = assets_page(&format!(
            r#"<a href="/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg" rel="nofollow">dmg</a><span>sha256:{hash}</span>
            <a href="/getnodalia/lienzo/releases/download/v0.5.0/no-digest.zip" rel="nofollow">z</a>"#
        ));
        let page = release_from_assets_page(&page, REPO, "v0.5.0").unwrap();
        // The lists name the Linux files only, as Forja's `SHA256SUMS` and `SHA256SUMS-windows` do.
        let sums = [("11".repeat(32), "lienzo-0.5.0-linux-x86_64.AppImage".to_string())];
        let mut r = release_from_sums(REPO, "v0.5.0", &sums);
        add_listed_files(&mut r, page);
        let dmg = r.assets.iter().find(|a| a.name == "lienzo-0.5.0-macos-universal.dmg").expect("the DMG is added");
        assert_eq!(dmg.sha256.as_deref(), Some(hash.as_str()));
        assert_eq!(dmg.url, "https://github.com/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg");
        assert!(r.assets.iter().all(|a| a.name != "no-digest.zip"), "a file nothing vouches for stays out");
        let appimage: Vec<_> = r.assets.iter().filter(|a| a.name.ends_with(".AppImage")).collect();
        assert_eq!(appimage.len(), 1, "a file the lists name is not added twice");
        assert_eq!(appimage[0].sha256.as_deref(), Some("11".repeat(32).as_str()), "and the list's digest stands");
        // An existing asset without a digest still picks up the page's digest.
        let mut without_hash = release_from_sums(REPO, "v0.5.0", &[]);
        without_hash.assets.push(Asset {
            name: "lienzo-0.5.0-macos-universal.dmg".into(),
            size: 0,
            url: "https://github.com/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg".into(),
            sha256: None,
        });
        let page2 = assets_page(&format!(
            r#"<a href="/getnodalia/lienzo/releases/download/v0.5.0/lienzo-0.5.0-macos-universal.dmg" rel="nofollow">dmg</a><span>sha256:{hash}</span>"#
        ));
        add_listed_files(&mut without_hash, release_from_assets_page(&page2, REPO, "v0.5.0").unwrap());
        let filled = without_hash.assets.iter().find(|a| a.name == "lienzo-0.5.0-macos-universal.dmg").unwrap();
        assert_eq!(filled.sha256.as_deref(), Some(hash.as_str()));
    }

    #[test]
    fn a_page_that_is_not_the_list_of_files_is_not_a_release() {
        assert!(release_from_assets_page("<html>Sign in to GitHub</html>", REPO, "v0.5.0").is_none());
        assert!(release_from_assets_page(&assets_page(""), REPO, "../x").is_none());
    }

    #[test]
    fn a_release_found_by_its_tag_knows_a_pre_release_by_its_version() {
        assert!(release_from_sums(REPO, "v0.6.0-nightly.3", &[]).prerelease);
        assert!(!release_from_sums(REPO, "v0.6.0", &[]).prerelease);
    }
}

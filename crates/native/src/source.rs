//! Where release information comes from.
//!
//! [`GitHubSource`] reads github.com's release pages first: the `releases/latest` redirect names
//! the tag and the release's `SHA256SUMS` lists every file with its checksum, which costs no API
//! quota at all (the REST API allows an anonymous network 60 requests an hour, and a catalog of
//! twenty apps spends that on one check). The REST API (one request per app, revalidated with
//! ETags) is only asked for what the pages cannot say: a release whose checksum lists are
//! missing, or an answer when github.com does not respond. Pre-releases come from `releases.atom`
//! and the list of versions from it and the release pages too. A later [`ReleaseSource`] may ask a Nodalia catalog API for every
//! app in one request.
//!
//! The two routes also cover for each other. `api.github.com` is a different host from
//! `github.com`, and on a managed machine either can be the one that doesn't answer: a firewall,
//! a filtering DNS resolver or an HTTPS-inspecting proxy blocks one (no connection at all, or a
//! 403/407 with none of GitHub's rate-limit headers) while the other loads normally.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use nodalia_launcher_core::protocol::{LatestRelease, Source};
use nodalia_launcher_core::release::{self, Release};
use serde::{Deserialize, Serialize};

use crate::http::{Fetched, Http};

/// One answer from a source.
#[derive(Clone, Debug)]
pub struct Answer {
    pub latest: LatestRelease,
    pub source: Source,
}

/// Looks up latest releases. Called from worker threads.
pub trait ReleaseSource: Send + Sync {
    fn latest(&self, repo: &str, prereleases: bool) -> Answer;
    /// `repo`'s published releases, newest first, for choosing a version.
    fn versions(&self, _repo: &str) -> Result<Vec<Release>, String> {
        Err("version list isn't available here".into())
    }
    /// The release `track` follows: the latest stable one, or the chosen nightly or exact version
    /// from [`versions`](Self::versions), with no fallback to another.
    fn chosen(&self, repo: &str, track: &nodalia_launcher_core::protocol::VersionTrack) -> Answer {
        if *track == nodalia_launcher_core::protocol::VersionTrack::Stable {
            return self.latest(repo, false);
        }
        let latest = match self.versions(repo) {
            Ok(list) => release::choose_version(&list, track).map_or(LatestRelease::None, LatestRelease::Found),
            Err(why) => LatestRelease::Failed(why),
        };
        Answer { latest, source: Source::GitHubApi }
    }
    /// The last answer saved for `repo`, for an instant first paint.
    fn cached(&self, repo: &str, prereleases: bool) -> Option<LatestRelease>;
    /// The tag of `repo`'s newest stable release, by a route that costs no API quota (GitHub's
    /// `releases/latest` redirect), or `None` when it can't be told. Quick: a check pressed by the
    /// user asks this for every app to see whether the feed has fallen behind.
    fn newest_tag(&self, repo: &str) -> Option<String> {
        let _ = repo;
        None
    }
    /// API refused until this time (Unix seconds).
    fn rate_limited_until(&self) -> Option<i64>;
    /// Persist anything worth keeping.
    fn save(&self);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Entry {
    etag: Option<String>,
    /// `None`: the repo has no releases.
    release: Option<Release>,
    prereleases: bool,
    fetched_at: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct CacheFile {
    entries: BTreeMap<String, Entry>,
}

/// Once github.com itself hasn't answered, the release-pages route is left alone for this long.
/// Without it a machine with no network at all would take that route for every app in the catalog
/// in turn, each waiting on the same unreachable host, before reporting what the first try already
/// settled. (A user-pressed check still probes github.com once per app through
/// [`ReleaseSource::newest_tag`], which answers a different question and has its own quick timeout.)
const PAGES_RETRY_AFTER: i64 = 60;

pub struct GitHubSource {
    http: Http,
    cache: Mutex<CacheFile>,
    versions_cache: Mutex<BTreeMap<String, (i64, Vec<Release>)>>,
    cache_path: std::path::PathBuf,
    limited_until: Mutex<Option<i64>>,
    /// github.com couldn't be reached; don't ask it again until this time (Unix seconds).
    pages_quiet_until: Mutex<Option<i64>>,
}

impl GitHubSource {
    pub fn new(http: Http, cache_path: std::path::PathBuf) -> Self {
        let cache = std::fs::read(&cache_path).ok().and_then(|b| serde_json::from_slice::<CacheFile>(&b).ok()).unwrap_or_default();
        Self {
            http,
            cache: Mutex::new(cache),
            versions_cache: Mutex::new(BTreeMap::new()),
            cache_path,
            limited_until: Mutex::new(None),
            pages_quiet_until: Mutex::new(None),
        }
    }

    fn entry(&self, repo: &str, prereleases: bool) -> Option<Entry> {
        let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.entries.get(repo).filter(|e| e.prereleases == prereleases).cloned()
    }

    fn store(&self, repo: &str, entry: Entry) {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).entries.insert(repo.to_string(), entry);
    }

    fn limited(&self) -> bool {
        let until = *self.limited_until.lock().unwrap_or_else(PoisonError::into_inner);
        until.is_some_and(|u| u > crate::now())
    }

    fn ask_api(&self, repo: &str, prereleases: bool) -> Result<Option<Answer>, String> {
        let url = if prereleases {
            format!("https://api.github.com/repos/{repo}/releases?per_page=30")
        } else {
            format!("https://api.github.com/repos/{repo}/releases/latest")
        };
        let saved = self.entry(repo, prereleases);
        let found =
            |release: Option<Release>| Answer { latest: release.map_or(LatestRelease::None, LatestRelease::Found), source: Source::GitHubApi };
        match self.http.get_api(&url, saved.as_ref().and_then(|e| e.etag.as_deref()))? {
            Fetched::Body { text, etag } => {
                let release = if prereleases {
                    release::parse_github_release_list(&text, repo, true)?
                } else {
                    Some(release::parse_github_release(&text, repo)?)
                };
                self.store(repo, Entry { etag, release: release.clone(), prereleases, fetched_at: crate::now() });
                Ok(Some(found(release)))
            }
            Fetched::NotModified => match saved {
                Some(e) => {
                    self.store(repo, Entry { fetched_at: crate::now(), ..e.clone() });
                    Ok(Some(found(e.release)))
                }
                None => Err("GitHub said nothing changed, but there's no saved answer".into()),
            },
            Fetched::NotFound => {
                self.store(repo, Entry { etag: None, release: None, prereleases, fetched_at: crate::now() });
                Ok(Some(found(None)))
            }
            Fetched::RateLimited { reset } => {
                *self.limited_until.lock().unwrap_or_else(PoisonError::into_inner) = Some(retry_at(reset, crate::now()));
                Ok(None)
            }
        }
    }

    /// Whether github.com has just shown it can't be reached, so there is no point asking it again
    /// for the next app in the same sweep.
    fn pages_quiet(&self) -> bool {
        let until = *self.pages_quiet_until.lock().unwrap_or_else(PoisonError::into_inner);
        until.is_some_and(|u| u > crate::now())
    }

    /// Passes a release-pages error through, noting it when it means github.com never answered.
    fn note_pages_error(&self, why: String) -> String {
        if crate::http::is_unreachable(&why) {
            *self.pages_quiet_until.lock().unwrap_or_else(PoisonError::into_inner) = Some(crate::now().saturating_add(PAGES_RETRY_AFTER));
        }
        why
    }

    /// The quota-free route through github.com: the `releases/latest` redirect for the newest
    /// stable release, or the first entry of `releases.atom` for the newest of any kind.
    fn ask_pages(&self, repo: &str, prereleases: bool) -> Result<Answer, String> {
        if self.pages_quiet() {
            return Err("github.com couldn't be reached a moment ago".into());
        }
        let no_release = || Ok(Answer { latest: LatestRelease::None, source: Source::GitHubPages });
        let tag = if prereleases {
            let feed = self.http.get_text(&format!("https://github.com/{repo}/releases.atom")).map_err(|e| self.note_pages_error(e))?;
            // A repo that isn't there answers 404.
            let Some(feed) = feed else { return no_release() };
            match release::parse_release_feed(&feed, repo).into_iter().next() {
                Some(newest) => newest.tag,
                // No entry: nothing published yet, or not the feed this reads. Only the API can tell.
                None if feed.contains("<feed") && !feed.contains("<entry") => return no_release(),
                None => return Err("the release feed could not be read".into()),
            }
        } else {
            let location = self.http.redirect_target(&format!("https://github.com/{repo}/releases/latest")).map_err(|e| self.note_pages_error(e))?;
            // A repo that isn't there answers 404, which `redirect_target` reports as no target at all.
            let Some(target) = location.as_deref() else { return no_release() };
            // Nothing published yet: github.com sends us to the repo's own release list instead.
            if is_release_list(target, repo) {
                return no_release();
            }
            let Some(tag) = release::tag_from_redirect(target, repo) else {
                // Somewhere that isn't github.com's: a captive portal's sign-in page, a filtering
                // proxy's notice. Reading that as "no release yet" would turn a blocked network into a
                // confident "Coming soon" on every card, so let the saved answer stand in instead.
                return Err("the latest-release redirect went somewhere that isn't github.com's".into());
            };
            tag
        };
        self.release_by_tag(repo, &tag, prereleases)
    }

    /// The release `tag` from its checksum lists and notes, remembered as the answer for `repo`.
    fn release_by_tag(&self, repo: &str, tag: &str, prereleases: bool) -> Result<Answer, String> {
        let tag = tag.to_string();
        if let Some(e) = self.entry(repo, prereleases)
            && let Some(r) = e.release.as_ref().filter(|r| r.tag == tag)
        {
            let mut known = r.clone();
            if known.notes.is_empty() {
                // A release the pages route made earlier has no notes yet: the repo's own file has them.
                known.notes = self.pages_notes(repo, &tag);
                if !known.notes.is_empty() {
                    self.store(repo, Entry { release: Some(known.clone()), ..e });
                }
            }
            return Ok(Answer { latest: LatestRelease::Found(known), source: Source::GitHubPages });
        }
        // The release workflows publish `SHA256SUMS` plus one list per platform; older ones a
        // single `SHA256SUMS.txt`. Between them they name every file of the release.
        let mut texts = Vec::new();
        let mut failure = None;
        for list in SUMS_LISTS {
            // Not `note_pages_error`: this one redirects to GitHub's asset CDN, so its failure says
            // nothing about whether github.com itself can be reached for the next app.
            match self.http.get_text(&format!("{}{tag}/{list}", release::download_prefix(repo))) {
                Ok(Some(text)) => texts.push(text),
                Ok(None) => {}
                Err(e) => failure = Some(e),
            }
        }
        let sums = release::merge_sha256sums(texts.iter().map(String::as_str));
        if sums.is_empty()
            && let Some(e) = failure
        {
            return Err(e);
        }
        let mut r = release::release_from_sums(repo, &tag, &sums);
        // A release may skip a platform's list (Forja's and Luz's publish none for macOS), so what
        // the lists leave out comes from the page the release shows its files on. Without that
        // the Mac had no download for them: "latest 0.8.0", and no Update button.
        let listed = match self.http.get_text(&format!("https://github.com/{repo}/releases/expanded_assets/{tag}")) {
            Ok(Some(html)) => release::release_from_assets_page(&html, repo, &tag).map(|page| release::add_listed_files(&mut r, page)).is_some(),
            Ok(None) => true,
            Err(e) => {
                log::debug!("{repo}: the files of {tag}: {e}");
                false
            }
        };
        r.notes = self.pages_notes(repo, &tag);
        // A release whose page couldn't be read isn't remembered, so the next check asks again.
        if listed {
            self.store(repo, Entry { etag: None, release: Some(r.clone()), prereleases, fetched_at: crate::now() });
        }
        Ok(Answer { latest: LatestRelease::Found(r), source: Source::GitHubPages })
    }

    /// The versions to choose from without the API: the releases `releases.atom` lists (GitHub
    /// keeps the ten most recent, pre-releases included), each with its files from the page a
    /// browser loads to show them. An entry whose page cannot be read is left out.
    fn versions_from_pages(&self, repo: &str) -> Result<Vec<Release>, String> {
        if self.pages_quiet() {
            return Err("github.com couldn't be reached a moment ago".into());
        }
        let feed = self.http.get_text(&format!("https://github.com/{repo}/releases.atom")).map_err(|e| self.note_pages_error(e))?;
        let Some(feed) = feed else { return Ok(Vec::new()) };
        let entries = release::parse_release_feed(&feed, repo);
        if entries.is_empty() {
            return if feed.contains("<feed") && !feed.contains("<entry") {
                Ok(Vec::new())
            } else {
                Err("the release feed could not be read".into())
            };
        }
        let mut list = Vec::new();
        let mut failure = None;
        for entry in entries {
            match self.http.get_text(&format!("https://github.com/{repo}/releases/expanded_assets/{}", entry.tag)) {
                Ok(Some(html)) => {
                    if let Some(mut r) = release::release_from_assets_page(&html, repo, &entry.tag).filter(|r| r.version.is_some()) {
                        r.published_at = entry.updated;
                        list.push(r);
                    }
                }
                Ok(None) => {}
                Err(e) => failure = Some(e),
            }
        }
        match (list.is_empty(), failure) {
            (true, Some(e)) => Err(e),
            (true, None) => Err("the release pages listed no files".into()),
            _ => Ok(list),
        }
    }

    fn versions_from_api(&self, repo: &str) -> Result<Vec<Release>, String> {
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=100");
        match self.http.get_api(&url, None)? {
            Fetched::Body { text, .. } => release::parse_github_versions(&text, repo),
            Fetched::NotFound => Ok(Vec::new()),
            Fetched::RateLimited { reset } => {
                *self.limited_until.lock().unwrap_or_else(PoisonError::into_inner) = Some(retry_at(reset, crate::now()));
                Err("GitHub's request limit was reached. Try again later.".into())
            }
            Fetched::NotModified => Err("GitHub returned no version list. Try again.".into()),
        }
    }

    /// The release's notes without the API: every app keeps them in `docs/release-notes/<tag>.md`
    /// at the tag, and raw.githubusercontent.com costs no quota. Empty when the file isn't there
    /// or can't be read; the notes are a convenience, never a reason to fail a check.
    fn pages_notes(&self, repo: &str, tag: &str) -> String {
        if !release::valid_tag(tag) {
            return String::new();
        }
        match self.http.get_text(&format!("https://raw.githubusercontent.com/{repo}/{tag}/docs/release-notes/{tag}.md")) {
            Ok(Some(text)) => release::cap_notes(&text),
            Ok(None) => String::new(),
            Err(e) => {
                log::debug!("{repo}: the notes file of {tag}: {e}");
                String::new()
            }
        }
    }
}

/// The checksum lists a release can carry, the plain ones first. A release with only Linux packages
/// (Buzón's) publishes just `SHA256SUMS-linux`; without it here, a lookup that cannot use the API
/// finds no file for such an app and the card reads "Not available here".
const SUMS_LISTS: [&str; 5] = ["SHA256SUMS", "SHA256SUMS-macos", "SHA256SUMS-windows", "SHA256SUMS-linux", "SHA256SUMS.txt"];

/// GitHub's quota refills within the hour, so a later reset is a bad answer.
const MAX_LIMIT_WAIT: i64 = 60 * 60;

/// When to ask the API again after a refusal.
fn retry_at(reset: Option<i64>, now: i64) -> i64 {
    reset.unwrap_or(now + 15 * 60).min(now + MAX_LIMIT_WAIT)
}

/// Whether `location` is github.com's own release list for `repo`, which is where it sends a
/// request for the latest release of a repo that has published none.
fn is_release_list(location: &str, repo: &str) -> bool {
    let list = format!("https://github.com/{repo}/releases");
    location == list || location.strip_suffix('/') == Some(list.as_str())
}

/// Which route one lookup takes, with the three ways of asking handed in so the policy can be
/// tested without a network.
///
/// github.com's release pages go first: the `releases/latest` redirect for the newest stable
/// release, `releases.atom` for the newest of any kind when pre-releases are on. They cost no
/// quota. The REST API follows when they produced no answer (github.com unreachable, a redirect
/// that was not github.com's, a release without checksum lists). Only when neither answered does
/// the lookup settle for what the pages did say, then the last saved answer, and report the
/// failure when there is none.
fn resolve(
    repo: &str,
    limited: bool,
    ask_api: impl FnOnce() -> Result<Option<Answer>, String>,
    ask_pages: impl FnOnce() -> Result<Answer, String>,
    cached: impl FnOnce() -> Option<LatestRelease>,
) -> Answer {
    let mut from_pages = None;
    let mut pages_error = None;
    match ask_pages() {
        Ok(answer) if names_files(&answer) => return answer,
        Ok(answer) => from_pages = Some(answer),
        Err(e) => {
            log::info!("{repo}: release pages: {e}; trying the GitHub API");
            pages_error = Some(e);
        }
    }
    let api_error = if limited {
        None
    } else {
        match ask_api() {
            Ok(Some(answer)) => return answer,
            Ok(None) => None,
            Err(e) => Some(e),
        }
    };
    if let Some(answer) = from_pages {
        return answer;
    }
    if let Some(e) = &pages_error {
        log::warn!("{repo}: release pages: {e}");
    }
    let why = api_error.or(pages_error).unwrap_or_else(|| "GitHub's request limit was reached".into());
    match cached() {
        Some(latest) => Answer { latest, source: Source::Cache },
        None => Answer { latest: LatestRelease::Failed(why), source: Source::Cache },
    }
}

/// Whether a pages answer is complete: no release at all, or one whose files are listed with
/// checksums. A release found by its tag alone is worth keeping only if the API cannot say more.
fn names_files(answer: &Answer) -> bool {
    match &answer.latest {
        LatestRelease::Found(r) => r.assets.iter().any(|a| a.sha256.is_some()),
        LatestRelease::None => true,
        _ => false,
    }
}

impl ReleaseSource for GitHubSource {
    fn versions(&self, repo: &str) -> Result<Vec<Release>, String> {
        if let Some((at, list)) = self.versions_cache.lock().unwrap_or_else(PoisonError::into_inner).get(repo)
            && crate::now().saturating_sub(*at) < 15 * 60
        {
            return Ok(list.clone());
        }
        let list = match self.versions_from_pages(repo) {
            Ok(list) => list,
            Err(why) => {
                log::info!("{repo}: release pages: {why}; trying the GitHub API");
                if self.limited() {
                    return Err("GitHub's request limit was reached. Try again later.".into());
                }
                self.versions_from_api(repo)?
            }
        };
        self.versions_cache.lock().unwrap_or_else(PoisonError::into_inner).insert(repo.to_string(), (crate::now(), list.clone()));
        Ok(list)
    }

    fn latest(&self, repo: &str, prereleases: bool) -> Answer {
        resolve(repo, self.limited(), || self.ask_api(repo, prereleases), || self.ask_pages(repo, prereleases), || self.cached(repo, prereleases))
    }

    fn cached(&self, repo: &str, prereleases: bool) -> Option<LatestRelease> {
        self.entry(repo, prereleases).map(|e| e.release.map_or(LatestRelease::None, LatestRelease::Found))
    }

    fn newest_tag(&self, repo: &str) -> Option<String> {
        match self.http.redirect_target(&format!("https://github.com/{repo}/releases/latest")) {
            Ok(location) => location.as_deref().and_then(|l| release::tag_from_redirect(l, repo)),
            Err(e) => {
                log::debug!("{repo}: couldn't read the latest-release redirect: {e}");
                None
            }
        }
    }

    fn rate_limited_until(&self) -> Option<i64> {
        let until = *self.limited_until.lock().unwrap_or_else(PoisonError::into_inner);
        until.filter(|u| *u > crate::now())
    }

    fn save(&self) {
        let json = {
            let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            serde_json::to_vec(&*cache)
        };
        match json {
            Ok(bytes) => {
                if let Err(e) = crate::paths::write_atomic(&self.cache_path, &bytes) {
                    log::warn!("release cache: {e}");
                }
            }
            Err(e) => log::warn!("release cache: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const REPO: &str = "getnodalia/lienzo";
    /// What a blocked `api.github.com` leaves behind, and what github.com then says in turn.
    const NO_API: &str = "couldn't reach GitHub (io: connection refused)";
    const NO_PAGES: &str = "couldn't reach github.com (io: connection refused)";

    fn answer(tag: &str, source: Source) -> Answer {
        Answer { latest: LatestRelease::Found(Release { tag: tag.to_string(), ..Release::default() }), source }
    }

    /// An answer that names a file with its checksum, as one made from `SHA256SUMS` does.
    fn complete(tag: &str, source: Source) -> Answer {
        let asset = nodalia_launcher_core::release::Asset {
            name: "lienzo.AppImage".into(),
            size: 0,
            url: "https://github.com/getnodalia/lienzo/releases/download/x/lienzo.AppImage".into(),
            sha256: Some("0".repeat(64)),
        };
        Answer { latest: LatestRelease::Found(Release { tag: tag.to_string(), assets: vec![asset], ..Release::default() }), source }
    }

    fn tag_of(a: &Answer) -> Option<&str> {
        match &a.latest {
            LatestRelease::Found(r) => Some(r.tag.as_str()),
            _ => None,
        }
    }

    /// Records whether the API was asked, and answers `reply` when it was.
    fn api(asked: &Cell<bool>, reply: Result<Option<Answer>, String>) -> impl FnOnce() -> Result<Option<Answer>, String> {
        move || {
            asked.set(true);
            reply
        }
    }

    /// The quota-free route names a release's files from its checksum lists only. Buzón publishes
    /// one list, `SHA256SUMS-linux`, so it must be among them (it read "Not available here" while
    /// the API was out of quota).
    #[test]
    fn the_quota_free_route_reads_the_linux_checksum_list() {
        assert!(SUMS_LISTS.contains(&"SHA256SUMS-linux"));
        // The API route already takes every `SHA256SUMS-*` list; the two must agree.
        assert!(["SHA256SUMS", "SHA256SUMS-macos", "SHA256SUMS-windows"].iter().all(|n| SUMS_LISTS.contains(n)));
    }

    #[test]
    fn a_complete_pages_answer_ends_the_lookup_without_the_api() {
        // The point of the order: asking the REST API for twenty apps spends an anonymous
        // network's whole hourly quota, so it is left alone when the pages said everything.
        let asked = Cell::new(false);
        let a =
            resolve(REPO, false, api(&asked, Ok(Some(answer("v0.5.0", Source::GitHubApi)))), || Ok(complete("v0.6.0", Source::GitHubPages)), || None);
        assert_eq!((tag_of(&a), a.source), (Some("v0.6.0"), Source::GitHubPages));
        assert!(!asked.get(), "the API is left alone when the pages answered");
        // A repository with no release yet is an answer too.
        let a = resolve(REPO, false, api(&asked, Ok(None)), || Ok(Answer { latest: LatestRelease::None, source: Source::GitHubPages }), || None);
        assert_eq!((a.latest, a.source), (LatestRelease::None, Source::GitHubPages));
        assert!(!asked.get());
    }

    #[test]
    fn pages_that_cannot_be_reached_still_reach_the_api() {
        // A machine where github.com is blocked but api.github.com is not.
        for pages_error in [NO_PAGES, "github.com answered HTTP 429", "the latest-release redirect went somewhere that isn't github.com's"] {
            let asked = Cell::new(false);
            let a = resolve(REPO, false, api(&asked, Ok(Some(answer("v0.6.0", Source::GitHubApi)))), || Err(pages_error.into()), || None);
            assert!(asked.get(), "{pages_error}");
            assert_eq!((tag_of(&a), a.source), (Some("v0.6.0"), Source::GitHubApi), "{pages_error}");
        }
    }

    #[test]
    fn a_release_the_pages_only_know_by_tag_is_completed_by_the_api() {
        let asked = Cell::new(false);
        let a =
            resolve(REPO, false, api(&asked, Ok(Some(complete("v0.6.0", Source::GitHubApi)))), || Ok(answer("v0.6.0", Source::GitHubPages)), || None);
        assert!(asked.get());
        assert_eq!(a.source, Source::GitHubApi);
        // The API refused or is out of quota: what the pages did say still beats nothing.
        for limited in [false, true] {
            let asked = Cell::new(false);
            let a = resolve(REPO, limited, api(&asked, Err(NO_API.into())), || Ok(answer("v0.6.0", Source::GitHubPages)), || None);
            assert_eq!((tag_of(&a), a.source), (Some("v0.6.0"), Source::GitHubPages), "limited={limited}");
            assert_eq!(asked.get(), !limited);
        }
    }

    #[test]
    fn with_prereleases_on_the_release_feed_answers_without_the_api() {
        // The feed names pre-releases too, so the pages are asked first and the API left alone.
        let asked = Cell::new(false);
        let a = resolve(
            REPO,
            false,
            api(&asked, Ok(Some(answer("v0.5.0", Source::GitHubApi)))),
            || Ok(complete("v0.6.0-rc.1", Source::GitHubPages)),
            || None,
        );
        assert_eq!((tag_of(&a), a.source), (Some("v0.6.0-rc.1"), Source::GitHubPages));
        assert!(!asked.get(), "the API is left alone when the feed answered");
        // And the API still covers for a feed that could not be read.
        let a = resolve(
            REPO,
            false,
            api(&asked, Ok(Some(answer("v0.6.0-rc.1", Source::GitHubApi)))),
            || Err("the release feed could not be read".into()),
            || None,
        );
        assert!(asked.get());
        assert_eq!((tag_of(&a), a.source), (Some("v0.6.0-rc.1"), Source::GitHubApi));
    }

    #[test]
    fn when_neither_route_answers_the_saved_answer_stands_in() {
        let saved = || Some(LatestRelease::Found(Release { tag: "v0.5.0".into(), ..Release::default() }));
        let a = resolve(REPO, false, || Err(NO_API.into()), || Err(NO_PAGES.into()), saved);
        assert_eq!((tag_of(&a), a.source), (Some("v0.5.0"), Source::Cache));
    }

    #[test]
    fn with_nothing_saved_the_reason_is_what_the_user_is_told() {
        let a = resolve(REPO, false, || Err(NO_API.into()), || Err(NO_PAGES.into()), || None);
        assert_eq!(a.latest, LatestRelease::Failed(NO_API.into()));
        // The API known to be out of quota and the pages no help either: say what the pages said.
        let a = resolve(REPO, true, || Ok(None), || Err(NO_PAGES.into()), || None);
        assert_eq!(a.latest, LatestRelease::Failed(NO_PAGES.into()));
        // Pre-releases ask the pages too now (the feed), so they always have something to say.
    }

    #[test]
    fn only_github_coms_own_answer_is_read_as_no_release_yet() {
        // github.com sends a repo without releases to its release list. A sign-in page from a
        // captive portal or a filtering proxy must not be read the same way: the saved answer is
        // better than a confident "Coming soon" on every card.
        assert!(is_release_list("https://github.com/getnodalia/lienzo/releases", REPO));
        assert!(is_release_list("https://github.com/getnodalia/lienzo/releases/", REPO));
        for elsewhere in [
            "https://github.com/getnodalia/lienzo/releases/tag/v0.6.0",
            "https://github.com/getnodalia/lienzo/releases/latest",
            "https://github.com/getnodalia/lienzo",
            "https://github.com/someone-else/lienzo/releases",
            "http://portal.example/login?continue=github.com",
        ] {
            assert!(!is_release_list(elsewhere, REPO), "{elsewhere}");
        }
    }

    #[test]
    fn github_com_is_not_probed_again_for_every_app_once_it_is_silent() {
        let dir = tempfile::tempdir().unwrap();
        let source = GitHubSource::new(Http::new().unwrap(), dir.path().join("releases.json"));
        assert!(!source.pages_quiet());
        // An HTTP status is an answer: github.com is still worth asking for the next app.
        assert_eq!(source.note_pages_error("github.com answered HTTP 500".into()), "github.com answered HTTP 500");
        assert!(!source.pages_quiet());
        assert_eq!(source.note_pages_error(NO_PAGES.into()), NO_PAGES);
        assert!(source.pages_quiet());
        let err = source.ask_pages(REPO, false).unwrap_err();
        assert!(err.contains("couldn't be reached a moment ago"), "{err}");
    }

    #[test]
    fn a_refusal_waits_for_the_reset_github_names() {
        assert_eq!(retry_at(Some(1_000 + 600), 1_000), 1_600);
        assert_eq!(retry_at(None, 1_000), 1_000 + 15 * 60);
    }

    #[test]
    fn a_reset_past_the_quota_window_cannot_stop_the_api_for_good() {
        assert_eq!(retry_at(Some(i64::MAX), 1_000), 1_000 + 60 * 60);
        assert_eq!(retry_at(Some(99_999_999_999), 1_000), 1_000 + 60 * 60);
    }
}

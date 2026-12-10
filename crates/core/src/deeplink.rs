// SPDX-License-Identifier: MIT OR Apache-2.0
//! Links that open the launcher on an app: `nodalia://app/<id>`, for the buttons on the website.
//!
//! A link only ever names an app of the catalog, and it only brings that app's page forward: it
//! never installs, updates or removes anything. Whatever else a link says is ignored, so a link
//! from the outside cannot be made to mean more than that.

use crate::catalog::SuiteApp;

/// The scheme the launcher answers to.
pub const SCHEME: &str = "nodalia";

/// The id of the catalog app `link` names (`nodalia://app/lienzo`), or `None` for anything else.
pub fn app_from_link(link: &str) -> Option<&'static str> {
    let link = link.trim();
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    // A query or a fragment is not part of the app's name.
    let rest = rest.split(['?', '#']).next()?;
    let id = rest.strip_prefix("app/")?.trim_end_matches('/');
    SuiteApp::by_id(&id.to_ascii_lowercase()).map(|app| app.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_app_is_found_whatever_the_case_or_the_trimmings() {
        for link in
            ["nodalia://app/lienzo", "NODALIA://app/Lienzo", "nodalia://app/lienzo/", "nodalia://app/lienzo?from=web#top", "  nodalia://app/lienzo\n"]
        {
            assert_eq!(app_from_link(link), Some("lienzo"), "{link}");
        }
    }

    #[test]
    fn anything_else_is_ignored() {
        for link in [
            "",
            "nodalia://",
            "nodalia://app/",
            "nodalia://app/notanapp",
            "nodalia://install/lienzo",
            "nodalia://app/lienzo/extra",
            "nodalia://app/../lienzo",
            "https://app/lienzo",
            "nodalia:app/lienzo",
            "nodalia://app/lienzo%00",
        ] {
            assert_eq!(app_from_link(link), None, "{link}");
        }
    }
}

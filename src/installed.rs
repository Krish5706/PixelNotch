//! Shared installed-app detection from `shell:AppsFolder` on a background
//! thread, used by Music, AI, and Settings.

/// Previously scanned `(display_name, AppUserModelID)` pairs from `shell:AppsFolder`.
pub fn cached() -> Option<Vec<(String, String)>> {
    crate::search::shell::cached_apps()
}

/// Scans `shell:AppsFolder` on a background thread and invokes `on_done` when ready.
pub fn refresh(on_done: impl FnOnce() + Send + 'static) {
    crate::search::shell::refresh_apps(on_done);
}

/// Filters out installer/uninstaller/documentation helper shortcuts.
pub fn is_ignored_shortcut(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["uninstall", "reset", "documentation", "website", "release notes", "skinned", "updater", "setup", "installer"]
        .iter()
        .any(|w| lower.contains(w))
}

/// Matches an installed app from `installed`:
/// 1. By any `id_fragments` substring in its AppUserModelID (case-insensitive).
/// 2. Otherwise by `exact_name` (case-insensitive).
/// Never treats a well-formed ID as proof of installation.
pub fn match_app(installed: &[(String, String)], id_fragments: &[&str], exact_name: &str) -> Option<(String, String)> {
    for (name, id) in installed {
        if is_ignored_shortcut(name) {
            continue;
        }
        let id_low = id.to_ascii_lowercase();
        if id_fragments.iter().any(|frag| !frag.is_empty() && id_low.contains(&frag.to_ascii_lowercase())) {
            return Some((name.clone(), id.clone()));
        }
    }
    let wanted = exact_name.trim();
    if wanted.is_empty() {
        return None;
    }
    for (name, id) in installed {
        if !is_ignored_shortcut(name) && name.trim().eq_ignore_ascii_case(wanted) {
            return Some((name.clone(), id.clone()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_by_id_fragment_then_exact_name() {
        let list = vec![
            ("Spotify Free".into(), "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into()),
            ("Rustle".into(), r"C:\Users\me\AppData\Local\Programs\Rustle\rustle.exe".into()),
            ("Sonora Beta".into(), r"C:\Apps\sonora-beta.exe".into()),
            ("Uninstall Rustle".into(), r"C:\Apps\uninstall-rustle.exe".into()),
        ];

        // Fragment match wins even if display name differs slightly.
        let sp = match_app(&list, &["SpotifyAB.SpotifyMusic"], "Spotify").unwrap();
        assert_eq!(sp.0, "Spotify Free");

        // Exact name match works when fragment isn't matched.
        let ru = match_app(&list, &["NoSuchFragment"], "Rustle").unwrap();
        assert_eq!(ru.0, "Rustle");

        // Partial name ("Sonora" vs "Sonora Beta") does not false-match exact name.
        assert_eq!(match_app(&list, &["NoSuchFragment"], "Sonora"), None);

        // Well-formed IDs not in `list` are never treated as installed.
        assert_eq!(match_app(&list, &["Claude_pzs8sxrjxfjjc!Claude"], "Claude"), None);
    }
}

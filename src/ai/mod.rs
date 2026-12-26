//! The AI tab: the well-known assistants a click away, and the user's own
//! (#27), apps on this PC or websites. A tile only opens the page or starts
//! the app; PixelNotch itself sends them nothing.

pub mod panel;

use crate::config::{AiApp, AiCfg};
use crate::settings::edit::toml_string;
use crate::taskbar::pins::valid_app_id;
use crate::ui::brand::Brand;

pub struct Link {
    /// How `ai.hidden` names it.
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub brand: Brand,
}

const fn link(id: &'static str, name: &'static str, brand: Brand, url: &'static str) -> Link {
    Link { id, name, url, brand }
}

pub const LINKS: [Link; 14] = [
    link("chatgpt", "ChatGPT", Brand::ChatGpt, "https://chatgpt.com/"),
    link("claude", "Claude", Brand::Claude, "https://claude.ai/"),
    link("gemini", "Gemini", Brand::Gemini, "https://gemini.google.com/"),
    link("perplexity", "Perplexity", Brand::Perplexity, "https://www.perplexity.ai/"),
    link("copilot", "Copilot", Brand::Copilot, "https://copilot.microsoft.com/"),
    link("grok", "Grok", Brand::Grok, "https://grok.com/"),
    link("deepseek", "DeepSeek", Brand::DeepSeek, "https://chat.deepseek.com/"),
    link("meta", "Meta AI", Brand::MetaAi, "https://www.meta.ai/"),
    link("mistral", "Mistral", Brand::Mistral, "https://chat.mistral.ai/"),
    link("qwen", "Qwen", Brand::Qwen, "https://chat.qwen.ai/"),
    link("kimi", "Kimi", Brand::Kimi, "https://www.kimi.com/"),
    link("notebooklm", "NotebookLM", Brand::NotebookLm, "https://notebooklm.google.com/"),
    link("poe", "Poe", Brand::Poe, "https://poe.com/"),
    link("huggingchat", "HuggingChat", Brand::HuggingFace, "https://huggingface.co/chat/"),
];

/// The most tiles the tab has room for: three rows of seven.
pub const MAX_TILES: usize = 21;

/// The longest name an added tile keeps.
const MAX_NAME: usize = 24;

/// What a tile shows above its name.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Brand(Brand),
    /// The app's own icon, read from this.
    App(String),
    /// A website the user added.
    Site,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// Stable key in `ai.order` (`Link::id` or `app:<target>`).
    pub key: String,
    pub name: String,
    pub target: String,
    pub face: Face,
}

/// Key used for a user-added assistant in `ai.order`.
pub fn app_order_key(target: &str) -> String {
    format!("app:{}", target.trim().to_ascii_lowercase())
}

/// One assistant in display order (built-in or user-added).
#[derive(Clone, Copy)]
pub enum Entry<'a> {
    BuiltIn(&'static Link),
    Own(usize, &'a AiApp),
}

impl Entry<'_> {
    pub fn order_key(&self) -> String {
        match self {
            Entry::BuiltIn(link) => link.id.to_string(),
            Entry::Own(_, app) => app_order_key(&app.target),
        }
    }
}

/// All built-in and user-added assistants in `cfg.order`, with unlisted
/// built-in ones next and unlisted added ones last.
pub fn ordered_entries(cfg: &AiCfg) -> Vec<Entry<'_>> {
    let mut all: Vec<(usize, Entry<'_>)> = Vec::with_capacity(LINKS.len() + cfg.apps.len());
    for (index, link) in LINKS.iter().enumerate() {
        all.push((index, Entry::BuiltIn(link)));
    }
    for (index, app) in cfg.apps.iter().enumerate() {
        all.push((LINKS.len() + index, Entry::Own(index, app)));
    }
    all.sort_by_key(|(default_index, entry)| {
        let key = entry.order_key();
        let pos = cfg.order.iter().position(|saved| saved.eq_ignore_ascii_case(&key)).unwrap_or(usize::MAX);
        (pos, *default_index)
    });
    all.into_iter().map(|(_, entry)| entry).collect()
}

/// `saved` with the keys in `shown` placed in that order; keys not currently
/// shown (hidden or removed) stay where they were.
pub fn reordered(saved: &[String], shown: &[String]) -> Vec<String> {
    let mut next = shown.iter().cloned();
    let mut seen: Vec<String> = Vec::with_capacity(saved.len());
    let mut out = Vec::with_capacity(saved.len().max(shown.len()));
    for key in saved {
        if seen.iter().any(|prior| prior.eq_ignore_ascii_case(key)) {
            continue;
        }
        seen.push(key.clone());
        if shown.iter().any(|shown_key| shown_key.eq_ignore_ascii_case(key)) {
            out.extend(next.next());
        } else {
            out.push(key.clone());
        }
    }
    out.extend(next);
    out
}

/// Built-in AI apps with their Windows AppUserModelID fragments for `shell:AppsFolder` matching.
const AI_ID_FRAGMENTS: [(&str, &[&str]); 5] = [
    ("chatgpt", &["OpenAI.ChatGPT"]),
    ("claude", &["Claude_"]),
    ("copilot", &["Microsoft.Copilot"]),
    ("perplexity", &["Perplexity.Perplexity"]),
    ("jan", &["Jan.Jan"]),
];

/// Matches an installed app's name to one of the built-in vector `Brand` icons.
pub fn brand_for_name(name: &str) -> Option<(&'static str, Brand)> {
    let n = name.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let has = |w: &str| n.match_indices(w).any(|(i, _)| edge(n[..i].chars().next_back()) && edge(n[i + w.len()..].chars().next()));
    if has("le chat") {
        return Some(("mistral", Brand::Mistral));
    }
    LINKS.iter().find(|l| has(&l.name.to_lowercase())).map(|l| (l.id, l.brand))
}

/// The tiles the AI tab shows: when `cfg.show_installed` is on, shows
/// installed desktop AI apps matched via `shell:AppsFolder` (by ID fragment,
/// then exact name, picking built-in brand icons when available, and falling
/// back to defaults if none are installed); otherwise shows built-in and
/// user-added assistants in `cfg.order`.
pub fn tiles(cfg: &AiCfg) -> Vec<Tile> {
    let installed = if cfg.show_installed {
        crate::installed::cached().unwrap_or_default()
    } else {
        Vec::new()
    };
    tiles_with(cfg, &installed, crate::taskbar::icons::opens)
}

pub fn tiles_with(cfg: &AiCfg, installed: &[(String, String)], _app_exists: impl Fn(&str) -> bool) -> Vec<Tile> {
    if cfg.show_installed {
        let mut inst: Vec<Tile> = Vec::new();
        // 1. Match known built-in assistants by ID fragment, then exact name.
        for link in LINKS {
            if is_hidden(cfg, link.id) {
                continue;
            }
            let frags = AI_ID_FRAGMENTS.iter().find(|(id, _)| *id == link.id).map_or(&[][..], |(_, f)| *f);
            if let Some((name, id)) = crate::installed::match_app(installed, frags, link.name) {
                let target = format!("{APPS_FOLDER}{id}");
                if !inst.iter().any(|t| t.target.eq_ignore_ascii_case(&target)) {
                    inst.push(Tile {
                        key: link.id.into(),
                        name: name.chars().take(MAX_NAME).collect(),
                        target,
                        face: Face::Brand(link.brand),
                    });
                }
            }
        }
        // 2. Any other local AI assistants in `shell:AppsFolder`.
        for (name, id) in installed {
            if !looks_like_assistant(name) || crate::installed::is_ignored_shortcut(name) {
                continue;
            }
            let target = format!("{APPS_FOLDER}{id}");
            let (key, face) = match brand_for_name(name) {
                Some((brand_id, brand)) => (brand_id.to_string(), Face::Brand(brand)),
                None => (app_order_key(&target), Face::App(target.clone())),
            };
            if is_hidden(cfg, &key)
                || inst.iter().any(|t| t.name.eq_ignore_ascii_case(name) || t.target.eq_ignore_ascii_case(&target))
            {
                continue;
            }
            inst.push(Tile {
                key,
                name: name.chars().take(MAX_NAME).collect(),
                target,
                face,
            });
        }
        // 3. User-added apps in Settings always win.
        for app in &cfg.apps {
            if !is_hidden(cfg, &app_order_key(&app.target))
                && opens(&app.target)
                && !inst.iter().any(|t| t.target.eq_ignore_ascii_case(&app.target))
            {
                let face = if is_site(&app.target) {
                    Face::Site
                } else {
                    brand_for_name(&app.name).map_or_else(|| Face::App(app.target.clone()), |(_, b)| Face::Brand(b))
                };
                inst.push(Tile {
                    key: app_order_key(&app.target),
                    name: app.name.chars().take(MAX_NAME).collect(),
                    target: app.target.clone(),
                    face,
                });
            }
        }
        if !inst.is_empty() {
            inst.truncate(MAX_TILES);
            return inst;
        }
    }
    ordered_entries(cfg)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::BuiltIn(link) if !is_hidden(cfg, link.id) => Some(Tile {
                key: link.id.into(),
                name: link.name.into(),
                target: link.url.into(),
                face: Face::Brand(link.brand),
            }),
            Entry::Own(_, app) if opens(&app.target) => Some(Tile {
                key: app_order_key(&app.target),
                name: app.name.chars().take(MAX_NAME).collect(),
                target: app.target.clone(),
                face: if is_site(&app.target) { Face::Site } else { Face::App(app.target.clone()) },
            }),
            _ => None,
        })
        .take(MAX_TILES)
        .collect()
}

pub fn is_hidden(cfg: &AiCfg, id: &str) -> bool {
    cfg.hidden.iter().any(|h| h == id)
}

/// Whether the tab has room for one more.
pub fn has_room(cfg: &AiCfg) -> bool {
    tiles(cfg).len() < MAX_TILES
}

pub fn is_site(target: &str) -> bool {
    let t = target.to_ascii_lowercase();
    (t.starts_with("https://") || t.starts_with("http://")) && site_host(target).is_some()
}

/// Whether `target` is something a tile may open: a web page, a Start app
/// or a program file. Anything else in the config is left out.
pub fn opens(target: &str) -> bool {
    if is_site(target) {
        return true;
    }
    if let Some(id) = target.strip_prefix(APPS_FOLDER) {
        return valid_app_id(id);
    }
    is_program_path(target)
}

const APPS_FOLDER: &str = r"shell:AppsFolder\";

/// A full path (`C:\…`) to a program or a shortcut.
fn is_program_path(t: &str) -> bool {
    let b = t.as_bytes();
    let lower = t.to_ascii_lowercase();
    b.len() > 3 && b[0].is_ascii_alphabetic() && &t[1..3] == ":\\" && (lower.ends_with(".exe") || lower.ends_with(".lnk")) && !t.contains('"')
}

/// The host of an `http(s)://` link, when it looks like one.
fn site_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    let ok = host.contains('.') && !host.starts_with('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    ok.then_some(host)
}

/// A site's name from its host: "chat.mistral.ai" is "Mistral".
fn site_name(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').collect();
    let main = labels.len().checked_sub(2).map_or(labels[0], |i| labels[i]);
    let mut c = main.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// What "Paste link" adds: a web page's link, or the path of a program or
/// shortcut on this PC (Explorer's "Copy as path" puts quotes around it).
pub fn from_paste(text: &str) -> Option<AiApp> {
    let t = text.trim().trim_matches('"').trim();
    if t.contains(['\r', '\n']) {
        return None;
    }
    if is_site(t) {
        return Some(AiApp { name: site_name(site_host(t)?), target: t.to_string() });
    }
    if !is_program_path(t) || !std::path::Path::new(t).is_file() {
        return None;
    }
    let name = std::path::Path::new(t).file_stem()?.to_string_lossy().chars().take(MAX_NAME).collect();
    Some(AiApp { name, target: t.to_string() })
}

/// Names that tell an AI assistant among the apps on this PC, as whole words.
const ASSISTANTS: [&str; 24] = [
    "chatgpt", "claude", "copilot", "gemini", "perplexity", "deepseek", "grok", "mistral", "le chat", "qwen", "kimi", "poe",
    "notebooklm", "huggingchat", "lm studio", "ollama", "jan", "msty", "opencode", "gpt4all", "anythingllm", "chatbox",
    "cherry studio", "meta ai",
];

pub fn looks_like_assistant(name: &str) -> bool {
    let n = name.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    ASSISTANTS.iter().any(|w| {
        n.match_indices(w).any(|(i, _)| edge(n[..i].chars().next_back()) && edge(n[i + w.len()..].chars().next()))
    })
}

/// The assistants among the apps (name, AppUserModelID) Windows lists that
/// the tab doesn't have yet, by name.
pub fn found(apps: &[(String, String)], cfg: &AiCfg) -> Vec<AiApp> {
    let mut out: Vec<AiApp> = apps
        .iter()
        .filter(|(name, id)| looks_like_assistant(name) && valid_app_id(id))
        .map(|(name, id)| AiApp { name: name.chars().take(MAX_NAME).collect(), target: format!("{APPS_FOLDER}{id}") })
        .filter(|a| !cfg.apps.iter().any(|b| b.target.eq_ignore_ascii_case(&a.target)))
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}

/// `ai.apps` as a one-line TOML array of tables.
pub fn apps_toml(list: &[AiApp]) -> String {
    let items: Vec<String> = list.iter().map(|a| format!("{{ name = {}, target = {} }}", toml_string(&a.name), toml_string(&a.target))).collect();
    format!("[{}]", items.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, target: &str) -> AiApp {
        AiApp { name: name.into(), target: target.into() }
    }

    #[test]
    fn by_default_the_tab_shows_the_fourteen_assistants_in_order() {
        let t = tiles(&AiCfg::default());
        assert_eq!(t.len(), LINKS.len());
        assert_eq!(t[0].name, "ChatGPT");
        assert!(t.iter().all(|t| matches!(t.face, Face::Brand(_))));
    }

    #[test]
    fn hidden_ones_go_and_added_ones_come_after_the_rest() {
        let cfg = AiCfg {
            hidden: vec!["poe".into(), "grok".into()],
            apps: vec![app("Claude", r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude"), app("Phind", "https://www.phind.com/")],
            ..Default::default()
        };
        let t = tiles(&cfg);
        assert_eq!(t.len(), 14);
        assert!(!t.iter().any(|t| t.name == "Poe" || t.name == "Grok"));
        assert_eq!(t[12].face, Face::App(r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude".into()));
        assert_eq!(t[13].face, Face::Site);
    }

    #[test]
    fn targets_that_are_not_a_page_an_app_or_a_program_are_left_out() {
        for bad in ["javascript:alert(1)", "file:///C:/x.exe", "cmd /c del", r"C:\x.bat", "https://", "notepad.exe", r#"C:\a".exe"#] {
            assert!(!opens(bad), "{bad}");
        }
        for good in ["https://claude.ai/", "http://localhost.test:8080/x", r"shell:AppsFolder\Microsoft.Copilot_8wekyb3d8bbwe!App", r"C:\Apps\LM Studio\LM Studio.exe", r"D:\x\Jan.lnk"] {
            assert!(opens(good), "{good}");
        }
    }

    #[test]
    fn the_tab_never_has_more_tiles_than_it_has_room_for() {
        let cfg = AiCfg { apps: (0..20).map(|i| app(&format!("S{i}"), &format!("https://s{i}.example.com/"))).collect(), ..Default::default() };
        assert_eq!(tiles(&cfg).len(), MAX_TILES);
        assert!(!has_room(&cfg));
        assert!(has_room(&AiCfg::default()));
    }

    #[test]
    fn a_pasted_link_is_named_after_its_site() {
        assert_eq!(from_paste("  https://chat.mistral.ai/chat \n"), Some(app("Mistral", "https://chat.mistral.ai/chat")));
        assert_eq!(from_paste("https://www.phind.com").map(|a| a.name), Some("Phind".into()));
        assert_eq!(from_paste("https://claude.ai/new").map(|a| a.name), Some("Claude".into()));
        assert_eq!(from_paste("just some words"), None);
        assert_eq!(from_paste("javascript:alert(1)"), None);
        assert_eq!(from_paste("https://a.com/\nhttps://b.com/"), None);
    }

    #[test]
    fn a_pasted_program_path_is_kept_only_when_the_file_is_there() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
        let got = from_paste(&format!("\"{exe}\"")).expect("this test's own program");
        assert_eq!(got.target, exe);
        assert!(!got.name.is_empty());
        assert_eq!(from_paste(r"C:\nowhere\none.exe"), None);
    }

    #[test]
    fn assistants_are_told_by_whole_words_in_their_names() {
        for yes in ["Claude", "ChatGPT", "LM Studio", "Jan", "Perplexity - Ask Anything", "Microsoft Copilot"] {
            assert!(looks_like_assistant(yes), "{yes}");
        }
        for no in ["Microsoft Edge", "Janitor", "Notepad", "Poetry", "Calculator"] {
            assert!(!looks_like_assistant(no), "{no}");
        }
    }

    #[test]
    fn found_lists_assistants_not_added_yet_once_each() {
        let apps = vec![
            ("Notepad".to_string(), "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".to_string()),
            ("Claude".to_string(), "Claude_pzs8sxrjxfjjc!Claude".to_string()),
            ("ChatGPT".to_string(), "OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0!ChatGPT".to_string()),
            ("ChatGPT".to_string(), "OpenAI.ChatGPT_other!App".to_string()),
        ];
        let cfg = AiCfg { apps: vec![app("Claude", r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude")], ..Default::default() };
        let f = found(&apps, &cfg);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "ChatGPT");
        assert!(f[0].target.starts_with(APPS_FOLDER));
    }

    #[test]
    fn added_ones_are_written_so_the_config_reads_them_back() {
        let list = vec![app("Say \"hi\"", r"C:\Apps\x.exe"), app("Phind", "https://www.phind.com/")];
        let text = crate::settings::edit::set_value("", "ai", "apps", &apps_toml(&list));
        let cfg = crate::config::parse(&text).expect("parses");
        assert_eq!(cfg.ai.apps, list);
        assert_eq!(apps_toml(&[]), "[]");
    }
    #[test]
    fn custom_order_mixes_built_in_and_added_assistants() {
        let phind = app("Phind", "https://www.phind.com/");
        let cfg = AiCfg {
            order: vec![app_order_key(&phind.target), "kimi".into(), "claude".into()],
            apps: vec![phind],
            ..Default::default()
        };
        let list = tiles(&cfg);
        assert_eq!(list[0].name, "Phind");
        assert_eq!(list[1].name, "Kimi");
        assert_eq!(list[2].name, "Claude");
        assert_eq!(list[3].name, "ChatGPT");
    }

    #[test]
    fn installed_ai_apps_use_built_in_brand_icons_when_known() {
        let cfg = AiCfg { show_installed: true, ..Default::default() };
        let installed = vec![
            ("ChatGPT".into(), "OpenAI.ChatGPT!App".into()),
            ("Claude".into(), "Anthropic.Claude!App".into()),
            ("Ollama".into(), r"C:\Apps\Ollama\ollama.exe".into()),
        ];
        let t = tiles_with(&cfg, &installed, |_| false);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].face, Face::Brand(Brand::ChatGpt));
        assert_eq!(t[1].face, Face::Brand(Brand::Claude));
        assert_eq!(t[2].face, Face::App(r"shell:AppsFolder\C:\Apps\Ollama\ollama.exe".into()));
    }

    #[test]
    fn reordering_keeps_hidden_assistants_in_place() {
        let saved = ["chatgpt", "poe", "claude"].map(String::from);
        let shown = ["claude", "chatgpt", "gemini"].map(String::from);
        assert_eq!(reordered(&saved, &shown), ["claude", "poe", "chatgpt", "gemini"]);
    }
}

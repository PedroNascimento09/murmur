// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
fn window(handle: usize, app: &str, title: &str) -> WindowInfo {
    WindowInfo {
        handle,
        app: app.to_string(),
        title: title.to_string(),
    }
}
#[test]
fn web_addresses_need_http_and_a_real_host() {
    assert_eq!(
        checked_url(" https://example.com/a?b=1 ").unwrap(),
        "https://example.com/a?b=1"
    );
    assert!(checked_url("http://localhost:3000").is_err());
    assert!(checked_url("example.com").is_err());
    assert!(checked_url("file:///C:/Windows").is_err());
    assert!(checked_url("javascript:alert(1)").is_err());
    assert!(checked_url("https://user@example.com").is_err());
    assert!(checked_url("https://exa mple.com").is_err());
    assert!(checked_url("https://example.com\nmore").is_err());
}
#[test]
fn known_apps_are_recognized_by_their_names_and_aliases() {
    let exes = vec![
        (
            "crashpad_handler".to_string(),
            PathBuf::from("crashpad_handler.exe"),
        ),
        ("ROB RUN".to_string(), PathBuf::from("ROB RUN.exe")),
    ];
    assert_eq!(
        game_exe("Rob Run", &exes),
        Some(PathBuf::from("ROB RUN.exe"))
    );
    assert_eq!(
        game_exe("Rob Run", &exes[..1]),
        Some(PathBuf::from("crashpad_handler.exe"))
    );
    assert_eq!(game_exe("Rob Run", &[]), None);
    let notepad = prepare_open(Some("notepad"), None, None).unwrap();
    assert_eq!(notepad.label, "Notepad");
    assert_eq!(notepad.launch, Launch::Program("notepad.exe".to_string()));
    assert!(approved(&notepad, "open notepad and write hello"));
    assert!(approved(&notepad, "abre o bloco de notas"));
    assert!(!approved(&notepad, "open the calculator"));
    let calc = prepare_open(Some("calculadora"), None, None).unwrap();
    assert_eq!(calc.label, "Calculator");
    assert!(approved(&calc, "abre a calculadora"));
    assert!(!approved(&calc, "open notepad"));
    assert!(prepare_open(Some("C:/Windows/System32/notepad.exe"), None, None).is_err());
    let unknown = prepare_open(Some("Figma"), None, None).unwrap();
    assert_eq!(unknown.launch, Launch::Search("Figma".to_string()));
    assert!(approved(&unknown, "abre o figma"));
    assert!(!approved(&unknown, "abre o notepad"));
    assert!(!approved(&notepad, "nao abre o notepad"));
    assert!(!approved(&notepad, "do not open notepad"));
    assert!(!approved_close("nao fecha o notepad", Some("Notepad")));
    assert!(!approved_close("do not close notepad", Some("Notepad")));
}
#[test]
fn phrase_boundaries_respect_unicode_letters() {
    assert!(has_phrase("abre o bloco de notas", "bloco"));
    assert!(!has_phrase("abre o bloco ação", "bloco aç"));
    assert!(has_phrase("configuração avançada", "configuração"));
    assert!(!has_phrase("reconfiguração", "configuração"));
    assert!(!has_phrase("ação", "çã"));
}
#[test]
fn a_bare_browser_close_needs_one_browser_and_tabs_are_rejected() {
    let two = vec![
        window(1, "chrome", "Docs - Google Chrome"),
        window(2, "msedge", "Mail"),
    ];
    assert!(pick_close_window(&two, "browser").is_err());
    assert!(pick_close_window(&two, "navegador").is_err());
    let one = vec![
        window(1, "firefox", "Docs"),
        window(2, "notepad", "notes.txt"),
    ];
    assert_eq!(pick_close_window(&one, "browser").unwrap().handle, 1);
    assert_eq!(pick_close_window(&one, "navegador").unwrap().handle, 1);
    assert!(pick_close_window(&one, "aba do browser")
        .unwrap_err()
        .contains("cannot close a single tab"));
    let none = vec![window(2, "notepad", "notes.txt")];
    assert!(pick_close_window(&none, "browser").is_err());
}
#[test]
fn urls_are_approved_only_when_the_request_mentions_the_host() {
    let site = prepare_open(None, Some("https://www.example.com/docs"), None).unwrap();
    assert_eq!(site.label, "https://www.example.com/docs");
    assert!(approved(&site, "open example.com"));
    assert!(approved(&site, "open example"));
    assert!(approved(&site, "abre https://www.example.com/docs"));
    assert!(!approved(&site, "open notepad"));
    let search = prepare_open(
        None,
        Some("https://www.google.com/search?q=paisagens+portuguesas"),
        None,
    )
    .unwrap();
    assert!(approved(
        &search,
        "Vai ao Google e pesquisa paisagens portuguesas."
    ));
    assert!(!approved(&search, "open notepad"));
    let page = prepare_open(None, Some(&search_url("Ronaldo")), None).unwrap();
    assert!(approved(&page, "Abre uma página do Ronaldo."));
    assert!(!approved(&page, "Abre uma página do Messi."));
}
#[test]
fn bare_domains_become_https_links_and_file_names_do_not() {
    assert_eq!(
        bare_url("github.com").as_deref(),
        Some("https://github.com")
    );
    assert_eq!(
        bare_url("www.example.pt").as_deref(),
        Some("https://www.example.pt")
    );
    assert_eq!(
        bare_url("news.ycombinator.com").as_deref(),
        Some("https://news.ycombinator.com")
    );
    assert_eq!(bare_url("notepad"), None);
    assert_eq!(bare_url("report.txt"), None);
    assert_eq!(bare_url("setup.exe"), None);
    assert_eq!(bare_url("Notes.app"), None);
    assert_eq!(bare_url("https://github.com"), None);
    assert_eq!(bare_url("github.com/user"), None);
    assert_eq!(bare_url("two words.com"), None);
    let site = prepare_open(Some("github.com"), None, None).unwrap();
    assert_eq!(site.launch, Launch::Url("https://github.com".to_string()));
    assert!(approved(&site, "abre github.com"));
    let app = prepare_open(Some("notepad"), None, None).unwrap();
    assert_eq!(app.launch, Launch::Program("notepad.exe".to_string()));
}
#[test]
fn mail_drafts_are_checked_and_need_the_address_in_the_request() {
    let draft = "mailto:ana@exemplo.pt?subject=Ol%C3%A1&body=Teste";
    assert_eq!(checked_url(draft).unwrap(), draft);
    assert!(checked_url("mailto:ana@exemplo.pt").is_ok());
    assert!(checked_url("mailto://ana@exemplo.pt").is_err());
    assert!(checked_url("mailto:ana@exemplo.pt?cc=joao@exemplo.pt").is_err());
    assert!(checked_url("mailto:ana@exemplo.pt?subject=bad%zz").is_err());
    assert!(checked_url("mailto:without-at").is_err());
    assert!(checked_url("mailto:ana@exemplo.pt#frag").is_err());
    let prepared = prepare_open(None, Some(draft), None).unwrap();
    assert!(matches!(prepared.launch, Launch::Mailto(_)));
    assert_eq!(prepared.label, "an email draft to ana@exemplo.pt");
    assert!(approved(
        &prepared,
        "manda um email para ana@exemplo.pt sobre o projeto"
    ));
    assert!(!approved(&prepared, "open notepad"));
}
#[test]
fn search_urls_encode_words_and_accents() {
    assert_eq!(
        search_url("paisagens portuguesas"),
        "https://www.google.com/search?q=paisagens+portuguesas"
    );
    assert_eq!(
        search_url("notícias de hoje"),
        "https://www.google.com/search?q=not%C3%ADcias+de+hoje"
    );
}
#[test]
fn folders_resolve_inside_the_profile_and_need_to_exist() {
    let home = std::env::temp_dir().join(format!("murmur-desktop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("Downloads")).unwrap();
    let (name, label, path) = folder_target("transferências", &home).unwrap();
    assert_eq!(name, "Downloads");
    assert_eq!(label, "the Downloads folder");
    assert_eq!(path, home.join("Downloads"));
    assert!(folder_target("documents", &home).is_err());
    assert!(folder_target("somewhere else", &home).is_err());
    let _ = std::fs::remove_dir_all(&home);
}
#[test]
fn a_single_open_request_is_required() {
    assert!(prepare_open(None, None, None).is_err());
    assert!(prepare_open(Some("notepad"), None, Some("downloads")).is_err());
}
#[test]
fn shortcuts_match_by_exact_name_then_unique_word() {
    let entries = vec![
        ("Visual Studio Code".to_string(), PathBuf::from("code.lnk")),
        (
            "Visual Studio Installer".to_string(),
            PathBuf::from("vs.lnk"),
        ),
        ("Spotify".to_string(), PathBuf::from("spotify.lnk")),
    ];
    assert_eq!(
        pick_shortcut(&entries, "spotify").unwrap().unwrap().0,
        "Spotify"
    );
    assert_eq!(
        pick_shortcut(&entries, "code").unwrap().unwrap().0,
        "Visual Studio Code"
    );
    assert!(pick_shortcut(&entries, "visual studio").is_err());
    assert!(pick_shortcut(&entries, "nothing").unwrap().is_none());
}
#[test]
fn discourse_negations_do_not_cancel_the_request() {
    assert!(!negated(
        "Não, estás a ver o bloco de notas aberto, apaga isso tudo."
    ));
    assert!(!negated("Não sei quem mais, apaga isso tudo."));
    assert!(negated("não apagues nada"));
    assert!(negated("do not open notepad"));
}
#[test]
fn opening_without_a_mention_waits_for_confirmation() {
    let prepared = prepare_open(Some("notepad"), None, None).unwrap();
    assert!(!approved(&prepared, "open the text editor"));
    assert_eq!(ask_open(&prepared), "Open Notepad?");
    assert!(pending());
    assert_eq!(decline_open().as_deref(), Some("Nothing was opened."));
    assert!(!pending());
}
#[test]
fn windows_are_picked_by_app_or_title_and_ambiguity_is_reported() {
    let list = vec![
        window(1, "notepad", "notes.txt - Notepad"),
        window(2, "chrome", "Docs - Google Chrome"),
        window(3, "chrome", "Mail - Google Chrome"),
    ];
    assert_eq!(pick_window(&list, "notepad").unwrap().handle, 1);
    assert_eq!(pick_window(&list, "Docs").unwrap().handle, 2);
    assert!(pick_window(&list, "chrome").is_err());
    assert!(pick_window(&list, "nothing").is_err());
    let text = windows_text(&list, 2);
    assert!(text.contains("- notepad: notes.txt - Notepad"));
    assert!(text.contains("(1 more)"));
}
#[test]
fn an_app_already_in_front_counts_as_opened() {
    let notepad = prepare_open(Some("notepad"), None, None).unwrap();
    assert!(super::same_app_window(
        &notepad,
        &window(1, "notepad", "notes.txt - Notepad")
    ));
    assert!(!super::same_app_window(
        &notepad,
        &window(2, "chrome", "Docs - Google Chrome")
    ));
    let url = prepare_open(None, Some("https://www.example.com"), None).unwrap();
    assert!(!super::same_app_window(
        &url,
        &window(2, "chrome", "Example")
    ));
}
#[test]
fn browser_and_explorer_processes_are_recognized() {
    assert!(super::browser_app("chrome"));
    assert!(super::browser_app("msedge"));
    assert!(super::browser_app("firefox"));
    assert!(super::browser_app("arc"));
    assert!(!super::browser_app("search"));
    assert!(!super::browser_app("notepad"));
    assert!(super::explorer_app("explorer"));
    assert!(!super::explorer_app("explorerx"));
}

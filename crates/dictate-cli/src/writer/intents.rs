// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn fast_click_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let text = crate::desktop::normalize(request);
    let mut words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.len() < 3 || words.len() > 14 {
        return None;
    }
    const PREFIX: &[&str] = &[
        "por",
        "favor",
        "please",
        "quero",
        "que",
        "podes",
        "pode",
        "podias",
        "consegues",
    ];
    while words.len() > 3 && PREFIX.contains(&words[0]) {
        words.remove(0);
    }
    if words.len() < 3 || words.len() > 10 {
        return None;
    }
    let mut count = 1;
    if words.len() >= 2
        && ((words[0] == "duplo" && words[1] == "clique")
            || (words[0] == "double" && (words[1] == "click" || words[1] == "clique")))
    {
        count = 2;
        words.remove(0);
    }
    const VERBS: &[&str] = &[
        "clica",
        "clicar",
        "clique",
        "cliques",
        "click",
        "toca",
        "tocar",
        "carrega",
        "carregar",
        "premir",
        "pressiona",
    ];
    if !VERBS.contains(&words[0]) {
        return None;
    }
    if words.len() > 10 || words.iter().any(|word| *word == "e" || *word == "and") {
        return None;
    }
    if words
        .iter()
        .any(|word| ["duas", "vezes", "twice", "double", "duplo"].contains(word))
    {
        count = 2;
    }
    let mut coords = Vec::new();
    for word in &words[1..] {
        if let Ok(value) = word.parse::<i32>() {
            coords.push(value);
        } else if !coords.is_empty() {
            return None;
        }
    }
    if coords.len() != 2 || coords.iter().any(|value| *value < 0) {
        return None;
    }
    let right = words.iter().any(|word| ["direito", "right"].contains(word));
    let mut args = serde_json::json!({ "x": coords[0], "y": coords[1] });
    if count == 2 {
        args["count"] = serde_json::json!(2);
    }
    if right {
        args["button"] = serde_json::json!("right");
    }
    Some(Call {
        tool: Tool::ClickAt,
        args,
    })
}

pub(super) fn is_open_verb(word: &str) -> bool {
    [
        "abre",
        "abres",
        "abra",
        "abras",
        "abrir",
        "abriste",
        "abriu",
        "open",
        "opens",
        "opened",
        "inicia",
        "iniciar",
        "iniciares",
        "lanca",
        "lancar",
        "start",
    ]
    .contains(&word)
}

pub(super) fn is_close_verb(word: &str) -> bool {
    [
        "fecha", "fechas", "feche", "feches", "fechar", "fechaste", "fechou", "close", "closes",
        "closed", "quit", "exit", "sai", "sair", "encerra", "encerres", "encerrar", "encerrou",
    ]
    .contains(&word)
}

pub(super) fn request_verb(words: &[&str]) -> Option<(usize, bool)> {
    const PREFIX: &[&str] = &[
        "por",
        "favor",
        "please",
        "quero",
        "queria",
        "que",
        "podes",
        "pode",
        "podias",
        "consegues",
        "consegue",
        "preciso",
        "gostava",
        "agora",
        "ja",
        "vai",
        "va",
        "ah",
        "eh",
        "oh",
        "oi",
        "ola",
        "ei",
        "hey",
        "hi",
        "hello",
        "ok",
        "okay",
        "bem",
        "tipo",
        "so",
        "entao",
    ];
    for (index, word) in words.iter().enumerate().take(5) {
        if is_open_verb(word) {
            return Some((index, true));
        }
        if is_close_verb(word) {
            return Some((index, false));
        }
        if !PREFIX.contains(word) {
            return None;
        }
    }
    None
}

pub(super) fn past_question(request: &str, words: &[&str]) -> bool {
    request.contains('?')
        && words.iter().take(5).any(|word| {
            ["abriste", "abriu", "opened", "fechaste", "fechou", "closed"].contains(word)
        })
}

pub(super) fn fast_site_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let clean = request
        .trim()
        .trim_matches(|ch: char| ch.is_ascii_punctuation() || "¿¡«»".contains(ch));
    if clean.is_empty() || clean.split_whitespace().count() > 9 || clean.contains('\n') {
        return None;
    }
    let lower = clean.to_lowercase();
    let mut rest = lower.trim();
    const POLITE: &[&str] = &[
        "por favor ",
        "please ",
        "podes ",
        "pode ",
        "podias ",
        "consegues ",
        "quero que ",
        "podia ",
    ];
    while let Some(next) = POLITE.iter().find_map(|prefix| rest.strip_prefix(prefix)) {
        rest = next.trim_start();
    }
    const VERBS: &[&str] = &[
        "abre ",
        "abres ",
        "abrir ",
        "abra ",
        "open ",
        "visita ",
        "visitar ",
        "vai a ",
        "vai para ",
        "vai ao ",
        "entra em ",
        "go to ",
        "navigate to ",
        "launch ",
    ];
    let mut target = VERBS.iter().find_map(|prefix| rest.strip_prefix(prefix))?;
    for suffix in [
        ", por favor",
        " por favor",
        ", please",
        " please",
        " obrigado",
        " obrigada",
        " thanks",
        " thank you",
    ] {
        if let Some(stripped) = target.trim_end().strip_suffix(suffix) {
            target = stripped;
        }
    }
    const ARTICLES: &[&str] = &[
        "o ", "a ", "os ", "as ", "um ", "uma ", "the ", "site ", "website ", "pagina ", "página ",
    ];
    loop {
        let trimmed = target.trim_start();
        if let Some(next) = ARTICLES
            .iter()
            .find_map(|prefix| trimmed.strip_prefix(prefix))
        {
            target = next;
        } else {
            target = trimmed;
            break;
        }
    }
    let url = crate::desktop::bare_url(target.trim())?;
    Some(Call {
        tool: Tool::Open,
        args: serde_json::json!({ "url": url }),
    })
}

pub(super) fn fast_scroll_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let text = crate::desktop::normalize(request);
    let text = text
        .trim_end_matches(" por favor")
        .trim_end_matches(" please")
        .to_string();
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() || words.len() > 5 {
        return None;
    }
    const JOINERS: &[&str] = &[
        "e", "and", "then", "depois", "mas", "but", "ou", "or", "para", "que",
    ];
    if words.iter().any(|word| JOINERS.contains(word)) {
        return None;
    }
    let scroll = |direction: &str, amount: u32| {
        Some(Call {
            tool: Tool::Scroll,
            args: serde_json::json!({ "direction": direction, "amount": amount }),
        })
    };
    if let ["scroll", direction, amount] = words.as_slice() {
        if *direction != "up" && *direction != "down" {
            return None;
        }
        if *amount == "page" {
            return scroll(direction, 6);
        }
        return amount
            .parse::<u32>()
            .ok()
            .filter(|notches| (1..=10).contains(notches))
            .and_then(|notches| scroll(direction, notches));
    }
    let jump = |keys: &str| {
        Some(Call {
            tool: Tool::PressKey,
            args: serde_json::json!({ "keys": keys }),
        })
    };
    match words.as_slice() {
        ["scroll", "to", "top"]
        | ["scroll", "to", "the", "top"]
        | ["go", "to", "top"]
        | ["go", "to", "the", "top"]
        | ["top", "of", "page"]
        | ["top", "of", "the", "page"]
        | ["beginning", "of", "the", "page"]
        | ["volta", "ao", "topo"]
        | ["topo", "da", "pagina"]
        | ["inicio", "da", "pagina"] => return jump("ctrl+home"),
        ["scroll", "to", "bottom"]
        | ["scroll", "to", "the", "bottom"]
        | ["go", "to", "bottom"]
        | ["go", "to", "the", "bottom"]
        | ["bottom", "of", "page"]
        | ["bottom", "of", "the", "page"]
        | ["end", "of", "the", "page"]
        | ["volta", "ao", "fim"]
        | ["fim", "da", "pagina"]
        | ["fundo", "da", "pagina"] => return jump("ctrl+end"),
        _ => {}
    }
    match words.as_slice() {
        ["scroll", "up"] | ["sobe"] => scroll("up", 3),
        ["scroll", "down"] | ["desce"] => scroll("down", 3),
        ["scroll", "up", "page"]
        | ["scroll", "up", "a", "page"]
        | ["page", "up"]
        | ["pagina", "acima"]
        | ["pagina", "cima"]
        | ["sobe", "a", "pagina"]
        | ["sobe", "pagina"] => scroll("up", 6),
        ["scroll", "down", "page"]
        | ["scroll", "down", "a", "page"]
        | ["page", "down"]
        | ["pagina", "abaixo"]
        | ["pagina", "baixo"]
        | ["desce", "a", "pagina"]
        | ["desce", "pagina"] => scroll("down", 6),
        ["scroll", "up", "a", "little"]
        | ["scroll", "up", "a", "bit"]
        | ["sobe", "um", "pouco"]
        | ["sobe", "um", "bocado"] => scroll("up", 1),
        ["scroll", "down", "a", "little"]
        | ["scroll", "down", "a", "bit"]
        | ["desce", "um", "pouco"]
        | ["desce", "um", "bocado"] => scroll("down", 1),
        _ => None,
    }
}

static LAST_SCROLL: std::sync::Mutex<Option<(String, u32, std::time::Instant)>> =
    std::sync::Mutex::new(None);
const SCROLL_REPEAT_WINDOW: std::time::Duration = std::time::Duration::from_secs(20);

pub(crate) fn remember_scroll(call: &Call) {
    if call.tool != Tool::Scroll {
        return;
    }
    let (Some(direction), Some(amount)) = (
        call.args["direction"].as_str(),
        call.args["amount"].as_u64(),
    ) else {
        return;
    };
    if let Ok(mut last) = LAST_SCROLL.lock() {
        *last = Some((
            direction.to_string(),
            amount as u32,
            std::time::Instant::now(),
        ));
    }
}

pub(super) fn repeat_scroll_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let text = crate::desktop::normalize(request);
    let text = text
        .trim_end_matches(" por favor")
        .trim_end_matches(" please");
    const AGAIN: &[&str] = &[
        "again",
        "do it again",
        "repeat",
        "outra vez",
        "repete",
        "repetir",
    ];
    const MORE: &[&str] = &[
        "a little more",
        "a bit more",
        "mais um pouco",
        "mais um bocado",
    ];
    let more = MORE.contains(&text);
    if !more && !AGAIN.contains(&text) {
        return None;
    }
    let last = LAST_SCROLL.lock().ok()?.clone()?;
    if last.2.elapsed() > SCROLL_REPEAT_WINDOW {
        return None;
    }
    let amount = if more { 1 } else { last.1 };
    Some(Call {
        tool: Tool::Scroll,
        args: serde_json::json!({ "direction": last.0, "amount": amount }),
    })
}

pub(super) fn fast_window_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let text = crate::desktop::normalize(request);
    let text = text
        .trim_end_matches(" por favor")
        .trim_end_matches(" please")
        .to_string();
    let keys = match text.as_str() {
        "minimiza"
        | "minimizar"
        | "minimiza a janela"
        | "minimizar a janela"
        | "minimiza isto"
        | "minimize"
        | "minimize the window"
        | "minimize this window"
        | "restaura a janela"
        | "restaurar a janela"
        | "restore the window" => "win+down",
        "maximiza"
        | "maximizar"
        | "maximiza a janela"
        | "maximizar a janela"
        | "maximiza isto"
        | "maximize"
        | "maximize the window"
        | "maximize this window" => "win+up",
        _ => return None,
    };
    Some(Call {
        tool: Tool::PressKey,
        args: serde_json::json!({ "keys": keys }),
    })
}

pub(super) fn fast_intent(request: &str) -> Option<Call> {
    if let Some(call) = fast_site_intent(request) {
        return Some(call);
    }
    let text = crate::desktop::normalize(request);
    let mut words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.len() < 2 || words.len() > 12 {
        return None;
    }
    if past_question(request, &words) {
        return None;
    }
    if words.first() == Some(&"nao")
        && words
            .get(1)
            .is_some_and(|word| ["abriste", "abriu", "opened"].contains(word))
    {
        words.remove(0);
    }
    let (verb_at, opening) = request_verb(&words)?;
    const JOINERS: &[&str] = &[
        "e", "and", "then", "depois", "after", "apos", "tambem", "also", "mas", "but", "ou", "or",
        "com", "with",
    ];
    const ARTICLES: &[&str] = &[
        "o", "a", "os", "as", "um", "uma", "the", "my", "meu", "minha", "no", "na", "em", "in",
        "do", "da", "me", "te", "lhe", "nos", "vos",
    ];
    const GENERIC: &[&str] = &[
        "isto", "esta", "este", "it", "janela", "window", "current", "atual", "tudo", "isso",
        "essa", "esse",
    ];
    const TRAILING: &[&str] = &[
        "por", "favor", "please", "para", "mim", "me", "for", "obrigado", "obrigada", "agora", "ja",
    ];
    let mut target_words: Vec<&str> = words[verb_at + 1..]
        .iter()
        .copied()
        .skip_while(|word| ARTICLES.contains(word))
        .collect();
    while target_words
        .last()
        .is_some_and(|word| TRAILING.contains(word))
    {
        target_words.pop();
    }
    if target_words.len() > 8 {
        return None;
    }
    if opening {
        if target_words.is_empty()
            || target_words
                .iter()
                .any(|word| JOINERS.contains(word) || GENERIC.contains(word))
        {
            return None;
        }
        let target = target_words.join(" ");
        let prepared = crate::desktop::prepare_open(Some(&target), None, None).ok()?;
        const SEARCH_STOP: &[&str] = &[
            "poema",
            "texto",
            "carta",
            "email",
            "mensagem",
            "historia",
            "resumo",
            "lista",
            "codigo",
            "filme",
            "video",
            "musica",
            "jogo",
            "imagem",
            "foto",
            "desenho",
            "documento",
            "ficheiro",
            "file",
            "pasta",
            "folder",
            "conta",
            "pagina",
            "site",
            "sobre",
            "para",
            "com",
            "que",
            "de",
            "do",
            "da",
            "no",
            "na",
            "em",
            "por",
            "programa",
            "aplicacao",
            "app",
            "novo",
            "nova",
            "meu",
            "minha",
            "google",
            "youtube",
            "gmail",
            "github",
            "facebook",
            "instagram",
            "twitter",
            "tiktok",
            "whatsapp",
            "website",
            "www",
            "http",
            "https",
            "com",
            "net",
            "org",
        ];
        if matches!(&prepared.launch, crate::desktop::Launch::Search(_))
            && (target_words.len() > 3
                || target_words.iter().any(|word| SEARCH_STOP.contains(word)))
        {
            return None;
        }
        return Some(Call {
            tool: Tool::Open,
            args: serde_json::json!({ "app": target }),
        });
    }
    if target_words.iter().any(|word| JOINERS.contains(word)) {
        return None;
    }
    if target_words.is_empty() || target_words.iter().all(|word| GENERIC.contains(word)) {
        return Some(Call {
            tool: Tool::CloseWindow,
            args: serde_json::json!({}),
        });
    }
    const WINDOW_WORDS: &[&str] = &[
        "janela",
        "janelas",
        "window",
        "windows",
        "aba",
        "abas",
        "tab",
        "tabs",
        "app",
        "apps",
        "aplicacao",
        "aplicacoes",
        "programa",
        "programas",
        "browser",
        "navegador",
        "ecra",
        "tela",
    ];
    let target = target_words.join(" ");
    let explicit = target_words.iter().any(|word| WINDOW_WORDS.contains(word))
        || crate::desktop::names_app(&target)
        || crate::desktop::list()
            .is_ok_and(|open| crate::desktop::pick_close_window(&open, &target).is_ok());
    if !explicit {
        return None;
    }
    Some(Call {
        tool: Tool::CloseWindow,
        args: serde_json::json!({ "name": target }),
    })
}

pub(super) fn fast_tab_intent(request: &str, context: &Context) -> Option<Call> {
    if crate::desktop::negated(request) || !crate::desktop::browser_app(&context.app) {
        return None;
    }
    let text = crate::desktop::normalize(request);
    let text = text
        .trim_end_matches(" por favor")
        .trim_end_matches(" please")
        .trim_end_matches(" obrigado")
        .trim_end_matches(" obrigada")
        .to_string();
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() || words.len() > 8 {
        return None;
    }
    const JOINERS: &[&str] = &[
        "e", "and", "then", "depois", "mas", "but", "porque", "because", "para", "que", "ou", "or",
    ];
    if words.iter().any(|word| JOINERS.contains(word)) {
        return None;
    }
    let key = |keys: &str| {
        Some(Call {
            tool: Tool::PressKey,
            args: serde_json::json!({ "keys": keys }),
        })
    };
    let has = |cues: &[&str]| {
        cues.iter()
            .any(|cue| crate::desktop::has_phrase(&text, cue))
    };
    let closing = has(&["fecha", "fechar", "close"]);
    if !closing
        && has(&[
            "nova aba",
            "novo separador",
            "nova guia",
            "new tab",
            "abre uma aba",
            "abre um separador",
            "abre uma guia",
            "open a tab",
        ])
    {
        return key("ctrl+t");
    }
    if closing && has(&["aba", "separador", "guia", "tab"]) {
        return key("ctrl+w");
    }
    if has(&[
        "proxima aba",
        "aba seguinte",
        "proximo separador",
        "next tab",
    ]) {
        return key("ctrl+tab");
    }
    if has(&[
        "aba anterior",
        "separador anterior",
        "previous tab",
        "last tab",
    ]) {
        return key("ctrl+shift+tab");
    }
    if has(&[
        "reabre o separador",
        "reabre a aba",
        "reabre a guia",
        "reabre o separador fechado",
        "reabre a aba fechada",
        "reabrir o separador",
        "reabrir a aba",
        "reopen tab",
        "reopen the tab",
        "reopen closed tab",
        "reopen the last tab",
        "undo close tab",
    ]) {
        return key("ctrl+shift+t");
    }
    if has(&[
        "barra de endereco",
        "barra de enderecos",
        "barra de url",
        "address bar",
        "url bar",
        "focus the address bar",
        "foca a barra de endereco",
    ]) {
        return key("ctrl+l");
    }
    const RELOAD: &[&str] = &[
        "recarrega",
        "recarregar",
        "recarrega a pagina",
        "recarregar a pagina",
        "atualiza a pagina",
        "atualizar a pagina",
        "reload",
        "reload page",
        "reload the page",
        "refresh",
        "refresh page",
        "refresh the page",
    ];
    if RELOAD.contains(&text.as_str()) {
        return key("ctrl+r");
    }
    const BACK: &[&str] = &[
        "volta atras",
        "voltar atras",
        "volta",
        "voltar",
        "pagina anterior",
        "go back",
        "back",
        "back a page",
        "previous page",
    ];
    if BACK.contains(&text.as_str()) {
        return key("alt+left");
    }
    const FORWARD: &[&str] = &[
        "avanca",
        "avancar",
        "go forward",
        "forward",
        "forward a page",
    ];
    if FORWARD.contains(&text.as_str()) {
        return key("alt+right");
    }
    const FIND: &[&str] = &[
        "encontrar",
        "encontrar na pagina",
        "localizar",
        "localizar na pagina",
        "procurar na pagina",
        "procurar nesta pagina",
        "pesquisar na pagina",
        "find",
        "find in page",
        "find on page",
        "find in this page",
    ];
    if FIND.contains(&text.as_str()) {
        return key("ctrl+f");
    }
    const ZOOM_IN: &[&str] = &[
        "zoom in",
        "ampliar",
        "ampliar a pagina",
        "aumenta o zoom",
        "aumentar o zoom",
        "aumenta zoom",
        "mais zoom",
    ];
    if ZOOM_IN.contains(&text.as_str()) {
        return key("ctrl+equals");
    }
    const ZOOM_OUT: &[&str] = &[
        "zoom out",
        "reduzir",
        "reduzir a pagina",
        "diminui o zoom",
        "diminuir o zoom",
        "diminui zoom",
        "menos zoom",
    ];
    if ZOOM_OUT.contains(&text.as_str()) {
        return key("ctrl+minus");
    }
    const DOWNLOADS: &[&str] = &[
        "downloads",
        "transferencias",
        "abre as transferencias",
        "abre os downloads",
        "ver transferencias",
        "ver os downloads",
        "show downloads",
        "open downloads",
    ];
    if DOWNLOADS.contains(&text.as_str()) {
        return key("ctrl+j");
    }
    const HISTORY: &[&str] = &[
        "abre o historico",
        "ver o historico",
        "mostra o historico",
        "historico do browser",
        "open history",
        "show history",
        "browser history",
    ];
    if HISTORY.contains(&text.as_str()) {
        return key("ctrl+h");
    }
    const PRIVATE: &[&str] = &[
        "modo privado",
        "janela privada",
        "aba privada",
        "incognito",
        "incognito window",
        "private window",
        "private browsing",
        "navegacao privada",
        "abre uma janela privada",
        "abre uma janela de navegacao privada",
        "open a private window",
        "open incognito",
    ];
    if PRIVATE.contains(&text.as_str()) {
        return key("ctrl+shift+n");
    }
    None
}

pub(super) fn fast_shortcut_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let text = crate::desktop::normalize(request);
    let mut text = text.as_str();
    for suffix in [" por favor", " please", " obrigado", " obrigada"] {
        if let Some(stripped) = text.strip_suffix(suffix) {
            text = stripped;
        }
    }
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() || words.len() > 5 {
        return None;
    }
    const JOINERS: &[&str] = &[
        "e", "and", "then", "depois", "mas", "but", "porque", "because", "ou", "or",
    ];
    if words.iter().any(|word| JOINERS.contains(word)) {
        return None;
    }
    const SHORTCUTS: &[(&[&str], &str)] = &[
        (
            &[
                "copia",
                "copiar",
                "copy",
                "copia isto",
                "copia isso",
                "copia o texto",
                "copia a selecao",
                "copy this",
                "copy that",
                "copy the text",
                "copy selection",
            ],
            "ctrl+c",
        ),
        (
            &[
                "cola",
                "colar",
                "paste",
                "cola aqui",
                "cola isto",
                "cola o texto",
                "paste here",
                "paste it",
            ],
            "ctrl+v",
        ),
        (
            &[
                "corta",
                "cortar",
                "cut",
                "corta isto",
                "corta o texto",
                "cut this",
            ],
            "ctrl+x",
        ),
        (
            &[
                "seleciona tudo",
                "seleccionar tudo",
                "selecionar tudo",
                "selecciona tudo",
                "seleciona todo o texto",
                "select all",
                "select everything",
            ],
            "ctrl+a",
        ),
        (
            &[
                "desfaz",
                "desfazer",
                "undo",
                "desfaz isto",
                "undo that",
                "undo this",
            ],
            "ctrl+z",
        ),
        (&["refaz", "refazer", "redo"], "ctrl+y"),
        (
            &[
                "guarda",
                "guardar",
                "save",
                "grava",
                "gravar",
                "guarda o ficheiro",
                "guarda o documento",
                "save the file",
                "save the document",
            ],
            "ctrl+s",
        ),
        (
            &[
                "imprime",
                "imprimir",
                "print",
                "imprime a pagina",
                "imprimir a pagina",
                "print this",
                "print the page",
            ],
            "ctrl+p",
        ),
        (
            &[
                "play",
                "pause",
                "pausa",
                "pausar",
                "toca",
                "tocar",
                "play pause",
                "playpause",
                "pause music",
                "play music",
                "pause the music",
                "play the music",
                "pausa a musica",
                "toca a musica",
                "toca musica",
                "retoma a musica",
                "retomar a musica",
                "pausa o video",
                "continua o video",
                "resume music",
                "resume the music",
            ],
            "playpause",
        ),
        (
            &[
                "next track",
                "next song",
                "next music",
                "proxima musica",
                "proxima faixa",
                "musica seguinte",
                "faixa seguinte",
                "skip track",
                "skip song",
                "skip",
            ],
            "nexttrack",
        ),
        (
            &[
                "previous track",
                "previous song",
                "prev track",
                "musica anterior",
                "faixa anterior",
                "track anterior",
                "previous music",
            ],
            "prevtrack",
        ),
        (
            &[
                "stop music",
                "stop the music",
                "stop media",
                "para a musica",
                "parar a musica",
                "desliga a musica",
            ],
            "stopmedia",
        ),
        (
            &[
                "volume up",
                "aumenta o volume",
                "aumentar o volume",
                "subir o volume",
                "sobe o volume",
                "aumenta o som",
                "mais volume",
                "turn up the volume",
                "louder",
            ],
            "volumeup",
        ),
        (
            &[
                "volume down",
                "baixa o volume",
                "baixar o volume",
                "desce o volume",
                "diminui o volume",
                "diminuir o volume",
                "baixa o som",
                "menos volume",
                "turn down the volume",
                "quieter",
            ],
            "volumedown",
        ),
        (
            &[
                "mute",
                "unmute",
                "silencia",
                "silenciar",
                "tira o som",
                "sem som",
                "muta",
                "mutar",
            ],
            "volumemute",
        ),
        (
            &[
                "mostra o ambiente de trabalho",
                "mostrar o ambiente de trabalho",
                "vai para o ambiente de trabalho",
                "show desktop",
                "show the desktop",
                "go to the desktop",
                "minimiza tudo",
                "minimize all",
                "minimize everything",
            ],
            "win+d",
        ),
        (
            &[
                "abre o explorador",
                "abrir o explorador",
                "abre o explorador de ficheiros",
                "abrir o explorador de ficheiros",
                "abre o file explorer",
                "open file explorer",
                "open explorer",
                "open the explorer",
                "abre o explorer",
            ],
            "win+e",
        ),
        (
            &[
                "abre as definicoes",
                "abrir as definicoes",
                "abre as configuracoes",
                "abrir as configuracoes",
                "open settings",
                "open windows settings",
            ],
            "win+i",
        ),
        (
            &[
                "muda de janela",
                "mudar de janela",
                "troca de janela",
                "trocar de janela",
                "proxima janela",
                "janela seguinte",
                "next window",
                "switch window",
                "switch windows",
                "alt tab",
                "alt+tab",
            ],
            "alt+tab",
        ),
        (
            &[
                "janela anterior",
                "previous window",
                "last window",
                "alt shift tab",
            ],
            "alt+shift+tab",
        ),
    ];
    SHORTCUTS
        .iter()
        .find(|(phrases, _)| phrases.contains(&text))
        .map(|(_, keys)| Call {
            tool: Tool::PressKey,
            args: serde_json::json!({ "keys": keys }),
        })
}

pub(super) fn fast_web_intent(request: &str) -> Option<Call> {
    if crate::desktop::negated(request) {
        return None;
    }
    let words: Vec<&str> = request
        .split_whitespace()
        .map(|word| word.trim_matches(|ch: char| ch.is_ascii_punctuation() || "¿¡«»".contains(ch)))
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() < 2 || words.len() > 16 {
        return None;
    }
    let plain: Vec<String> = words
        .iter()
        .map(|word| crate::desktop::normalize(word))
        .collect();
    const VERBS: &[&str] = &[
        "pesquisa",
        "pesquisar",
        "pesquise",
        "procura",
        "procurar",
        "procure",
        "busca",
        "buscar",
        "busque",
        "search",
    ];
    const CONNECTORS: &[&str] = &[
        "e", "and", "then", "depois", "apos", "mas", "but", "ou", "or",
    ];
    const PICTURES: &[&str] = &[
        "imagem", "imagens", "image", "images", "foto", "fotos", "photo", "photos",
    ];
    if plain.iter().any(|word| PICTURES.contains(&word.as_str())) {
        return None;
    }
    let google = plain.iter().position(|word| word == "google");
    let verb = plain.iter().position(|word| VERBS.contains(&word.as_str()));
    let mut query: Vec<&str> = Vec::new();
    if let Some(verb) = verb {
        if plain[verb + 1..]
            .iter()
            .any(|word| CONNECTORS.contains(&word.as_str()))
        {
            return None;
        }
        for (index, word) in words.iter().enumerate() {
            if index <= verb || Some(index) == google {
                continue;
            }
            if (Some(index + 1) == google || Some(index) == google.map(|at| at + 1))
                && ["no", "na", "em", "on"].contains(&plain[index].as_str())
            {
                continue;
            }
            query.push(*word);
        }
    } else {
        let page = plain
            .iter()
            .position(|word| ["pagina", "page"].contains(&word.as_str()))?;
        if google.is_none()
            && !plain[..page].iter().any(|word| {
                [
                    "abre", "abrir", "abra", "open", "mostra", "mostrar", "vai", "va", "go",
                ]
                .contains(&word.as_str())
            })
        {
            return None;
        }
        if plain[page + 1..]
            .iter()
            .any(|word| CONNECTORS.contains(&word.as_str()))
        {
            return None;
        }
        const DROP: &[&str] = &[
            "de", "do", "da", "dos", "das", "no", "na", "nos", "nas", "em", "on", "sobre", "about",
            "the", "a", "o", "os", "as", "um", "uma", "com", "with", "por", "para", "for", "to",
        ];
        for (offset, word) in words[page + 1..].iter().enumerate() {
            let index = page + 1 + offset;
            if Some(index) == google || DROP.contains(&plain[index].as_str()) {
                continue;
            }
            query.push(*word);
        }
    }
    const LEADING: &[&str] = &[
        "por", "for", "de", "do", "da", "o", "a", "os", "as", "um", "uma", "the",
    ];
    while let Some(first) = query.first() {
        let plain_first = crate::desktop::normalize(first);
        if LEADING.contains(&plain_first.as_str()) {
            query.remove(0);
        } else {
            break;
        }
    }
    if query.is_empty() {
        return None;
    }
    let text = query.join(" ");
    if text.chars().count() > 120 {
        return None;
    }
    if let Ok(prepared) = crate::desktop::prepare_open(Some(&text), None, None) {
        if !matches!(prepared.launch, crate::desktop::Launch::Search(_)) {
            return None;
        }
    }
    Some(Call {
        tool: Tool::Open,
        args: serde_json::json!({ "url": crate::desktop::search_url(&text) }),
    })
}

pub(super) fn repeated_edit_key(calls: &[Call]) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for call in calls {
        for inner in call.inner_calls() {
            if matches!(inner.tool, Tool::TypeText | Tool::Sketch | Tool::Annotate) {
                parts.push(format!("{}:{}", inner.action_name(), inner.args));
            }
        }
    }
    (!parts.is_empty()).then_some(parts.join("|"))
}

pub(super) fn simple_action_request(request: &str) -> bool {
    let text = crate::desktop::normalize(request);
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() || words.len() > 7 {
        return false;
    }
    const CONNECTORS: &[&str] = &[
        "e", "and", "then", "after", "depois", "seguida", "apos", "tambem", "also", "com", "with",
        "para", "porque", "que", "favor", "please", "se", "if", "when", "quando", "enquanto",
        "while", "mas", "but", "ou", "or",
    ];
    !words.iter().any(|word| CONNECTORS.contains(word))
}

// SPDX-License-Identifier: AGPL-3.0-only

mod context;
pub(crate) mod grammar;
pub(crate) mod images;
pub use context::*;
pub mod provider;
mod tasks;
pub use tasks::*;
mod tools;
pub use tools::*;
pub(crate) mod web;

const MAX_STEPS: usize = 28;
const MAX_ACTIONS: usize = 24;
const MAX_NAVIGATION: usize = 20;
const MAX_WAIT: f64 = 60.0;

thread_local! {
    static JSON_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ROUTE_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Consumed by the provider bridge: the next chat call asks a local writer
/// for one JSON object.
pub fn take_json_mode() -> bool {
    JSON_MODE.with(|flag| flag.replace(false))
}

/// Read by the local writer to pick the tiny routing grammar instead of the
/// tool grammar during that JSON call.
pub fn route_mode_active() -> bool {
    ROUTE_MODE.with(|flag| flag.get())
}

fn json_mode(on: bool) {
    JSON_MODE.with(|flag| flag.set(on));
    ROUTE_MODE.with(|flag| flag.set(false));
}

fn route_mode() {
    JSON_MODE.with(|flag| flag.set(true));
    ROUTE_MODE.with(|flag| flag.set(true));
}

pub enum Turn {
    Answer(String),
    Written(String),
    Done { text: String, action: &'static str },
    Confirm(String),
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Act,
    Write,
}

#[cfg(test)]
struct Gate {
    held: String,
    open: bool,
}

#[cfg(test)]
impl Gate {
    fn new() -> Self {
        Self {
            held: String::new(),
            open: false,
        }
    }

    fn push(&mut self, token: &str, emit: &mut dyn FnMut(&str)) {
        if self.open {
            emit(token);
            return;
        }
        self.held.push_str(token);
        let trimmed = self.held.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('{') || trimmed.starts_with('[') {
            return;
        }
        self.open = true;
        emit(&self.held);
    }

    fn looks_like_tool(&self) -> bool {
        if self.open {
            return false;
        }
        let trimmed = self.held.trim_start();
        trimmed.starts_with('{') || trimmed.starts_with('[')
    }
}

pub trait Hooks {
    fn token(&mut self, _token: &str) {}
    fn step(&mut self, _step: &str) {}
    fn plan(&mut self, _steps: &[String]) {}
    fn action(&mut self, _target: &str, _action: &str, _result: &str, _ok: bool) {}
    fn annotation(&mut self, _scene: serde_json::Value) {}
    fn clear_annotations(&mut self) {}
}

pub fn write_run(
    request: &str,
    context: &Context,
    keep_going: &dyn Fn() -> bool,
    hooks: &mut dyn Hooks,
    mut chat: impl FnMut(&str, &[(&str, &str)], &mut dyn FnMut(&str)) -> Result<String, String>,
    mut execute: impl FnMut(&Call, &mut RunState, &dyn Fn() -> bool) -> Outcome,
) -> Result<Turn, String> {
    run(request, context, keep_going, hooks, &mut chat, &mut execute)
}

fn fast_click_intent(request: &str) -> Option<Call> {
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

fn is_open_verb(word: &str) -> bool {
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

fn is_close_verb(word: &str) -> bool {
    [
        "fecha", "fechas", "feche", "feches", "fechar", "fechaste", "fechou", "close", "closes",
        "closed", "quit", "exit", "sai", "sair", "encerra", "encerres", "encerrar", "encerrou",
    ]
    .contains(&word)
}

fn request_verb(words: &[&str]) -> Option<(usize, bool)> {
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

fn past_question(request: &str, words: &[&str]) -> bool {
    request.contains('?')
        && words.iter().take(5).any(|word| {
            ["abriste", "abriu", "opened", "fechaste", "fechou", "closed"].contains(word)
        })
}

fn fast_intent(request: &str) -> Option<Call> {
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

fn fast_web_intent(request: &str) -> Option<Call> {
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

fn simple_action_request(request: &str) -> bool {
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

/// True when the request asks for text to be written at the cursor. Questions
fn finish(output: String, acted: bool, worked: bool, failed: Option<String>) -> Turn {
    if !acted {
        if let Some(error) = failed {
            return Turn::Error(error);
        }
        return Turn::Answer(output);
    }
    if !worked {
        if let Some(error) = failed {
            return Turn::Error(error);
        }
        if claims_completion(&output) {
            return Turn::Error(
                "I could not complete that request with the available tools.".to_string(),
            );
        }
        return Turn::Answer(output);
    }
    if let Some(error) = &failed {
        if claims_completion(&output) {
            return Turn::Error(error.clone());
        }
    }
    let text = if output.trim().is_empty() {
        "Done.".to_string()
    } else {
        output
    };
    Turn::Done {
        text,
        action: "acted",
    }
}

#[cfg(test)]
struct Callbacks<'a> {
    on_token: &'a mut dyn FnMut(&str),
    on_step: &'a mut dyn FnMut(&str),
}

#[cfg(test)]
impl Hooks for Callbacks<'_> {
    fn token(&mut self, token: &str) {
        (self.on_token)(token);
    }

    fn step(&mut self, step: &str) {
        (self.on_step)(step);
    }
}

#[cfg(test)]
fn write_with(
    request: &str,
    context: &Context,
    keep_going: &dyn Fn() -> bool,
    mut on_token: impl FnMut(&str),
    mut on_step: impl FnMut(&str),
    mut chat: impl FnMut(&str, &[(&str, &str)], &mut dyn FnMut(&str)) -> Result<String, String>,
) -> Result<Turn, String> {
    let mut hooks = Callbacks {
        on_token: &mut on_token,
        on_step: &mut on_step,
    };
    let mut routed = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
        if system == crate::writer::ROUTE_INTENT {
            return Ok("{\"mode\":\"act\"}".to_string());
        }
        chat(system, turns, emit)
    };
    run(
        request,
        context,
        keep_going,
        &mut hooks,
        &mut routed,
        &mut |call, state, keep| call.execute(state, keep),
    )
}

type ChatFn<'a> =
    dyn FnMut(&str, &[(&str, &str)], &mut dyn FnMut(&str)) -> Result<String, String> + 'a;
type ExecuteFn<'a> = dyn FnMut(&Call, &mut RunState, &dyn Fn() -> bool) -> Outcome + 'a;

fn skill_process(context: &Context) -> String {
    if !context.app.trim().is_empty() {
        return context.app.clone();
    }
    let Some(window) = context.window else {
        return String::new();
    };
    crate::desktop::list()
        .ok()
        .and_then(|list| list.into_iter().find(|item| item.handle == window))
        .map(|item| item.app)
        .unwrap_or_default()
}

fn skill_targets_ok(window: Option<usize>, calls: &[Call]) -> bool {
    let bounds = window.and_then(crate::screen::window_bounds);
    for call in calls {
        match call.tool {
            Tool::Wait => {}
            Tool::TypeText | Tool::PressKey | Tool::Scroll => {
                if window.is_none() {
                    return false;
                }
            }
            Tool::FocusWindow => {
                let Some(name) = call.args.get("name").and_then(|name| name.as_str()) else {
                    return false;
                };
                let found = crate::desktop::list()
                    .and_then(|list| crate::desktop::pick_window(&list, name))
                    .is_ok();
                if !found {
                    return false;
                }
            }
            Tool::ClickControl => {
                let (Some(window), Some(reference)) = (window, call.control_ref()) else {
                    return false;
                };
                if crate::screen::is_destructive(&reference) {
                    return false;
                }
                match crate::screen::resolved_name(window, &reference) {
                    Ok(name) if !crate::screen::is_destructive(&name) => {}
                    _ => return false,
                }
            }
            Tool::ClickAt | Tool::Drag => {
                let Some(rect) = bounds else {
                    return false;
                };
                let points: Vec<i64> = if call.tool == Tool::ClickAt {
                    vec![0, 1]
                } else {
                    vec![0, 1, 2, 3]
                }
                .into_iter()
                .filter_map(|index| match index {
                    0 => call.args.get("x"),
                    1 => call.args.get("y"),
                    2 => call.args.get("x2"),
                    _ => call.args.get("y2"),
                })
                .filter_map(|value| value.as_i64())
                .collect();
                let expected = if call.tool == Tool::ClickAt { 2 } else { 4 };
                if points.len() != expected {
                    return false;
                }
                for pair in points.chunks(2) {
                    let x = pair[0] as i32;
                    let y = pair[1] as i32;
                    let inside = x >= rect.x
                        && y >= rect.y
                        && x < rect.x + rect.width
                        && y < rect.y + rect.height;
                    if !inside || !crate::screen::on_active_monitor(x, y) {
                        return false;
                    }
                }
            }
            _ => return false,
        }
    }
    true
}

fn replay_skill(
    app: &str,
    request: &str,
    skill: &crate::skills::Skill,
    context: &Context,
    keep_going: &dyn Fn() -> bool,
    hooks: &mut dyn Hooks,
    execute: &mut ExecuteFn<'_>,
) -> Result<Option<Turn>, String> {
    let mut calls = Vec::new();
    let bounds = context.window.and_then(crate::screen::window_bounds);
    for raw in &skill.actions {
        let Some(tool) = raw.get("tool").and_then(|tool| tool.as_str()) else {
            return Ok(None);
        };
        let stored = raw
            .get("args")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let args = match &bounds {
            Some(rect) => {
                let handle = context.window.unwrap_or(0);
                let located = crate::skills::expand_anchored(&stored, rect, &|name| {
                    crate::screen::rect(handle, name).ok()
                });
                match located {
                    Some(expanded) => expanded,
                    None => return Ok(None),
                }
            }
            None => stored,
        };
        let Some(call) = Call::from_action(tool, args) else {
            return Ok(None);
        };
        calls.push(call);
    }
    if calls.is_empty() || !skill_targets_ok(context.window, &calls) {
        return Ok(None);
    }
    let mut state = RunState::new(context.window, request);
    let mut last = String::from("Done.");
    for call in &calls {
        if !keep_going() {
            return Err("The writer stopped.".to_string());
        }
        hooks.step(&call.label());
        match execute(call, &mut state, keep_going) {
            Outcome::Reply(result) => {
                hooks.action(&call.target(), call.action_name(), &result, true);
                last = result;
            }
            Outcome::Done { text, action } => {
                hooks.action(&call.target(), action, &text, true);
                last = text;
            }
            _ => return Ok(None),
        }
    }
    crate::skills::record_use(app, request);
    Ok(Some(Turn::Done {
        text: format!("{last} (replayed from a learned recipe)"),
        action: "skill_cache",
    }))
}

fn run(
    request: &str,
    context: &Context,
    keep_going: &dyn Fn() -> bool,
    hooks: &mut dyn Hooks,
    chat: &mut ChatFn<'_>,
    execute: &mut ExecuteFn<'_>,
) -> Result<Turn, String> {
    let app_key = skill_process(context);
    if !crate::skills::normalize(&app_key).is_empty() {
        if !keep_going() {
            return Err("The writer stopped.".to_string());
        }
        if let Some(skill) = crate::skills::find(&app_key, request) {
            if let Some(turn) = replay_skill(
                &app_key, request, &skill, context, keep_going, hooks, execute,
            )? {
                return Ok(turn);
            }
        }
    }
    let mut fast_failure: Option<String> = None;
    if let Some(call) = fast_intent(request)
        .or_else(|| fast_web_intent(request))
        .or_else(|| fast_click_intent(request))
    {
        if !keep_going() {
            return Err("The writer stopped.".to_string());
        }
        let mut fast_state = RunState::new(context.window, request);
        hooks.step(&call.label());
        match execute(&call, &mut fast_state, keep_going) {
            Outcome::Reply(result) => {
                hooks.action(&call.target(), call.action_name(), &result, true);
                if let Some(name) = fast_state.fallback.take() {
                    hooks.action(&call.target(), name, &result, true);
                }
                return Ok(Turn::Done {
                    text: result,
                    action: call.action_name(),
                });
            }
            Outcome::Failed(error) => {
                hooks.action(&call.target(), call.action_name(), &error, false);
                fast_failure = Some(error);
            }
            Outcome::Confirm(text) => return Ok(Turn::Confirm(text)),
            _ => {}
        }
    }
    let mode = match fast_write(request) {
        Some(mode) => mode,
        None => route_intent(request, context, chat)?,
    };
    if mode == Mode::Write {
        let task = detect(request);
        let system = system_prompt(task, context, false);
        json_mode(false);
        let answer = chat(&system, &[("user", request)], &mut |token| {
            hooks.token(token)
        })?;
        if answer.trim().is_empty() {
            return Ok(Turn::Error(
                "the writer gave no words back. Try again.".to_string(),
            ));
        }
        return Ok(Turn::Written(answer));
    }
    run_actions(
        request,
        context,
        fast_failure,
        keep_going,
        hooks,
        chat,
        execute,
    )
}

fn parse_mode(output: &str) -> Option<Mode> {
    let lower = output.to_ascii_lowercase();
    if let (Some(start), Some(end)) = (lower.find('{'), lower.rfind('}')) {
        if end >= start {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&lower[start..=end]) {
                match value.get("mode").and_then(|mode| mode.as_str()) {
                    Some("act") => return Some(Mode::Act),
                    Some("write") => return Some(Mode::Write),
                    _ => {}
                }
            }
        }
    }
    let act = lower.contains("\"act\"");
    let write = lower.contains("\"write\"");
    match (act, write) {
        (true, false) => Some(Mode::Act),
        (false, true) => Some(Mode::Write),
        _ => None,
    }
}

/// Clear writing requests go straight to the writer. A request that names a
/// field, file, window or app can be an action, so it still goes to the router.
fn fast_write(request: &str) -> Option<Mode> {
    let text = crate::desktop::normalize(request);
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.len() < 2 {
        return None;
    }
    const VERBS: &[&str] = &[
        "escreve",
        "escrever",
        "redige",
        "redigir",
        "traduz",
        "traduzir",
        "corrige",
        "corrigir",
        "responde",
        "responder",
        "reescreve",
        "reescrever",
        "dita",
        "ditar",
        "write",
        "draft",
        "compose",
        "rewrite",
        "translate",
        "summarize",
        "reply",
        "paraphrase",
        "proofread",
        "rephrase",
    ];
    const TARGETS: &[&str] = &[
        "campo",
        "caixa",
        "janela",
        "ficheiro",
        "arquivo",
        "pasta",
        "app",
        "apps",
        "aplicacao",
        "ecra",
        "tela",
        "chat",
        "field",
        "box",
        "window",
        "file",
        "folder",
        "screen",
        "browser",
        "pagina",
        "documento",
        "document",
        "celula",
        "cell",
        "formulario",
        "form",
        "site",
        "tab",
        "aba",
        "botao",
        "button",
        "menu",
        "desktop",
    ];
    if !VERBS.contains(&words[0]) {
        return None;
    }
    if words.iter().any(|word| TARGETS.contains(word)) {
        return None;
    }
    Some(Mode::Write)
}

fn route_intent(request: &str, context: &Context, chat: &mut ChatFn<'_>) -> Result<Mode, String> {
    let mut brief = format!("Request: {}\n", request.trim());
    if !context.app.trim().is_empty() {
        brief.push_str(&format!("App: {}\n", context.app.trim()));
    }
    if !context.semantic.trim().is_empty() {
        brief.push_str(&format!("Window: {}\n", clip(context.semantic.trim(), 240)));
    }
    if !context.selection.trim().is_empty() {
        brief.push_str(&format!(
            "Selected text: {}\n",
            clip(context.selection.trim(), 500)
        ));
    }
    if !context.task_memory.trim().is_empty() {
        brief.push_str(&format!(
            "Task in progress: {}\n",
            clip(context.task_memory.trim(), 500)
        ));
    }
    route_mode();
    let first = chat(ROUTE_INTENT, &[("user", brief.as_str())], &mut |_| {})?;
    if let Some(mode) = parse_mode(&first) {
        return Ok(mode);
    }
    let retry = format!(
        "{brief}\nReply with one JSON object only: {{\"mode\":\"act\"}} or {{\"mode\":\"write\"}}."
    );
    route_mode();
    let second = chat(ROUTE_INTENT, &[("user", retry.as_str())], &mut |_| {})?;
    Ok(parse_mode(&second).unwrap_or(Mode::Act))
}

fn claims_completion(text: &str) -> bool {
    let clean: String = text
        .trim()
        .trim_matches(|ch: char| !ch.is_alphanumeric())
        .to_lowercase();
    matches!(
        clean.as_str(),
        "done"
            | "finished"
            | "completed"
            | "complete"
            | "all done"
            | "feito"
            | "concluido"
            | "concluído"
            | "pronto"
            | "terminado"
            | "ok"
            | "okay"
    )
}

fn run_actions(
    request: &str,
    context: &Context,
    fast_failure: Option<String>,
    keep_going: &dyn Fn() -> bool,
    hooks: &mut dyn Hooks,
    chat: &mut ChatFn<'_>,
    execute: &mut ExecuteFn<'_>,
) -> Result<Turn, String> {
    let app_key = skill_process(context);
    let task = detect(request);
    let budget = provider::budget_for(context.context_window);
    let mut live = context.clone();
    if !app_key.trim().is_empty() {
        live.skill_hint = crate::skills::hint(&app_key, request).unwrap_or_default();
    }
    let mut fixed = live.clone();
    fixed.screen.clear();
    let system = system_prompt(task, &fixed, true);
    const SCREEN_CHARS: usize = 2300;
    let mut turns: Vec<(String, String)> = vec![("user".to_string(), request.to_string())];
    if !live.screen.trim().is_empty() {
        turns.push((
            "user".to_string(),
            format!(
                "Current screen:\n{}",
                clip(live.screen.trim(), SCREEN_CHARS)
            ),
        ));
    }
    if let Some(error) = fast_failure {
        turns.push((
            "user".to_string(),
            format!(
                "A direct attempt failed: {error}. If a different tool can still do the task, use it; otherwise answer briefly."
            ),
        ));
    }
    let mut state = RunState::new(context.window, request);
    let mut plan_state = crate::task::TaskState::new(request);
    let mut plan_warned = false;
    let mut actions = 0usize;
    let mut navigation = 0usize;
    let mut waited = 0.0f64;
    let mut acted = false;
    let mut worked = false;
    let mut failed: Option<String> = None;
    let mut learned: Vec<serde_json::Value> = Vec::new();
    let mut last_call: Option<String> = None;
    let mut repeats = 0usize;
    let mut retried = false;
    let mut used_tool = false;
    let mut finish_retried = false;
    let mut failures = 0usize;
    for _ in 0..MAX_STEPS {
        if !keep_going() {
            return Err("The writer stopped.".to_string());
        }
        let (output, calls) = {
            let turn_refs = refs(&turns, budget.turn_budget, budget.keep_turns);
            json_mode(true);
            let mut out = chat(&system, &turn_refs, &mut |_: &str| {})?;
            let mut parsed = Call::parse_many(&out);
            let looks_json = out.trim_start().starts_with('{') || out.trim_start().starts_with('[');
            let plain_after_tool = used_tool && parsed.is_none() && !looks_json;
            if parsed.is_none() && !retried && !plain_after_tool {
                retried = true;
                let correction = if looks_json || used_tool {
                    "That was not valid JSON. Reply with one valid JSON tool call and nothing else."
                } else {
                    "Do the task with one tool call. Reply with one valid JSON tool call and nothing else."
                };
                let mut retry_turns = turns.clone();
                retry_turns.push(("assistant".to_string(), out.clone()));
                retry_turns.push(("user".to_string(), correction.to_string()));
                let retry_refs = refs(&retry_turns, budget.turn_budget, budget.keep_turns);
                json_mode(true);
                let second = chat(&system, &retry_refs, &mut |_: &str| {})?;
                match Call::parse_many(&second) {
                    Some(calls) => {
                        out = second;
                        parsed = Some(calls);
                    }
                    None => {
                        if used_tool {
                            let turn = finish(second, acted, worked, failed.clone());
                            learn_turn(
                                &app_key,
                                request,
                                &learned,
                                &turn,
                                failed.is_some(),
                                state.window,
                            );
                            return Ok(turn);
                        }
                        if claims_completion(&second) {
                            return Ok(Turn::Error(
                                "I could not complete that request. Try again with more detail."
                                    .to_string(),
                            ));
                        }
                        return Ok(Turn::Answer(second));
                    }
                }
            }
            match parsed {
                Some(calls) => (out, calls),
                None => {
                    if used_tool {
                        let turn = finish(out, acted, worked, failed.clone());
                        learn_turn(
                            &app_key,
                            request,
                            &learned,
                            &turn,
                            failed.is_some(),
                            state.window,
                        );
                        return Ok(turn);
                    }
                    if claims_completion(&out) {
                        return Ok(Turn::Error(
                            "I could not complete that request. Try again with more detail."
                                .to_string(),
                        ));
                    }
                    return Ok(Turn::Answer(out));
                }
            }
        };
        let only_finish = calls.iter().all(|call| call.tool == Tool::Finish);
        if only_finish && !used_tool {
            let text = calls
                .iter()
                .filter_map(|call| call.args.get("text").and_then(|value| value.as_str()))
                .collect::<Vec<_>>()
                .join(" ");
            let text = text.trim();
            let text = if text.is_empty() { "Done." } else { text }.to_string();
            if !finish_retried {
                finish_retried = true;
                turns.push(("assistant".to_string(), output));
                turns.push((
                    "user".to_string(),
                    "Tool result:\nYou called finish before using any tool. Do not say it is done. Call the tool that performs the task, or explain briefly why it cannot be done."
                        .to_string(),
                ));
                continue;
            }
            if claims_completion(&text) {
                return Ok(Turn::Error(
                    "I could not complete that request with the available tools.".to_string(),
                ));
            }
            return Ok(Turn::Answer(text));
        }
        if !plan_warned
            && plan_state.pending_steps() > 0
            && calls.iter().any(|call| call.tool == Tool::Finish)
        {
            plan_warned = true;
            let pending = plan_state.pending_steps();
            let left: Vec<String> = plan_state
                .steps
                .iter()
                .filter(|step| step.status == crate::task::StepStatus::Pending)
                .map(|step| step.text.clone())
                .collect();
            turns.push(("assistant".to_string(), output.clone()));
            turns.push((
                "user".to_string(),
                format!(
                    "Tool result:
Plan still has {pending} pending steps: {}. Do the next pending step now, or say what blocks it; finish only when every step is done or blocked.",
                    left.join("; ")
                ),
            ));
            continue;
        }
        let signature = output.trim().to_string();
        if last_call.as_deref() == Some(signature.as_str()) {
            repeats += 1;
            turns.push(("assistant".to_string(), signature));
            if repeats >= 2 {
                turns.push((
                    "user".to_string(),
                    "Tool result:\nYou repeated the same tool call without progress. Stop using tools and answer the person with what you have.".to_string(),
                ));
                break;
            }
            turns.push((
                "user".to_string(),
                "Tool result:\nYou already ran that exact tool call. Run a different tool or answer the person.".to_string(),
            ));
            continue;
        }
        last_call = Some(signature);
        repeats = 0;
        let asked_actions: usize = calls.iter().map(Call::action_count).sum();
        let asked_navigation: usize = calls.iter().map(Call::navigation_count).sum();
        let over_actions = actions + asked_actions > MAX_ACTIONS;
        let over_navigation = navigation + asked_navigation > MAX_NAVIGATION;
        if over_actions || over_navigation {
            let limit = if over_actions {
                format!(
                    "Murmur reached the limit of {MAX_ACTIONS} click, type or key actions in this request; it cannot do more."
                )
            } else {
                format!(
                    "Murmur reached the limit of {MAX_NAVIGATION} scroll, open or window switches in this request; it cannot do more."
                )
            };
            turns.push(("assistant".to_string(), output));
            turns.push((
                "user".to_string(),
                format!(
                    "Tool result:\n{limit} Do not act again. Answer the person's request with what you have."
                ),
            ));
            break;
        }
        let fast_ok = calls.len() == 1
            && simple_action_request(request)
            && matches!(calls[0].tool, Tool::Open | Tool::CloseWindow);
        let mut results: Vec<String> = Vec::new();
        let mut progress: Vec<String> = Vec::new();
        let mut dragged = false;
        let mut pressed = false;
        let mut cleared = false;
        let mut screen_moved = false;
        let mut opened_page = false;
        let mut pending_done: Option<(String, &'static str)> = None;
        let mut final_text: Option<String> = None;
        let mut give_up = false;
        for call in calls {
            if !keep_going() {
                return Err("The writer stopped.".to_string());
            }
            if call.tool == Tool::Finish {
                let text = call
                    .args
                    .get("text")
                    .and_then(|value| value.as_str())
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or("Done.")
                    .to_string();
                final_text = Some(text);
                break;
            }
            used_tool = true;
            dragged |= call
                .inner_calls()
                .iter()
                .any(|inner| inner.tool == Tool::Drag);
            pressed |= call
                .inner_calls()
                .iter()
                .any(|inner| inner.tool == Tool::PressKey);
            let wait = call.wait_seconds();
            if wait > 0.0 && waited + wait > MAX_WAIT {
                results.push(format!(
                    "Murmur reached the {MAX_WAIT:.0}-second wait limit in this request; it did not wait again."
                ));
                continue;
            }
            waited += wait;
            actions += call.action_count();
            navigation += call.navigation_count();
            if call.is_acting() {
                acted = true;
            }
            if call.is_mutation() || call.is_navigation() {
                screen_moved = true;
            }
            if call.tool == Tool::Open {
                opened_page = true;
            }
            hooks.step(&call.label());
            let outcome = execute(&call, &mut state, keep_going);
            let entry = match &outcome {
                Outcome::Reply(text) if call.is_acting() => {
                    format!("{} -> {}", call.label(), clip(text, 60))
                }
                Outcome::Reply(_) => call.label(),
                Outcome::Done { text, .. } => {
                    format!("{} -> {}", call.label(), clip(text, 60))
                }
                Outcome::Failed(_) => format!("{} -> failed", call.label()),
                Outcome::Plan(steps) => {
                    format!("{} -> {} steps", call.label(), steps.len())
                }
                Outcome::Annotate(_) => format!("{} -> shown", call.label()),
                Outcome::Cleared => format!("{} -> cleared", call.label()),
                Outcome::Confirm(_) => call.label(),
            };
            progress.push(entry);
            match outcome {
                Outcome::Done { text, action } => {
                    failures = 0;
                    if call.is_action() && failed.is_none() {
                        for inner in call.inner_calls() {
                            if let Some(item) =
                                crate::skills::action_json(inner.action_name(), &inner.args)
                            {
                                learned.push(item);
                            }
                        }
                    }
                    pending_done = Some((text, action));
                }
                Outcome::Confirm(text) => return Ok(Turn::Confirm(text)),
                Outcome::Plan(steps) => {
                    plan_state.plan(&steps);
                    hooks.plan(&steps);
                    results.push(format!(
                        "Plan recorded ({} steps): {}",
                        steps.len(),
                        steps.join("; ")
                    ));
                }
                Outcome::Reply(result) => {
                    failures = 0;
                    if result.starts_with("Cleared the ") {
                        cleared = true;
                    }
                    if call.is_action() {
                        hooks.action(&call.target(), call.action_name(), &result, true);
                        plan_state.log_action(&call.target(), call.action_name(), &result, true);
                        worked = true;
                    }
                    if let Some(name) = state.fallback.take() {
                        hooks.action(&call.target(), name, &result, true);
                    }
                    if call.is_action() && failed.is_none() {
                        for inner in call.inner_calls() {
                            if let Some(action) =
                                crate::skills::action_json(inner.action_name(), &inner.args)
                            {
                                learned.push(action);
                            }
                        }
                    }
                    if call.clears_annotations() {
                        hooks.clear_annotations();
                    }
                    if fast_ok {
                        let turn = Turn::Done {
                            text: result,
                            action: call.action_name(),
                        };
                        learn_turn(
                            &app_key,
                            request,
                            &learned,
                            &turn,
                            failed.is_some(),
                            state.window,
                        );
                        return Ok(turn);
                    }
                    results.push(result);
                }
                Outcome::Annotate(scene) => {
                    failures = 0;
                    worked = true;
                    hooks.annotation(scene);
                    if let Some(name) = state.fallback.take() {
                        hooks.action(
                            &call.target(),
                            name,
                            "highlighted the text found on screen",
                            true,
                        );
                    }
                    results.push("Shown on the screen. Nothing was pressed.".to_string());
                }
                Outcome::Cleared => {
                    failures = 0;
                    worked = true;
                    hooks.clear_annotations();
                    results.push("Highlights and notes cleared.".to_string());
                }
                Outcome::Failed(result) => {
                    if call.is_action() {
                        hooks.action(&call.target(), call.action_name(), &result, false);
                        plan_state.log_action(&call.target(), call.action_name(), &result, false);
                        worked = false;
                        if failed.is_none() {
                            failed = Some(result.clone());
                        }
                    }
                    state.fallback = None;
                    learned.clear();
                    results.push(result);
                    failures += 1;
                    if failures >= 3 {
                        give_up = true;
                        break;
                    }
                }
            }
            if !keep_going() {
                return Err("The writer stopped.".to_string());
            }
        }
        if give_up {
            turns.push(("assistant".to_string(), output));
            turns.push((
                "user".to_string(),
                "Tool result:\nThe last three tools failed. Stop using tools and answer the person honestly with what is still missing.".to_string(),
            ));
            break;
        }
        if let Some(text) = final_text {
            let turn = finish(text, acted, worked, failed.clone());
            learn_turn(
                &app_key,
                request,
                &learned,
                &turn,
                failed.is_some(),
                state.window,
            );
            return Ok(turn);
        }
        if let Some((text, action)) = pending_done {
            let turn = Turn::Done { text, action };
            learn_turn(
                &app_key,
                request,
                &learned,
                &turn,
                failed.is_some(),
                state.window,
            );
            return Ok(turn);
        }
        let result = clip(&results.join("\n"), budget.result_limit);
        let mut screen_update = String::new();
        if screen_moved {
            live.window = state.window;
            if live.window.is_some() {
                let settle = if opened_page { 250 } else { 35 };
                std::thread::sleep(std::time::Duration::from_millis(settle));
            }
            let fresh = live
                .window
                .and_then(crate::screen::summary)
                .unwrap_or_default();
            if fresh != live.screen {
                live.screen = fresh;
            }
        }
        if state.window.is_some() && !live.screen.trim().is_empty() && result.chars().count() < 1600
        {
            screen_update = format!(
                "\n\nCurrent screen:\n{}",
                clip(live.screen.trim(), SCREEN_CHARS)
            );
        }
        let mut hint = String::new();
        let clearing = crate::screen::clear_requested(request);
        if crate::screen::drag_requested(request) && !dragged && !clearing {
            hint.push_str(" Now call drag(x1,y1,x2,y2) to draw or select near the centre of the Window area; x1 and x2 must differ and y1 and y2 must differ.");
        }
        if clearing && !pressed && !cleared {
            hint.push_str(" To clear the field, call press_key(keys=\"ctrl+a\") then press_key(keys=\"backspace\"); do not call type_text with blank text.");
        }
        let done_steps = if progress.is_empty() {
            String::new()
        } else {
            let start = progress.len().saturating_sub(8);
            format!("\n\nSteps already done:\n{}", progress[start..].join("\n"))
        };
        turns.push(("assistant".to_string(), output));
        turns.push((
            "user".to_string(),
            format!(
                "Tool result:\n{result}{screen_update}{done_steps}\n\nIf the task still needs steps, call the next tool now; do not stop after one step. When every step is complete, call finish(text) with one short sentence about what actually happened. Never claim success before the needed tool ran.{hint}"
            ),
        ));
    }
    if !keep_going() {
        return Err("The writer stopped.".to_string());
    }
    let plain = system_prompt(task, &live, false);
    let refs = refs(&turns, budget.turn_budget, budget.keep_turns);
    json_mode(false);
    let answer = if acted {
        chat(&plain, &refs, &mut |_: &str| {})?
    } else {
        chat(&plain, &refs, &mut |token: &str| hooks.token(token))?
    };
    let turn = finish(answer, acted, worked, failed.clone());
    learn_turn(
        &app_key,
        request,
        &learned,
        &turn,
        failed.is_some(),
        state.window,
    );
    Ok(turn)
}

fn learn_turn(
    app: &str,
    request: &str,
    learned: &[serde_json::Value],
    turn: &Turn,
    had_failure: bool,
    window: Option<usize>,
) {
    if had_failure || !matches!(turn, Turn::Done { .. }) {
        return;
    }
    if crate::skills::normalize(app).is_empty() {
        return;
    }
    let bounds = window.and_then(crate::screen::window_bounds);
    let anchors: Vec<(String, crate::screen::Rect)> = window
        .and_then(|handle| crate::screen::read(handle).ok())
        .map(|screen| {
            screen
                .controls
                .iter()
                .filter(|control| control.enabled && !control.offscreen && !control.name.is_empty())
                .take(24)
                .filter_map(|control| {
                    let handle = window?;
                    crate::screen::rect(handle, &control.name)
                        .ok()
                        .map(|rect| (control.name.clone(), rect))
                })
                .collect()
        })
        .unwrap_or_default();
    let stored: Vec<serde_json::Value> = learned
        .iter()
        .map(|action| match &bounds {
            Some(rect) => crate::skills::relativize_anchored(action, rect, &anchors),
            None => action.clone(),
        })
        .collect();
    crate::skills::learn(app, request, &stored);
}

fn refs(turns: &[(String, String)], turn_budget: usize, keep_turns: usize) -> Vec<(&str, &str)> {
    let mut chosen: Vec<usize> = Vec::new();
    let mut total = 0usize;
    for index in (1..turns.len()).rev() {
        let len = turns[index].1.chars().count();
        if chosen.len() >= keep_turns {
            break;
        }
        if !chosen.is_empty() && total + len > turn_budget {
            break;
        }
        chosen.push(index);
        total += len;
    }
    chosen.sort_unstable();
    let mut out: Vec<(&str, &str)> = Vec::new();
    if let Some((role, text)) = turns.first() {
        out.push((role.as_str(), text.as_str()));
    }
    for index in chosen {
        let (role, text) = &turns[index];
        out.push((role.as_str(), text.as_str()));
    }
    out
}

#[cfg(test)]
mod tests;

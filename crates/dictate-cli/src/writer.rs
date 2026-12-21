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
        "do", "da",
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
    let google = plain.iter().position(|word| word == "google")?;
    let verb = plain
        .iter()
        .position(|word| VERBS.contains(&word.as_str()))?;
    if plain[verb + 1..]
        .iter()
        .any(|word| CONNECTORS.contains(&word.as_str()))
    {
        return None;
    }
    const PICTURES: &[&str] = &[
        "imagem", "imagens", "image", "images", "foto", "fotos", "photo", "photos",
    ];
    if plain.iter().any(|word| PICTURES.contains(&word.as_str())) {
        return None;
    }
    let mut query: Vec<&str> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if index <= verb || index == google {
            continue;
        }
        if (index + 1 == google || index == google + 1)
            && ["no", "na", "em", "on"].contains(&plain[index].as_str())
        {
            continue;
        }
        query.push(*word);
    }
    while let Some(first) = query.first() {
        let plain_first = crate::desktop::normalize(first);
        if plain_first == "por" || plain_first == "for" {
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
        return Turn::Answer(output);
    }
    if !worked {
        if let Some(error) = failed {
            return Turn::Error(error);
        }
        return Turn::Answer(output);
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
    let mode = route_intent(request, context, chat)?;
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
    let mut system = system_prompt(task, &live, true);
    let mut turns: Vec<(String, String)> = vec![("user".to_string(), request.to_string())];
    if let Some(error) = fast_failure {
        turns.push((
            "user".to_string(),
            format!(
                "A direct attempt failed: {error}. If a different tool can still do the task, use it; otherwise answer briefly."
            ),
        ));
    }
    let mut state = RunState::new(context.window, request);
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
        let mut screen_moved = false;
        let mut opened_page = false;
        let mut pending_done: Option<(String, &'static str)> = None;
        let mut final_text: Option<String> = None;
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
            match execute(&call, &mut state, keep_going) {
                Outcome::Done { text, action } => {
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
                    hooks.plan(&steps);
                    results.push(format!(
                        "Plan recorded ({} steps): {}",
                        steps.len(),
                        steps.join("; ")
                    ));
                }
                Outcome::Reply(result) => {
                    if call.is_action() {
                        hooks.action(&call.target(), call.action_name(), &result, true);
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
                    worked = true;
                    hooks.clear_annotations();
                    results.push("Highlights and notes cleared.".to_string());
                }
                Outcome::Failed(result) => {
                    if call.is_action() {
                        hooks.action(&call.target(), call.action_name(), &result, false);
                        worked = false;
                        if failed.is_none() {
                            failed = Some(result.clone());
                        }
                    }
                    state.fallback = None;
                    learned.clear();
                    results.push(result);
                }
            }
            if !keep_going() {
                return Err("The writer stopped.".to_string());
            }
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
                system = system_prompt(task, &live, true);
            }
        }
        let result = clip(&results.join("\n"), budget.result_limit);
        turns.push(("assistant".to_string(), output));
        turns.push((
            "user".to_string(),
            format!(
                "Tool result:\n{result}\n\nIf the task still needs steps, call the next tool now; do not stop after one step. When every step is complete, call finish(text) with one short sentence about what actually happened. Never claim success before the needed tool ran."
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
mod tests {
    use super::{
        fast_click_intent, fast_intent, fast_web_intent, parse_mode, route_intent, write_with,
        Gate, Mode, Tool, Turn, MAX_ACTIONS, MAX_STEPS, ROUTE_INTENT,
    };
    use crate::writer::Context;

    fn feed(gate: &mut Gate, emissions: &mut Vec<String>, token: &str) {
        let mut emit = |text: &str| emissions.push(text.to_string());
        gate.push(token, &mut emit);
    }

    #[test]
    fn plain_words_stream_as_soon_as_they_are_not_a_tool() {
        let mut gate = Gate::new();
        let mut emitted: Vec<String> = Vec::new();
        feed(&mut gate, &mut emitted, "Ol");
        assert_eq!(emitted.concat(), "Ol");
        feed(&mut gate, &mut emitted, "a");
        assert_eq!(emitted.concat(), "Ola");
        feed(&mut gate, &mut emitted, " mundo");
        assert_eq!(emitted.concat(), "Ola mundo");
        assert!(!gate.looks_like_tool());
    }

    #[test]
    fn a_leading_brace_is_held_until_the_call_is_known() {
        let mut gate = Gate::new();
        let mut emitted: Vec<String> = Vec::new();
        feed(&mut gate, &mut emitted, "  ");
        feed(&mut gate, &mut emitted, "{\"tool\":\"copy\",");
        feed(&mut gate, &mut emitted, "\"args\":{\"text\":\"hi\"}}");
        assert!(emitted.is_empty());
        assert!(gate.looks_like_tool());
        assert_eq!(gate.held.trim(), r#"{"tool":"copy","args":{"text":"hi"}}"#);
    }

    #[test]
    fn a_tool_result_goes_back_to_the_model_and_the_final_text_streams() {
        let mut calls = 0;
        let mut emitted = String::new();
        let turn = write_with(
            "what is on the screen?",
            &Context::default(),
            &|| true,
            |text| emitted.push_str(text),
            |_| {},
            |_system, turns, emit| {
                calls += 1;
                if calls == 1 {
                    emit(r#"{"tool":"read_screen","args":{}}"#);
                    Ok(r#"{"tool":"read_screen","args":{}}"#.to_string())
                } else {
                    assert!(turns
                        .iter()
                        .any(|(role, text)| *role == "user" && text.contains("Tool result")));
                    emit("The window is empty.");
                    Ok("The window is empty.".to_string())
                }
            },
        )
        .unwrap();
        assert!(matches!(turn, Turn::Answer(text) if text == "The window is empty."));
        assert!(emitted.is_empty());
        assert_eq!(calls, 2);
    }

    #[test]
    fn the_tool_loop_stops_after_the_step_limit_and_asks_for_a_plain_answer() {
        let mut calls = 0;
        let turn = write_with(
            "look at the screen",
            &Context::default(),
            &|| true,
            |_| {},
            |_| {},
            |_system, _turns, emit| {
                calls += 1;
                if calls <= MAX_STEPS {
                    let call =
                        serde_json::json!({"tool": "recent_dictations", "args": {"limit": calls}})
                            .to_string();
                    emit(&call);
                    Ok(call)
                } else {
                    emit("I could not read the screen.");
                    Ok("I could not read the screen.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, MAX_STEPS + 1);
        assert!(matches!(turn, Turn::Answer(text) if text.contains("could not")));
    }

    #[test]
    fn two_calls_in_one_answer_run_in_order_and_report_together() {
        let mut calls = 0;
        let mut seen = String::new();
        let turn = write_with(
            "look twice",
            &Context::default(),
            &|| true,
            |_| {},
            |_| {},
            |_system, turns, emit| {
                calls += 1;
                if calls == 1 {
                    emit(r#"{"tool":"read_screen","args":{}},{"tool":"read_screen","args":{}}"#);
                    Ok(
                        r#"{"tool":"read_screen","args":{}},{"tool":"read_screen","args":{}}"#
                            .to_string(),
                    )
                } else {
                    seen = turns
                        .iter()
                        .filter(|(role, _)| *role == "user")
                        .map(|(_, text)| *text)
                        .collect::<Vec<_>>()
                        .join("\n");
                    emit("Done.");
                    Ok("Done.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(seen.matches("no window").count(), 2);
        assert!(matches!(turn, Turn::Answer(text) if text == "Done."));
    }

    #[test]
    fn the_action_budget_stops_a_third_action_and_asks_for_the_answer() {
        let mut calls = 0;
        let mut seen: Vec<String> = Vec::new();
        let turn = write_with(
            "press things",
            &Context::default(),
            &|| true,
            |_| {},
            |_| {},
            |_system, turns, emit| {
                calls += 1;
                if calls <= MAX_ACTIONS + 1 {
                    let call =
                        format!(r#"{{"tool":"click_control","args":{{"name":"Reply {calls}"}}}}"#);
                    emit(&call);
                    Ok(call)
                } else {
                    seen = turns.iter().map(|(_, text)| text.to_string()).collect();
                    emit("Stopped.");
                    Ok("Stopped.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, MAX_ACTIONS + 2);
        assert!(seen.iter().any(|text| text.contains("limit")));
        assert!(matches!(turn, Turn::Error(text) if !text.is_empty()));
    }

    #[test]
    fn a_repeated_tool_call_is_not_run_forever() {
        let mut calls = 0;
        let mut seen: Vec<String> = Vec::new();
        let turn = write_with(
            "look at the screen",
            &Context::default(),
            &|| true,
            |_| {},
            |_| {},
            |_system, turns, emit| {
                calls += 1;
                if calls <= 3 {
                    emit(r#"{"tool":"read_screen","args":{}}"#);
                    Ok(r#"{"tool":"read_screen","args":{}}"#.to_string())
                } else {
                    seen = turns.iter().map(|(_, text)| text.to_string()).collect();
                    emit("The window is empty.");
                    Ok("The window is empty.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, 4);
        assert!(seen.iter().any(|text| text.contains("same tool call")));
        assert!(matches!(turn, Turn::Answer(text) if text == "The window is empty."));
    }

    #[test]
    fn a_failed_action_is_reported_as_an_error_instead_of_done() {
        let mut calls = 0;
        let mut emitted = String::new();
        let turn = write_with(
            "press reply",
            &Context::default(),
            &|| true,
            |text| emitted.push_str(text),
            |_| {},
            |_system, _turns, emit| {
                calls += 1;
                if calls == 1 {
                    let call = r#"{"tool":"click_control","args":{"name":"Reply"}}"#;
                    emit(call);
                    Ok(call.to_string())
                } else {
                    Ok("I could not press Reply.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert!(emitted.is_empty());
        assert!(matches!(turn, Turn::Error(text) if !text.is_empty()));
    }

    #[test]
    fn invalid_json_that_starts_with_a_brace_is_retried_once() {
        let mut calls = 0;
        let mut emitted = String::new();
        let mut saw_retry = false;
        let turn = write_with(
            "what is on the screen?",
            &Context::default(),
            &|| true,
            |text| emitted.push_str(text),
            |_| {},
            |_system, turns, emit| {
                calls += 1;
                if calls == 1 {
                    let bad = r#"{"tool":"read_screen","args":"#;
                    emit(bad);
                    Ok(bad.to_string())
                } else {
                    saw_retry = turns
                        .iter()
                        .any(|(role, text)| *role == "user" && text.contains("not valid JSON"));
                    emit("I could not read the screen.");
                    Ok("I could not read the screen.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert!(saw_retry);
        assert!(emitted.is_empty());
        assert!(matches!(turn, Turn::Answer(text) if text == "I could not read the screen."));
    }

    #[test]
    fn simple_open_close_requests_skip_the_model() {
        let open = fast_intent("Abre o bloco de notas").expect("open intent");
        assert_eq!(open.tool, Tool::Open);
        assert_eq!(open.args["app"], "bloco de notas");
        let close = fast_intent("Fecha o bloco de notas").expect("close intent");
        assert_eq!(close.tool, Tool::CloseWindow);
        assert_eq!(close.args["name"], "bloco de notas");
        let generic = fast_intent("fecha isto").expect("close front intent");
        assert_eq!(generic.tool, Tool::CloseWindow);
        assert!(generic.args.get("name").is_none());
        assert!(fast_intent("Abre o bloco de notas e escreve olá").is_none());
        assert!(fast_intent("fecha a porta").is_none());
        assert!(fast_intent("fecha a aba do browser").is_some());
        assert!(fast_intent("Abre um poema sobre o mar").is_none());
        assert!(fast_intent("open a poem about the sea").is_none());
        assert!(fast_intent("what is on the screen?").is_none());
        let click = fast_click_intent("Clica no ponto 200, 200").expect("click intent");
        assert_eq!(click.tool, Tool::ClickAt);
        assert_eq!(click.args["x"], 200);
        assert_eq!(click.args["y"], 200);
        assert!(click.args.get("count").is_none());
        let double = fast_click_intent("Duplo clique em 300 400").expect("double click");
        assert_eq!(double.args["x"], 300);
        assert_eq!(double.args["count"], 2);
        let right = fast_click_intent("Clica com o botão direito em 100 200").expect("right click");
        assert_eq!(right.args["button"], "right");
        assert!(fast_click_intent("Abre o bloco de notas").is_none());
        assert!(fast_intent("Não abre o bloco de notas").is_none());
        assert!(fast_intent("do not open notepad").is_none());
        assert!(fast_intent("Abriste o bloco de notas?").is_none());
        assert!(fast_intent("Fechaste o bloco de notas?").is_none());
        assert!(fast_intent("Executa ipconfig").is_none());
        assert!(fast_intent("run ipconfig").is_none());
        assert!(fast_intent("Abre o website").is_none());
        assert!(fast_click_intent("Não clica em 200, 200").is_none());
        assert!(fast_web_intent("Não pesquisa gatos no google").is_none());
    }

    #[test]
    fn polite_requests_and_google_searches_skip_the_model() {
        let polite = fast_intent("Quero que abras o bloco de notas.").expect("polite open");
        assert_eq!(polite.tool, Tool::Open);
        assert_eq!(polite.args["app"], "bloco de notas");
        let fix = fast_intent("Não abriste o bloco de notas.").expect("open after complaint");
        assert_eq!(fix.tool, Tool::Open);
        assert_eq!(fix.args["app"], "bloco de notas");
        let please = fast_intent("Podes abrir a calculadora, por favor?").expect("please open");
        assert_eq!(please.args["app"], "calculadora");
        let search =
            fast_web_intent("Vai ao Google e pesquisa paisagens portuguesas.").expect("web open");
        assert_eq!(search.tool, Tool::Open);
        assert_eq!(
            search.args["url"],
            "https://www.google.com/search?q=paisagens+portuguesas"
        );
        let with_google = fast_web_intent("Pesquisa notícias de hoje no Google").expect("search");
        assert_eq!(
            with_google.args["url"],
            "https://www.google.com/search?q=not%C3%ADcias+de+hoje"
        );
        let leading = fast_web_intent("Procura no google gatos fofos").expect("search first");
        assert_eq!(
            leading.args["url"],
            "https://www.google.com/search?q=gatos+fofos"
        );
        assert!(fast_web_intent("Abre o bloco de notas e escreve olá").is_none());
        assert!(fast_web_intent("pesquisa gatos no google e abre o bloco de notas").is_none());
        assert!(fast_web_intent("Pesquisa imagens de gatos no Google").is_none());
        let click = fast_click_intent("Por favor clica em 200, 200").expect("polite click");
        assert_eq!(click.tool, Tool::ClickAt);
    }

    #[test]
    fn a_failed_fast_action_falls_back_to_the_model() {
        struct Quiet;
        impl super::Hooks for Quiet {}
        let mut hooks = Quiet;
        let mut calls = 0usize;
        let mut chat = |system: &str, _turns: &[(&str, &str)], _emit: &mut dyn FnMut(&str)| {
            if system == ROUTE_INTENT {
                return Ok("{\"mode\":\"act\"}".to_string());
            }
            calls += 1;
            Ok("I could not open the calculator.".to_string())
        };
        let mut execute =
            |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
                super::Outcome::Failed("no shortcut".to_string())
            };
        let turn = super::write_run(
            "Abre o bloco de notas",
            &Context::default(),
            &|| true,
            &mut hooks,
            &mut chat,
            &mut execute,
        )
        .unwrap();
        assert!(calls >= 1);
        assert!(matches!(turn, Turn::Answer(text) if text.contains("could not open")));
    }

    #[test]
    fn the_wait_budget_refuses_extra_waits_and_tells_the_model() {
        struct Quiet;
        impl super::Hooks for Quiet {}
        let mut hooks = Quiet;
        let mut calls = 0usize;
        let mut saw_limit = false;
        let mut chat = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
            if system == ROUTE_INTENT {
                return Ok("{\"mode\":\"act\"}".to_string());
            }
            calls += 1;
            if calls <= 2 {
                let count = if calls == 1 { 8 } else { 7 };
                let call = serde_json::json!({
                    "tool": "batch",
                    "actions": (0..count)
                        .map(|_| serde_json::json!({"tool": "wait", "seconds": 5}))
                        .collect::<Vec<_>>()
                })
                .to_string();
                emit(&call);
                Ok(call)
            } else {
                saw_limit = turns
                    .iter()
                    .any(|(_, text)| text.contains("60-second wait limit"));
                Ok("I did not wait.".to_string())
            }
        };
        let mut executed = 0usize;
        let mut execute =
            |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
                executed += 1;
                super::Outcome::Reply("Waited.".to_string())
            };
        let turn = super::write_run(
            "wait a long time",
            &Context::default(),
            &|| true,
            &mut hooks,
            &mut chat,
            &mut execute,
        )
        .unwrap();
        assert_eq!(executed, 1);
        assert!(saw_limit);
        assert_eq!(calls, 3);
        assert!(matches!(turn, Turn::Answer(text) if text == "I did not wait."));
    }

    #[test]
    fn a_done_result_mid_batch_still_runs_the_remaining_calls() {
        struct Quiet;
        impl super::Hooks for Quiet {}
        let mut hooks = Quiet;
        let mut calls = 0usize;
        let mut chat = |system: &str, _turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
            if system == ROUTE_INTENT {
                return Ok("{\"mode\":\"act\"}".to_string());
            }
            calls += 1;
            let call = r#"{"tool":"read_screen","args":{}},{"tool":"read_screen","args":{}}"#;
            emit(call);
            Ok(call.to_string())
        };
        let mut executed = 0usize;
        let mut execute =
            |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
                executed += 1;
                if executed == 1 {
                    super::Outcome::Done {
                        text: "Saved to notes.".to_string(),
                        action: "note",
                    }
                } else {
                    super::Outcome::Reply("second ran".to_string())
                }
            };
        let turn = super::write_run(
            "save this",
            &Context::default(),
            &|| true,
            &mut hooks,
            &mut chat,
            &mut execute,
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(executed, 2);
        assert!(matches!(turn, Turn::Done { text, .. } if text == "Saved to notes."));
    }

    #[test]
    fn a_plain_answer_to_an_action_request_is_retried_once() {
        let mut calls = 0;
        let mut emitted = String::new();
        let mut guided = false;
        let turn = write_with(
            "Quero que abras o bloco de notas e escrevas olá",
            &Context::default(),
            &|| true,
            |text| emitted.push_str(text),
            |_| {},
            |_system, turns, _emit| {
                calls += 1;
                if calls == 1 {
                    Ok("Done.".to_string())
                } else {
                    guided = turns
                        .iter()
                        .any(|(role, text)| *role == "user" && text.contains("one tool call"));
                    Ok("I could not open it.".to_string())
                }
            },
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert!(guided);
        assert!(emitted.is_empty());
        assert!(matches!(turn, Turn::Answer(text) if text == "I could not open it."));
    }

    #[test]
    fn short_unknown_app_names_open_without_the_model() {
        let figma = fast_intent("Abre o figma").expect("unknown short app");
        assert_eq!(figma.tool, Tool::Open);
        assert_eq!(figma.args["app"], "figma");
        let code = fast_intent("abre o visual studio code").expect("three word app");
        assert_eq!(code.tool, Tool::Open);
        assert!(fast_intent("Abre o poema").is_none());
        assert!(fast_intent("abre uma historia").is_none());
        assert!(fast_intent("Abre um poema sobre o mar").is_none());
    }

    #[test]
    fn the_screen_block_is_refreshed_in_the_prompt_after_an_action() {
        struct Quiet;
        impl super::Hooks for Quiet {}
        let context = Context {
            window: None,
            screen: "Window: Old\nControls:\n#1 btn \"Gone\"".to_string(),
            ..Context::default()
        };
        let mut systems: Vec<String> = Vec::new();
        let mut calls = 0usize;
        let mut hooks = Quiet;
        let mut chat = |system: &str, _turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
            if system == ROUTE_INTENT {
                return Ok("{\"mode\":\"act\"}".to_string());
            }
            calls += 1;
            systems.push(system.to_string());
            if calls == 1 {
                let call = r#"{"tool":"open","app":"notepad"}"#;
                emit(call);
                Ok(call.to_string())
            } else {
                Ok("Finished.".to_string())
            }
        };
        let mut execute =
            |_call: &super::Call, state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
                state.window = None;
                super::Outcome::Reply("Opened Notepad.".to_string())
            };
        let turn = super::write_run(
            "Open notepad and type hello",
            &context,
            &|| true,
            &mut hooks,
            &mut chat,
            &mut execute,
        )
        .unwrap();
        assert_eq!(systems.len(), 2);
        assert!(systems[0].contains("Gone"));
        assert!(
            !systems[1].contains("Gone"),
            "stale screen stayed in prompt"
        );
        assert!(matches!(turn, Turn::Done { text, .. } if text == "Finished."));
    }

    #[test]
    fn the_mode_router_reads_json_and_a_plain_mode_answer() {
        assert_eq!(parse_mode("{\"mode\":\"act\"}"), Some(Mode::Act));
        assert_eq!(parse_mode("{\"mode\":\"write\"}"), Some(Mode::Write));
        assert_eq!(parse_mode(" mode: \"write\" "), Some(Mode::Write));
        assert_eq!(parse_mode("I am not sure"), None);
    }

    #[test]
    fn the_model_router_sends_clearing_notepad_to_actions_and_poems_to_writing() {
        struct Quiet;
        impl super::Hooks for Quiet {}
        let mut hooks = Quiet;
        let mut route_calls = 0usize;
        let mut router = |system: &str, turns: &[(&str, &str)], _emit: &mut dyn FnMut(&str)| {
            if system == ROUTE_INTENT {
                route_calls += 1;
                assert!(turns[0].1.contains("limpa-me o bloco de notas"));
                return Ok("{\"mode\":\"act\"}".to_string());
            }
            let call = r#"{"tool":"finish","text":"Done."}"#;
            Ok(call.to_string())
        };
        let mut execute =
            |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
                super::Outcome::Reply("unexpected".to_string())
            };
        let turn = super::write_run(
            "limpa-me o bloco de notas",
            &Context::default(),
            &|| true,
            &mut hooks,
            &mut router,
            &mut execute,
        )
        .unwrap();
        assert_eq!(route_calls, 1);
        assert!(!matches!(turn, Turn::Written(_)));
        assert!(matches!(turn, Turn::Error(_)));

        let mut route_calls = 0usize;
        let context = Context::default();
        let mut writer = |system: &str, _turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
            if system == ROUTE_INTENT {
                route_calls += 1;
                return Ok("{\"mode\":\"write\"}".to_string());
            }
            emit("Poema ");
            emit("novo");
            Ok("Poema novo".to_string())
        };
        let mut execute =
            |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
                super::Outcome::Reply("unexpected".to_string())
            };
        let turn = super::write_run(
            "Escreve um poema sobre o mar",
            &context,
            &|| true,
            &mut hooks,
            &mut writer,
            &mut execute,
        )
        .unwrap();
        assert_eq!(route_calls, 1);
        assert!(matches!(turn, Turn::Written(text) if text == "Poema novo"));
    }

    #[test]
    fn finish_without_any_tool_never_returns_done() {
        let mut calls = 0usize;
        let turn = write_with(
            "limpa-me o bloco de notas",
            &Context::default(),
            &|| true,
            |_| {},
            |_| {},
            |_system, _turns, _emit| {
                calls += 1;
                Ok("{\"tool\":\"finish\",\"text\":\"Done.\"}".to_string())
            },
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert!(matches!(turn, Turn::Error(_)));
    }

    #[test]
    fn route_intent_uses_an_act_fallback_when_the_router_replies_with_nonsense() {
        let mut calls = 0usize;
        let mut chat = |system: &str, _turns: &[(&str, &str)], _emit: &mut dyn FnMut(&str)| {
            assert_eq!(system, ROUTE_INTENT);
            calls += 1;
            Ok("hmm".to_string())
        };
        let mode =
            route_intent("limpa-me o bloco de notas", &Context::default(), &mut chat).unwrap();
        assert_eq!(mode, Mode::Act);
        assert_eq!(calls, 2);
    }
}

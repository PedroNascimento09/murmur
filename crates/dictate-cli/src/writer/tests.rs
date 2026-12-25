// SPDX-License-Identifier: AGPL-3.0-only
use super::{
    fast_click_intent, fast_intent, fast_scroll_intent, fast_shortcut_intent, fast_tab_intent,
    fast_web_intent, fast_window_intent, fast_write, parse_mode, remember_scroll,
    repeat_scroll_intent, route_intent, write_with, Gate, Mode, Tool, Turn, MAX_ACTIONS, MAX_STEPS,
    ROUTE_INTENT,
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
    struct Quiet;
    impl super::Hooks for Quiet {}
    let mut hooks = Quiet;
    let mut calls = 0;
    let mut seen: Vec<String> = Vec::new();
    let mut chat = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
        if system == ROUTE_INTENT {
            return Ok("{\"mode\":\"act\"}".to_string());
        }
        calls += 1;
        if calls <= MAX_ACTIONS + 1 {
            let call = format!(r#"{{"tool":"click_control","args":{{"name":"Reply {calls}"}}}}"#);
            emit(&call);
            Ok(call)
        } else {
            seen = turns.iter().map(|(_, text)| text.to_string()).collect();
            emit("Stopped.");
            Ok("Stopped.".to_string())
        }
    };
    let mut execute =
        |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
            super::Outcome::Reply("Pressed.".to_string())
        };
    let turn = super::write_run(
        "press things",
        &Context::default(),
        &|| true,
        &mut hooks,
        &mut chat,
        &mut execute,
    )
    .unwrap();
    assert_eq!(calls, MAX_ACTIONS + 2);
    assert!(seen.iter().any(|text| text.contains("limit")));
    assert!(matches!(turn, Turn::Done { .. }));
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
fn repeating_the_same_typing_or_drawing_step_stops_the_task() {
    struct Quiet;
    impl super::Hooks for Quiet {}
    let mut hooks = Quiet;
    let mut calls = 0;
    let mut seen: Vec<String> = Vec::new();
    let mut chat = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
        if system == ROUTE_INTENT {
            return Ok("{\"mode\":\"act\"}".to_string());
        }
        calls += 1;
        let call = match calls {
            1 => r#"{"tool":"type_text","args":{"text":"hello"}}"#.to_string(),
            2 => r#"{"tool":"sketch","args":{"lines":[[[1,2],[3,4]]]}}"#.to_string(),
            3 => r#"{"tool":"type_text","args":{"text":"hello"}}"#.to_string(),
            _ => {
                seen = turns.iter().map(|(_, text)| text.to_string()).collect();
                emit("Stopped.");
                return Ok("Stopped.".to_string());
            }
        };
        emit(&call);
        Ok(call)
    };
    let mut execute =
        |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
            super::Outcome::Reply("Done.".to_string())
        };
    let turn = super::write_run(
        "type hello and draw",
        &Context::default(),
        &|| true,
        &mut hooks,
        &mut chat,
        &mut execute,
    )
    .unwrap();
    assert_eq!(calls, 4);
    assert!(seen.iter().any(|text| text.contains("repeated")));
    assert!(matches!(turn, Turn::Done { text, .. } if text == "Stopped."));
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
fn again_and_a_little_more_repeat_the_last_scroll_without_the_model() {
    let down = fast_scroll_intent("scroll down 4").expect("scroll");
    remember_scroll(&down);
    let again = repeat_scroll_intent("again").expect("again");
    assert_eq!(again.tool, Tool::Scroll);
    assert_eq!(again.args["direction"], "down");
    assert_eq!(again.args["amount"], 4);
    let more = repeat_scroll_intent("A little more").expect("more");
    assert_eq!(more.args["direction"], "down");
    assert_eq!(more.args["amount"], 1);
    let outra = repeat_scroll_intent("outra vez").expect("outra vez");
    assert_eq!(outra.args["amount"], 4);
    assert!(repeat_scroll_intent("again and open the file").is_none());
    assert!(repeat_scroll_intent("n\u{e3}o outra vez").is_none());
}

#[test]
fn scroll_window_and_address_bar_requests_skip_the_model() {
    let down = fast_scroll_intent("scroll down 4").expect("scroll");
    assert_eq!(down.tool, Tool::Scroll);
    assert_eq!(down.args["direction"], "down");
    assert_eq!(down.args["amount"], 4);
    let page = fast_scroll_intent("page up").expect("page up");
    assert_eq!(page.args["direction"], "up");
    assert_eq!(page.args["amount"], 6);
    let little = fast_scroll_intent("desce um pouco").expect("a little");
    assert_eq!(little.args["direction"], "down");
    assert_eq!(little.args["amount"], 1);
    assert!(fast_scroll_intent("scroll down and read the next item").is_none());
    assert!(fast_scroll_intent("desce a página e clica").is_none());
    assert!(fast_scroll_intent("scroll down 99").is_none());
    let top = fast_scroll_intent("volta ao topo").expect("top");
    assert_eq!(top.tool, Tool::PressKey);
    assert_eq!(top.args["keys"], "ctrl+home");
    let end = fast_scroll_intent("go to the bottom").expect("bottom");
    assert_eq!(end.args["keys"], "ctrl+end");
    let minimize = fast_window_intent("minimiza a janela").expect("minimize");
    assert_eq!(minimize.tool, Tool::PressKey);
    assert_eq!(minimize.args["keys"], "win+down");
    let maximize = fast_window_intent("Maximizar a janela").expect("maximize");
    assert_eq!(maximize.args["keys"], "win+up");
    assert!(fast_window_intent("minimiza o texto da resposta").is_none());
    let browser = Context {
        app: "Chrome".to_string(),
        ..Context::default()
    };
    let address = fast_tab_intent("foca a barra de endereço", &browser).expect("address bar");
    assert_eq!(address.args["keys"], "ctrl+l");
    assert!(fast_tab_intent("foca a barra de endereço", &Context::default()).is_none());
}
#[test]
fn editing_media_system_and_more_browser_shortcuts_skip_the_model() {
    for (request, keys) in [
        ("Copia isto", "ctrl+c"),
        ("cola aqui", "ctrl+v"),
        ("corta o texto", "ctrl+x"),
        ("seleciona tudo", "ctrl+a"),
        ("desfaz", "ctrl+z"),
        ("Guarda o ficheiro", "ctrl+s"),
        ("imprime a página", "ctrl+p"),
        ("pausa a música", "playpause"),
        ("toca", "playpause"),
        ("próxima faixa", "nexttrack"),
        ("música anterior", "prevtrack"),
        ("para a música", "stopmedia"),
        ("aumenta o volume", "volumeup"),
        ("baixa o volume", "volumedown"),
        ("silencia", "volumemute"),
        ("mostra o ambiente de trabalho", "win+d"),
        ("abre o explorador de ficheiros", "win+e"),
        ("abre as definições", "win+i"),
        ("muda de janela", "alt+tab"),
        ("janela anterior", "alt+shift+tab"),
    ] {
        let call = fast_shortcut_intent(request).unwrap_or_else(|| panic!("{request}"));
        assert_eq!(call.tool, Tool::PressKey, "{request}");
        assert_eq!(call.args["keys"], keys, "{request}");
    }
    assert!(fast_shortcut_intent("copia o ficheiro para a pasta").is_none());
    assert!(fast_shortcut_intent("aumenta o volume e fecha a janela").is_none());
    assert!(fast_shortcut_intent("não bloqueia o ecrã").is_none());
    assert!(fast_shortcut_intent("bloqueia o ecrã").is_none());
    assert!(fast_shortcut_intent("bloquear o computador").is_none());
    assert!(fast_shortcut_intent("lock the screen").is_none());
    assert!(fast_shortcut_intent("guarda o texto num ficheiro").is_none());
    let browser = Context {
        app: "Chrome".to_string(),
        window: Some(1),
        ..Context::default()
    };
    for (request, keys) in [
        ("reabre o separador", "ctrl+shift+t"),
        ("reopen closed tab", "ctrl+shift+t"),
        ("abre as transferências", "ctrl+j"),
        ("abre o histórico", "ctrl+h"),
        ("janela privada", "ctrl+shift+n"),
    ] {
        let call = fast_tab_intent(request, &browser).unwrap_or_else(|| panic!("{request}"));
        assert_eq!(call.args["keys"], keys, "{request}");
    }
    assert!(fast_tab_intent("reabre o separador", &Context::default()).is_none());
    assert!(fast_tab_intent("abre o histórico e fecha a aba", &browser).is_none());
}

#[test]
fn browser_shortcuts_skip_the_model_and_complex_requests_do_not() {
    let browser = Context {
        app: "Chrome".to_string(),
        window: Some(1),
        ..Context::default()
    };
    for (request, keys) in [
        ("Recarrega a página", "ctrl+r"),
        ("reload", "ctrl+r"),
        ("volta atrás", "alt+left"),
        ("go back", "alt+left"),
        ("avançar", "alt+right"),
        ("find in page", "ctrl+f"),
        ("localizar na página", "ctrl+f"),
        ("zoom in", "ctrl+equals"),
        ("aumenta o zoom", "ctrl+equals"),
        ("zoom out", "ctrl+minus"),
        ("reduzir", "ctrl+minus"),
    ] {
        let call = fast_tab_intent(request, &browser).unwrap_or_else(|| panic!("{request}"));
        assert_eq!(call.tool, Tool::PressKey, "{request}");
        assert_eq!(call.args["keys"], keys, "{request}");
    }
    assert!(fast_tab_intent("Recarrega a página e abre o email", &browser).is_none());
    assert!(fast_tab_intent("find the report on my computer", &browser).is_none());
    assert!(fast_tab_intent("volta atrás e fecha a aba", &browser).is_none());
    assert!(fast_tab_intent("zoom in", &Context::default()).is_none());
}
#[test]
fn a_bare_domain_opens_the_site_without_the_model() {
    let site = fast_intent("Abre github.com").expect("bare domain");
    assert_eq!(site.tool, Tool::Open);
    assert_eq!(site.args["url"], "https://github.com");
    let polite =
        fast_intent("Podes abrir o site www.example.pt, por favor?").expect("polite domain");
    assert_eq!(polite.args["url"], "https://www.example.pt");
    assert!(fast_intent("Abre um poema sobre o mar").is_none());
    assert!(fast_intent("open a poem about the sea").is_none());
    assert!(fast_intent("Abre o bloco de notas").is_some());
    let file = fast_intent("abre report.txt");
    assert!(file.is_none() || file.unwrap().args.get("url").is_none());
}
#[test]
fn browser_tabs_skip_the_model() {
    let browser = Context {
        app: "Chrome".to_string(),
        window: Some(1),
        ..Context::default()
    };
    let open = fast_tab_intent("Abre um separador novo", &browser).expect("new tab");
    assert_eq!(open.tool, Tool::PressKey);
    assert_eq!(open.args["keys"], "ctrl+t");
    let close = fast_tab_intent("Fecha a aba", &browser).expect("close tab");
    assert_eq!(close.args["keys"], "ctrl+w");
    let next = fast_tab_intent("Proxima aba", &browser).expect("next tab");
    assert_eq!(next.args["keys"], "ctrl+tab");
    assert!(fast_tab_intent("Abre um separador novo", &Context::default()).is_none());
    assert!(fast_tab_intent("Nao fecha a aba", &browser).is_none());
}

#[test]
fn simple_open_close_requests_skip_the_model() {
    let open = fast_intent("Abre o bloco de notas").expect("open intent");
    assert_eq!(open.tool, Tool::Open);
    assert_eq!(open.args["app"], "bloco de notas");
    let greeting = fast_intent("Ah, abre-me o paint.").expect("open after greeting");
    assert_eq!(greeting.tool, Tool::Open);
    assert_eq!(greeting.args["app"], "paint");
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
fn page_requests_open_the_search_page_directly() {
    let page = fast_web_intent("Abre uma página do Ronaldo.").expect("page");
    assert_eq!(page.tool, Tool::Open);
    assert_eq!(page.args["url"], "https://www.google.com/search?q=Ronaldo");
    let google = fast_web_intent("Abre o Google na página do Ronaldo.").expect("google page");
    assert_eq!(
        google.args["url"],
        "https://www.google.com/search?q=Ronaldo"
    );
    let both = fast_web_intent("Abre o Google e pesquisa o Ronaldo").expect("google search");
    assert_eq!(both.args["url"], "https://www.google.com/search?q=Ronaldo");
    let wiki = fast_web_intent("Abre a página da Wikipédia sobre o Ronaldo").expect("wiki");
    assert_eq!(
        wiki.args["url"],
        "https://www.google.com/search?q=Wikip%C3%A9dia+Ronaldo"
    );
    let spoken = fast_web_intent(
        "Abre me o. Google e abre me ali dentro a. Wikipédia na. Página do. Ronaldo.",
    )
    .expect("spoken page");
    assert_eq!(
        spoken.args["url"],
        "https://www.google.com/search?q=Ronaldo"
    );
    assert!(fast_web_intent("Abre uma página do bloco de notas").is_none());
    assert!(fast_web_intent("Abre uma página do Ronaldo e fecha o Google").is_none());
}
#[test]
fn finish_never_claims_done_after_a_failure() {
    assert!(
        matches!(        super::finish(            "Done.".to_string(),            true,            false,            Some("open failed".to_string())        ),        Turn::Error(text) if text == "open failed"    )
    );
    assert!(matches!(
        super::finish("Done.".to_string(), true, false, None),
        Turn::Error(_)
    ));
    assert!(matches!(
        super::finish(
            "Done.".to_string(),
            true,
            true,
            Some("a later step failed".to_string())
        ),
        Turn::Error(_)
    ));
    assert!(matches!(
        super::finish("Opened Notepad.".to_string(), true, true, None),
        Turn::Done { .. }
    ));
    assert!(matches!(
        super::finish("Done.".to_string(), false, false, None),
        Turn::Answer(_)
    ));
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
            let call = serde_json::json!({                "tool": "batch",                "actions": (0..count)                    .map(|_| serde_json::json!({"tool": "wait", "seconds": 5}))                    .collect::<Vec<_>>()            })            .to_string();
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
fn the_screen_block_refreshes_in_the_turns_while_the_system_prompt_stays_cached() {
    struct Quiet;
    impl super::Hooks for Quiet {}
    let context = Context {
        window: None,
        screen: "Window: Old\nControls:\n#1 btn \"Gone\"".to_string(),
        ..Context::default()
    };
    let mut seen: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut calls = 0usize;
    let mut hooks = Quiet;
    let mut chat = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
        if system == ROUTE_INTENT {
            return Ok("{\"mode\":\"act\"}".to_string());
        }
        calls += 1;
        seen.push((
            system.to_string(),
            turns
                .iter()
                .map(|(role, text)| ((*role).to_string(), (*text).to_string()))
                .collect(),
        ));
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
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[0].0, seen[1].0,
        "system prompt changed after an action"
    );
    assert!(!seen[0].0.contains("Gone"));
    assert_eq!(seen[0].1[0].1, "Open notepad and type hello");
    assert!(seen[0].1[1].1.contains("Gone"));
    let latest = &seen[1].1[seen[1].1.len() - 1].1;
    assert!(
        !latest.contains("Gone"),
        "stale screen stayed in the prompt"
    );
    assert!(latest.contains("Opened Notepad."));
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
    assert_eq!(route_calls, 0);
    assert!(matches!(turn, Turn::Written(text) if text == "Poema novo"));
}
#[test]
fn finish_waits_for_the_planned_steps_and_notifies_the_model_once() {
    struct Quiet;
    impl super::Hooks for Quiet {}
    let mut hooks = Quiet;
    let mut calls = 0;
    let mut seen: Vec<String> = Vec::new();
    let mut chat = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
        if system == ROUTE_INTENT {
            return Ok("{\"mode\":\"act\"}".to_string());
        }
        calls += 1;
        seen.extend(turns.iter().map(|(_, text)| text.to_string()));
        let reply = match calls {
            1 => r#"{"tool":"plan","args":{"steps":["Open Notepad","Type the note"]}}"#,
            2 => r#"{"tool":"finish","args":{"text":"Done."}}"#,
            3 => r#"{"tool":"click_control","args":{"name":"Open Notepad"}}"#,
            4 => r#"{"tool":"click_control","args":{"name":"Type the note"}}"#,
            _ => r#"{"tool":"finish","args":{"text":"All done."}}"#,
        };
        emit(reply);
        Ok(reply.to_string())
    };
    let mut execute =
        |call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
            if call.tool == Tool::Plan {
                let steps = call
                    .args
                    .get("steps")
                    .and_then(|value| value.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                super::Outcome::Plan(steps)
            } else {
                super::Outcome::Reply("Pressed.".to_string())
            }
        };
    let turn = super::write_run(
        "open notepad and type the note",
        &Context::default(),
        &|| true,
        &mut hooks,
        &mut chat,
        &mut execute,
    )
    .unwrap();
    assert_eq!(calls, 5);
    assert!(
        seen.iter().any(|text| text.contains("pending steps")),
        "seen: {seen:?}"
    );
    assert!(matches!(turn, Turn::Done { .. }));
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
fn a_clear_writing_request_skips_the_router_call() {
    assert_eq!(
        fast_write("escreve um poema sobre o mar"),
        Some(Mode::Write)
    );
    assert_eq!(fast_write("traduz para ingles: bom dia"), Some(Mode::Write));
    assert_eq!(fast_write("write a short story"), Some(Mode::Write));
    assert_eq!(fast_write("corrige o texto"), Some(Mode::Write));
    assert_eq!(fast_write("escreve no campo de email"), None);
    assert_eq!(fast_write("escreve isto no ficheiro"), None);
    assert_eq!(fast_write("abre o bloco de notas"), None);
    assert_eq!(fast_write("resume a tarefa"), None);
    assert_eq!(fast_write("escreve"), None);
}
#[test]
fn route_intent_uses_an_act_fallback_when_the_router_replies_with_nonsense() {
    let mut calls = 0usize;
    let mut chat = |system: &str, _turns: &[(&str, &str)], _emit: &mut dyn FnMut(&str)| {
        assert_eq!(system, ROUTE_INTENT);
        calls += 1;
        Ok("hmm".to_string())
    };
    let mode = route_intent("limpa-me o bloco de notas", &Context::default(), &mut chat).unwrap();
    assert_eq!(mode, Mode::Act);
    assert_eq!(calls, 2);
}
#[test]
fn limits_keep_the_negated_clauses_of_the_request() {
    let kept = super::limits(
        "Abre o email e responde ao João. Não envies nada. Sem anexos. Nunca apagues o rascunho.",
    );
    assert_eq!(
        kept,
        vec![
            "Não envies nada".to_string(),
            "Sem anexos".to_string(),
            "Nunca apagues o rascunho".to_string(),
        ]
    );
    let english = super::limits("Reply to the thread but do not send it. Keep it short.");
    assert_eq!(
        english,
        vec!["Reply to the thread but do not send it".to_string()]
    );
    assert!(super::limits("Abre o bloco de notas e escreve olá").is_empty());
}
#[test]
fn streamed_calls_close_one_by_one() {
    use super::StreamCalls;
    let mut stream = StreamCalls::new();
    assert!(stream.push(r#"{"tool":"read_screen","#).is_empty());
    let first = stream.push(r#""args":{}}"#);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].tool, Tool::ReadScreen);
    let second = stream.push(r#",{"tool":"wait","args":{"seconds":1}}"#);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].tool, Tool::Wait);
    assert!(!stream.failed());
    let mut array = StreamCalls::new();
    assert!(array
        .push(r#"[{"tool":"read_screen","args":{"name":"}"}"#)
        .is_empty());
    let calls = array.push(r#"},{"tool":"wait","args":{"seconds":1}}]"#);
    assert_eq!(calls.len(), 2);
    assert!(!array.failed());
    let mut bad = StreamCalls::new();
    assert!(bad.push("not json").is_empty());
    assert!(bad.failed());
    assert!(!bad.is_tool_like());
}
#[test]
fn array_calls_run_while_the_reply_is_still_streaming() {
    struct Quiet;
    impl super::Hooks for Quiet {}
    let executed = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let seen = executed.clone();
    let mut steps = 0;
    let mut chat = |system: &str, _turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
        if system == ROUTE_INTENT {
            return Ok("{\"mode\":\"act\"}".to_string());
        }
        steps += 1;
        if steps == 1 {
            emit(r#"{"tool":"read_screen","args":{}},"#);
            emit(r#"{"tool":"wait","args":{"seconds":1}}"#);
            assert_eq!(seen.get(), 2);
            Ok(
                r#"{"tool":"read_screen","args":{}},{"tool":"wait","args":{"seconds":1}}"#
                    .to_string(),
            )
        } else {
            emit("Finished reading.");
            Ok("Finished reading.".to_string())
        }
    };
    let count = executed.clone();
    let mut execute =
        |_call: &super::Call, _state: &mut super::RunState, _keep: &dyn Fn() -> bool| {
            count.set(count.get() + 1);
            super::Outcome::Reply("Read the window.".to_string())
        };
    let mut hooks = Quiet;
    let _ = super::write_run(
        "read the screen and wait",
        &Context::default(),
        &|| true,
        &mut hooks,
        &mut chat,
        &mut execute,
    )
    .unwrap();
    assert_eq!(executed.get(), 2);
    assert_eq!(steps, 2);
}

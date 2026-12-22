use super::*;

fn control(name: &str, kind: &str) -> Control {
    Control {
        name: name.to_string(),
        kind: kind.to_string(),
        enabled: true,
        offscreen: false,
        focused: false,
        value: String::new(),
    }
}

#[test]
fn actionability_guard_names_disabled_and_offscreen_controls() {
    let mut disabled = control("Save", "button");
    disabled.enabled = false;
    assert_eq!(
        guard_control(&disabled).unwrap_err(),
        "Button \"Save\" is currently disabled."
    );
    let mut hidden = control("Save", "button");
    hidden.offscreen = true;
    assert!(guard_control(&hidden)
        .unwrap_err()
        .contains("is not visible on screen"));
    assert!(guard_control(&control("Save", "button")).is_ok());
}

#[test]
fn outbound_and_destructive_controls_are_refused_in_many_languages() {
    for name in [
        "Send",
        "Send message",
        "Enviar",
        "Enviar mensagem",
        "Supprimer",
        "Löschen",
        "Удалить",
        "Gönder",
        "Sil",
        "حذف",
        "删除",
        "送信",
        "삭제",
        "Eliminar",
        "Pagar",
        "Comprar",
        "Fechar",
        "Confirmar",
        "Cancelar",
        "Publicar",
        "Partilhar",
        "Bezahlen",
        "Kaufen",
        "Schließen",
        "Bestätigen",
        "Annuler",
        "Publier",
        "Partager",
        "Invia",
        "Elimina",
        "Chiudi",
        "Conferma",
        "Annulla",
        "Verzenden",
        "Verwijderen",
        "Sluiten",
        "Bevestigen",
        "Wyślij",
        "Usuń",
        "Zamknij",
        "Potwierdź",
        "Отправить",
        "Закрыть",
        "Подтвердить",
        "Надіслати",
        "Закрити",
        "Zapłać",
        "Trimite",
        "Șterge",
        "Închide",
        "Küldés",
        "Törlés",
        "Bezár",
        "Kirim",
        "Hapus",
        "Tutup",
        "Konfirmasi",
        "إرسال",
        "إغلاق",
        "تأكيد",
        "भेजें",
        "हटाएं",
        "बंद",
        "发送",
        "删除",
        "关闭",
        "确认",
        "送信",
        "削除",
        "閉じる",
        "確認",
        "보내기",
        "삭제",
        "닫기",
        "확인",
        "OK",
        "Yes",
        "Continue",
        "Done",
        "Save",
        "Save changes",
        "Sim",
        "Oui",
        "Ja",
        "Да",
        "Evet",
        "Ya",
        "نعم",
        "हाँ",
        "是",
        "はい",
        "예",
        "Guardar",
        "Enregistrer",
        "Speichern",
        "Salva",
        "Opslaan",
        "Zapisz",
        "Сохранить",
        "Kaydet",
        "Salvează",
        "Mentés",
        "Simpan",
        "保存",
        "저장",
    ] {
        assert!(is_destructive(name), "{name} should be refused");
    }
}

#[test]
fn ordinary_controls_are_allowed() {
    for name in [
        "Reply",
        "Responder",
        "Next",
        "Seguinte",
        "Search",
        "Pesquisar",
        "Bold",
        "Italic",
        "Undo",
        "Desfazer",
        "Inbox",
        "Caixa de entrada",
        "Font",
        "Insert",
        "New message",
        "Nova mensagem",
        "Attach",
        "Anexar",
        "Zoom",
        "Print",
        "Ver",
    ] {
        assert!(!is_destructive(name), "{name} should be allowed");
    }
}

#[test]
fn a_control_is_found_by_its_exact_name_ignoring_case_and_spaces() {
    let controls = vec![control("Send", "button"), control("Reply", "button")];
    assert_eq!(pick(&controls, "  reply ").unwrap().name, "Reply");
    assert_eq!(pick(&controls, "REPLY").unwrap().name, "Reply");
}

#[test]
fn a_missing_or_ambiguous_control_is_refused_with_the_visible_names() {
    let controls = vec![control("Reply", "button"), control("Reply", "link")];
    let ambiguous = pick(&controls, "Reply").unwrap_err();
    assert!(ambiguous.contains("More than one"));
    assert!(ambiguous.contains("#1 btn"), "{ambiguous}");
    assert!(ambiguous.contains("#2 lnk"), "{ambiguous}");
    assert!(ambiguous.contains("Use the id"), "{ambiguous}");
    let missing = pick(&controls, "Archive").unwrap_err();
    assert!(missing.contains("No control named"));
    assert!(missing.contains("Reply"));
}

#[test]
fn ids_pick_the_exact_control_and_a_single_interactive_one_wins_by_name() {
    let controls = vec![
        control("Oval", "button"),
        control("Oval", "text"),
        control("Line", "button"),
        control("Line", "menu item"),
    ];
    let first = pick(&controls, "#1").unwrap();
    assert_eq!(
        (first.name.as_str(), first.kind.as_str()),
        ("Oval", "button")
    );
    let second = pick(&controls, "#2").unwrap();
    assert_eq!(
        (second.name.as_str(), second.kind.as_str()),
        ("Oval", "text")
    );
    let named = pick(&controls, "Oval").unwrap();
    assert_eq!(named.kind, "button");
    let ambiguous = pick(&controls, "Line").unwrap_err();
    assert!(ambiguous.contains("#3 btn"), "{ambiguous}");
    assert!(ambiguous.contains("#4 mi"), "{ambiguous}");
}

#[test]
fn a_disabled_or_hidden_control_is_not_pressed() {
    let mut disabled = control("Reply", "button");
    disabled.enabled = false;
    let mut hidden = control("Reply", "button");
    hidden.offscreen = true;
    let controls = vec![disabled, hidden];
    assert!(pick(&controls, "Reply").is_err());
}

#[test]
fn the_screen_text_names_the_window_the_focus_and_the_controls() {
    let mut focused = control("Subject", "field");
    focused.focused = true;
    focused.value = "Re: report".to_string();
    let mut hidden = control("Hidden", "button");
    hidden.offscreen = true;
    let screen = Screen {
        title: "Write a message".to_string(),
        controls: vec![focused, control("Send", "button"), hidden],
        scroll: None,
        text: String::new(),
    };
    let text = describe(&screen);
    assert!(text.contains("Window: Write a message"));
    assert!(text.contains("Focused: field \"Subject\" value \"Re: report\""));
    assert!(
        text.contains("#1 inp \"Subject\" val=\"Re: report\" (focused)"),
        "{text}"
    );
    assert!(text.contains("#2 btn \"Send\""), "{text}");
    assert!(!text.contains("Hidden"));
}

#[test]
fn dense_ids_skip_hidden_and_duplicate_controls_and_resolve_by_number() {
    let mut hidden = control("Hidden", "button");
    hidden.offscreen = true;
    let mut disabled = control("Disabled", "button");
    disabled.enabled = false;
    let controls = vec![
        hidden,
        control("Reply", "button"),
        control(" Reply ", "button"),
        disabled,
        control("Archive", "link"),
    ];
    let screen = Screen {
        title: "Mail".to_string(),
        controls,
        scroll: None,
        text: String::new(),
    };
    let text = describe(&screen);
    assert!(text.contains("#1 btn \"Reply\""), "{text}");
    assert!(text.contains("#2 lnk \"Archive\""), "{text}");
    assert!(!text.contains("#3"), "{text}");
    assert_eq!(pick(&screen.controls, "#2").unwrap().name, "Archive");
    assert_eq!(pick(&screen.controls, " #1 ").unwrap().name, "Reply");
    assert!(pick(&screen.controls, "#9").unwrap_err().contains("id #9"));
    assert!(parse_id("#0").is_none());
    assert!(parse_id("1").is_none());
}

#[test]
fn wheel_scroll_matches_the_direction_and_size() {
    assert_eq!(wheel_delta(Way::Up, false), (false, 120));
    assert_eq!(wheel_delta(Way::Down, true), (false, -480));
    assert_eq!(wheel_delta(Way::Left, false), (true, -120));
    assert_eq!(wheel_delta(Way::Right, true), (true, 480));
}

#[test]
fn the_screen_text_includes_the_document_text() {
    let screen = Screen {
        title: "Notes".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: "First line
Second line"
            .to_string(),
    };
    let text = describe(&screen);
    assert!(text.contains(
        "Text:
First line
Second line"
    ));
}

#[test]
fn the_brief_screen_keeps_text_tabs_and_controls_inside_the_turn_budget() {
    let mut focused = control("Editor de texto", "document");
    focused.focused = true;
    focused.value = "hello".to_string();
    let mut field = control("Barra de pesquisa e endereço", "field");
    field.value = "example.com".to_string();
    let mut controls = vec![
        control("Minimizar", "button"),
        control("Restaurar", "button"),
        focused,
        field,
        control("Nova guia", "tab"),
    ];
    for index in 0..40 {
        controls.push(control(
            &format!("A very long bookmark name with many words number {index}"),
            "button",
        ));
    }
    controls.push(control("ChatGPT", "link"));
    let mut long = "word ".repeat(200);
    long.push_str("final line");
    let screen = Screen {
        title: "Google Chrome".to_string(),
        controls,
        scroll: None,
        text: long,
    };
    let text = brief(&screen);
    assert!(text.starts_with("Window: Google Chrome"), "{text}");
    assert!(
        text.contains("inp \"Barra de pesquisa e endereço\""),
        "{text}"
    );
    assert!(text.contains("Tabs: "), "{text}");
    assert!(text.contains("\"Nova guia\""), "{text}");
    assert!(text.contains("lnk \"ChatGPT\""), "{text}");
    assert!(text.contains("final line"), "{text}");
    assert!(!text.contains("Minimizar"), "{text}");
    assert!(!text.contains("Restaurar"), "{text}");
    assert!(text.chars().count() <= 2300, "{}", text.chars().count());
}

#[test]
fn browser_page_documents_are_not_text_fields() {
    let mut page = control("ChatGPT", "document");
    page.value = "https://chatgpt.com/".to_string();
    assert!(page_document(&page, "ChatGPT - Google Chrome", true));
    let composer = control("Pergunte ao ChatGPT", "document");
    assert!(!page_document(&composer, "ChatGPT - Google Chrome", true));
    let editor = control("Editor de texto", "document");
    assert!(!page_document(&editor, "notes.txt - Bloco de notas", false));
}

#[test]
fn clearing_typing_and_navigation_are_told_apart() {
    assert!(delete_requested("apaga isso tudo"));
    assert!(!write_requested("apaga isso tudo"));
    assert!(write_requested("apaga e escreve olá"));
    assert!(navigate_requested("pesquisa chatgpt"));
    assert!(!navigate_requested("escreve uma carta"));
    let mut bar = control("Barra de pesquisa e endereço", "field");
    assert!(is_navigation_field(&bar));
    bar.name = "Mensagem".to_string();
    bar.value = "Olá".to_string();
    assert!(!is_navigation_field(&bar));
    bar.value = "example.com".to_string();
    assert!(is_navigation_field(&bar));
}

#[test]
fn a_screen_without_a_title_or_controls_still_reads() {
    let text = describe(&Screen {
        title: String::new(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    });
    assert_eq!(text, "Window: untitled");
}

#[test]
fn a_scrolled_window_says_how_far_down_it_is() {
    let screen = Screen {
        title: "Inbox".to_string(),
        controls: Vec::new(),
        scroll: Some(Scroll {
            horizontal: 0.0,
            vertical: 42.4,
        }),
        text: String::new(),
    };
    assert!(describe(&screen).contains("Scroll: 42% down"));
    let top = Screen {
        title: "Inbox".to_string(),
        controls: Vec::new(),
        scroll: Some(Scroll {
            horizontal: 0.0,
            vertical: 0.0,
        }),
        text: String::new(),
    };
    assert!(!describe(&top).contains("Scroll:"));
}

#[test]
fn negated_requests_do_not_count_as_clicks_or_drags() {
    assert!(click_requested("clica no botão Save"));
    assert!(!click_requested("nao cliques no botão Save"));
    assert!(drag_requested("arrasta isto para baixo"));
    assert!(drag_requested("desenha um círculo no Paint"));
    assert!(drag_requested("draw a line on the canvas"));
    assert!(drag_requested("seleciona esta área"));
    assert!(!drag_requested("nao arrastes isto"));
    assert!(!drag_requested("nao desenhes nada"));
    assert!(!drag_requested("desliza a página"));
    assert!(clear_requested("Apaga-me todas as frases."));
    assert!(clear_requested("esvazia o campo"));
    assert!(clear_requested("clear the document"));
    assert!(!clear_requested("não apagues nada"));
    assert!(!clear_requested("escreve uma frase"));
    assert!(!window_open(0));
}

#[test]
fn the_action_switch_reads_off_values() {
    for value in ["off", "OFF", "0", "false", "no", " off "] {
        assert!(!parse_allowed(value), "{value} should turn actions off");
    }
    for value in ["on", "1", "true", "yes", ""] {
        assert!(parse_allowed(value), "{value} should keep actions on");
    }
}

#[test]
fn a_missing_window_is_refused_before_any_screen_call() {
    assert!(read(0).unwrap_err().contains("no window"));
    assert!(click(0, "Reply").unwrap_err().contains("not in front"));
    assert!(type_text(0, "hello").unwrap_err().contains("not in front"));
}

#[test]
fn a_destructive_control_is_refused_before_the_window_is_checked() {
    assert!(click(0, "Send").unwrap_err().contains("will not press"));
}

#[test]
fn typing_accepts_lines_and_refuses_empty_text_or_too_many_lines() {
    assert!(type_text(0, "  ").unwrap_err().contains("needs the text"));
    assert!(type_text(0, "one\ntwo")
        .unwrap_err()
        .contains("not in front"));
    assert!(type_text(0, &"line\n".repeat(MAX_LINES + 1))
        .unwrap_err()
        .contains("up to 20 lines"));
}

#[test]
fn a_readback_confirmation_names_the_text_that_landed() {
    assert!(typed(Some("Hello")).contains("\"Hello\""));
    assert!(typed(Some("")).contains("could not read"));
    assert!(typed(None).contains("could not read"));
}

#[test]
fn keys_and_combinations_are_read_in_generic_form() {
    for (asked, label) in [
        ("tab", "Tab"),
        (" Tab ", "Tab"),
        ("shift+tab", "Shift+Tab"),
        ("Shift + Tab", "Shift+Tab"),
        ("arrowup", "Up"),
        ("ArrowDown", "Down"),
        ("page up", "Page Up"),
        ("pagedown", "Page Down"),
        ("home", "Home"),
        ("end", "End"),
        ("backspace", "Backspace"),
        ("enter", "Enter"),
        ("return", "Enter"),
        ("delete", "Delete"),
        ("space", "Space"),
        ("ctrl+a", "Ctrl+A"),
        ("Control + Shift + Esc", "Ctrl+Shift+Escape"),
        ("alt+f4", "Alt+F4"),
        ("win+r", "Win+R"),
        ("ctrl+shift+tab", "Ctrl+Shift+Tab"),
        ("f5", "F5"),
        ("ctrl+0", "Ctrl+0"),
        ("ctrl+v", "Ctrl+V"),
    ] {
        assert_eq!(key_of(asked).unwrap().label, label, "{asked}");
    }
    for refused in ["", "ctrl+", "ctrl+banana", "hyper+a", "ctrl+ctrl+a"] {
        assert!(key_of(refused).is_err(), "{refused} should be refused");
    }
}

#[test]
fn a_key_refusal_explains_the_accepted_keys() {
    let reason = key_of("banana").unwrap_err();
    assert!(reason.contains("does not press"));
    assert!(reason.contains("Ctrl"));
    assert!(reason.contains("letters"));
}

#[test]
fn a_scroll_direction_is_read_in_four_ways() {
    assert_eq!(way_of("up").unwrap(), Way::Up);
    assert_eq!(way_of(" DOWN ").unwrap(), Way::Down);
    assert_eq!(way_of("left").unwrap(), Way::Left);
    assert_eq!(way_of("right").unwrap(), Way::Right);
    assert!(way_of("sideways").unwrap_err().contains("up, down"));
}

#[test]
fn a_scroll_and_a_key_need_the_window_in_front() {
    assert!(press_key(0, "tab").unwrap_err().contains("not in front"));
    assert!(scroll(0, "down", 3).unwrap_err().contains("not in front"));
    for key in [
        crate::reflex::Key::Left,
        crate::reflex::Key::Right,
        crate::reflex::Key::Up,
        crate::reflex::Key::Down,
        crate::reflex::Key::PageUp,
        crate::reflex::Key::PageDown,
        crate::reflex::Key::Backspace,
        crate::reflex::Key::Delete,
        crate::reflex::Key::Enter,
        crate::reflex::Key::Escape,
    ] {
        assert!(reflex_key(0, key).unwrap_err().contains("not in front"));
    }
}

#[test]
fn scroll_stops_before_touching_the_window_when_the_task_pauses() {
    assert!(scroll_cooperative(0, "down", 3, &|| false)
        .unwrap_err()
        .contains("Stopped scrolling"));
}

#[test]
fn a_confirmation_waits_for_the_person_and_is_pressed_once() {
    assert!(confirm().unwrap_err().contains("nothing waiting"));
    assert_eq!(decline(), "Nothing was pressed.");
    assert!(ask(0, "Send").unwrap_err().contains("not in front"));
    assert!(ask(0, "  ").unwrap_err().contains("needs the name"));
    assert!(ask_point(0, 10, 10, false, 1)
        .unwrap_err()
        .contains("not in front"));
    assert!(ask_point(0, 10, 10, false, 3)
        .unwrap_err()
        .contains("count"));
    assert!(ask_drag(0, 10, 10, 40, 40)
        .unwrap_err()
        .contains("not in front"));
}

#[test]
fn a_long_control_name_is_refused() {
    assert!(click(0, &"a".repeat(MAX_NAME + 1))
        .unwrap_err()
        .contains("longer"));
}

#[cfg(windows)]
#[test]
#[ignore = "reads the live desktop"]
fn the_desktop_can_be_read() {
    #[link(name = "user32")]
    extern "system" {
        fn GetDesktopWindow() -> *mut core::ffi::c_void;
    }
    let window = unsafe { GetDesktopWindow() } as usize;
    let screen = read(window).unwrap();
    assert!(!screen.controls.is_empty());
    println!("{} controls\n{}", screen.controls.len(), describe(&screen));
}

#[test]
fn semantic_titles_name_the_browser_page_and_site() {
    let mut screen = Screen {
        title: "Example Domain - Google Chrome".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert_eq!(
        semantic_from(&screen),
        "Web page in Chrome · tab \"Example Domain\""
    );
    screen.controls.push(Control {
        name: "Address and search bar".to_string(),
        kind: "edit".to_string(),
        enabled: true,
        offscreen: false,
        focused: true,
        value: "https://www.example.com/path?q=1".to_string(),
    });
    assert_eq!(
        semantic_from(&screen),
        "Web page in Chrome · tab \"Example Domain\" · site example.com"
    );
}

#[test]
fn semantic_titles_name_editor_files_and_folders() {
    let editor = Screen {
        title: "report.txt - notes - Visual Studio Code".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert_eq!(semantic_from(&editor), "Document \"report.txt\" in VS Code");
    let word = Screen {
        title: "Letter.docx - Word".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert_eq!(semantic_from(&word), "Document \"Letter.docx\" in Word");
    let explorer = Screen {
        title: "Downloads - File Explorer".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert_eq!(
        semantic_from(&explorer),
        "Folder \"Downloads\" in File Explorer"
    );
    let unknown = Screen {
        title: "Calculator".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert!(semantic_from(&unknown).is_empty());
}

#[test]
fn semantic_context_uses_the_process_and_ignores_english_title_suffixes() {
    let page = Screen {
        title: "Inbox - Gmail - Google Chrome".to_string(),
        controls: vec![Control {
            value: "https://mail.google.com/mail/u/0".to_string(),
            ..control("Address and search bar", "edit")
        }],
        scroll: None,
        text: String::new(),
    };
    assert_eq!(
        semantic_from_process(&page, "chrome.exe"),
        "Web page in Chrome · tab \"Inbox - Gmail\" · site mail.google.com"
    );
    let localized = Screen {
        title: "relatório.docx - Microsoft Word".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert_eq!(
        semantic_from_process(&localized, "WINWORD.EXE"),
        "Document \"relatório.docx\" in Word"
    );
    let code = Screen {
        title: "main.rs - projeto - Visual Studio Code".to_string(),
        controls: Vec::new(),
        scroll: None,
        text: String::new(),
    };
    assert_eq!(
        semantic_from_process(&code, "Code.exe"),
        "Document \"main.rs\" in VS Code"
    );
}

#[test]
fn a_large_window_with_few_controls_is_sparse() {
    let bounds = Rect {
        x: 0,
        y: 0,
        width: 1280,
        height: 800,
    };
    let mut screen = Screen {
        title: "App".to_string(),
        controls: vec![control("Panel", "document"), control("Text", "text")],
        scroll: None,
        text: String::new(),
    };
    assert!(sparse_screen(&screen, bounds));
    screen.controls.push(control("Save", "button"));
    screen.controls.push(control("Cancel", "button"));
    assert!(sparse_screen(&screen, bounds));
    screen.controls.push(control("Help", "button"));
    assert!(!sparse_screen(&screen, bounds));
    let small = Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 240,
    };
    screen.controls.clear();
    assert!(!sparse_screen(&screen, small));
}

#[test]
fn background_words_switch_to_the_silent_pattern_mode() {
    assert!(background_request("abre em segundo plano"));
    assert!(background_request("click it silently"));
    assert!(background_request("without moving the pointer"));
    assert!(!background_request("abre o menu"));
}

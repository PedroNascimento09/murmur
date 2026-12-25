// SPDX-License-Identifier: AGPL-3.0-only
use super::http::event_content;
use super::{
    active_provider, anthropic_endpoint, budget_for, capabilities_for, check, cli_label,
    codex_args, endpoint, gemini_endpoint, json_envelope, parse_command, preset_args,
    run_anthropic, run_cli, run_gemini, Budget, Config, PROVIDERS,
};
use super::{check_cmd_text, retry_pause, transient_error};
use std::io::Write;
use std::time::{Duration, Instant};

#[test]
fn batch_commands_refuse_shell_metacharacters() {
    assert!(check_cmd_text("C:/Users/Ana/AppData/Local/Programs/Murmur/agent.exe").is_ok());
    assert!(check_cmd_text("--model gpt-5").is_ok());
    for bad in [
        "a&calc", "a|b", "a>b", "a%PATH%", "a^b", "a!b", "a\"b", "a\nb",
    ] {
        assert!(check_cmd_text(bad).is_err(), "{bad}");
    }
}

#[test]
fn transient_errors_retry_with_short_jitter() {
    assert!(transient_error("the writer server answered 429: slow down"));
    assert!(transient_error("the writer server answered 503: busy"));
    assert!(transient_error(
        "the writer server could not be reached: timed out"
    ));
    assert!(!transient_error(
        "the writer server answered 401: wrong key"
    ));
    let nonce = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..20 {
        let delay = retry_pause(&nonce).as_millis();
        assert!((300..=600).contains(&delay), "{delay}");
    }
}

#[test]
fn the_default_provider_is_local_and_budget_stays_conservative() {
    let config = Config::default();
    assert!(check(&config).is_ok());
    assert_eq!(super::normalize(&config.writer_provider), "local");
    let budget = budget_for(4096);
    assert_eq!(budget.context_window, 4096);
    assert_eq!(budget.memory_chars, 1000);
    assert_eq!(budget.keep_turns, 4);
    assert!(budget.prompt_chars <= 5200);
    assert_eq!(budget.max_tokens, 1536);
}

#[test]
fn larger_windows_grow_memory_history_and_results() {
    let small = budget_for(4096);
    let medium = budget_for(8192);
    let large = budget_for(32768);
    let huge = budget_for(131072);
    for budget in [medium, large, huge] {
        assert!(budget.memory_chars > small.memory_chars);
        assert!(budget.prompt_chars > small.prompt_chars);
        assert!(budget.turn_budget > small.turn_budget);
        assert!(budget.keep_turns > small.keep_turns);
        assert!(budget.result_limit > small.result_limit);
    }
    assert!(large.memory_chars >= 4000);
    assert!(huge.memory_chars >= 8000);
    assert_eq!(huge.context_window, 131072);
}

#[test]
fn provider_settings_are_validated() {
    for provider in PROVIDERS {
        let mut config = Config {
            writer_provider: provider.to_string(),
            ..Config::default()
        };
        if provider == "cli" {
            config.writer_command = "claude".to_string();
        } else if provider != "local" {
            config.writer_model = "gpt-4o-mini".to_string();
            if provider == "custom" {
                config.writer_base_url = "https://example.com/v1".to_string();
            }
        }
        assert!(check(&config).is_ok(), "{provider} should be accepted");
    }
    assert!(check(&Config {
        writer_provider: "unknown".to_string(),
        ..Config::default()
    })
    .is_err());
    assert!(check(&Config {
        writer_provider: "custom".to_string(),
        writer_model: "model".to_string(),
        ..Config::default()
    })
    .is_err());
    assert!(check(&Config {
        writer_provider: "openai".to_string(),
        ..Config::default()
    })
    .is_err());
    assert!(check(&Config {
        writer_provider: "openai".to_string(),
        writer_model: "gpt-4o-mini".to_string(),
        writer_context_window: 512,
        ..Config::default()
    })
    .is_err());
    assert!(check(&Config {
        writer_provider: "cli".to_string(),
        writer_command: String::new(),
        ..Config::default()
    })
    .is_err());
    assert!(check(&Config {
        writer_vision: "sometimes".to_string(),
        ..Config::default()
    })
    .is_err());
}

#[test]
fn vision_routing_is_on_for_every_provider_until_turned_off() {
    let mut config = Config {
        writer_provider: "openai".to_string(),
        writer_model: "gpt-3.5-turbo".to_string(),
        ..Config::default()
    };
    assert!(super::vision_for(&config));
    config.writer_provider = "anthropic".to_string();
    config.writer_model = "claude-sonnet-4-5".to_string();
    assert!(super::vision_for(&config));
    config.writer_provider = "custom".to_string();
    config.writer_model = "my-local-model".to_string();
    assert!(super::vision_for(&config));
    let cli = Config {
        writer_provider: "cli".to_string(),
        writer_command: "my-tool --flag".to_string(),
        ..Config::default()
    };
    assert!(super::vision_for(&cli));
    config.writer_vision = "on".to_string();
    assert!(super::vision_for(&config));
    config.writer_vision = "off".to_string();
    assert!(!super::vision_for(&config));
}

#[test]
fn openai_vision_requests_carry_the_image_and_read_the_reply() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut head_end = 0usize;
        let mut content_length = 0usize;
        loop {
            let count = std::io::Read::read(&mut stream, &mut chunk).unwrap_or(0);
            if count == 0 {
                break;
            }
            request.extend_from_slice(&chunk[..count]);
            if head_end == 0 {
                if let Some(index) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    head_end = index + 4;
                    let head = String::from_utf8_lossy(&request[..index]).to_ascii_lowercase();
                    content_length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                }
            }
            if head_end > 0 && request.len() >= head_end + content_length {
                break;
            }
        }
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Red.\"}}]}\n\ndata: [DONE]\n\n";
        let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        String::from_utf8_lossy(&request).into_owned()
    });
    let image = "data:image/jpeg;base64,AAAA";
    let output = super::run_openai_request(
        &format!("http://127.0.0.1:{port}/v1/chat/completions"),
        "test-model",
        "",
        128,
        "system",
        &[("user", "what colour is it?")],
        &|| true,
        &mut |_| {},
        Some(image),
    )
    .unwrap();
    let request = server.join().unwrap();
    assert_eq!(output, "Red.");
    assert!(request.contains("\"type\":\"image_url\""), "{request}");
    assert!(request.contains(image), "{request}");
}

#[test]
fn endpoints_work_for_openai_ollama_and_openrouter() {
    assert_eq!(
        endpoint("https://api.openai.com/v1"),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        endpoint("http://127.0.0.1:11434/v1/"),
        "http://127.0.0.1:11434/v1/chat/completions"
    );
    assert_eq!(
        endpoint("https://openrouter.ai/api/v1"),
        "https://openrouter.ai/api/v1/chat/completions"
    );
    assert_eq!(
        endpoint("https://example.com/custom/chat/completions"),
        "https://example.com/custom/chat/completions"
    );
    assert_eq!(
        endpoint("https://example.com"),
        "https://example.com/v1/chat/completions"
    );
}

#[test]
fn stream_and_plain_replies_share_one_parser() {
    let stream = r#"{"choices":[{"delta":{"content":"Olá"}}]}"#;
    assert_eq!(event_content(stream), Some("Olá".to_string()));
    let plain = r#"{"choices":[{"message":{"content":"Done."}}]}"#;
    assert_eq!(event_content(plain), Some("Done.".to_string()));
    let ollama = r#"{"message":{"content":"Local."}}"#;
    assert_eq!(event_content(ollama), Some("Local.".to_string()));
    assert_eq!(event_content(r#"{"choices":[]}"#), None);
}

#[test]
fn command_parsing_keeps_windows_paths_and_quotes() {
    assert_eq!(
        parse_command("claude -p --output-format text").unwrap(),
        (
            "claude".to_string(),
            vec![
                "-p".to_string(),
                "--output-format".to_string(),
                "text".to_string()
            ]
        )
    );
    assert_eq!(
        parse_command(r#""C:\Program Files\Tool\tool.exe" --json"#).unwrap(),
        (
            r#"C:\Program Files\Tool\tool.exe"#.to_string(),
            vec!["--json".to_string()]
        )
    );
    assert!(parse_command("   ").is_err());
    assert!(parse_command("claude \"open").is_err());
}

#[test]
fn preset_args_pass_the_chosen_cli_model() {
    assert_eq!(
        preset_args("opencode", "opencode/big-pickle"),
        vec!["run", "--model", "opencode/big-pickle"]
    );
    assert_eq!(
        preset_args("claude", ""),
        vec!["-p", "--output-format", "text"]
    );
    assert_eq!(
        codex_args(
            "gpt-5.2",
            &["shell_tool".to_string(), "browser_use".to_string()]
        )
        .unwrap(),
        vec![
            "exec",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only",
            "--ephemeral",
            "--ignore-user-config",
            "-c",
            "web_search=\"disabled\"",
            "--disable",
            "shell_tool",
            "--disable",
            "browser_use",
            "--model",
            "gpt-5.2",
            "-"
        ]
    );
    assert!(codex_args("gpt-5.2", &["browser_use".to_string()]).is_err());
    assert_eq!(
        preset_args("gemini", "gemini-2.5-pro"),
        vec!["--model", "gemini-2.5-pro"]
    );
    assert_eq!(cli_label("opencode"), "opencode");
    assert_eq!(cli_label("kilo"), "CLI agent");
}

#[test]
fn a_custom_cli_receives_json_and_returns_its_output() {
    let command = if cfg!(windows) { "cmd /C more" } else { "cat" };
    let mut emitted = String::new();
    let tokens = [("user", "hello")];
    let output = run_cli(command, "system prompt", &tokens, &|| true, &mut |text| {
        emitted.push_str(text)
    })
    .unwrap();
    assert!(output.contains("\"system\":\"system prompt\""));
    assert!(output.contains("\"role\":\"user\""));
    assert_eq!(emitted, output);
}

#[test]
fn a_stopped_cli_is_killed_right_away() {
    let command = if cfg!(windows) {
        "ping -n 30 127.0.0.1"
    } else {
        "sleep 30"
    };
    let started = Instant::now();
    let result = run_cli(
        command,
        "system",
        &[("user", "hello")],
        &|| started.elapsed() < Duration::from_millis(120),
        &mut |_| {},
    );
    let elapsed = started.elapsed();
    assert!(matches!(result, Err(ref error) if error.contains("stopped")));
    assert!(
        elapsed < Duration::from_millis(1500),
        "the CLI took {elapsed:?} to stop"
    );
}

fn one_shot(body: &'static str) -> (u16, std::thread::JoinHandle<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut head_end = 0usize;
        let mut content_length = 0usize;
        loop {
            let count = std::io::Read::read(&mut stream, &mut chunk).unwrap_or(0);
            if count == 0 {
                break;
            }
            request.extend_from_slice(&chunk[..count]);
            if head_end == 0 {
                if let Some(index) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    head_end = index + 4;
                    let head = String::from_utf8_lossy(&request[..index]).to_ascii_lowercase();
                    content_length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                }
            }
            if head_end > 0 && request.len() >= head_end + content_length {
                break;
            }
        }
        let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        String::from_utf8_lossy(&request).into_owned()
    });
    (port, server)
}

#[test]
fn anthropic_native_driver_streams_and_sends_image_blocks() {
    let body = "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Bon\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"jour\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    let (port, server) = one_shot(body);
    let mut emitted = String::new();
    let answer = run_anthropic(
        &format!("http://127.0.0.1:{port}/v1/messages"),
        "claude-sonnet-4",
        "secret-key",
        128,
        "system prompt",
        &[("user", "what is this?")],
        Some("data:image/jpeg;base64,QUJD"),
        &|| true,
        &mut |text| emitted.push_str(text),
    )
    .unwrap();
    let request = server.join().unwrap();
    assert_eq!(answer, "Bonjour");
    assert_eq!(emitted, "Bonjour");
    let head = request.to_ascii_lowercase();
    assert!(head.contains("x-api-key: secret-key"), "{head}");
    assert!(head.contains("anthropic-version: 2023-06-01"), "{head}");
    assert!(request.contains("\"type\":\"image\""), "{request}");
    assert!(
        request.contains("\"media_type\":\"image/jpeg\""),
        "{request}"
    );
    assert!(request.contains("\"data\":\"QUJD\""), "{request}");
    assert!(
        request.contains("\"system\":\"system prompt\""),
        "{request}"
    );
}

#[test]
fn gemini_native_driver_streams_and_sends_inline_data() {
    let body = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Ol\"}]}}]}\n\ndata: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"a\"}]}}]}\n\n";
    let (port, server) = one_shot(body);
    let mut emitted = String::new();
    let answer = run_gemini(
        &format!("http://127.0.0.1:{port}/v1beta"),
        "gemini-2.5-flash",
        "gem-key",
        128,
        "system prompt",
        &[("user", "what is this?")],
        Some("data:image/jpeg;base64,QUJD"),
        &|| true,
        &mut |text| emitted.push_str(text),
    )
    .unwrap();
    let request = server.join().unwrap();
    assert_eq!(answer, "Ola");
    assert_eq!(emitted, "Ola");
    let line = request.lines().next().unwrap_or("");
    assert!(
        line.contains("/v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse"),
        "{line}"
    );
    assert!(!line.contains("gem-key"), "{line}");
    let head = request.to_ascii_lowercase();
    assert!(head.contains("x-goog-api-key: gem-key"), "{head}");
    assert!(request.contains("\"inlineData\""), "{request}");
    assert!(request.contains("\"mimeType\":\"image/jpeg\""), "{request}");
    assert!(request.contains("\"data\":\"QUJD\""), "{request}");
    assert!(request.contains("\"systemInstruction\""), "{request}");
}

#[test]
fn native_endpoints_and_capabilities_follow_the_provider() {
    assert_eq!(
        anthropic_endpoint("https://api.anthropic.com"),
        "https://api.anthropic.com/v1/messages"
    );
    assert_eq!(
        anthropic_endpoint("https://proxy.example/v1/"),
        "https://proxy.example/v1/messages"
    );
    assert_eq!(
            gemini_endpoint("https://generativelanguage.googleapis.com/v1beta", "gemini-2.5-flash", true),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse"
        );
    assert_eq!(
        gemini_endpoint("https://proxy.example", "models/gemini-2.5-pro", false),
        "https://proxy.example/v1beta/models/gemini-2.5-pro:generateContent"
    );
    assert_eq!(super::default_base("lmstudio"), "http://127.0.0.1:1234/v1");
    assert_eq!(super::default_base("localai"), "http://127.0.0.1:8080/v1");
    assert_eq!(
        super::default_base("groq"),
        "https://api.groq.com/openai/v1"
    );

    let gemini = Config {
        writer_provider: "gemini".to_string(),
        writer_model: "gemini-2.5-flash".to_string(),
        writer_context_window: 32768,
        ..Config::default()
    };
    let caps = capabilities_for(&gemini);
    assert!(caps.supports_vision);
    assert!(caps.supports_streaming);
    assert!(caps.supports_native_tools);
    assert_eq!(caps.context_window, 32768);
    assert_eq!(caps.max_output_tokens, budget_for(32768).max_tokens);

    let text_only = Config {
        writer_provider: "custom".to_string(),
        writer_model: "gpt-3.5-turbo".to_string(),
        writer_base_url: "http://127.0.0.1:1234/v1".to_string(),
        writer_vision: "off".to_string(),
        ..Config::default()
    };
    let small = capabilities_for(&text_only);
    assert!(!small.supports_vision);
    assert_eq!(small.context_window, 8192);

    assert_eq!(active_provider(&gemini).unwrap().id(), "gemini");
    assert_eq!(active_provider(&Config::default()).unwrap().id(), "local");
    let cli = Config {
        writer_provider: "cli".to_string(),
        writer_command: "claude".to_string(),
        ..Config::default()
    };
    assert_eq!(active_provider(&cli).unwrap().id(), "cli");
    let envelope = json_envelope("system", &[("user", "hi")], None);
    assert!(envelope.contains("tool_protocol"));
    assert!(envelope.contains("\"system\":\"system\""));
}

#[test]
fn openai_streaming_reads_tokens_from_a_local_server() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut head_end = 0usize;
        let mut content_length = 0usize;
        loop {
            let count = std::io::Read::read(&mut stream, &mut chunk).unwrap_or(0);
            if count == 0 {
                break;
            }
            request.extend_from_slice(&chunk[..count]);
            if head_end == 0 {
                if let Some(index) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    head_end = index + 4;
                    let head = String::from_utf8_lossy(&request[..index]).to_ascii_lowercase();
                    content_length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                }
            }
            if head_end > 0 && request.len() >= head_end + content_length {
                break;
            }
        }
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\ndata: [DONE]\n\n";
        let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Write);
    });
    let mut emitted = String::new();
    let output = super::run_openai_messages(
        &format!("http://127.0.0.1:{port}/v1/chat/completions"),
        "test-model",
        "",
        128,
        "system",
        &[("user", "hi")],
        &|| true,
        &mut |text| emitted.push_str(text),
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(output, "Hello");
    assert_eq!(emitted, "Hello");
}

#[test]
fn budget_is_monotonic_in_window_size() {
    let values: Vec<Budget> = [4096, 8192, 32768, 131072]
        .into_iter()
        .map(budget_for)
        .collect();
    for pair in values.windows(2) {
        assert!(pair[1].prompt_chars >= pair[0].prompt_chars);
        assert!(pair[1].memory_chars >= pair[0].memory_chars);
        assert!(pair[1].turn_budget >= pair[0].turn_budget);
    }
}

#[test]
fn every_provider_has_a_label_base_kind_and_model_hints() {
    assert_eq!(PROVIDERS.len(), 18);
    for name in PROVIDERS {
        assert_ne!(super::label(name), "Murmur", "{name}");
        let base = super::default_base(name);
        if super::kind(name) == "api" {
            assert!(base.starts_with("https://"), "{name}: {base}");
            assert!(!super::suggestions(name).is_empty(), "{name}");
        }
        for model in super::suggestions(name) {
            assert!(super::check_model(model).is_ok(), "{name}: {model}");
        }
    }
    assert_eq!(super::kind("ollama"), "server");
    assert_eq!(super::kind("deepseek"), "api");
    assert_eq!(super::kind("cli"), "cli");
    assert_eq!(
        super::default_base("deepseek"),
        "https://api.deepseek.com/v1"
    );
    assert_eq!(super::default_base("mistral"), "https://api.mistral.ai/v1");
    assert_eq!(super::default_base("xai"), "https://api.x.ai/v1");
    assert_eq!(
        super::default_base("moonshot"),
        "https://api.moonshot.ai/v1"
    );
    assert_eq!(
        super::endpoint(super::default_base("fireworks")),
        "https://api.fireworks.ai/inference/v1/chat/completions"
    );
    let catalog = super::catalog();
    let rows = catalog.as_array().unwrap();
    assert_eq!(rows.len(), PROVIDERS.len());
    assert!(rows
        .iter()
        .any(|row| row["name"] == "deepseek" && row["label"] == "DeepSeek"));
}

#[test]
fn local_server_models_are_read_from_the_openai_list() {
    let body =
        r#"{"data":[{"id":"qwen3:8b"},{"id":"llama3.2:latest"},{"id":"qwen3:8b"},{"id":""}]}"#;
    assert_eq!(
        super::model_ids(body),
        vec!["llama3.2:latest".to_string(), "qwen3:8b".to_string()]
    );
    assert!(super::model_ids("not json").is_empty());
    assert!(super::model_ids("{}").is_empty());
    assert_eq!(
        super::server_base("http://127.0.0.1:11434/v1/"),
        "http://127.0.0.1:11434"
    );
    assert_eq!(
        super::server_base("http://127.0.0.1:1234"),
        "http://127.0.0.1:1234"
    );
}

#[test]
fn a_missing_cli_is_explained_in_plain_words() {
    let missing = Config {
        writer_provider: "cli".to_string(),
        writer_command: "surely-not-installed-tool-xyz".to_string(),
        ..Config::default()
    };
    let reason = super::cli_missing(&missing).expect("a missing tool is reported");
    assert!(
        reason.contains("was not found on this computer"),
        "{reason}"
    );
    let present = Config {
        writer_provider: "cli".to_string(),
        writer_command: if cfg!(windows) {
            "cmd".to_string()
        } else {
            "sh".to_string()
        },
        ..Config::default()
    };
    assert!(super::cli_missing(&present).is_none());
}

#[test]
fn ollama_tag_lists_are_read_when_the_openai_list_is_empty() {
    let body = r#"{"models":[{"name":"qwen3:8b"},{"name":"llama3.2:latest"},{"name":"qwen3:8b"},{"name":""}]}"#;
    assert_eq!(
        super::tag_ids(body),
        vec!["llama3.2:latest".to_string(), "qwen3:8b".to_string()]
    );
    assert!(super::tag_ids("not json").is_empty());
    assert!(super::tag_ids("{}").is_empty());
}

#[test]
fn an_api_provider_without_a_key_is_not_ready() {
    let missing_key = Config {
        writer_provider: "openai".to_string(),
        writer_api_key: String::new(),
        writer_model: "gpt-4o-mini".to_string(),
        ..Config::default()
    };
    let reason = super::config_missing(&missing_key).expect("a missing key is reported");
    assert!(reason.contains("needs an API key"), "{reason}");
    let with_key = Config {
        writer_provider: "openai".to_string(),
        writer_api_key: "sk-test".to_string(),
        writer_model: "gpt-4o-mini".to_string(),
        ..Config::default()
    };
    assert!(super::config_missing(&with_key).is_none());
    let local_server = Config {
        writer_provider: "custom".to_string(),
        writer_api_key: String::new(),
        writer_base_url: "http://127.0.0.1:1234/v1".to_string(),
        writer_model: "local-model".to_string(),
        ..Config::default()
    };
    assert!(super::config_missing(&local_server).is_none());
}

#[test]
fn remote_providers_get_a_warm_url_and_local_does_not() {
    let mut config = Config::default();
    for (provider, prefix) in [
        ("openai", "https://api.openai.com/v1/chat/completions"),
        ("anthropic", "https://api.anthropic.com/v1/messages"),
        ("groq", "https://api.groq.com/openai/v1/chat/completions"),
        (
            "openrouter",
            "https://openrouter.ai/api/v1/chat/completions",
        ),
    ] {
        config.writer_provider = provider.to_string();
        assert_eq!(
            super::remote_warm_url(&config).as_deref(),
            Some(prefix),
            "provider {provider}"
        );
    }
    config.writer_provider = "gemini".to_string();
    assert!(super::remote_warm_url(&config)
        .is_some_and(|url| url.starts_with("https://generativelanguage.googleapis.com/")));
    for provider in ["local", "ollama", "lmstudio", "cli", "custom"] {
        config.writer_provider = provider.to_string();
        assert_eq!(super::remote_warm_url(&config), None, "provider {provider}");
    }
}

#[test]
fn warm_origin_strips_api_paths() {
    use super::http::origin;
    assert_eq!(
        origin("https://api.openai.com/v1/chat/completions"),
        "https://api.openai.com"
    );
    assert_eq!(
        origin("http://127.0.0.1:11434/v1/chat/completions"),
        "http://127.0.0.1:11434"
    );
    assert_eq!(origin("not a url"), "");
}

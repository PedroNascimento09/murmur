// SPDX-License-Identifier: AGPL-3.0-only

use super::{request_body, sse_token};

#[test]
fn a_token_is_read_from_a_streamed_line() {
    let line = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}";
    assert_eq!(sse_token(line), Some("hello".to_string()));
}

#[test]
fn done_and_garbage_lines_carry_no_token() {
    assert_eq!(sse_token("data: [DONE]"), None);
    assert_eq!(sse_token(": keep-alive"), None);
    assert_eq!(sse_token("data: not json"), None);
    assert_eq!(sse_token("data: {\"choices\":[{\"delta\":{}}]}"), None);
    assert_eq!(
        sse_token("data: {\"choices\":[{\"delta\":{\"content\":\"\"}}]}"),
        None
    );
}

#[test]
fn every_local_model_carries_a_plain_tag_and_ram_need() {
    for entry in &super::MODELS {
        assert!(!entry.tag.is_empty(), "{}", entry.id);
        assert!(entry.ram_gb >= 4, "{}", entry.id);
    }
    assert_eq!(
        super::model("qwen3-0.6b").map(|entry| entry.ram_gb),
        Some(4)
    );
    assert_eq!(
        super::model("gemma-writer").map(|entry| entry.tag),
        Some("Vision + High precision")
    );
}

#[test]
fn the_model_is_told_not_to_think_first() {
    let body: serde_json::Value =
        serde_json::from_str(&request_body("system", &[("user", "hello")])).unwrap();
    assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
    assert_eq!(body["cache_prompt"], true);
    assert!(body.get("grammar").is_none());
    let guarded: serde_json::Value =
        serde_json::from_str(&super::request_body_json("system", &[("user", "hello")])).unwrap();
    let grammar = guarded["grammar"].as_str().unwrap();
    assert!(grammar.starts_with("root ::= ws (call | callarray) ws"));
    assert!(grammar.contains("quickarray ::="));
    assert!(grammar.contains("\"\\\"click_at\\\"\""));
    assert_eq!(guarded["stream"], true);
}

#[test]
fn the_recommendation_fits_the_memory_this_pc_has() {
    let gb = 1_000_000_000u64;
    assert_eq!(super::recommendation_for(4 * gb), "qwen3-0.6b");
    assert_eq!(super::recommendation_for(6 * gb), "llama-3.2-3b");
    assert_eq!(super::recommendation_for(8 * gb), "writer");
    assert_eq!(super::recommendation_for(12 * gb), "qwen3-8b");
    assert_eq!(super::recommendation_for(16 * gb), "gemma-writer");
    for ram in [4u64, 6, 8, 12, 16] {
        let entry = super::model(super::recommendation_for(ram * gb)).unwrap();
        assert!(
            u64::from(entry.ram_gb) <= ram,
            "{} does not fit {ram} GB",
            entry.id
        );
    }
}

#[test]
fn the_draft_model_only_helps_when_a_tiny_model_fits() {
    let gb = 1024 * 1024 * 1024;
    assert!(!super::draft_choice("writer", false, 32 * gb));
    assert!(!super::draft_choice("writer", true, 8 * gb));
    assert!(super::draft_choice("writer", true, 16 * gb));
    assert!(!super::draft_choice("qwen3-0.6b", true, 32 * gb));
    let vision: serde_json::Value = serde_json::from_str(&super::request_body_vision(
        "system",
        "what is this?",
        "aa==",
    ))
    .unwrap();
    assert_eq!(vision["cache_prompt"], true);
}

#[test]
fn the_card_takes_what_fits_by_default() {
    std::env::remove_var("DICTATE_WRITER_GPU");
    assert_eq!(super::layers(), "auto");
    std::env::set_var("DICTATE_WRITER_GPU", "Auto");
    assert_eq!(super::layers(), "auto");
    std::env::set_var("DICTATE_WRITER_GPU", "12");
    assert_eq!(super::layers(), "12");
    std::env::set_var("DICTATE_WRITER_GPU", "nonsense");
    assert_eq!(super::layers(), "auto");
    std::env::remove_var("DICTATE_WRITER_GPU");
}

#[test]
fn the_writer_table_pins_every_model() {
    use std::collections::BTreeSet;
    assert_eq!(super::MODELS.len(), 12);
    assert_eq!(super::MODELS[0].id, "writer");
    assert_eq!(
        super::model("writer").map(|entry| entry.name),
        Some("Qwen3 4B")
    );
    assert_eq!(
        super::model("gemma-writer").map(|entry| entry.name),
        Some("Gemma 4 E4B")
    );
    let mut ids = BTreeSet::new();
    let mut files = BTreeSet::new();
    for entry in &super::MODELS {
        assert!(ids.insert(entry.id), "duplicate id {}", entry.id);
        assert!(files.insert(entry.file), "duplicate file {}", entry.file);
        assert!(entry.bytes > 0, "{}", entry.id);
        assert_eq!(entry.sha256.len(), 64, "{}", entry.id);
        assert!(entry.url.starts_with("https://"), "{}", entry.id);
        assert!(!entry.licence.is_empty(), "{}", entry.id);
        assert!(!entry.note.is_empty(), "{}", entry.id);
        if let Some(projector) = entry.projector.as_ref() {
            assert!(
                files.insert(projector.file),
                "duplicate file {}",
                projector.file
            );
            assert_eq!(projector.sha256.len(), 64, "{}", entry.id);
            assert!(projector.bytes > 0, "{}", entry.id);
        }
    }
    assert_eq!(super::size("gemma-3-4b"), 2_489_894_016 + 851_251_328);
    assert!(super::model("nope").is_none());
}

#[test]
fn the_request_carries_the_words_and_the_system_prompt() {
    let body: serde_json::Value = serde_json::from_str(&request_body(
        "You are a writing assistant.",
        &[("user", "write a poem about the sea")],
    ))
    .unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][1]["content"], "write a poem about the sea");
    assert_eq!(
        body["messages"][0]["content"],
        "You are a writing assistant."
    );
}

#[test]
fn extra_turns_follow_the_user_message() {
    let body: serde_json::Value = serde_json::from_str(&request_body(
        "system",
        &[
            ("user", "save this"),
            ("assistant", "{\"tool\":\"save_note\"}"),
            ("user", "Tool result: Saved to notes."),
        ],
    ))
    .unwrap();
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[2]["role"], "assistant");
    assert_eq!(messages[3]["role"], "user");
}

#[test]
fn health_accepts_ready_or_busy_headers() {
    assert!(super::healthy_head("HTTP/1.1 200 OK\r\n"));
    assert!(super::healthy_head("HTTP/1.1 503 no slot available"));
    assert!(!super::healthy_head("HTTP/1.1 404 Not Found"));
}

#[test]
fn the_vision_request_carries_the_image() {
    let body: serde_json::Value =
        serde_json::from_str(&super::request_body_vision("system", "what is it?", "AAAA")).unwrap();
    assert_eq!(body["messages"][1]["content"][0]["type"], "text");
    assert_eq!(body["messages"][1]["content"][1]["type"], "image_url");
    assert_eq!(
        body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/jpeg;base64,AAAA"
    );
}

// SPDX-License-Identifier: AGPL-3.0-only
//! Strict GBNF grammar per tool schema for the local writer. Every call must
//! name a real tool and use only the argument names and value types that tool
//! reads, so a small model cannot invent parameters.

#[derive(Clone, Copy)]
enum Kind {
    Str,
    Int,
    Num,
    Bool,
    Id,
    StrOrList,
    Choice(&'static [&'static str]),
    NumberChoice(&'static [&'static str]),
    QuickList,
}

struct Field {
    name: &'static str,
    kind: Kind,
}

struct Tool {
    name: &'static str,
    fields: &'static [Field],
}

const LEFT_RIGHT: &[&str] = &["left", "right"];
const COUNT: &[&str] = &["1", "2"];
const DIRECTIONS: &[&str] = &["up", "down", "left", "right"];
const SHAPES: &[&str] = &["circle", "box"];

const fn f(name: &'static str, kind: Kind) -> Field {
    Field { name, kind }
}

const CONTROLS: &[Field] = &[f("name", Kind::Str), f("id", Kind::Id)];

const TOOLS: &[Tool] = &[
    Tool {
        name: "save_note",
        fields: &[f("text", Kind::Str)],
    },
    Tool {
        name: "copy",
        fields: &[f("text", Kind::Str)],
    },
    Tool {
        name: "search_dictations",
        fields: &[f("query", Kind::Str)],
    },
    Tool {
        name: "recent_dictations",
        fields: &[f("limit", Kind::Int)],
    },
    Tool {
        name: "read_screen",
        fields: &[],
    },
    Tool {
        name: "click_control",
        fields: CONTROLS,
    },
    Tool {
        name: "type_text",
        fields: &[f("text", Kind::Str)],
    },
    Tool {
        name: "press_key",
        fields: &[f("keys", Kind::Str)],
    },
    Tool {
        name: "scroll",
        fields: &[
            f("direction", Kind::Choice(DIRECTIONS)),
            f("amount", Kind::Int),
        ],
    },
    Tool {
        name: "annotate",
        fields: &[
            f("name", Kind::Str),
            f("id", Kind::Id),
            f("label", Kind::Str),
            f("shape", Kind::Choice(SHAPES)),
            f("seconds", Kind::Int),
            f("x", Kind::Int),
            f("y", Kind::Int),
            f("width", Kind::Int),
            f("height", Kind::Int),
        ],
    },
    Tool {
        name: "show_control",
        fields: &[
            f("name", Kind::Str),
            f("id", Kind::Id),
            f("label", Kind::Str),
            f("shape", Kind::Choice(SHAPES)),
            f("seconds", Kind::Int),
            f("x", Kind::Int),
            f("y", Kind::Int),
            f("width", Kind::Int),
            f("height", Kind::Int),
        ],
    },
    Tool {
        name: "screen_note",
        fields: &[
            f("title", Kind::Str),
            f("lines", Kind::StrOrList),
            f("persist", Kind::Bool),
            f("seconds", Kind::Int),
        ],
    },
    Tool {
        name: "clear_annotations",
        fields: &[],
    },
    Tool {
        name: "inspect_screen",
        fields: &[
            f("question", Kind::Str),
            f("region", Kind::Str),
            f("seconds_ago", Kind::Num),
        ],
    },
    Tool {
        name: "click_mark",
        fields: &[f("id", Kind::Int)],
    },
    Tool {
        name: "web_search",
        fields: &[f("query", Kind::Str), f("limit", Kind::Int)],
    },
    Tool {
        name: "read_url",
        fields: &[f("url", Kind::Str), f("query", Kind::Str)],
    },
    Tool {
        name: "find_image",
        fields: &[f("query", Kind::Str), f("path", Kind::Str)],
    },
    Tool {
        name: "list_windows",
        fields: &[],
    },
    Tool {
        name: "focus_window",
        fields: &[f("name", Kind::Str)],
    },
    Tool {
        name: "open",
        fields: &[
            f("app", Kind::Str),
            f("url", Kind::Str),
            f("folder", Kind::Str),
            f("query", Kind::Str),
        ],
    },
    Tool {
        name: "close_window",
        fields: &[f("name", Kind::Str)],
    },
    Tool {
        name: "wait",
        fields: &[f("seconds", Kind::Num)],
    },
    Tool {
        name: "plan",
        fields: &[f("steps", Kind::StrOrList)],
    },
    Tool {
        name: "click_at",
        fields: &[
            f("x", Kind::Int),
            f("y", Kind::Int),
            f("rx", Kind::Num),
            f("ry", Kind::Num),
            f("button", Kind::Choice(LEFT_RIGHT)),
            f("count", Kind::NumberChoice(COUNT)),
        ],
    },
    Tool {
        name: "run_command",
        fields: &[f("command", Kind::Str), f("timeout", Kind::Int)],
    },
    Tool {
        name: "read_file",
        fields: &[f("path", Kind::Str)],
    },
    Tool {
        name: "write_file",
        fields: &[
            f("path", Kind::Str),
            f("text", Kind::Str),
            f("append", Kind::Bool),
        ],
    },
    Tool {
        name: "list_folder",
        fields: &[f("path", Kind::Str)],
    },
    Tool {
        name: "drag",
        fields: &[
            f("x1", Kind::Int),
            f("y1", Kind::Int),
            f("x2", Kind::Int),
            f("y2", Kind::Int),
            f("rx1", Kind::Num),
            f("ry1", Kind::Num),
            f("rx2", Kind::Num),
            f("ry2", Kind::Num),
        ],
    },
    Tool {
        name: "search_files",
        fields: &[f("query", Kind::Str), f("path", Kind::Str)],
    },
    Tool {
        name: "remind",
        fields: &[
            f("seconds", Kind::Int),
            f("minutes", Kind::Num),
            f("text", Kind::Str),
            f("message", Kind::Str),
        ],
    },
    Tool {
        name: "finish",
        fields: &[f("text", Kind::Str)],
    },
    Tool {
        name: "batch",
        fields: &[
            f("actions", Kind::QuickList),
            f("steps", Kind::QuickList),
            f("calls", Kind::QuickList),
        ],
    },
    Tool {
        name: "run_batch",
        fields: &[
            f("actions", Kind::QuickList),
            f("steps", Kind::QuickList),
            f("calls", Kind::QuickList),
        ],
    },
];

const QUICK: &[&str] = &[
    "click_control",
    "type_text",
    "press_key",
    "click_at",
    "drag",
    "scroll",
    "wait",
    "focus_window",
];

fn value_rule(kind: Kind) -> String {
    match kind {
        Kind::Str => "string".to_string(),
        Kind::Int => "integer".to_string(),
        Kind::Num => "number".to_string(),
        Kind::Bool => "boolean".to_string(),
        Kind::Id => "(integer | string)".to_string(),
        Kind::StrOrList => "(string | strarray)".to_string(),
        Kind::Choice(values) => {
            let options: Vec<String> = values
                .iter()
                .map(|value| format!("\"\\\"{value}\\\"\""))
                .collect();
            format!("({})", options.join(" | "))
        }
        Kind::NumberChoice(values) => {
            let options: Vec<String> = values.iter().map(|value| format!("\"{value}\"")).collect();
            format!("({})", options.join(" | "))
        }
        Kind::QuickList => "quickarray".to_string(),
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Builds the tiny grammar that makes the intent router answer with one mode.
pub fn route_grammar() -> String {
    "root ::= ws \"{\" ws \"\\\"mode\\\"\" ws \":\" ws (\"\\\"act\\\"\" | \"\\\"write\\\"\") ws \"}\" ws\nws ::= [ \\t\\n\\r]*".to_string()
}

/// Builds the complete GBNF text for one tool call or a short array of calls.
pub fn tool_grammar() -> String {
    let mut rules: Vec<String> = Vec::new();
    rules.push("root ::= ws (call | callarray) ws".to_string());
    rules.push("callarray ::= \"[\" ws call (ws \",\" ws call)* ws \"]\"".to_string());
    let call_names: Vec<String> = TOOLS
        .iter()
        .enumerate()
        .map(|(index, _)| format!("o{index}"))
        .collect();
    rules.push(format!("call ::= {}", call_names.join(" | ")));
    for (index, tool) in TOOLS.iter().enumerate() {
        let name = escape(tool.name);
        if tool.fields.is_empty() {
            rules.push(format!(
                "o{index} ::= \"{{\" ws \"\\\"tool\\\"\" ws \":\" ws \"\\\"{name}\\\"\" ws \"}}\""
            ));
            continue;
        }
        let pairs: Vec<String> = tool
            .fields
            .iter()
            .map(|field| {
                format!(
                    "\"\\\"{}\\\"\" ws \":\" ws {}",
                    escape(field.name),
                    value_rule(field.kind)
                )
            })
            .collect();
        if pairs.len() == 1 {
            rules.push(format!("p{index} ::= {}", pairs[0]));
        } else {
            rules.push(format!("p{index} ::= {}", pairs.join(" | ")));
        }
        rules.push(format!(
            "a{index} ::= \"{{\" ws (p{index} (ws \",\" ws p{index})*)? ws \"}}\""
        ));
        rules.push(format!(
            "f{index} ::= p{index} | \"\\\"args\\\"\" ws \":\" ws a{index}"
        ));
        rules.push(format!(
            "o{index} ::= \"{{\" ws \"\\\"tool\\\"\" ws \":\" ws \"\\\"{name}\\\"\" ws (\",\" ws f{index} (ws \",\" ws f{index})*)? ws \"}}\""
        ));
    }
    let quick: Vec<String> = QUICK
        .iter()
        .filter_map(|name| TOOLS.iter().position(|tool| tool.name == *name))
        .map(|index| format!("o{index}"))
        .collect();
    rules.push(format!(
        "quickarray ::= \"[\" ws ({}) (ws \",\" ws ({}))* ws \"]\"",
        quick.join(" | "),
        quick.join(" | ")
    ));
    rules.push("strarray ::= \"[\" ws (string (ws \",\" ws string)*)? ws \"]\"".to_string());
    rules.push("string ::= \"\\\"\" char* \"\\\"\"".to_string());
    rules
        .push("char ::= [^\"\\\\] | \"\\\\\" ([\"\\\\/bfnrt] | \"u\" hex hex hex hex)".to_string());
    rules.push("hex ::= [0-9a-fA-F]".to_string());
    rules.push("integer ::= \"-\"? (\"0\" | [1-9] [0-9]*)".to_string());
    rules.push("number ::= \"-\"? (\"0\" | [1-9] [0-9]*) (\".\" [0-9]+)?".to_string());
    rules.push("boolean ::= \"true\" | \"false\"".to_string());
    rules.push("ws ::= [ \\t\\n\\r]*".to_string());
    rules.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{route_grammar, tool_grammar, TOOLS};

    #[test]
    fn every_tool_and_field_name_is_in_the_grammar() {
        let grammar = tool_grammar();
        assert!(grammar.starts_with("root ::= ws (call | callarray) ws\n"));
        assert!(grammar.contains("quickarray ::="));
        for tool in TOOLS {
            assert!(
                grammar.contains(&format!("\"\\\"{}\\\"\"", tool.name)),
                "missing tool {}",
                tool.name
            );
            for field in tool.fields {
                assert!(
                    grammar.contains(&format!("\"\\\"{}\\\"\"", field.name)),
                    "missing field {} on {}",
                    field.name,
                    tool.name
                );
            }
        }
    }

    #[test]
    fn argument_types_are_locked_per_tool() {
        let grammar = tool_grammar();
        let click_line = grammar
            .lines()
            .find(|line| line.contains("\"\\\"button\\\"\""))
            .expect("click_at fields");
        assert!(click_line.contains("(\"\\\"left\\\"\" | \"\\\"right\\\"\")"));
        assert!(click_line.contains("(\"1\" | \"2\")"));
        assert!(!click_line.contains("timeout"));
        let wait_index = TOOLS
            .iter()
            .position(|tool| tool.name == "wait")
            .expect("wait");
        assert!(grammar.contains(&format!(
            "p{wait_index} ::= \"\\\"seconds\\\"\" ws \":\" ws number"
        )));
    }

    #[test]
    fn the_route_grammar_allows_only_act_or_write() {
        let grammar = route_grammar();
        assert!(grammar.contains("act"));
        assert!(grammar.contains("write"));
        assert!(grammar.contains("mode"));
        assert!(grammar.contains("root ::="));
    }

    #[test]
    fn the_tool_grammar_includes_finish_with_text() {
        let grammar = tool_grammar();
        assert!(grammar.contains("finish"));
        let finish_index = TOOLS
            .iter()
            .position(|tool| tool.name == "finish")
            .expect("finish tool");
        assert!(grammar.contains(&format!("p{finish_index} ::= \"\\\"text\\\"\"")));
    }

    #[test]
    fn every_rule_reference_is_defined() {
        let grammar = tool_grammar();
        let mut defined = std::collections::BTreeSet::new();
        for line in grammar.lines() {
            if let Some((name, _)) = line.split_once(" ::= ") {
                assert!(defined.insert(name.to_string()), "duplicate rule {name}");
            }
        }
        let mut used = std::collections::BTreeSet::new();
        for line in grammar.lines() {
            let Some((_, body)) = line.split_once(" ::= ") else {
                continue;
            };
            let mut in_string = false;
            let mut escaped = false;
            let mut in_class = false;
            let mut token = String::new();
            for character in body.chars() {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if character == '\\' {
                        escaped = true;
                    } else if character == '"' {
                        in_string = false;
                    }
                    continue;
                }
                if in_class {
                    if character == ']' {
                        in_class = false;
                    }
                    continue;
                }
                if character == '"' {
                    in_string = true;
                } else if character == '[' {
                    in_class = true;
                } else if character.is_ascii_alphanumeric() || character == '_' {
                    token.push(character);
                    continue;
                }
                if !token.is_empty() {
                    used.insert(std::mem::take(&mut token));
                }
            }
            if !token.is_empty() {
                used.insert(token);
            }
        }
        for token in used {
            let is_rule = token.chars().next().is_some_and(|c| c.is_ascii_lowercase());
            assert!(
                !is_rule || defined.contains(&token),
                "rule {token} is used but not defined"
            );
        }
    }
}

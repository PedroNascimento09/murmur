// SPDX-License-Identifier: AGPL-3.0-only
const WINDOW: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Translate,
    Shorten,
    Summarize,
    Formal,
    Casual,
    Expand,
    Reply,
    Email,
    List,
    Fix,
    Continue,
    Ideas,
    Rewrite,
}

const CUES: &[(Task, &[&str])] = &[
    (
        Task::Translate,
        &[
            "translate",
            "translation",
            "traduz",
            "traduzir",
            "traducao",
            "traduce",
            "traducir",
            "traduccion",
            "traduis",
            "traduire",
            "traduction",
            "ubersetze",
            "ubersetzen",
            "ubersetzung",
            "traduci",
            "tradurre",
            "traduzione",
            "vertaal",
            "vertaling",
            "przetlumacz",
            "переведи",
            "перевод",
            "переклади",
            "cevir",
            "ceviri",
            "翻译",
            "翻訳",
            "訳して",
            "번역",
            "ترجم",
            "अनुवाद",
        ],
    ),
    (
        Task::Shorten,
        &[
            "shorten",
            "shorter",
            "concise",
            "condense",
            "encurta",
            "encurtar",
            "mais curto",
            "conciso",
            "acorta",
            "acortar",
            "mas corto",
            "raccourcis",
            "raccourcir",
            "plus court",
            "concis",
            "kurzer",
            "kurze",
            "knapper",
            "accorcia",
            "piu corto",
            "korter",
            "inkorten",
            "beknopt",
            "skroc",
            "krocej",
            "zwiezle",
            "сократи",
            "короче",
            "кратко",
            "kisalt",
            "kisa",
            "简短",
            "缩短",
            "精简",
            "短く",
            "簡潔",
            "짧게",
            "간결",
        ],
    ),
    (
        Task::Summarize,
        &[
            "summarize",
            "summary",
            "sum up",
            "tldr",
            "key points",
            "main points",
            "resume",
            "resumir",
            "resumo",
            "sintetiza",
            "puntos clave",
            "resumer",
            "synthese",
            "en bref",
            "points cles",
            "fasse zusammen",
            "fasse es zusammen",
            "fasse das kurz zusammen",
            "kurz zusammen",
            "zusammenfassen",
            "zusammenfassung",
            "kurzfassung",
            "kernpunkte",
            "riassumi",
            "riassunto",
            "sintetizza",
            "vat samen",
            "samenvatting",
            "kernpunten",
            "podsumuj",
            "streszczenie",
            "streszcz",
            "резюме",
            "подытожь",
            "суммируй",
            "ozetle",
            "ozet",
            "总结",
            "概括",
            "摘要",
            "要点",
            "要約",
            "まとめ",
            "요약",
        ],
    ),
    (
        Task::Formal,
        &[
            "formal",
            "formally",
            "formeller",
            "formalere",
            "professional",
            "professionally",
            "profissional",
            "profesional",
            "formel",
            "professionnel",
            "formell",
            "professionell",
            "formale",
            "professionale",
            "formeel",
            "professioneel",
            "formalny",
            "formalnie",
            "formalniej",
            "oficjalny",
            "официальным",
            "официальный",
            "официально",
            "формальным",
            "формально",
            "resmi",
            "profesyonel",
            "resmie",
            "正式",
            "丁寧",
            "フォーマル",
            "격식",
        ],
    ),
    (
        Task::Casual,
        &[
            "casual",
            "informal",
            "relaxed",
            "friendly tone",
            "descontraido",
            "descontraida",
            "informel",
            "decontracte",
            "locker",
            "umgangssprachlich",
            "informell",
            "informale",
            "colloquiale",
            "informeel",
            "losjes",
            "nieformalny",
            "potoczny",
            "неформально",
            "неформальный",
            "разговорно",
            "samimi",
            "gundelik",
            "günlük",
            "轻松",
            "口语",
            "カジュアル",
            "くだけた",
            "캐주얼",
        ],
    ),
    (
        Task::Expand,
        &[
            "expand",
            "develop",
            "longer",
            "elaborate",
            "more detail",
            "more details",
            "expande",
            "expandir",
            "alonga",
            "mais longo",
            "mais detalhe",
            "desenvolve",
            "amplia",
            "mas largo",
            "mas detalle",
            "desarrolla",
            "developpe",
            "plus long",
            "plus de details",
            "etoffe",
            "ausfuhrlicher",
            "langer",
            "erweitere",
            "mehr details",
            "piu lungo",
            "piu dettagli",
            "uitbreiden",
            "meer detail",
            "rozwin",
            "dluzszy",
            "wiecej szczegolow",
            "расширь",
            "подробнее",
            "длиннее",
            "genislet",
            "daha uzun",
            "detaylandir",
            "扩展",
            "详细",
            "加长",
            "詳しく",
            "長く",
            "길게",
            "자세히",
        ],
    ),
    (
        Task::Reply,
        &[
            "reply",
            "respond to",
            "answer this",
            "answer the",
            "responde",
            "responder a",
            "contest",
            "contesta",
            "reponds",
            "repondre a",
            "antworte",
            "antworten auf",
            "rispondi",
            "risposta a",
            "beantwoord",
            "antwoord",
            "odpowiedz",
            "odpisz",
            "ответь",
            "ответ на",
            "cevapla",
            "yanitla",
            "回复",
            "答复",
            "返信",
            "返事",
            "답장",
            "회신",
        ],
    ),
    (
        Task::Email,
        &[
            "email",
            "e-mail",
            "mail to",
            "letter",
            "carta",
            "correo",
            "courriel",
            "lettre",
            "brief",
            "lettera",
            "письмо",
            "eposta",
            "e-posta",
            "mail",
            "邮件",
            "电邮",
            "メール",
            "이메일",
        ],
    ),
    (
        Task::List,
        &[
            "list",
            "bullet points",
            "bullet list",
            "steps",
            "checklist",
            "lista",
            "pontos",
            "passos",
            "liste",
            "etapes",
            "punkte",
            "schritte",
            "elenco",
            "punti",
            "passaggi",
            "lijst",
            "opsomming",
            "stappen",
            "punkty",
            "kroki",
            "список",
            "перечисли",
            "пункты",
            "maddeler",
            "清单",
            "列表",
            "列出",
            "リスト",
            "箇条書き",
            "一覧",
            "목록",
            "리스트",
        ],
    ),
    (
        Task::Fix,
        &[
            "fix",
            "correct",
            "proofread",
            "grammar",
            "spelling",
            "typos",
            "mistakes",
            "corrige",
            "corrigir",
            "correcao",
            "gramatica",
            "ortografia",
            "erros",
            "corregir",
            "errores",
            "corriger",
            "orthographe",
            "grammaire",
            "fautes",
            "korrigiere",
            "korrigieren",
            "rechtschreibung",
            "grammatik",
            "fehler",
            "correggi",
            "correggere",
            "grammatica",
            "corrigeer",
            "spelling",
            "fouten",
            "popraw",
            "poprawic",
            "gramatyka",
            "bledy",
            "исправь",
            "орфография",
            "грамматика",
            "ошибки",
            "duzelt",
            "yazim",
            "dilbilgisi",
            "纠正",
            "修改",
            "语法",
            "错别字",
            "校正",
            "添削",
            "文法",
            "교정",
            "맞춤법",
        ],
    ),
    (
        Task::Continue,
        &[
            "continue",
            "keep going",
            "finish the",
            "complete the",
            "continua",
            "continuar",
            "acaba",
            "completa",
            "termina",
            "continuer",
            "termine",
            "complete",
            "weiter",
            "fuhre fort",
            "continua",
            "continuare",
            "ga verder",
            "verder",
            "vul aan",
            "kontynuuj",
            "dokoncz",
            "продолжи",
            "допиши",
            "devam et",
            "tamamla",
            "继续",
            "接着写",
            "続けて",
            "続きを",
            "계속",
        ],
    ),
    (
        Task::Ideas,
        &[
            "ideas",
            "brainstorm",
            "suggestions",
            "suggest",
            "propose",
            "options for",
            "ideias",
            "sugestoes",
            "sugere",
            "sugerir",
            "propoe",
            "opcoes",
            "ideas",
            "sugerencias",
            "sugiere",
            "propone",
            "opciones",
            "idees",
            "suggestions",
            "propose",
            "suggere",
            "ideen",
            "vorschlage",
            "schlage vor",
            "idee",
            "suggerimenti",
            "suggerisci",
            "proponi",
            "ideeen",
            "suggesties",
            "stel voor",
            "pomysly",
            "propozycje",
            "zaproponuj",
            "идеи",
            "предложи",
            "варианты",
            "fikirler",
            "oneriler",
            "想法",
            "建议",
            "方案",
            "アイデア",
            "提案",
            "아이디어",
            "제안",
        ],
    ),
    (
        Task::Rewrite,
        &[
            "rewrite",
            "rephrase",
            "redo",
            "improve",
            "make it better",
            "polish",
            "reescreve",
            "reescrever",
            "melhora",
            "melhorar",
            "reformula",
            "reformular",
            "reescribe",
            "reescribir",
            "mejora",
            "mejorar",
            "reformule",
            "ameliore",
            "umschreiben",
            "formuliere",
            "verbessere",
            "riscrivi",
            "riformula",
            "migliora",
            "herschrijf",
            "verbeter",
            "herformuleer",
            "skriv om",
            "formulera om",
            "przepisz",
            "popraw",
            "перепиши",
            "перефразируй",
            "улучши",
            "перепиши",
            "покращ",
            "yeniden yaz",
            "rescrie",
            "reformuleaza",
            "fogalmazd at",
            "tulis ulang",
            "改写",
            "润色",
            "重写",
            "書き直",
            "リライト",
            "다시 써",
            "أعد صياغة",
            "फिर से लिख",
        ],
    ),
];

impl Task {
    pub fn instruction(self, usual_language: &str) -> String {
        match self {
            Task::Translate => {
                let fallback = if usual_language.is_empty() {
                    "English"
                } else {
                    usual_language
                };
                format!(
                    "Translate the content into the language named in the request. When the request names none, translate into {fallback}. Output only the translation."
                )
            }
            Task::Shorten => "Shorten the content. Keep every fact, name, number and the language.".to_string(),
            Task::Summarize => "Summarise the content in the language of the content: the main points, short, nothing invented.".to_string(),
            Task::Formal => "Rewrite the content in a formal, professional tone, keeping every fact, name, number and the language.".to_string(),
            Task::Casual => "Rewrite the content in a relaxed, everyday tone, keeping every fact, name, number and the language.".to_string(),
            Task::Expand => "Expand the content with useful detail. Do not invent facts, names or numbers.".to_string(),
            Task::Reply => "Write a reply to the message in the context or in the request. Keep its language and its register.".to_string(),
            Task::Email => "Write the email the request describes. Keep the language of the request. Use a clear greeting, a short body and a sign-off.".to_string(),
            Task::List => "Turn the content into a clear list, one item per line. Keep every fact, name, number and the language.".to_string(),
            Task::Fix => "Fix spelling, grammar and punctuation only. Keep the person's own words, order and tone.".to_string(),
            Task::Continue => "Continue the text in the context from where it stops. Match its tone, its language and its subject. Do not repeat what is already there.".to_string(),
            Task::Ideas => "Offer practical, specific ideas for what the request asks, in the language of the request. Short items, no filler.".to_string(),
            Task::Rewrite => "Rewrite the content so it reads better and stays clear. Keep every fact, name, number and the language of the content.".to_string(),
        }
    }
}

pub fn detect(request: &str) -> Option<Task> {
    let folded = fold(request);
    let tokens = words(&folded);
    let window = &tokens[..tokens.len().min(WINDOW)];
    for (task, phrases) in CUES {
        for phrase in *phrases {
            if is_cjk(phrase) {
                if folded.contains(phrase) {
                    return Some(*task);
                }
            } else if matches(window, phrase) {
                return Some(*task);
            }
        }
    }
    None
}

fn matches(tokens: &[String], phrase: &str) -> bool {
    let cue = words(phrase);
    if cue.is_empty() || cue.len() > tokens.len() {
        return false;
    }
    tokens
        .windows(cue.len())
        .any(|window| window == cue.as_slice())
}

fn words(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn is_cjk(text: &str) -> bool {
    text.chars().any(|character| {
        matches!(character,
            '\u{3040}'..='\u{30ff}'
            | '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{ac00}'..='\u{d7af}'
        )
    })
}

pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(|character| {
            let lower = character.to_lowercase().next().unwrap_or(character);
            let plain = match lower {
                'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ą' => 'a',
                'é' | 'è' | 'ê' | 'ë' | 'ę' | 'ě' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ő' => 'o',
                'ú' | 'ù' | 'û' | 'ü' | 'ű' | 'ů' => 'u',
                'ç' | 'ć' | 'č' => 'c',
                'ñ' | 'ń' | 'ň' => 'n',
                'ý' | 'ÿ' => 'y',
                'ž' => 'z',
                'š' => 's',
                'ř' => 'r',
                'ď' => 'd',
                'ť' => 't',
                'ľ' | 'ł' => 'l',
                'ş' | 'ș' => 's',
                'ğ' => 'g',
                'ı' => 'i',
                'ø' => 'o',
                'æ' => 'a',
                'œ' => 'o',
                other => other,
            };
            plain.to_lowercase()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{detect, Task};

    #[test]
    fn a_formal_rewrite_is_found_in_many_languages() {
        for request in [
            "Make this more formal",
            "Torna isto mais formal",
            "Hazlo mas formal",
            "Mets ce texte au formel",
            "Mach das formeller",
            "Rendilo formale",
            "Maak dit formeel",
            "Zrób to bardziej formalnie",
            "Сделай это официальным",
            "Bunu daha resmi yap",
            "正式一点",
            "フォーマルにして",
            "격식 있게 고쳐줘",
        ] {
            assert_eq!(detect(request), Some(Task::Formal), "{request}");
        }
    }

    #[test]
    fn the_common_tasks_are_told_apart() {
        for (task, request) in [
            (Task::Translate, "Translate this into French"),
            (Task::Translate, "Traduz isto para ingles"),
            (Task::Translate, "Traduce esto al ingles"),
            (Task::Translate, "把这个翻译成英文"),
            (Task::Summarize, "Resume isto em tres pontos"),
            (Task::Summarize, "Fasse das kurz zusammen"),
            (Task::Summarize, "要約して"),
            (Task::Shorten, "Encurta esta frase"),
            (Task::Shorten, "Make it shorter"),
            (Task::Expand, "Develop this a bit more"),
            (Task::Reply, "Responde ao email do Joao"),
            (Task::Email, "Escreve um email para a equipa"),
            (Task::Email, "Draft a letter to the landlord"),
            (Task::List, "Faz uma lista de compras"),
            (Task::List, "List the steps"),
            (Task::Fix, "Corrige a gramatica desta frase"),
            (Task::Fix, "Proofread this paragraph"),
            (Task::Continue, "Continua o texto"),
            (Task::Continue, "Keep going"),
            (Task::Ideas, "Da-me ideias para o jantar"),
            (Task::Ideas, "Brainstorm names for a cafe"),
            (Task::Rewrite, "Reescreve isto melhor"),
            (Task::Rewrite, "Rewrite this sentence"),
        ] {
            assert_eq!(detect(request), Some(task), "{request}");
        }
    }

    #[test]
    fn a_request_without_a_cue_stays_free_form() {
        assert_eq!(detect("A reunião passou para as três da tarde."), None);
        assert_eq!(detect("Write a haiku about the sea"), None);
        assert_eq!(detect(""), None);
    }

    #[test]
    fn a_cue_far_from_the_start_is_not_the_task() {
        let request = "I need to tell you about my day at the very formal office downtown";
        assert_eq!(detect(request), None);
    }

    #[test]
    fn every_task_has_its_own_instruction() {
        for task in [
            Task::Translate,
            Task::Shorten,
            Task::Summarize,
            Task::Formal,
            Task::Casual,
            Task::Expand,
            Task::Reply,
            Task::Email,
            Task::List,
            Task::Fix,
            Task::Continue,
            Task::Ideas,
            Task::Rewrite,
        ] {
            assert!(!task.instruction("Portuguese").is_empty());
        }
        assert!(Task::Translate
            .instruction("Portuguese")
            .contains("Portuguese"));
        assert!(Task::Translate.instruction("").contains("English"));
    }
}

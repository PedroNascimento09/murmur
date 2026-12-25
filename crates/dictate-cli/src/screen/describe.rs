// SPDX-License-Identifier: AGPL-3.0-only
use super::{interactive_kind, Control, Screen, ANSWER_FOR, MAX_CONTROLS, MAX_VALUE};

pub(super) fn typed(value: Option<&str>) -> String {
    match value {
        Some(value) if !value.is_empty() => format!(
            "Typed the text. The field now reads: \"{}\"",
            clip(value, MAX_VALUE)
        ),
        _ => "Typed the text into the focused field. Murmur could not read it back.".to_string(),
    }
}

pub(super) fn parse_id(reference: &str) -> Option<usize> {
    let trimmed = reference.trim();
    let digits = trimmed.strip_prefix('#')?;
    if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let id = digits.parse::<usize>().ok()?;
    (id > 0).then_some(id)
}

pub(super) fn short_kind(kind: &str) -> &str {
    match kind {
        "button" => "btn",
        "link" => "lnk",
        "field" => "inp",
        "combo box" => "cmb",
        "check box" => "chk",
        "radio button" => "rad",
        "list item" => "li",
        "menu item" => "mi",
        "tree item" => "ti",
        "text" => "txt",
        "document" => "doc",
        "" => "el",
        other => other,
    }
}

/// Visible, enabled, non-duplicate controls numbered from #1. Both the dense
/// prompt text and `click_control(id=1)` use this same ordering.
pub(super) fn indexed(controls: &[Control]) -> Vec<(usize, &Control)> {
    let mut out: Vec<(usize, &Control)> = Vec::new();
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for control in controls {
        if out.len() >= MAX_CONTROLS {
            break;
        }
        if !control.enabled || control.offscreen || control.name.trim().is_empty() {
            continue;
        }
        let key = (
            fold(&control.kind),
            fold(&control.name),
            control.value.clone(),
        );
        if seen.iter().any(|known| known == &key) {
            continue;
        }
        seen.push(key);
        out.push((out.len() + 1, control));
    }
    out
}

const BRIEF_TEXT: usize = 420;
const BRIEF_NAME: usize = 44;
const BRIEF_VALUE: usize = 70;
const BRIEF_TABS: usize = 8;
const BRIEF_TAB_NAME: usize = 28;
const BRIEF_CONTROLS: usize = 26;

fn compact_text(raw: &str) -> String {
    let cleaned = raw.replace('\u{fffc}', " ");
    let lines: Vec<&str> = cleaned
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let joined = lines.join("\n");
    let total = joined.chars().count();
    if total <= BRIEF_TEXT {
        return joined;
    }
    let head_chars = BRIEF_TEXT * 3 / 4;
    let tail_chars = BRIEF_TEXT / 4;
    let head: String = joined.chars().take(head_chars).collect();
    let tail: String = joined.chars().skip(total - tail_chars).collect();
    format!("{head}…{tail}")
}

fn brief_rank(kind: &str) -> u8 {
    match kind {
        "field" | "combo box" => 0,
        "document" => 1,
        "check box" | "radio button" => 2,
        "button" | "link" => 3,
        "list item" | "menu item" | "tree item" => 4,
        _ => 5,
    }
}

fn window_button(control: &Control) -> bool {
    matches!(
        fold(&control.name).as_str(),
        "minimizar"
            | "minimize"
            | "maximizar"
            | "maximize"
            | "restaurar"
            | "restore"
            | "fechar"
            | "close"
    )
}

/// Compact screen view for the action prompt: visible text, tabs and the
/// controls that can be used, keeping their dense ids from `indexed`.
pub fn brief(screen: &Screen) -> String {
    let title = if screen.title.trim().is_empty() {
        "untitled"
    } else {
        screen.title.trim()
    };
    let mut out = format!("Window: {title}");
    if let Some(focused) = screen.controls.iter().find(|control| control.focused) {
        out.push_str(&format!(
            "\nFocused: {} \"{}\"",
            focused.kind,
            clip(&focused.name, BRIEF_NAME)
        ));
        if !focused.value.is_empty() {
            out.push_str(&format!(" value \"{}\"", clip(&focused.value, BRIEF_VALUE)));
        }
    }
    if let Some(scroll) = &screen.scroll {
        let mut parts: Vec<String> = Vec::new();
        if scroll.vertical > 0.5 {
            parts.push(format!("{:.0}% down", scroll.vertical));
        }
        if scroll.horizontal > 0.5 {
            parts.push(format!("{:.0}% right", scroll.horizontal));
        }
        if !parts.is_empty() {
            out.push_str(&format!("\nScroll: {}", parts.join(", ")));
        }
    }
    let text = compact_text(&screen.text);
    if !text.is_empty() {
        out.push_str("\nText:\n");
        out.push_str(&text);
    }
    let entries = indexed(&screen.controls);
    let tab_names: Vec<String> = entries
        .iter()
        .filter(|(_, control)| control.kind == "tab")
        .map(|(_, control)| fold(&control.name))
        .collect();
    let tabs: Vec<String> = entries
        .iter()
        .filter(|(_, control)| control.kind == "tab")
        .take(BRIEF_TABS)
        .map(|(id, control)| format!("#{id} \"{}\"", clip(&control.name, BRIEF_TAB_NAME)))
        .collect();
    if !tabs.is_empty() {
        out.push_str("\nTabs: ");
        out.push_str(&tabs.join(" | "));
    }
    let mut controls: Vec<(usize, &Control)> = entries
        .iter()
        .filter(|(_, control)| {
            let kind = control.kind.as_str();
            if kind == "tab" || kind == "text" {
                return false;
            }
            if !matches!(
                kind,
                "button"
                    | "link"
                    | "field"
                    | "combo box"
                    | "check box"
                    | "radio button"
                    | "list item"
                    | "menu item"
                    | "tree item"
                    | "document"
            ) {
                return false;
            }
            if kind == "button"
                && (window_button(control) || tab_names.contains(&fold(&control.name)))
            {
                return false;
            }
            true
        })
        .map(|(id, control)| (*id, *control))
        .collect();
    controls.sort_by_key(|(_, control)| {
        (
            brief_rank(&control.kind),
            clip(&control.name, BRIEF_NAME).chars().count(),
        )
    });
    controls.truncate(BRIEF_CONTROLS);
    if !controls.is_empty() {
        let lines: Vec<String> = controls
            .iter()
            .map(|(id, control)| {
                let mut line = format!(
                    "#{id} {} \"{}\"",
                    short_kind(&control.kind),
                    clip(&control.name, BRIEF_NAME)
                );
                if !control.value.is_empty() {
                    line.push_str(&format!(" val=\"{}\"", clip(&control.value, BRIEF_VALUE)));
                }
                if control.focused {
                    line.push_str(" (focused)");
                }
                line
            })
            .collect();
        out.push_str("\nControls:\n");
        out.push_str(&lines.join("\n"));
    }
    out
}

pub fn describe(screen: &Screen) -> String {
    let title = if screen.title.trim().is_empty() {
        "untitled"
    } else {
        screen.title.trim()
    };
    let mut out = format!("Window: {title}");
    if let Some(focused) = screen.controls.iter().find(|control| control.focused) {
        out.push_str(&format!("\nFocused: {} \"{}\"", focused.kind, focused.name));
        if !focused.value.is_empty() {
            out.push_str(&format!(" value \"{}\"", focused.value));
        }
    }
    if !screen.text.trim().is_empty() {
        out.push_str("\nText:\n");
        out.push_str(screen.text.trim());
    }
    if let Some(scroll) = &screen.scroll {
        let mut parts: Vec<String> = Vec::new();
        if scroll.vertical > 0.5 {
            parts.push(format!("{:.0}% down", scroll.vertical));
        }
        if scroll.horizontal > 0.5 {
            parts.push(format!("{:.0}% right", scroll.horizontal));
        }
        if !parts.is_empty() {
            out.push_str(&format!("\nScroll: {}", parts.join(", ")));
        }
    }
    let entries = indexed(&screen.controls);
    let mut lines: Vec<String> = Vec::new();
    for (id, control) in entries {
        let mut line = format!("#{id} {} \"{}\"", short_kind(&control.kind), control.name);
        if !control.value.is_empty() {
            line.push_str(&format!(" val=\"{}\"", control.value));
        }
        if control.focused {
            line.push_str(" (focused)");
        }
        lines.push(line);
    }
    if !lines.is_empty() {
        out.push_str("\nControls:\n");
        out.push_str(&lines.join("\n"));
    }
    out
}

pub(super) fn answer<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
        .recv_timeout(ANSWER_FOR)
        .map_err(|_| "The window did not answer in time.".to_string())?
}

pub(super) fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

pub(super) fn fold(text: &str) -> String {
    clean(&text.to_lowercase())
}

pub(super) fn pick<'a>(controls: &'a [Control], name: &str) -> Result<&'a Control, String> {
    let entries = indexed(controls);
    if let Some(id) = parse_id(name) {
        if let Some((_, control)) = entries.iter().find(|(index, _)| *index == id) {
            return Ok(control);
        }
        return Err(format!(
            "No visible control with id #{id}. Visible controls: {}.",
            visible(controls)
        ));
    }
    let wanted = fold(name);
    let matches: Vec<(usize, &Control)> = entries
        .iter()
        .filter(|(_, control)| fold(&control.name) == wanted)
        .map(|(id, control)| (*id, *control))
        .collect();
    match matches.len() {
        1 => Ok(matches[0].1),
        0 => Err(format!(
            "No control named \"{name}\" is available. Visible controls: {}.",
            visible(controls)
        )),
        _ => {
            let interactive: Vec<&Control> = matches
                .iter()
                .map(|(_, control)| *control)
                .filter(|control| interactive_kind(&control.kind))
                .collect();
            if interactive.len() == 1 {
                return Ok(interactive[0]);
            }
            let listed: Vec<String> = matches
                .iter()
                .take(4)
                .map(|(id, control)| {
                    format!("#{id} {} \"{}\"", short_kind(&control.kind), control.name)
                })
                .collect();
            Err(format!(
                "More than one control is named \"{name}\": {}. Use the id with click_control(id=...).",
                listed.join(", ")
            ))
        }
    }
}

pub(super) fn visible(controls: &[Control]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for (_, control) in indexed(controls) {
        if !names.iter().any(|name| fold(name) == fold(&control.name)) {
            names.push(control.name.as_str());
        }
        if names.len() >= 8 {
            break;
        }
    }
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

pub fn is_destructive(name: &str) -> bool {
    let folded = crate::desktop::normalize(name);
    let tokens: Vec<&str> = folded
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    DESTRUCTIVE.iter().any(|cue| {
        if is_unspaced(cue) {
            folded.contains(cue)
        } else {
            let cue = crate::desktop::normalize(cue);
            tokens.iter().any(|token| *token == cue)
        }
    }) || DESTRUCTIVE_PHRASES
        .iter()
        .any(|phrase| crate::desktop::has_phrase(&folded, phrase))
}

const DESTRUCTIVE_PHRASES: &[&str] = &[
    "log in",
    "sign in",
    "place order",
    "iniciar sessao",
    "finalizar compra",
];

/// Fields where typing can sign in, prove identity or move money, so the
/// agent asks the person before it types there.
pub fn is_sensitive_field(name: &str) -> bool {
    let folded = crate::desktop::normalize(name);
    if folded.is_empty() {
        return false;
    }
    const WORDS: &[&str] = &[
        "password",
        "passwd",
        "passcode",
        "senha",
        "cvv",
        "cvc",
        "otp",
        "pin",
        "username",
        "login",
        "utilizador",
        "usuario",
        "utilisateur",
        "contrasena",
        "passwort",
        "kennwort",
        "benutzername",
        "kartennummer",
        "sicherheitscode",
        "bestatigungscode",
    ];
    const PHRASES: &[&str] = &[
        "palavra passe",
        "user name",
        "nome de utilizador",
        "nome de usuario",
        "card number",
        "numero do cartao",
        "numero de cartao",
        "verification code",
        "codigo de verificacao",
        "codigo de verificacion",
        "one time code",
        "one time password",
        "security code",
        "codigo de seguranca",
        "codigo de seguridad",
        "numero de tarjeta",
        "mot de passe",
        "nom dutilisateur",
        "numero de carte",
        "code de verification",
        "code de securite",
        "nome utente",
        "numero di carta",
        "codice di verifica",
        "codice di sicurezza",
        "iniciar sessao",
        "sign in",
    ];
    let tokens: Vec<&str> = folded
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    WORDS.iter().any(|word| tokens.contains(word))
        || PHRASES
            .iter()
            .any(|phrase| crate::desktop::has_phrase(&folded, phrase))
}

const ENTER_SEND_EXCEPTIONS: &[&str] = &[
    "search",
    "pesquisa",
    "pesquisar",
    "find",
    "procurar",
    "address",
    "endereco",
    "url",
    "subject",
    "assunto",
    "name",
    "nome",
    "title",
    "titulo",
    "contact",
    "contacto",
    "to",
    "para",
    "cc",
    "bcc",
];

pub fn blocks_enter_send(name: &str) -> bool {
    let folded = crate::desktop::normalize(name);
    ENTER_SEND_EXCEPTIONS
        .iter()
        .any(|cue| crate::desktop::has_phrase(&folded, cue))
}

pub fn is_send_field(name: &str) -> bool {
    if blocks_enter_send(name) {
        return false;
    }
    let folded = crate::desktop::normalize(name);
    const CUES: &[&str] = &[
        "message", "mensagem", "reply", "resposta", "chat", "compose",
    ];
    CUES.iter()
        .any(|cue| crate::desktop::has_phrase(&folded, cue))
}

pub fn is_chat_window(title: &str) -> bool {
    let folded = crate::desktop::normalize(title);
    const APPS: &[&str] = &[
        "whatsapp",
        "telegram",
        "discord",
        "slack",
        "teams",
        "messenger",
        "signal",
        "outlook",
        "gmail",
        "mail",
        "thunderbird",
        "mensagens",
        "messages",
        "chat",
    ];
    APPS.iter()
        .any(|app| crate::desktop::has_phrase(&folded, app))
}

pub(super) fn is_unspaced(cue: &str) -> bool {
    cue.chars().any(|character| {
        ('\u{3040}'..='\u{30ff}').contains(&character)
            || ('\u{4e00}'..='\u{9fff}').contains(&character)
            || ('\u{ac00}'..='\u{d7af}').contains(&character)
    })
}

const DESTRUCTIVE: &[&str] = &[
    "send",
    "login",
    "signin",
    "checkout",
    "submit",
    "delete",
    "remove",
    "erase",
    "discard",
    "pay",
    "buy",
    "purchase",
    "order",
    "close",
    "quit",
    "exit",
    "confirm",
    "unsubscribe",
    "archive",
    "block",
    "report",
    "reset",
    "format",
    "shutdown",
    "restart",
    "install",
    "update",
    "upgrade",
    "allow",
    "accept",
    "decline",
    "reject",
    "cancel",
    "publish",
    "post",
    "share",
    "upload",
    "overwrite",
    "replace",
    "clear",
    "trash",
    "drop",
    "deploy",
    "merge",
    "approve",
    "sign",
    "transfer",
    "withdraw",
    "donate",
    "subscribe",
    "follow",
    "like",
    "ok",
    "okay",
    "yes",
    "continue",
    "proceed",
    "done",
    "apply",
    "finish",
    "save",
    "enviar",
    "entrar",
    "encomendar",
    "submeter",
    "eliminar",
    "apagar",
    "excluir",
    "remover",
    "pagar",
    "comprar",
    "fechar",
    "sair",
    "confirmar",
    "cancelar",
    "publicar",
    "partilhar",
    "compartilhar",
    "arquivar",
    "bloquear",
    "denunciar",
    "repor",
    "reiniciar",
    "instalar",
    "atualizar",
    "aceitar",
    "recusar",
    "transferir",
    "levantar",
    "doar",
    "subscrever",
    "seguir",
    "gostar",
    "sim",
    "continuar",
    "concluir",
    "terminar",
    "finalizar",
    "aplicar",
    "guardar",
    "salvar",
    "borrar",
    "quitar",
    "cerrar",
    "salir",
    "restablecer",
    "actualizar",
    "rechazar",
    "retirar",
    "suscribir",
    "sí",
    "si",
    "finalizar",
    "aplicar",
    "guardar",
    "envoyer",
    "supprimer",
    "effacer",
    "retirer",
    "payer",
    "acheter",
    "fermer",
    "quitter",
    "confirmer",
    "annuler",
    "publier",
    "partager",
    "archiver",
    "bloquer",
    "signaler",
    "réinitialiser",
    "redémarrer",
    "installer",
    "accepter",
    "refuser",
    "transférer",
    "donner",
    "s'abonner",
    "abonner",
    "actualiser",
    "suivre",
    "oui",
    "continuer",
    "terminer",
    "appliquer",
    "enregistrer",
    "sauvegarder",
    "senden",
    "schicken",
    "löschen",
    "entfernen",
    "bezahlen",
    "kaufen",
    "schließen",
    "beenden",
    "bestätigen",
    "abbrechen",
    "veröffentlichen",
    "ja",
    "weiter",
    "fertig",
    "abschließen",
    "anwenden",
    "speichern",
    "sichern",
    "teilen",
    "archivieren",
    "blockieren",
    "melden",
    "zurücksetzen",
    "installieren",
    "aktualisieren",
    "akzeptieren",
    "ablehnen",
    "überweisen",
    "spenden",
    "abonnieren",
    "folgen",
    "invia",
    "inviare",
    "elimina",
    "cancella",
    "cancellare",
    "rimuovi",
    "rimuovere",
    "paga",
    "pagare",
    "compra",
    "comprare",
    "chiudi",
    "chiudere",
    "esci",
    "uscire",
    "conferma",
    "confermare",
    "annulla",
    "annullare",
    "pubblica",
    "condividi",
    "archivia",
    "blocca",
    "segnala",
    "ripristina",
    "riavvia",
    "installa",
    "aggiorna",
    "accetta",
    "rifiuta",
    "trasferisci",
    "dona",
    "iscriviti",
    "segui",
    "sì",
    "si",
    "continua",
    "fine",
    "finisci",
    "applica",
    "salva",
    "verzenden",
    "versturen",
    "verwijderen",
    "wissen",
    "betalen",
    "kopen",
    "sluiten",
    "afsluiten",
    "bevestigen",
    "annuleren",
    "publiceren",
    "delen",
    "archiveren",
    "blokkeren",
    "melden",
    "resetten",
    "herstarten",
    "installeren",
    "bijwerken",
    "accepteren",
    "weigeren",
    "overmaken",
    "doneren",
    "abonneren",
    "volgen",
    "doorgaan",
    "verder",
    "voltooien",
    "toepassen",
    "opslaan",
    "bewaren",
    "wyślij",
    "usuń",
    "usunąć",
    "skasuj",
    "zapłać",
    "kup",
    "kupić",
    "zamknij",
    "wyjdź",
    "potwierdź",
    "anuluj",
    "opublikuj",
    "udostępnij",
    "archiwizuj",
    "zablokuj",
    "zgłoś",
    "zresetuj",
    "zainstaluj",
    "zaktualizuj",
    "zaakceptuj",
    "odrzuć",
    "przelej",
    "przekaż",
    "subskrybuj",
    "obserwuj",
    "tak",
    "dalej",
    "kontynuuj",
    "zakończ",
    "zastosuj",
    "zapisz",
    "отправить",
    "удалить",
    "стереть",
    "оплатить",
    "купить",
    "закрыть",
    "выйти",
    "подтвердить",
    "отменить",
    "опубликовать",
    "поделиться",
    "архивировать",
    "заблокировать",
    "пожаловаться",
    "сбросить",
    "перезапустить",
    "установить",
    "обновить",
    "принять",
    "отклонить",
    "перевести",
    "пожертвовать",
    "подписаться",
    "да",
    "продолжить",
    "готово",
    "завершить",
    "применить",
    "сохранить",
    "надіслати",
    "видалити",
    "стерти",
    "оплатити",
    "купити",
    "закрити",
    "вийти",
    "підтвердити",
    "скасувати",
    "опублікувати",
    "поділитися",
    "архівувати",
    "заблокувати",
    "поскаржитися",
    "скинути",
    "перезапустити",
    "встановити",
    "оновити",
    "прийняти",
    "відхилити",
    "переказати",
    "пожертвувати",
    "підписатися",
    "так",
    "продовжити",
    "готово",
    "завершити",
    "застосувати",
    "зберегти",
    "gönder",
    "sil",
    "kaldır",
    "öde",
    "satın",
    "kapat",
    "çık",
    "onayla",
    "iptal",
    "yayınla",
    "paylaş",
    "arşivle",
    "engelle",
    "bildir",
    "sıfırla",
    "yükle",
    "güncelle",
    "kabul",
    "reddet",
    "bağışla",
    "abone",
    "takip",
    "evet",
    "devam",
    "tamam",
    "bitir",
    "uygula",
    "kaydet",
    "trimite",
    "șterge",
    "sterge",
    "elimină",
    "elimin",
    "plătește",
    "cumpără",
    "închide",
    "ieși",
    "confirmă",
    "anulează",
    "publică",
    "distribuie",
    "arhivează",
    "blochează",
    "raportează",
    "resetează",
    "repornește",
    "instalează",
    "actualizează",
    "acceptă",
    "refuză",
    "transferă",
    "donează",
    "abonează",
    "da",
    "continuă",
    "termină",
    "finalizează",
    "aplică",
    "salvează",
    "küldés",
    "küld",
    "törlés",
    "töröl",
    "fizet",
    "vásárol",
    "bezár",
    "kilép",
    "megerősít",
    "mégse",
    "közzététel",
    "megosztás",
    "archivál",
    "blokkol",
    "jelentés",
    "visszaállít",
    "újraindít",
    "telepít",
    "frissít",
    "elfogad",
    "elutasít",
    "átutal",
    "adományoz",
    "feliratkozik",
    "követ",
    "igen",
    "folytatás",
    "kész",
    "befejezés",
    "alkalmaz",
    "mentés",
    "kirim",
    "hapus",
    "bayar",
    "beli",
    "tutup",
    "keluar",
    "konfirmasi",
    "batal",
    "publikasikan",
    "bagikan",
    "arsipkan",
    "blokir",
    "laporkan",
    "pasang",
    "perbarui",
    "terima",
    "tolak",
    "donasi",
    "berlangganan",
    "ikuti",
    "ya",
    "lanjut",
    "selesai",
    "terapkan",
    "simpan",
    "إرسال",
    "حذف",
    "دفع",
    "شراء",
    "إغلاق",
    "خروج",
    "تأكيد",
    "إلغاء",
    "نشر",
    "مشاركة",
    "أرشفة",
    "حظر",
    "إبلاغ",
    "تثبيت",
    "تحديث",
    "قبول",
    "رفض",
    "تحويل",
    "تبرع",
    "اشتراك",
    "متابعة",
    "نعم",
    "تم",
    "إنهاء",
    "تطبيق",
    "حفظ",
    "भेजें",
    "भेजना",
    "हटाएं",
    "मिटाएं",
    "भुगतान",
    "खरीदें",
    "बंद",
    "पुष्टि",
    "रद्द",
    "प्रकाशित",
    "साझा",
    "संग्रह",
    "ब्लॉक",
    "रिपोर्ट",
    "रीसेट",
    "इंस्टॉल",
    "अपडेट",
    "स्वीकार",
    "अस्वीकार",
    "स्थानांतर",
    "दान",
    "सदस्यता",
    "फ़ॉलो",
    "हाँ",
    "हां",
    "जारी",
    "पूर्ण",
    "सहेजें",
    "लागू",
    "发送",
    "提交",
    "删除",
    "移除",
    "付款",
    "支付",
    "购买",
    "关闭",
    "退出",
    "确认",
    "取消",
    "发布",
    "分享",
    "归档",
    "屏蔽",
    "举报",
    "重置",
    "重启",
    "安装",
    "更新",
    "接受",
    "拒绝",
    "转账",
    "捐赠",
    "订阅",
    "关注",
    "是",
    "好",
    "确定",
    "继续",
    "完成",
    "保存",
    "应用",
    "送信",
    "削除",
    "支払",
    "購入",
    "閉じる",
    "終了",
    "確認",
    "キャンセル",
    "公開",
    "共有",
    "アーカイブ",
    "ブロック",
    "報告",
    "リセット",
    "再起動",
    "インストール",
    "更新",
    "承認",
    "拒否",
    "振込",
    "寄付",
    "登録",
    "フォロー",
    "はい",
    "続行",
    "完了",
    "保存",
    "適用",
    "보내기",
    "전송",
    "삭제",
    "제거",
    "결제",
    "구매",
    "닫기",
    "종료",
    "확인",
    "취소",
    "게시",
    "공유",
    "보관",
    "차단",
    "신고",
    "재설정",
    "설치",
    "업데이트",
    "수락",
    "거부",
    "이체",
    "기부",
    "구독",
    "팔로우",
    "예",
    "네",
    "계속",
    "완료",
    "저장",
    "적용",
];

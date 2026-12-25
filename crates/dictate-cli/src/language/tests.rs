// SPDX-License-Identifier: AGPL-3.0-only
use super::{check_list, detect, guess, split};
fn codes(list: &[&str]) -> Vec<String> {
    list.iter().map(|code| code.to_string()).collect()
}
#[test]
fn a_sentence_is_read_in_the_language_of_its_words() {
    let english = guess(
        "The eight o'clock train leaves from platform three.",
        &codes(&["pt", "en"]),
    );
    assert_eq!(english.map(|guess| guess.language), Some("en".to_string()));
    let portuguese = guess(
        "O comboio das oito parte da plataforma três.",
        &codes(&["pt", "en"]),
    );
    assert_eq!(
        portuguese.map(|guess| guess.language),
        Some("pt".to_string())
    );
}
#[test]
fn a_name_alone_is_not_guessed() {
    assert!(guess("Dictatew", &codes(&["pt", "en"])).is_none());
}
#[test]
fn a_mixed_sentence_keeps_every_language_it_uses() {
    let detection = detect(
        "Abre o bloco de notas and write me a short poem",
        &codes(&["pt", "en"]),
    );
    assert!(detection.languages.contains(&"pt".to_string()));
    assert!(detection.languages.contains(&"en".to_string()));
}
#[test]
fn a_script_names_its_language_without_function_words() {
    let japanese = guess("こんにちは", &codes(&["en", "ja", "pt"]));
    assert_eq!(japanese.map(|guess| guess.language), Some("ja".to_string()));
    let russian = guess("Привет мир", &codes(&["en", "ru", "uk"]));
    assert_eq!(russian.map(|guess| guess.language), Some("ru".to_string()));
    let ukrainian = guess("Привіт світе", &codes(&["en", "ru", "uk"]));
    assert_eq!(
        ukrainian.map(|guess| guess.language),
        Some("uk".to_string())
    );
}
#[test]
fn shared_words_do_not_invent_a_second_language() {
    let pool = codes(&["pt", "es", "fr", "it", "en", "de", "ca", "nl"]);
    let spanish = detect("El gato está aquí", &pool);
    assert_eq!(spanish.languages, codes(&["es"]));
    let portuguese = detect("O gato está aqui", &pool);
    assert_eq!(portuguese.languages, codes(&["pt"]));
    let english = detect("This is a test of the system", &pool);
    assert_eq!(english.languages, codes(&["en"]));
}
#[test]
fn a_list_refuses_a_word_that_is_not_a_code() {
    assert_eq!(
        check_list(&codes(&["PT", "en", "pt"])),
        Ok(codes(&["pt", "en"]))
    );
    assert!(check_list(&codes(&["english"])).is_err());
}
#[test]
fn a_list_refuses_unknown_codes_and_more_than_eight_languages() {
    assert_eq!(
        check_list(&split("pt, en; es")),
        Ok(codes(&["pt", "en", "es"]))
    );
    assert!(check_list(&codes(&["xx"])).is_err());
    let many = codes(&["en", "pt", "es", "fr", "de", "it", "nl", "pl", "sv"]);
    assert!(check_list(&many).is_err());
}
#[test]
fn a_second_script_is_kept_beside_the_main_language() {
    let detection = detect("The meeting is at noon こんにちは", &codes(&["en", "ja"]));
    assert!(detection.languages.contains(&"en".to_string()));
    assert!(detection.languages.contains(&"ja".to_string()));
}

#[test]
fn short_phrases_with_technical_loanwords_keep_the_usual_language() {
    let preferred = vec!["pt".to_string(), "en".to_string()];
    for phrase in [
        "faz deploy",
        "deploy",
        "pull request",
        "abre o ficheiro",
        "faz o commit da branch",
    ] {
        let guess = super::guess(phrase, &preferred).expect("a language");
        assert_eq!(guess.language, "pt", "phrase: {phrase}");
    }
}

#[test]
fn short_phrases_with_english_structure_switch_to_english() {
    let preferred = vec!["pt".to_string(), "en".to_string()];
    for phrase in [
        "where is the error",
        "click continue",
        "open the pull request",
        "write it for me",
    ] {
        let guess = super::guess(phrase, &preferred).expect("a language");
        assert_eq!(guess.language, "en", "phrase: {phrase}");
    }
}

#[test]
fn mixed_portuguese_with_technical_terms_stays_portuguese() {
    let preferred = vec!["pt".to_string(), "en".to_string()];
    let detection = super::detect("faz o deploy da branch e abre o pull request", &preferred);
    let primary = detection.primary.expect("primary");
    assert_eq!(primary.language, "pt");
}

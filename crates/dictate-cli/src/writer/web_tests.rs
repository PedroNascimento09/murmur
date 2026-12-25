// SPDX-License-Identifier: AGPL-3.0-only

use super::{
    check_fetch_url, html_to_text, is_public_v6, matching_passages, parse_bing_images,
    parse_ddg_images, parse_search, parse_vqd, percent_decode, percent_encode, resolve_url,
};

#[test]
fn urls_are_encoded_and_decoded_for_queries() {
    assert_eq!(percent_encode("a b+c"), "a%20b%2Bc");
    assert_eq!(percent_decode("a%20b%2Bc+d"), "a b+c d");
    assert_eq!(
        percent_decode("https%3A%2F%2Fexample.com%2Fpath"),
        "https://example.com/path"
    );
}

#[test]
fn redirect_locations_resolve_against_the_page() {
    assert_eq!(
        resolve_url("https://example.com/a/b", "https://other.test/x"),
        "https://other.test/x"
    );
    assert_eq!(
        resolve_url("https://example.com/a/b", "/next"),
        "https://example.com/next"
    );
    assert_eq!(
        resolve_url("https://example.com/a/b", "//cdn.test/x"),
        "https://cdn.test/x"
    );
    assert_eq!(
        resolve_url("https://example.com/a/b?x=1", "c"),
        "https://example.com/a/c"
    );
}

#[test]
fn private_and_odd_addresses_are_refused() {
    for bad in [
        "file:///C:/secret.txt",
        "ftp://example.com/file",
        "http://127.0.0.1/",
        "http://localhost/",
        "http://[::1]/",
        "http://10.0.0.5/",
        "http://192.168.1.1/",
        "http://169.254.169.254/latest/meta-data",
        "http://100.64.0.1/",
        "http://[64:ff9b::a9fe:a9fe]/",
        "http://[2002:a9fe:a9fe::1]/",
        "http://[2001:db8::1]/",
        "http://intranet/",
        "https://user:pass@example.com/",
        "https://example.com/a b",
    ] {
        assert!(check_fetch_url(bad).is_err(), "{bad} should be refused");
    }
    assert_eq!(
        check_fetch_url("https://93.184.216.34/page").unwrap(),
        "https://93.184.216.34/page"
    );
    assert!(!is_public_v6("64:ff9b::808:808".parse().unwrap()));
    assert!(!is_public_v6("2002:808:808::1".parse().unwrap()));
    assert!(!is_public_v6("2001:db8::1".parse().unwrap()));
    assert!(is_public_v6("2606:4700:4700::1111".parse().unwrap()));
}

#[test]
fn search_results_parse_from_both_duckduckgo_layouts() {
    let html = r##"<div class="result"><h2><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fquotes&amp;rut=x">Famous <b>Quotes</b></a></h2><a class="result__snippet" href="#">A page of &quot;exact&quot; words.</a></div>"##;
    let hits = parse_search(html);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Famous Quotes");
    assert_eq!(hits[0].url, "https://example.com/quotes");
    assert_eq!(hits[0].snippet, "A page of \"exact\" words.");
    let lite = r#"<a rel="nofollow" href="https://example.org/a" class='result-link'>Example</a><td class='result-snippet'>Short <b>text</b></td>"#;
    let hits = parse_search(lite);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].url, "https://example.org/a");
    assert_eq!(hits[0].snippet, "Short text");
}

#[test]
fn image_results_parse_from_bing_and_duckduckgo() {
    let bing = r#"<a m="{&quot;murl&quot;:&quot;https://example.com/a.jpg&quot;}"></a><a m="{&quot;murl&quot;:&quot;https://example.com/b.png&quot;}"></a><a m="{&quot;murl&quot;:&quot;https://example.com/a.jpg&quot;}"></a>"#;
    assert_eq!(
        parse_bing_images(bing),
        vec![
            "https://example.com/a.jpg".to_string(),
            "https://example.com/b.png".to_string()
        ]
    );
    let html = r#"<script>vqd="4-1234567890-abcdef";</script>"#;
    assert_eq!(parse_vqd(html).as_deref(), Some("4-1234567890-abcdef"));
    let json = r#"{"results":[{"image":"https://example.com/c.jpg"},{"image":"https://example.com/d.jpg"}]}"#;
    assert_eq!(
        parse_ddg_images(json),
        vec![
            "https://example.com/c.jpg".to_string(),
            "https://example.com/d.jpg".to_string()
        ]
    );
}

#[test]
fn pages_become_clean_text_with_their_title() {
    let html = r#"<html><head><title>Quotes &amp; Notes</title><style>body{color:red}</style><script>alert(1)</script></head><body><h1>Quotes</h1><p>First   line.</p><p>Second &quot;line&quot;.</p><!-- hidden --><noscript>no</noscript></body></html>"#;
    let (title, text) = html_to_text(html);
    assert_eq!(title, "Quotes & Notes");
    assert_eq!(text, "Quotes\nFirst line.\nSecond \"line\".");
    assert!(!text.contains("alert"));
    assert!(!text.contains("hidden"));
}

#[test]
fn matching_passages_keep_the_closest_paragraphs() {
    let text = "Intro line about nothing.\nA quote says the sea is deep and calm.\nAnother line about ships.\nThe sea is deep, said the sailor.";
    let result = matching_passages(text, "sea is deep", 2);
    assert!(result.contains("The sea is deep, said the sailor."));
    assert!(result.contains("A quote says the sea is deep and calm."));
    assert!(!result.contains("Intro line"));
}

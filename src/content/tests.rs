use super::*;
use randomness::{ChaCha20Rng, RngExt, SeedableRng, make_true_rng};
use rstest::rstest;

#[rstest]
#[case(31)]
#[case(make_true_rng().random())]
#[trace]
fn all_types(#[case] seed: u64) {
    let suffix = ChaCha20Rng::seed_from_u64(seed).random::<u16>();
    let first = format!("Person{suffix}");
    let mut f: Fields = [
        ("First name", first.as_str()),
        ("Website URL", "https://example.org/a"),
        ("Email address", "a@example.org"),
        ("Phone number", "+1 (234)"),
        ("Message", "x & y"),
        ("Network name", "A;B"),
        ("Password", "key"),
        ("Security", "WPA"),
        ("Version", "3.0"),
        ("Address", "New York"),
        ("Action", "Profile"),
        ("Profile URL or tweet", "https://x.com/a"),
        ("Event title", "Meeting"),
        ("Start", "2026-12-01T10:30"),
        ("End", "2026-12-01T11:30"),
        ("Wallet address", "abc"),
        ("Currency", "Bitcoin"),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect();
    for (kind, prefix) in Kind::all().zip([
        "text",
        "https://",
        "mailto:a@example.org?",
        "tel:+1234",
        "sms:+1234?body=x%20%26%20y",
        "WIFI:T:WPA;S:A\\;B;",
        "BEGIN:VCARD\r\n",
        "MECARD:N:",
        "https://www.google.com/maps/search/?api=1&query=New%20York",
        "https://example.org/a",
        "https://x.com/a",
        "https://example.org/a",
        "BEGIN:VCALENDAR\r\n",
        "bitcoin:abc",
    ]) {
        assert!(
            encode(kind, "text", &f).unwrap().starts_with(prefix),
            "{kind:?}"
        );
    }
    f.insert("Currency".into(), "Ethereum".into());
    f.insert("Amount".into(), "0.01".into());
    assert_eq!(
        encode(Kind::Cryptocurrency, "", &f).unwrap(),
        "ethereum:abc?value=10000000000000000"
    );
    f.insert("Currency".into(), "Solana".into());
    let recipient = "7YttLkHDoNj9wyDur5yB6F1AFxMeZTqFT2pe7TgELbBc";
    f.insert("Wallet address".into(), recipient.into());
    f.insert("Amount".into(), "0.000000001".into());
    assert_eq!(
        encode(Kind::Cryptocurrency, "", &f).unwrap(),
        format!("solana:{recipient}?amount=0.000000001")
    );
    f.insert("Amount".into(), "0.0000000001".into());
    assert!(encode(Kind::Cryptocurrency, "", &f).is_err());
    f.remove("Amount");
    assert_eq!(
        encode(Kind::Cryptocurrency, "", &f).unwrap(),
        format!("solana:{recipient}")
    );
    f.insert("Currency".into(), "Monero (XMR)".into());
    let recipient = "4".to_owned() + &"A".repeat(94);
    f.insert("Wallet address".into(), recipient.clone());
    assert_eq!(
        encode(Kind::Cryptocurrency, "", &f).unwrap(),
        format!("monero:{recipient}")
    );
    f.insert("Amount".into(), "0.000000000001".into());
    assert_eq!(
        encode(Kind::Cryptocurrency, "", &f).unwrap(),
        format!("monero:{recipient}?tx_amount=0.000000000001")
    );
    f.insert("Amount".into(), "0.0000000000001".into());
    assert!(encode(Kind::Cryptocurrency, "", &f).is_err());
    f.insert("Latitude".into(), "NaN".into());
    assert!(encode(Kind::Location, "", &f).is_err());
}

#[rstest]
#[case("example.com", "https://example.com")]
#[case("  a.dev  ", "https://a.dev")]
#[case("HTTP://Example.com", "HTTP://Example.com")]
#[case("https://x.dev/path?q=1", "https://x.dev/path?q=1")]
#[case("ftp://example.com", "ftp://example.com")]
#[case("FTP://Example.com", "FTP://Example.com")]
fn url_smoothing_mirrors_the_encode_rule(#[case] given: &str, #[case] want: &str) {
    assert_eq!(smoothed(given), want);
}

#[test]
fn explicit_schemes_pass_through_and_validate() {
    let mut f = Fields::new();
    f.insert("Website URL".into(), "ftp://example.com".into());
    assert_eq!(
        encode(Kind::Website, "", &f).unwrap(),
        "ftp://example.com".to_owned()
    );
    f.insert("Website URL".into(), "FTP://Example.com".into());
    assert_eq!(
        encode(Kind::Website, "", &f).unwrap(),
        "FTP://Example.com".to_owned()
    );
    for bad in ["a b://example.com", "://example.com", "https://"] {
        f.insert("Website URL".into(), bad.into());
        assert!(encode(Kind::Website, "", &f).is_err(), "{bad}");
    }
}

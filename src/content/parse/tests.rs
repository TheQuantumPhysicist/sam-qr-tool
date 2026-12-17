use super::classify;
use randomness::{ChaCha20Rng, RngExt, SeedableRng, make_true_rng};
use rstest::rstest;

fn kind_of(text: &str) -> String {
    classify(text).kind.as_ref().to_owned()
}

// The value of one labeled field, if the classification carries it.
fn field_of(text: &str, label: &str) -> String {
    classify(text)
        .fields
        .into_iter()
        .find(|(k, _)| k == label)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

fn field_count(text: &str) -> usize {
    classify(text).fields.len()
}

#[test]
fn website_and_plain_text() {
    assert_eq!(kind_of("https://example.com/pay?x=1"), "Website");
    assert_eq!(kind_of("http://insecure.example"), "Website");
    assert_eq!(field_count("https://example.com"), 0);
    assert_eq!(kind_of("hello world"), "Plain text");
    assert_eq!(kind_of("  padded text  "), "Plain text");
    assert_eq!(kind_of(""), "Plain text");
}

#[test]
fn payment_schemes_carry_the_address_and_fields() {
    let scanned = classify("bitcoin:1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH?amount=0.001&label=tip");
    assert_eq!(scanned.kind.as_ref(), "Bitcoin payment request");
    assert_eq!(scanned.fields.len(), 3);
    assert_eq!(
        field_of(
            "bitcoin:1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH?amount=0.001&label=tip",
            "Address"
        ),
        "1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH"
    );
    assert_eq!(
        field_of(
            "bitcoin:1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH?amount=0.001&label=tip",
            "Amount"
        ),
        "0.001"
    );
    assert_eq!(
        field_of(
            "bitcoin:1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH?amount=0.001&label=tip",
            "Label"
        ),
        "tip"
    );
    let monero = classify("monero:4A5B6C7D8E?tx_amount=12.5");
    assert_eq!(monero.kind.as_ref(), "Monero payment request");
    assert_eq!(
        field_of("monero:4A5B6C7D8E?tx_amount=12.5", "Amount"),
        "12.5"
    );
    assert_eq!(
        kind_of("ethereum:0xabc?value=100"),
        "Ethereum payment request"
    );
    assert_eq!(
        kind_of("solana:9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin"),
        "Solana payment request"
    );
    assert_eq!(
        kind_of("bitcoincash:qqqqqq"),
        "Bitcoin Cash payment request"
    );
    assert_eq!(kind_of("litecoin:LY1abc"), "Litecoin payment request");
    // Address case must survive: base58 is case-sensitive.
    let raw = "bitcoin:1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH";
    assert_eq!(
        field_of(raw, "Address"),
        "1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH"
    );
    // Unknown query keys are ignored, not shown.
    assert_eq!(
        field_count("bitcoin:1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH?extra=1"),
        1
    );
}

#[test]
fn bare_address_shapes_recognized() {
    // The user's screenshot case: a raw legacy Bitcoin address, no scheme.
    assert_eq!(
        kind_of("33JmhSVWYZfmyqoJYatWCwSfqAVLQdXXGW"),
        "Bitcoin address"
    );
    assert_eq!(field_count("33JmhSVWYZfmyqoJYatWCwSfqAVLQdXXGW"), 0);
    assert_eq!(
        kind_of("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"),
        "Bitcoin address"
    );
    assert_eq!(
        kind_of("0x71C7656EC7ab88b098defB751B7401B5f6d8976F"),
        "Ethereum address"
    );
    let monero = format!("4{}B", "A".repeat(93));
    assert_eq!(kind_of(&monero), "Monero address");
    assert_eq!(
        kind_of("9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin"),
        "Solana address"
    );
    // Rejected by length (under 26) and the embedded space; note base58
    // includes lowercase, so length and the leading digit carry the shape.
    assert_eq!(kind_of("33jmhsvwy zfmq"), "Plain text");
    // Wrong lengths fall through.
    assert_eq!(kind_of("3short"), "Plain text");
    assert_eq!(kind_of("0x123"), "Plain text");
}

#[test]
fn wifi_fields_parse_with_escapes() {
    let scanned = classify("WIFI:T:WPA;S:My Net;P:pass;H:false;;");
    assert_eq!(scanned.kind.as_ref(), "Wi-Fi network");
    assert_eq!(
        field_of("WIFI:T:WPA;S:My Net;P:pass;H:false;;", "SSID"),
        "My Net"
    );
    assert_eq!(
        field_of("WIFI:T:WPA;S:My Net;P:pass;H:false;;", "Security"),
        "WPA"
    );
    assert_eq!(
        field_of("WIFI:T:WPA;S:My Net;P:pass;H:false;;", "Password"),
        "pass"
    );
    // Escaped separators stay inside the value.
    assert_eq!(
        field_of(r"WIFI:T:WPA;S:back\;yard;P:pa\;ss;;", "SSID"),
        r"back;yard"
    );
    assert_eq!(
        field_of(r"WIFI:T:WPA;S:back\;yard;P:pa\;ss;;", "Password"),
        r"pa;ss"
    );
    // Open networks have no password field.
    assert_eq!(field_count("WIFI:T:nopass;S:Free;;"), 2);
    assert_eq!(field_of("WIFI:T:nopass;S:Free;;", "SSID"), "Free");
}

#[test]
fn contact_and_calendar_payloads() {
    let vcard = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada Lovelace\r\nN:Lovelace;Ada;;;\r\nEND:VCARD";
    assert_eq!(classify(vcard).kind.as_ref(), "Contact card");
    assert_eq!(field_of(vcard, "Name"), "Ada Lovelace");
    // N: fallback when FN is missing.
    let n_only = "BEGIN:VCARD\r\nN:Lovelace;Ada;;;\r\nEND:VCARD";
    assert_eq!(field_of(n_only, "Name"), "Lovelace, Ada");
    let mecard = "MECARD:N:Doe,John;TEL:13075551212;";
    assert_eq!(classify(mecard).kind.as_ref(), "Contact card");
    assert_eq!(field_of(mecard, "Name"), "Doe,John");
    let event = "BEGIN:VCALENDAR\r\nSUMMARY:Standup meeting\r\nEND:VCALENDAR";
    assert_eq!(classify(event).kind.as_ref(), "Calendar event");
    assert_eq!(field_of(event, "Summary"), "Standup meeting");
}

#[test]
fn email_phone_sms_location() {
    let scanned = classify("mailto:user@example.com?subject=Hi&body=Yo");
    assert_eq!(scanned.kind.as_ref(), "Email message");
    assert_eq!(scanned.fields.len(), 3);
    assert_eq!(
        field_of("mailto:user@example.com?subject=Hi&body=Yo", "To"),
        "user@example.com"
    );
    assert_eq!(
        field_of("mailto:user@example.com?subject=Hi&body=Yo", "Subject"),
        "Hi"
    );
    assert_eq!(
        field_of("mailto:user@example.com?subject=Hi&body=Yo", "Body"),
        "Yo"
    );
    assert_eq!(
        field_of("mailto:user@example.com", "To"),
        "user@example.com"
    );
    assert_eq!(kind_of("tel:+15551234567"), "Phone number");
    assert_eq!(field_of("tel:+15551234567", "Number"), "+15551234567");
    let sms = classify("sms:+15551234567?body=hello%20there");
    assert_eq!(sms.kind.as_ref(), "SMS message");
    assert_eq!(
        field_of("sms:+15551234567?body=hello%20there", "To"),
        "+15551234567"
    );
    assert_eq!(
        field_of("sms:+15551234567?body=hello%20there", "Message"),
        "hello%20there"
    );
    let smsto = classify("smsto:+15551234567:hello there");
    assert_eq!(smsto.kind.as_ref(), "SMS message");
    assert_eq!(
        field_of("smsto:+15551234567:hello there", "To"),
        "+15551234567"
    );
    assert_eq!(
        field_of("smsto:+15551234567:hello there", "Message"),
        "hello there"
    );
    assert_eq!(kind_of("geo:52.1,4.9"), "Map location");
    assert_eq!(field_of("geo:52.1,4.9", "Coordinates"), "52.1,4.9");
}

#[rstest]
#[case(1)]
#[case(2)]
#[case(make_true_rng().random())]
#[trace]
fn randomized_input_never_panics(#[case] seed: u64) {
    // Open input space: any byte soup must classify into a known kind without
    // panicking, especially multi-byte chars across the prefix-cut indexes.
    let pieces = [
        "BEGIN:VCARD\r\n",
        "BEGIN:VCALENDAR\r\n",
        "MECARD:",
        "WIFI:S:",
        "bitcoin:",
        "monero:",
        "FN:",
        "N:",
        "SUMMARY:",
        "\u{e9}",
        "\u{20ac}",
        ":",
        ";",
        "?",
        "3",
        "bc1",
        "a",
    ];
    let mut rng = ChaCha20Rng::seed_from_u64(seed);
    for _ in 0..64 {
        let mut text = String::new();
        for _ in 0..(rng.random::<u64>() % 24) {
            let pick = usize::try_from(rng.random::<u64>() % u64::try_from(pieces.len()).unwrap())
                .unwrap();
            text.push_str(pieces[pick]);
        }
        let _ = classify(&text);
    }
}

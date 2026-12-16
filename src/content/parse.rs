// Pure classification of scanned payloads: known URI schemes and common bare
// address shapes get a human-readable kind plus a field summary. The formats
// mirror the encoder in this module. No regex: hand-coded shape predicates
// with explicit length bounds and allowed character sets.

/// The scanned payload's type and its labeled fields, ready for a
/// structured display ("Type: ..." plus one row per field).
pub struct Scanned {
    pub kind: String,
    pub fields: Vec<(String, String)>,
}

impl Scanned {
    fn new(kind: &str, fields: Vec<(&str, String)>) -> Self {
        Self {
            kind: kind.to_owned(),
            fields: fields
                .into_iter()
                .map(|(label, value)| (label.to_owned(), value))
                .collect(),
        }
    }
}

// (scheme, query key carrying the amount, display coin) — mirrors the
// Cryptocurrency encoder.
const PAYMENT_SCHEMES: &[(&str, &str, &str)] = &[
    ("bitcoin", "amount", "Bitcoin"),
    ("bitcoincash", "amount", "Bitcoin Cash"),
    ("litecoin", "amount", "Litecoin"),
    ("solana", "amount", "Solana"),
    ("monero", "tx_amount", "Monero"),
    ("ethereum", "value", "Ethereum"),
];

const BASE58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const BECH32: &str = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";
const HEX: &str = "0123456789abcdefABCDEF";

fn only_chars(text: &str, allowed: &str) -> bool {
    text.bytes().all(|b| allowed.as_bytes().contains(&b))
}

// ASCII-case-insensitive prefix test that cannot panic: a multi-byte char
// straddling the cut is simply a non-match, never a slice panic.
fn ascii_prefix_matches(line: &str, prefix: &str) -> bool {
    match line.as_bytes().get(..prefix.len()) {
        Some(bytes) => bytes.eq_ignore_ascii_case(prefix.as_bytes()),
        None => false,
    }
}

/// Classify a scanned string. Open-ended text input: every unmatched shape
/// falls through to plain text.
pub fn classify(text: &str) -> Scanned {
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    let upper = trimmed.to_ascii_uppercase();

    for (scheme, amount_key, coin) in PAYMENT_SCHEMES {
        // The scheme is ASCII, so slicing the original at scheme.len() + 1
        // stays on a char boundary and keeps the address's original case.
        if lower.starts_with(scheme)
            && trimmed.len() > scheme.len() + 1
            && trimmed.as_bytes().get(scheme.len()) == Some(&b':')
        {
            let rest = &trimmed[scheme.len() + 1..];
            return payment(rest, amount_key, coin);
        }
    }
    if lower.starts_with("wifi:") {
        return wifi(&trimmed["wifi:".len()..]);
    }
    if lower.starts_with("mailto:") {
        let (to, params) = query(&trimmed["mailto:".len()..]);
        let mut fields = vec![("To", to.to_owned())];
        for (key, value) in &params {
            match key.as_str() {
                "subject" => fields.push(("Subject", value.to_owned())),
                "body" => fields.push(("Body", value.to_owned())),
                _ => (),
            }
        }
        return Scanned::new("Email message", fields);
    }
    if lower.starts_with("tel:") {
        return Scanned::new(
            "Phone number",
            vec![("Number", trimmed["tel:".len()..].trim().to_owned())],
        );
    }
    if lower.starts_with("sms:") {
        // The encoder emits sms:{number}?body={message}.
        let (number, params) = query(&trimmed["sms:".len()..]);
        let mut fields = vec![("To", number.to_owned())];
        for (key, value) in &params {
            if key == "body" {
                fields.push(("Message", value.to_owned()));
            }
        }
        return Scanned::new("SMS message", fields);
    }
    if lower.starts_with("smsto:") {
        let rest = &trimmed["smsto:".len()..];
        return match rest.split_once(':') {
            Some((number, message)) => Scanned::new(
                "SMS message",
                vec![("To", number.to_owned()), ("Message", message.to_owned())],
            ),
            None => Scanned::new("SMS message", vec![("To", rest.to_owned())]),
        };
    }
    if lower.starts_with("geo:") {
        return Scanned::new(
            "Map location",
            vec![("Coordinates", trimmed["geo:".len()..].to_owned())],
        );
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Scanned::new("Website", Vec::new());
    }
    if upper.starts_with("BEGIN:VCARD") {
        return vcard(trimmed);
    }
    if upper.starts_with("BEGIN:VCALENDAR") {
        return summary_line(trimmed, "SUMMARY:", "Calendar event", "Summary");
    }
    if upper.starts_with("MECARD:") {
        // MeCard fields are ';'-separated segments; N: holds the name.
        for segment in trimmed["MECARD:".len()..].split(';') {
            if ascii_prefix_matches(segment, "N:") {
                return Scanned::new("Contact card", vec![("Name", segment[2..].to_owned())]);
            }
        }
        return Scanned::new("Contact card", Vec::new());
    }
    if let Some(kind) = bare_address(trimmed) {
        // The raw string is the address itself; the field already shows it.
        return Scanned::new(kind, Vec::new());
    }
    Scanned::new("Plain text", Vec::new())
}

fn payment(rest: &str, amount_key: &str, coin: &str) -> Scanned {
    let (addr, params) = match rest.split_once('?') {
        Some((addr, query)) => (addr, Some(query)),
        None => (rest, None),
    };
    let mut fields = vec![("Address", addr.to_owned())];
    for pair in params.unwrap_or_default().split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            let name = if key == amount_key {
                "Amount"
            } else {
                match key {
                    "label" => "Label",
                    "message" => "Message",
                    _ => continue,
                }
            };
            fields.push((name, value.to_owned()));
        }
    }
    Scanned::new(&format!("{coin} payment request"), fields)
}

// Splits an address from its query string and the query into key/value pairs.
fn query(rest: &str) -> (&str, Vec<(String, String)>) {
    match rest.split_once('?') {
        None => (rest, Vec::new()),
        Some((head, tail)) => (
            head,
            tail.split('&')
                .filter_map(|pair| pair.split_once('='))
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect(),
        ),
    }
}

// WIFI:T:auth;S:ssid;P:pass;H:hidden;; with backslash-escaped separators.
fn wifi(rest: &str) -> Scanned {
    let mut ssid = String::new();
    let mut security = String::new();
    let mut password = String::new();
    let mut hidden = String::new();
    let mut key = ' ';
    let mut value = String::new();
    let mut in_key = true;
    let mut escaped = false;
    for c in rest.chars() {
        if escaped {
            value.push(c);
            escaped = false;
        } else {
            match c {
                '\\' => escaped = true,
                ':' if in_key => in_key = false,
                ';' => {
                    match key {
                        'S' => ssid = value.clone(),
                        'T' => security = value.clone(),
                        'P' => password = value.clone(),
                        'H' => hidden = value.clone(),
                        // The spec fixes the key set; unknown keys are ignored.
                        _ => (),
                    }
                    value.clear();
                    in_key = true;
                    // Trailing ";;" segments must not clobber stored fields.
                    key = ' ';
                }
                c if in_key => key = c,
                c => value.push(c),
            }
        }
    }
    let mut fields = vec![("SSID", ssid)];
    if !security.is_empty() {
        fields.push(("Security", security));
    }
    if !password.is_empty() {
        fields.push(("Password", password));
    }
    if hidden == "true" {
        fields.push(("Hidden", "yes".to_owned()));
    }
    Scanned::new("Wi-Fi network", fields)
}

// First line matching the prefix decides the summary; used for vCalendar.
fn summary_line(text: &str, prefix: &str, kind: &str, label: &str) -> Scanned {
    for line in text.lines() {
        if ascii_prefix_matches(line, prefix) {
            let value = line[prefix.len()..].trim();
            return Scanned::new(kind, vec![(label, value.replace(',', ", "))]);
        }
    }
    Scanned::new(kind, Vec::new())
}

fn vcard(text: &str) -> Scanned {
    // FN: is the display name; N: (family;given) is the fallback.
    let mut name = None;
    for line in text.lines() {
        if ascii_prefix_matches(line, "FN:") {
            return Scanned::new("Contact card", vec![("Name", line[3..].trim().to_owned())]);
        }
        if name.is_none() && ascii_prefix_matches(line, "N:") {
            name = Some(
                line[2..]
                    .trim()
                    .replace(';', ", ")
                    .trim_end_matches(", ")
                    .to_owned(),
            );
        }
    }
    Scanned::new(
        "Contact card",
        name.map(|n| vec![("Name", n)]).unwrap_or_default(),
    )
}

// Bare cryptocurrency addresses, most specific shape first.
fn bare_address(text: &str) -> Option<&'static str> {
    if let Some(data) = text.strip_prefix("bc1")
        && (14..=90).contains(&text.len())
        && only_chars(data, BECH32)
    {
        return Some("Bitcoin address");
    }
    if text.len() == 42 && text.starts_with("0x") && only_chars(&text[2..], HEX) {
        return Some("Ethereum address");
    }
    if text.len() == 95 && text.starts_with('4') && only_chars(text, BASE58) {
        return Some("Monero address");
    }
    if text.len() >= 26
        && text.len() <= 34
        && (text.starts_with('1') || text.starts_with('3'))
        && only_chars(text, BASE58)
    {
        return Some("Bitcoin address");
    }
    if (32..=44).contains(&text.len()) && only_chars(text, BASE58) {
        return Some("Solana address");
    }
    None
}

#[cfg(test)]
mod tests;

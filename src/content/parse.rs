// Pure classification of scanned payloads: known URI schemes and common bare
// address shapes get a human-readable kind plus a field summary. The formats
// mirror the encoder in this module. No regex: hand-coded shape predicates
// with explicit length bounds and allowed character sets.

/// The closed set of scanned payload kinds; strum serializes each to its
/// display string, so classification cannot emit a typo'd label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr)]
pub enum ScannedKind {
    #[strum(serialize = "Website")]
    Website,
    #[strum(serialize = "Email message")]
    EmailMessage,
    #[strum(serialize = "Phone number")]
    PhoneNumber,
    #[strum(serialize = "SMS message")]
    SmsMessage,
    #[strum(serialize = "Map location")]
    MapLocation,
    #[strum(serialize = "Wi-Fi network")]
    WiFiNetwork,
    #[strum(serialize = "Contact card")]
    ContactCard,
    #[strum(serialize = "Calendar event")]
    CalendarEvent,
    #[strum(serialize = "Bitcoin address")]
    BitcoinAddress,
    #[strum(serialize = "Ethereum address")]
    EthereumAddress,
    #[strum(serialize = "Monero address")]
    MoneroAddress,
    #[strum(serialize = "Solana address")]
    SolanaAddress,
    #[strum(serialize = "Bitcoin payment request")]
    BitcoinPaymentRequest,
    #[strum(serialize = "Bitcoin Cash payment request")]
    BitcoinCashPaymentRequest,
    #[strum(serialize = "Ethereum payment request")]
    EthereumPaymentRequest,
    #[strum(serialize = "Litecoin payment request")]
    LitecoinPaymentRequest,
    #[strum(serialize = "Solana payment request")]
    SolanaPaymentRequest,
    #[strum(serialize = "Monero payment request")]
    MoneroPaymentRequest,
    #[strum(serialize = "Plain text")]
    PlainText,
}

impl ScannedKind {
    fn payment(currency: super::Currency) -> ScannedKind {
        match currency {
            super::Currency::Bitcoin => Self::BitcoinPaymentRequest,
            super::Currency::BitcoinCash => Self::BitcoinCashPaymentRequest,
            super::Currency::Ethereum => Self::EthereumPaymentRequest,
            super::Currency::Litecoin => Self::LitecoinPaymentRequest,
            super::Currency::Solana => Self::SolanaPaymentRequest,
            super::Currency::Monero => Self::MoneroPaymentRequest,
        }
    }
}

/// The scanned payload's type and its labeled fields, ready for a
/// structured display ("Type: ..." plus one row per field).
pub struct Scanned {
    pub kind: ScannedKind,
    pub fields: Vec<(String, String)>,
}

impl Scanned {
    fn new(kind: ScannedKind, fields: Vec<(&str, String)>) -> Self {
        Self {
            kind,
            fields: fields
                .into_iter()
                .map(|(label, value)| (label.to_owned(), value))
                .collect(),
        }
    }
}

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

    for currency in super::Currency::all() {
        let (scheme, amount_key, _) = currency.spec();
        // The scheme is ASCII, so slicing the original at scheme.len() + 1
        // stays on a char boundary and keeps the address's original case.
        if lower.starts_with(scheme)
            && trimmed.len() > scheme.len() + 1
            && trimmed.as_bytes().get(scheme.len()) == Some(&b':')
        {
            let rest = &trimmed[scheme.len() + 1..];
            return payment(rest, amount_key, currency);
        }
    }
    if lower.starts_with("wifi:") {
        return wifi(&trimmed["wifi:".len()..]);
    }
    if lower.starts_with("mailto:") {
        let (to, params) = query(&trimmed["mailto:".len()..]);
        let mut fields = vec![("To", to.to_owned())];
        if let Some(subject) = take(&params, "subject") {
            fields.push(("Subject", subject.to_owned()));
        }
        if let Some(body) = take(&params, "body") {
            fields.push(("Body", body.to_owned()));
        }
        return Scanned::new(ScannedKind::EmailMessage, fields);
    }
    if lower.starts_with("tel:") {
        return Scanned::new(
            ScannedKind::PhoneNumber,
            vec![("Number", trimmed["tel:".len()..].trim().to_owned())],
        );
    }
    if lower.starts_with("sms:") {
        // The encoder emits sms:{number}?body={message}.
        let (number, params) = query(&trimmed["sms:".len()..]);
        let mut fields = vec![("To", number.to_owned())];
        if let Some(body) = take(&params, "body") {
            fields.push(("Message", body.to_owned()));
        }
        return Scanned::new(ScannedKind::SmsMessage, fields);
    }
    if lower.starts_with("smsto:") {
        let rest = &trimmed["smsto:".len()..];
        return match rest.split_once(':') {
            Some((number, message)) => Scanned::new(
                ScannedKind::SmsMessage,
                vec![("To", number.to_owned()), ("Message", message.to_owned())],
            ),
            None => Scanned::new(ScannedKind::SmsMessage, vec![("To", rest.to_owned())]),
        };
    }
    if lower.starts_with("geo:") {
        return Scanned::new(
            ScannedKind::MapLocation,
            vec![("Coordinates", trimmed["geo:".len()..].to_owned())],
        );
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Scanned::new(ScannedKind::Website, Vec::new());
    }
    if upper.starts_with("BEGIN:VCARD") {
        return vcard(trimmed);
    }
    if upper.starts_with("BEGIN:VCALENDAR") {
        return summary_line(trimmed, "SUMMARY:", ScannedKind::CalendarEvent, "Summary");
    }
    if upper.starts_with("MECARD:") {
        // MeCard fields are ';'-separated segments; N: holds the name.
        for segment in trimmed["MECARD:".len()..].split(';') {
            if ascii_prefix_matches(segment, "N:") {
                return Scanned::new(
                    ScannedKind::ContactCard,
                    vec![("Name", segment[2..].to_owned())],
                );
            }
        }
        return Scanned::new(ScannedKind::ContactCard, Vec::new());
    }
    if let Some(kind) = bare_address(trimmed) {
        // The raw string is the address itself; the field already shows it.
        return Scanned::new(kind, Vec::new());
    }
    Scanned::new(ScannedKind::PlainText, Vec::new())
}

fn payment(rest: &str, amount_key: &str, currency: super::Currency) -> Scanned {
    let (addr, params) = query(rest);
    let mut fields = vec![("Address", addr.to_owned())];
    for (key, value) in &params {
        let name = if key == amount_key {
            "Amount"
        } else {
            match key.as_str() {
                "label" => "Label",
                "message" => "Message",
                _ => continue,
            }
        };
        fields.push((name, value.to_owned()));
    }
    Scanned::new(ScannedKind::payment(currency), fields)
}

// The one query-key lookup both the mailto and sms scanners share.
fn take<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, value)| value.as_str())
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
    // The WIFI spec fixes the key set; unknown keys are ignored, and a
    // None key commits nothing (so trailing ";;" cannot clobber fields).
    #[derive(Clone, Copy)]
    enum Slot {
        S,
        T,
        P,
        H,
    }
    fn slot(c: char) -> Option<Slot> {
        match c {
            'S' => Some(Slot::S),
            'T' => Some(Slot::T),
            'P' => Some(Slot::P),
            'H' => Some(Slot::H),
            _ => None,
        }
    }
    let mut ssid = String::new();
    let mut security = String::new();
    let mut password = String::new();
    let mut hidden = String::new();
    let mut key: Option<Slot> = None;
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
                    match key.take() {
                        Some(Slot::S) => ssid = value.clone(),
                        Some(Slot::T) => security = value.clone(),
                        Some(Slot::P) => password = value.clone(),
                        Some(Slot::H) => hidden = value.clone(),
                        None => (),
                    }
                    value.clear();
                    in_key = true;
                }
                c if in_key => key = slot(c),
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
    Scanned::new(ScannedKind::WiFiNetwork, fields)
}

// First line matching the prefix decides the summary; used for vCalendar.
fn summary_line(text: &str, prefix: &str, kind: ScannedKind, label: &str) -> Scanned {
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
    let name = text
        .lines()
        .find(|line| ascii_prefix_matches(line, "FN:"))
        .map(|line| line[3..].trim().to_owned())
        .or_else(|| {
            text.lines()
                .find(|line| ascii_prefix_matches(line, "N:"))
                .map(|line| {
                    line[2..]
                        .trim()
                        .replace(';', ", ")
                        .trim_end_matches(", ")
                        .to_owned()
                })
        });
    Scanned::new(
        ScannedKind::ContactCard,
        name.map(|n| vec![("Name", n)]).unwrap_or_default(),
    )
}

// Bare cryptocurrency addresses, most specific shape first.
fn bare_address(text: &str) -> Option<ScannedKind> {
    if let Some(data) = text.strip_prefix("bc1")
        && (14..=90).contains(&text.len())
        && only_chars(data, BECH32)
    {
        return Some(ScannedKind::BitcoinAddress);
    }
    if text.len() == 42 && text.starts_with("0x") && only_chars(&text[2..], HEX) {
        return Some(ScannedKind::EthereumAddress);
    }
    if text.len() == 95 && text.starts_with('4') && only_chars(text, BASE58) {
        return Some(ScannedKind::MoneroAddress);
    }
    if text.len() >= 26
        && text.len() <= 34
        && (text.starts_with('1') || text.starts_with('3'))
        && only_chars(text, BASE58)
    {
        return Some(ScannedKind::BitcoinAddress);
    }
    if (32..=44).contains(&text.len()) && only_chars(text, BASE58) {
        return Some(ScannedKind::SolanaAddress);
    }
    None
}

#[cfg(test)]
mod tests;

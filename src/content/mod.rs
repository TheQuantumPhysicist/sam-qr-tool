use std::collections::BTreeMap;
use std::fmt::Write;

pub type Fields = BTreeMap<String, String>;
pub const TYPES: &[&str] = &[
    "Text",
    "Website",
    "Email",
    "Phone",
    "SMS",
    "Wi-Fi",
    "vCard",
    "MeCard",
    "Location",
    "Facebook",
    "Twitter",
    "YouTube",
    "Event",
    "Cryptocurrency",
];

// Field names are also form labels. A vertical bar separates select options.
pub fn fields(kind: &str) -> Result<&'static [&'static str], &'static str> {
    Ok(match kind {
        "Text" => &[],
        "Website" | "YouTube" => &["Website URL"],
        "Email" => &["Email address", "Subject", "Message"],
        "Phone" => &["Phone number"],
        "SMS" => &["Phone number", "Message"],
        "Wi-Fi" => &[
            "Network name",
            "Security|WPA|WEP|nopass",
            "Password",
            "Hidden network|No|Yes",
        ],
        "vCard" => &[
            "Version|3.0|2.1",
            "First name",
            "Last name",
            "Organization",
            "Job title",
            "Work phone",
            "Home phone",
            "Mobile",
            "Work fax",
            "Home fax",
            "Email address",
            "Website URL",
            "Street",
            "City",
            "State",
            "Postal code",
            "Country",
        ],
        "MeCard" => &[
            "First name",
            "Last name",
            "Nickname",
            "Phone number",
            "Second phone",
            "Third phone",
            "Email address",
            "Website URL",
            "Birthday",
            "Street",
            "City",
            "State",
            "Postal code",
            "Country",
            "Notes",
        ],
        "Location" => &["Address", "Latitude", "Longitude"],
        "Facebook" => &["Action|Profile|Share", "Website URL"],
        "Twitter" => &["Action|Profile|Tweet", "Profile URL or tweet"],
        "Event" => &["Event title", "Location", "Start", "End"],
        "Cryptocurrency" => &[
            "Currency|Bitcoin|Bitcoin Cash|Ethereum|Litecoin|Solana|Monero (XMR)",
            "Wallet address",
            "Amount",
        ],
        _ => return Err("Unknown QR type"),
    })
}

fn percent(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            write!(out, "%{b:02X}").expect("String writes cannot fail");
        }
    }
    out
}
fn escaped(s: &str, special: &str) -> String {
    let mut out = String::new();
    for c in s.replace("\r\n", "\n").replace('\r', "\n").chars() {
        if c == '\n' {
            out.push_str("\\n");
        } else {
            if c == '\\' || special.contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}
/// The URL smoothing rule shared by `url` and the form field mirror: a bare
/// domain gains https://, an explicit scheme keeps its original case.
pub fn smoothed(s: &str) -> String {
    let trimmed = s.trim();
    let lower = trimmed.to_ascii_lowercase();
    // Any explicit scheme (https, ftp, ...) is left untouched; only a bare
    // domain gains https://.
    if lower.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    }
}

fn url(s: &str) -> Result<String, &'static str> {
    let trimmed = s.trim();
    // A bare domain is smoothed into https:// automatically; any explicit
    // scheme passes through with its case kept. Only a real defect
    // (whitespace, empty host, malformed scheme) errors.
    let full = smoothed(trimmed);
    let scheme_end = full
        .to_ascii_lowercase()
        .find("://")
        .ok_or("Enter a complete URL without spaces, like https://example.com.")?;
    let scheme = &full[..scheme_end];
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return Err("Enter a complete URL without spaces, like https://example.com.");
    }
    let rest = &full[scheme_end + 3..];
    if rest.split(['/', '?', '#']).next().is_none_or(str::is_empty)
        || full.chars().any(char::is_whitespace)
    {
        Err("Enter a complete URL without spaces, like https://example.com.")
    } else {
        Ok(full)
    }
}
fn phone(s: &str) -> Result<String, &'static str> {
    let p: String = s.chars().filter(|c| !" ()-.".contains(*c)).collect();
    let digits = p.strip_prefix('+').unwrap_or(&p);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        Err("Enter a phone number including the country code.")
    } else {
        Ok(p)
    }
}
fn date(s: &str) -> Result<String, &'static str> {
    let bytes = s.as_bytes();
    if bytes.len() != 16
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
    {
        return Err("Choose a valid event date and time.");
    }
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 12 {
        return Err("Invalid event time");
    }
    Ok(format!("{}00", s.replace(['-', ':'], "")))
}

pub fn encode(kind: &str, text: &str, f: &Fields) -> Result<String, &'static str> {
    let get = |k: &str| f.get(k).map_or("", String::as_str);
    let required = |k: &str| {
        get(k)
            .trim()
            .is_empty()
            .then_some(())
            .map_or(Ok(get(k)), |()| {
                Err("Fill in the required fields for this QR type.")
            })
    };
    let link = || url(get("Website URL"));
    let vc = |k| escaped(get(k), ";,");
    let mc = |k| escaped(get(k), ";:,");
    Ok(match kind {
        "Text" => {
            if text.is_empty() {
                return Err("Enter the text to encode.");
            }
            text.to_owned()
        }
        "Website" | "YouTube" => link()?,
        "Phone" => format!("tel:{}", phone(get("Phone number"))?),
        "SMS" => format!(
            "sms:{}?body={}",
            phone(get("Phone number"))?,
            percent(get("Message"))
        ),
        "Email" => {
            let addr = required("Email address")?.trim().to_owned();
            let (user, domain) = addr
                .split_once('@')
                .ok_or("Enter a full email address like name@example.com.")?;
            if user.is_empty()
                || domain.is_empty()
                || domain.contains('@')
                || addr.chars().any(char::is_whitespace)
            {
                return Err("Enter a full email address like name@example.com.");
            }
            format!(
                "mailto:{}@{}?subject={}&body={}",
                percent(user),
                percent(domain),
                percent(get("Subject")),
                percent(get("Message"))
            )
        }
        "Wi-Fi" => {
            let ssid = escaped(required("Network name")?, ";:,\"");
            let auth = get("Security");
            let pass = match auth {
                "WPA" | "WEP" => format!("P:{};", escaped(required("Password")?, ";:,\"")),
                "nopass" => String::new(),
                _ => return Err("Choose a network security type."),
            };
            format!(
                "WIFI:T:{auth};S:{ssid};{pass}H:{};;",
                get("Hidden network") == "Yes"
            )
        }
        "Facebook" => match get("Action") {
            "Profile" => link()?,
            "Share" => format!(
                "https://www.facebook.com/sharer/sharer.php?u={}",
                percent(&link()?)
            ),
            _ => return Err("Choose a Facebook action."),
        },
        "Twitter" => {
            let s = required("Profile URL or tweet")?;
            match get("Action") {
                "Profile" => url(s)?,
                "Tweet" => format!("https://x.com/intent/tweet?text={}", percent(s)),
                _ => return Err("Choose a Twitter / X action."),
            }
        }
        "Location" => {
            let (lat, lon) = (get("Latitude"), get("Longitude"));
            if lat.is_empty() && lon.is_empty() {
                format!(
                    "https://www.google.com/maps/search/?api=1&query={}",
                    percent(required("Address")?)
                )
            } else {
                let num = |s: &str, bound: f64| {
                    s.parse::<f64>()
                        .ok()
                        .filter(|n| (-bound..=bound).contains(n))
                        .ok_or("Enter valid latitude and longitude.")
                };
                format!("geo:{},{}", num(lat, 90.)?, num(lon, 180.)?)
            }
        }
        "Event" => {
            let title = escaped(required("Event title")?, ";,");
            let start = date(get("Start"))?;
            let end = date(get("End"))?;
            if end <= start {
                return Err("End must be after start.");
            }
            format!(
                "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Sam QR Tool//EN\r\nBEGIN:VEVENT\r\nSUMMARY:{title}\r\nLOCATION:{}\r\nDTSTART:{start}\r\nDTEND:{end}\r\nEND:VEVENT\r\nEND:VCALENDAR",
                vc("Location")
            )
        }
        "Cryptocurrency" => {
            let (scheme, key) = match get("Currency") {
                "Bitcoin" => ("bitcoin", "amount"),
                "Bitcoin Cash" => ("bitcoincash", "amount"),
                "Litecoin" => ("litecoin", "amount"),
                "Solana" => ("solana", "amount"),
                "Monero (XMR)" => ("monero", "tx_amount"),
                "Ethereum" => ("ethereum", "value"),
                _ => return Err("Choose a currency."),
            };
            let addr = required("Wallet address")?;
            let addr = addr.strip_prefix(&format!("{scheme}:")).unwrap_or(addr);
            if addr.is_empty() || !addr.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err("Enter a wallet address without spaces or query parameters.");
            }
            let mut uri = format!("{scheme}:{addr}");
            let a = get("Amount");
            if !a.is_empty() {
                let (whole, frac) = a.split_once('.').unwrap_or((a, ""));
                let precision = match scheme {
                    "ethereum" => 18,
                    "solana" => 9,
                    "monero" => 12,
                    _ => 8,
                };
                if whole.is_empty()
                    || frac.len() > precision
                    || !whole
                        .bytes()
                        .chain(frac.bytes())
                        .all(|b| b.is_ascii_digit())
                {
                    return Err("Enter a positive decimal amount with valid precision.");
                }
                let v = if scheme == "ethereum" {
                    let n = format!("{whole}{frac:0<18}");
                    n.trim_start_matches('0').to_owned()
                } else {
                    a.to_owned()
                };
                if !v.bytes().any(|b| matches!(b, b'1'..=b'9')) {
                    return Err("Amount must be positive.");
                }
                uri.push_str(&format!("?{key}={v}"));
            }
            uri
        }
        "vCard" | "MeCard" => {
            if get("First name").is_empty() && get("Last name").is_empty() {
                return Err("Enter a contact name.");
            }
            if kind == "vCard" {
                let version = get("Version");
                if !["2.1", "3.0"].contains(&version) {
                    return Err("Choose a vCard version.");
                }
                let mut lines = vec![
                    "BEGIN:VCARD".into(),
                    format!("VERSION:{version}"),
                    format!("N:{};{};;;", vc("Last name"), vc("First name")),
                    format!(
                        "FN:{}",
                        format!("{} {}", vc("First name"), vc("Last name")).trim()
                    ),
                ];
                for (k, prop) in [
                    ("Organization", "ORG"),
                    ("Job title", "TITLE"),
                    ("Work phone", "TEL;TYPE=WORK"),
                    ("Home phone", "TEL;TYPE=HOME"),
                    ("Mobile", "TEL;TYPE=CELL"),
                    ("Work fax", "TEL;TYPE=WORK,FAX"),
                    ("Home fax", "TEL;TYPE=HOME,FAX"),
                    ("Email address", "EMAIL"),
                    ("Website URL", "URL"),
                ] {
                    if !get(k).is_empty() {
                        let tag = if version == "2.1" {
                            prop.replace("TYPE=", "").replace(',', ";")
                        } else {
                            prop.to_owned()
                        };
                        lines.push(format!("{tag}:{}", vc(k)));
                    }
                }
                let addr = ["Street", "City", "State", "Postal code", "Country"].map(vc);
                if addr.iter().any(|s| !s.is_empty()) {
                    lines.push(format!("ADR:;;{}", addr.join(";")));
                }
                lines.push("END:VCARD".into());
                lines.join("\r\n")
            } else {
                let mut parts = vec![format!("MECARD:N:{},{}", mc("Last name"), mc("First name"))];
                for (k, tag) in [
                    ("Nickname", "NICKNAME"),
                    ("Phone number", "TEL"),
                    ("Second phone", "TEL"),
                    ("Third phone", "TEL"),
                    ("Email address", "EMAIL"),
                    ("Website URL", "URL"),
                    ("Notes", "NOTE"),
                ] {
                    if !get(k).is_empty() {
                        parts.push(format!("{tag}:{}", mc(k)));
                    }
                }
                if !get("Birthday").is_empty() {
                    parts.push(format!("BDAY:{}", mc("Birthday").replace('-', "")));
                }
                let addr = ["Street", "City", "State", "Postal code", "Country"].map(mc);
                if addr.iter().any(|s| !s.is_empty()) {
                    parts.push(format!("ADR:,,{}", addr.join(",")));
                }
                format!("{};;", parts.join(";"))
            }
        }
        _ => return Err("Unknown QR type"),
    })
}

pub mod parse;

#[cfg(test)]
mod tests;

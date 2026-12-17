use super::{element, listen};
use sam_qr_tool::artwork::style::{
    Ball, Body, EyePaint, Frame, GradientKind, Logo, LogoMode, Paint, Style,
};
use sam_qr_tool::content::{self, Fields};
use strum::IntoEnumIterator;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    Document, Element, HtmlButtonElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement,
};

fn option(doc: &Document, parent: &Element, value: &str) -> Result<(), JsValue> {
    let opt = doc.create_element("option")?;
    opt.set_text_content(Some(value));
    parent.append_child(&opt)?;
    Ok(())
}

// The kind select's options are Kind::all()'s serializations, so the value
// always parses; a corrupt persisted value falls back to Text.
fn kind_of(value: &str) -> content::Kind {
    value.parse().unwrap_or(content::Kind::Text)
}

fn render_fields(doc: &Document, kind: content::Kind) -> Result<(), JsValue> {
    let area = element::<Element>(doc, "fields")?;
    area.set_text_content(None);
    let text = element::<web_sys::HtmlElement>(doc, "text-field")?;
    text.set_hidden(kind != content::Kind::Text);
    for (i, spec) in content::fields(kind).iter().enumerate() {
        let mut parts = spec.split('|');
        let label = parts.next().ok_or("Missing field label")?;
        let tag = doc.create_element("label")?;
        tag.set_text_content(Some(label));
        let control = if spec.contains('|') {
            let select = doc.create_element("select")?;
            for value in parts {
                option(doc, &select, value)?;
            }
            select
        } else if ["Notes", "Message"].contains(&label) {
            doc.create_element("textarea")?
        } else {
            let input = doc.create_element("input")?;
            input.set_attribute(
                "type",
                match label {
                    "Start" | "End" => "datetime-local",
                    "Birthday" => "date",
                    "Password" => "password",
                    "Email address" => "email",
                    "Website URL" => "url",
                    _ => "text",
                },
            )?;
            input
        };
        control.set_id(&format!("field-{i}"));
        tag.append_child(&control)?;
        area.append_child(&tag)?;
    }
    Ok(())
}

fn set(doc: &Document, id: &str, value: &str) -> Result<(), JsValue> {
    let control = element::<Element>(doc, id)?;
    if let Some(select) = control.dyn_ref::<HtmlSelectElement>() {
        select.set_value(value);
    } else if let Some(input) = control.dyn_ref::<HtmlInputElement>() {
        input.set_value(value);
    }
    Ok(())
}

// Templates set the design controls; the payload keeps whatever is entered.
type Template = (
    &'static str,
    Body,
    Frame,
    Ball,
    &'static str,
    &'static str,
    &'static str,
);
const TEMPLATES: &[Template] = &[
    (
        "Classic",
        Body::Square,
        Frame::Square,
        Ball::Square,
        "None",
        "#152537",
        "#6dd5ed",
    ),
    (
        "Ocean",
        Body::Dot,
        Frame::Circle,
        Ball::Dot,
        "Linear",
        "#0e7490",
        "#1e3a8a",
    ),
    (
        "Sunset",
        Body::Rounded,
        Frame::Rounded,
        Ball::Diamond,
        "Linear",
        "#c2410c",
        "#9f1239",
    ),
    (
        "Forest",
        Body::Leaf,
        Frame::Rounded,
        Ball::Rounded,
        "Radial",
        "#15803d",
        "#14532d",
    ),
    (
        "Night",
        Body::Circle,
        Frame::Square,
        Ball::Dot,
        "None",
        "#e94560",
        "#6dd5ed",
    ),
];

// Inline icons for the local logo gallery; no network requests.
const ICONS: &[(&str, &str, &str)] = &[
    (
        "Heart",
        "M12 21C7 16.6 4 13.2 4 9.8 4 7.2 6 5.2 8.6 5.2c1.4 0 2.7.7 3.4 1.8.7-1.1 2-1.8 3.4-1.8C18 5.2 20 7.2 20 9.8c0 3.4-3 6.8-8 11.2z",
        "#e0245e",
    ),
    (
        "Star",
        "M12 2l3 6.5 7 .9-5.1 4.8 1.3 6.9-6.2-3.4-6.2 3.4 1.3-6.9L2 9.4l7-.9z",
        "#f6993f",
    ),
    (
        "Camera",
        "M9 5l1.5-2h3L15 5h5v14H4V5zM12 9a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
        "#476190",
    ),
    ("Chat", "M4 4h16v12H9l-5 4z", "#2094c9"),
    (
        "Wi-Fi",
        "M12 19.5a1.8 1.8 0 1 0 0-3.6 1.8 1.8 0 0 0 0 3.6zM8.5 14.5a5 5 0 0 1 7 0l-2 2a2.2 2.2 0 0 0-3 0zM4.5 10.5a10.6 10.6 0 0 1 15 0l-2 2a7.7 7.7 0 0 0-11 0z",
        "#38a89d",
    ),
    ("Home", "M4 11.5L12 4l8 7.5V20h-5.5v-5h-5v5H4z", "#1f9d55"),
    (
        "Bell",
        "M12 22a2.2 2.2 0 0 0 2.2-2.2H9.8A2.2 2.2 0 0 0 12 22zm6.4-6V11c0-3.1-1.7-5.7-4.6-6.4V4a1.8 1.8 0 1 0-3.6 0v.6C7.3 5.3 5.6 7.9 5.6 11v5l-1.6 1.6v.8h16v-.8z",
        "#f66d9b",
    ),
    ("Music", "M12 3v10.55A4 4 0 1 0 14 17V7h4V3z", "#9561e2"),
    (
        "Cart",
        "M7 18c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2zM1 2v2h2l3.6 7.6-1.4 2.4c-.1.3-.2.7-.2 1 0 1.1.9 2 2 2h12v-2H7.4c-.1 0-.2-.1-.2-.2l.1-.2.9-1.6h7.4c.7 0 1.4-.4 1.7-1l3.6-6.5c.1-.2.1-.3.1-.5 0-.6-.4-1-1-1H5.2l-.9-2H1zm16 16c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2z",
        "#de751f",
    ),
    (
        "Mail",
        "M20 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2zm0 4l-8 5-8-5V6l8 5 8-5z",
        "#4299e1",
    ),
    (
        "Phone",
        "M6.6 10.8c1.4 2.8 3.8 5.1 6.6 6.6l2.2-2.2c.3-.3.7-.4 1-.2 1.1.4 2.3.6 3.6.6.6 0 1 .4 1 1V20c0 .6-.4 1-1 1C10.6 21 3 13.4 3 4c0-.6.4-1 1-1h3.5c.6 0 1 .4 1 1 0 1.2.2 2.4.6 3.6.1.3 0 .7-.2 1z",
        "#38c172",
    ),
    (
        "Globe",
        "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm7 6h-3a15.6 15.6 0 0 0-1.4-3.6A8 8 0 0 1 19 8zM12 4c.8 1.2 1.5 2.5 1.9 4h-3.8c.4-1.5 1.1-2.8 1.9-4zM4.3 14a8.2 8.2 0 0 1 0-4h3.3a16.6 16.6 0 0 0 0 4zm.7 2h3c.3 1.3.8 2.5 1.4 3.6A8 8 0 0 1 5 16zm3-8H5a8 8 0 0 1 4.4-3.6C8.8 5.5 8.3 6.7 8 8zM12 20c-.8-1.2-1.5-2.5-1.9-4h3.8c-.4 1.5-1.1 2.8-1.9 4zm2.3-6H9.7a14.8 14.8 0 0 1 0-4h4.6a14.8 14.8 0 0 1 0 4zm.3 5.6c.6-1.1 1.1-2.3 1.4-3.6h3a8 8 0 0 1-4.4 3.6zm1.7-5.6a16.6 16.6 0 0 0 0-4h3.3a8.2 8.2 0 0 1 0 4z",
        "#2779bd",
    ),
    (
        "Person",
        "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zm0 2c-3.3 0-8 1.7-8 5v1h16v-1c0-3.3-4.7-5-8-5z",
        "#5c6bc0",
    ),
    (
        "Calendar",
        "M19 4h-1V2h-2v2H8V2H6v2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2zm0 16H5V10h14z",
        "#e3342f",
    ),
    (
        "Clock",
        "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm4.2 14.2L11 13V7h1.5v5.2l4.5 2.7z",
        "#3490dc",
    ),
    (
        "Pin",
        "M12 2a7 7 0 0 0-7 7c0 5.2 7 13 7 13s7-7.8 7-13a7 7 0 0 0-7-7zm0 9.5a2.5 2.5 0 1 1 0-5 2.5 2.5 0 0 1 0 5z",
        "#da4453",
    ),
    (
        "Lock",
        "M18 8h-1V6a5 5 0 0 0-10 0v2H6a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V10a2 2 0 0 0-2-2zM9 6a3 3 0 0 1 6 0v2H9z",
        "#f2a33c",
    ),
    (
        "Sun",
        "M6.8 3.9L5.4 2.6 2.6 5.4l1.3 1.4zM4 11H1v2h3zM11 1h2v3h-2zm6.2 2.6l1.3-1.4 2.8 2.8-1.3 1.4zM20 11v2h3v-2zM12 6.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zm-1 16.5h2v3h-2zm6.9-2.6l1.3 1.4 2.8-2.8-1.3-1.4z",
        "#fbab18",
    ),
    (
        "Moon",
        "M12.3 2a9.9 9.9 0 0 0-9.8 8.6 9.9 9.9 0 0 0 14.9 10.5A10 10 0 0 1 12.3 2z",
        "#7886d7",
    ),
    (
        "Cloud",
        "M19.4 10a7.5 7.5 0 0 0-14.1 2A4.5 4.5 0 0 0 6.5 21h12.3a5.5 5.5 0 0 0 .6-11z",
        "#65b0e8",
    ),
    (
        "Video",
        "M17 10.5V7a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-3.5l4 4v-11z",
        "#e3342f",
    ),
    (
        "Bookmark",
        "M17 3H7a2 2 0 0 0-2 2v16l7-3 7 3V5a2 2 0 0 0-2-2z",
        "#4299e1",
    ),
    (
        "Tag",
        "M21.4 11.6l-9-9A2 2 0 0 0 11 2H4a2 2 0 0 0-2 2v7c0 .5.2 1 .6 1.4l9 9a2 2 0 0 0 2.8 0l7-7a2 2 0 0 0 0-2.8zM6.5 8a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3z",
        "#1f9d55",
    ),
    (
        "Headphones",
        "M12 3a9 9 0 0 0-9 9v7a2 2 0 0 0 2 2h2a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2H5v-1a7 7 0 0 1 14 0v1h-2a2 2 0 0 0-2 2v4a2 2 0 0 0 2 2h2a2 2 0 0 0 2-2v-7a9 9 0 0 0-9-9z",
        "#9561e2",
    ),
    (
        "Printer",
        "M19 8H5a3 3 0 0 0-3 3v6h4v4h12v-4h4v-6a3 3 0 0 0-3-3zm-3 11H8v-5h8zm3-7a1 1 0 1 1 0-2 1 1 0 0 1 0 2zM6 2v4h12V2z",
        "#6574cd",
    ),
    ("Download", "M19 9h-4V3H9v6H5l7 7zM5 18v2h14v-2z", "#2094c9"),
    (
        "Search",
        "M15.5 14h-.8l-.3-.3a6.5 6.5 0 1 0-.7.7l.3.3v.8l5 5 1.5-1.5zm-6 0a4.5 4.5 0 1 1 0-9 4.5 4.5 0 0 1 0 9z",
        "#2779bd",
    ),
    (
        "Settings",
        "M19.1 12a6.8 6.8 0 0 0-.1-1l2.1-1.7a.5.5 0 0 0 .1-.6l-2-3.5a.5.5 0 0 0-.6-.2l-2.5 1a7 7 0 0 0-1.7-1l-.4-2.6a.5.5 0 0 0-.5-.4h-4a.5.5 0 0 0-.5.4l-.4 2.7a7 7 0 0 0-1.7 1l-2.5-1a.5.5 0 0 0-.6.2l-2 3.5a.5.5 0 0 0 .1.6L4.5 11a6.8 6.8 0 0 0 0 2l-2.1 1.7a.5.5 0 0 0-.1.6l2 3.5c.1.2.4.3.6.2l2.5-1a7 7 0 0 0 1.7 1l.4 2.6c0 .2.2.4.5.4h4c.2 0 .4-.2.5-.4l.4-2.7a7 7 0 0 0 1.7-1l2.5 1c.2.1.5 0 .6-.2l2-3.5a.5.5 0 0 0-.1-.6L20.5 13a6.8 6.8 0 0 0 .1-1zM12 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7z",
        "#8795a1",
    ),
    (
        "Link",
        "M3.9 12a3.1 3.1 0 0 1 3.1-3.1h4V7H7a6 6 0 0 0 0 12h4v-1.9H7a3.1 3.1 0 0 1 0-6.2h4V9H7a6 6 0 0 0-3.1 3zm5.1 1h8v-2H9zm5-6h4a6 6 0 0 1 0 12h-4v-1.9h4a4.1 4.1 0 0 0 0-8.2h-4z",
        "#4299e1",
    ),
    ("Send", "M2 21l21-9L2 3v7l15 2-15 2z", "#2094c9"),
    (
        "Card",
        "M20 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2zm0 14H4v-6h16zm0-10H4V6h16z",
        "#1f9d55",
    ),
    (
        "Shield",
        "M12 1L3 5v6c0 5.6 3.8 10.7 9 12 5.2-1.3 9-6.4 9-12V5z",
        "#38c172",
    ),
    ("Bolt", "M7 2v11h3v9l7-12h-4l4-8z", "#fbab18"),
    (
        "Plane",
        "M21 16v-2l-8-5V3.5a1.5 1.5 0 0 0-3 0V9l-8 5v2l8-2.5V19l-2 1.5V22l3.5-1 3.5 1v-1.5L13 19v-5.5z",
        "#65b0e8",
    ),
    (
        "Restaurant",
        "M11 9H9V2H7v7H5V2H3v7c0 2.12 1.66 3.84 3.75 3.97V22h2.5v-9.03C10.34 12.84 12 11.12 12 9V2h-1zm5-3v8h2.5v8h2.5V2c-2.76 0-5 2.24-5 4z",
        "#de751f",
    ),
    (
        "Car",
        "M18.9 6.5c-.2-.6-.8-1-1.4-1H5.5c-.6 0-1.2.4-1.4 1L2 12v8a1 1 0 0 0 1 1h1a1 1 0 0 0 1-1v-1h12v1a1 1 0 0 0 1 1h1a1 1 0 0 0 1-1v-8zM4.5 16a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zm13.5 0a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zM4 11l1.5-4.5h11L18 11z",
        "#e3342f",
    ),
    (
        "Palette",
        "M12 3a9 9 0 0 0 0 18c.8 0 1.5-.7 1.5-1.5 0-.4-.2-.8-.4-1-.3-.3-.4-.6-.4-1 0-.8.7-1.5 1.5-1.5H16a5 5 0 0 0 5-5c0-4.4-4-8-9-8zm-5.5 8a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zm3.5-4a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zm5 0a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zm3.5 4a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3z",
        "#f6993f",
    ),
    (
        "Check",
        "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm-2 15l-5-5 1.4-1.4L10 14.2l7.6-7.6L19 8z",
        "#38c172",
    ),
    (
        "Gift",
        "M20 6h-2.2c.1-.3.2-.7.2-1a3 3 0 0 0-5.5-1.7L12 5l-.5-.7A3 3 0 0 0 6 5c0 .3.1.7.2 1H4a2 2 0 0 0-2 2v3h9V6h2v5h9V8a2 2 0 0 0-2-2zm-8.7-3.4c.4-.4.9-.6 1.2-.6.6 0 1.1.4 1.4 1H11V2.6zM7.5 2c.4 0 .8.2 1.2.6l.3.4V4H6.4c.2-.6.7-1 1.1-1zM3 20a2 2 0 0 0 2 2h6v-9H3zm10 2h6a2 2 0 0 0 2-2v-7h-8z",
        "#e0245e",
    ),
    (
        "Coffee",
        "M20 3H4v10a4 4 0 0 0 4 4h4a4 4 0 0 0 4-4v-3h2a3 3 0 0 0 0-6zm0 5h-2V5h2a1.5 1.5 0 0 1 0 3zM3 21h18v2H3z",
        "#8d6a4c",
    ),
    (
        "Eye",
        "M12 4.5C7 4.5 2.7 7.6 1 12c1.7 4.4 6 7.5 11 7.5s9.3-3.1 11-7.5c-1.7-4.4-6-7.5-11-7.5zm0 12a4.5 4.5 0 1 1 0-9 4.5 4.5 0 0 1 0 9zm0-7a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z",
        "#2094c9",
    ),
    (
        "Photo",
        "M21 19V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2zM8.5 13.5l2.5 3 3.5-4.5 4.5 6H5z",
        "#1f9d55",
    ),
    (
        "Folder",
        "M10 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-8z",
        "#fbab18",
    ),
    (
        "File",
        "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zm-1 7V3.5L18.5 9z",
        "#6574cd",
    ),
    (
        "Trash",
        "M6 19a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7H6zM19 4h-3.5l-1-1h-5l-1 1H5v2h14z",
        "#da4453",
    ),
    (
        "Pencil",
        "M3 17.2V21h3.8L17.8 9.9l-3.7-3.7zM20.7 7a1 1 0 0 0 0-1.4L18.4 3.3a1 1 0 0 0-1.4 0l-1.8 1.8 3.7 3.7z",
        "#f6993f",
    ),
    (
        "Key",
        "M12.65 10A5.99 5.99 0 0 0 7 6c-3.31 0-6 2.69-6 6s2.69 6 6 6a5.99 5.99 0 0 0 5.65-4H17v4h4v-4h2v-4H12.65zM7 14c-1.1 0-2-.9-2-2s.9-2 2-2 2 .9 2 2-.9 2-2 2z",
        "#f2a33c",
    ),
    ("Play", "M8 5v14l11-7z", "#9561e2"),
    ("Stop", "M6 6h12v12H6z", "#e3342f"),
    ("Plus", "M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6z", "#38c172"),
    (
        "Close",
        "M19 6.4L17.6 5 12 10.6 6.4 5 5 6.4 10.6 12 5 17.6 6.4 19 12 13.4 17.6 19 19 17.6 13.4 12z",
        "#da4453",
    ),
    (
        "Up",
        "M4 12l1.4 1.4L11 7.8V20h2V7.8l5.6 5.6L20 12l-8-8z",
        "#2779bd",
    ),
    (
        "Down",
        "M4 12l1.4-1.4L11 16.2V4h2v12.2l5.6-5.6L20 12l-8 8z",
        "#2779bd",
    ),
    (
        "Refresh",
        "M17.65 6.35A8 8 0 0 0 5.4 8.4L3.3 6.3v6h6L6.9 9.9a6 6 0 0 1 9.3-1.5l1.5-2zM6.35 17.65A8 8 0 0 0 18.6 15.6l2.1 2.1v-6h-6l2.4 2.4a6 6 0 0 1-9.3 1.5z",
        "#2094c9",
    ),
    (
        "Grid",
        "M3 3h8v8H3zm10 0h8v8h-8zM3 13h8v8H3zm10 0h8v8h-8z",
        "#8795a1",
    ),
    ("Flag", "M14.4 6L14 4H5v17h2v-7h5.6l.4 2h7V6z", "#e0245e"),
    (
        "Fire",
        "M13.5.7s.8 2.8.8 5.1c0 2.2-1.4 4-3.6 4-2.2 0-3.9-1.8-3.9-4l.1-.4A13.3 13.3 0 0 0 2 14.5 10 10 0 0 0 22 15c0-5.9-3.4-11-8.5-14.3zm-1.4 17.9c-1.7 0-3-1.3-3-2.9 0-1.5.9-2.5 2.5-2.9 1.7-.4 3.4-1.3 4.4-2.7.4 1.2.6 2.5.6 3.7a4.6 4.6 0 0 1-4.5 4.8z",
        "#f6993f",
    ),
    (
        "Smile",
        "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm-3.5 7a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm7 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM12 18a5 5 0 0 1-4.6-3h9.2a5 5 0 0 1-4.6 3z",
        "#fbab18",
    ),
    (
        "Battery",
        "M15.7 4H14V2h-4v2H8.3C7.6 4 7 4.6 7 5.3v15.4c0 .7.6 1.3 1.3 1.3h7.4c.7 0 1.3-.6 1.3-1.3V5.3C17 4.6 16.4 4 15.7 4z",
        "#38c172",
    ),
    (
        "Bluetooth",
        "M17.71 7.71L12 2h-1v7.59L6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 11 14.41V22h1l5.71-5.71-4.3-4.29 4.3-4.29zM13 5.83l1.88 1.88L13 9.59zm1.88 10.46L13 18.17v-3.76z",
        "#4299e1",
    ),
    (
        "Volume",
        "M3 10v4h4l5 5V5L7 10zm13.5 2a4.5 4.5 0 0 0-2.5-4v8a4.5 4.5 0 0 0 2.5-4zM14 3.2v2.1a7 7 0 0 1 0 13.4v2.1a9 9 0 0 0 0-17.6z",
        "#9561e2",
    ),
];

fn encoded(url: &str) -> String {
    let encoded: String = js_sys::encode_uri_component(url).into();
    encoded
}

fn show_logo(doc: &Document, data: &str) -> Result<(), JsValue> {
    element::<HtmlInputElement>(doc, "logo-data")?.set_value(data);
    let preview = element::<Element>(doc, "logo-preview")?;
    if data.is_empty() {
        preview.set_attribute("hidden", "")?;
    } else {
        preview.remove_attribute("hidden")?;
        preview.set_attribute("src", data)?;
    }
    Ok(())
}

// The localStorage key holding the serialized form state.
const FORM_KEY: &str = "form";

// Control ids persisted across reloads (plus the dynamic field-N set).
const PERSIST_IDS: &[&str] = &[
    "payload",
    "kind",
    "size",
    "body",
    "frame",
    "ball",
    "gradient",
    "ink",
    "ink2",
    "custom-eyes",
    "eye-color",
    "logo-data",
    "logo-size",
    "logo-clear",
    "logo-style",
];

// The current value of any form control: checkboxes report their checked
// state, everything else its value.
fn control_value(el: &Element) -> Option<String> {
    if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
        if input.type_() == "checkbox" {
            return Some(input.checked().to_string());
        }
        return Some(input.value());
    }
    if let Some(select) = el.dyn_ref::<HtmlSelectElement>() {
        return Some(select.value());
    }
    el.dyn_ref::<HtmlTextAreaElement>().map(|area| area.value())
}

fn set_control(el: &Element, value: &JsValue) -> bool {
    if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
        if input.type_() == "checkbox" {
            input.set_checked(value.as_bool().unwrap_or(false));
            return true;
        }
        if let Some(text) = value.as_string() {
            input.set_value(&text);
            return true;
        }
        return false;
    }
    if let Some(select) = el.dyn_ref::<HtmlSelectElement>() {
        if let Some(text) = value.as_string() {
            select.set_value(&text);
            return true;
        }
        return false;
    }
    if let Some(area) = el.dyn_ref::<HtmlTextAreaElement>()
        && let Some(text) = value.as_string()
    {
        area.set_value(&text);
        return true;
    }
    false
}

fn save_form(doc: &Document) -> Result<(), JsValue> {
    let window = doc.default_view().ok_or("Window unavailable")?;
    // Storage refusal (privacy modes) skips saving; the form still works.
    let Some(storage) = window.local_storage()? else {
        return Ok(());
    };
    let state = js_sys::Object::new();
    for id in PERSIST_IDS {
        let Some(el) = doc.get_element_by_id(id) else {
            continue;
        };
        if let Some(value) = control_value(&el) {
            js_sys::Reflect::set(&state, &(*id).into(), &value.into())?;
        }
    }
    // The dynamic per-type fields: field-0..N exist only for some types.
    // The dynamic per-type fields: consecutive ids from field-0 upward.
    let mut index = 0;
    loop {
        let Some(el) = doc.get_element_by_id(&format!("field-{index}")) else {
            break;
        };
        if let Some(value) = control_value(&el) {
            js_sys::Reflect::set(&state, &(el.id().into()), &value.into())?;
        }
        index += 1;
    }
    let json = js_sys::JSON::stringify(&state)?;
    let Some(json) = json.as_string() else {
        return Ok(());
    };
    storage.set_item(FORM_KEY, &json)?;
    Ok(())
}

fn restore_form(doc: &Document) -> Result<bool, JsValue> {
    let window = doc.default_view().ok_or("Window unavailable")?;
    let storage = match window.local_storage() {
        Ok(Some(storage)) => storage,
        // Privacy modes refuse storage; the form simply starts fresh.
        Ok(None) => return Ok(false),
        Err(e) => {
            web_sys::console::error_1(&format!("Form persistence unavailable: {e:?}").into());
            return Ok(false);
        }
    };
    let Some(saved) = storage.get_item(FORM_KEY)? else {
        return Ok(false);
    };
    let state = match js_sys::JSON::parse(&saved) {
        Ok(state) => state.dyn_into::<js_sys::Object>()?,
        Err(e) => {
            web_sys::console::error_1(&"Saved form state was corrupt; defaults restored.".into());
            let _ = e;
            return Ok(false);
        }
    };
    let keys = js_sys::Object::keys(&state);
    let mut restored = false;
    // Two passes: the kind first (its change re-renders the fields), then
    // every other control including the freshly rendered fields.
    for kind_pass in [true, false] {
        for i in 0..keys.length() {
            let key = keys.get(i);
            let Some(key) = key.as_string() else { continue };
            if kind_pass != (key == "kind") {
                continue;
            }
            let value = js_sys::Reflect::get(&state, &(key.clone().into()))?;
            let Some(el) = doc.get_element_by_id(&key) else {
                continue;
            };
            if set_control(&el, &value) {
                // The dependent UI (field render, ink2 sync, readout) follows.
                el.dispatch_event(&web_sys::Event::new("change")?)?;
                restored = true;
            }
        }
    }
    // The restored logo data URL: refresh its preview image.
    if let Some(el) = doc.get_element_by_id("logo-data")
        && let Some(input) = el.dyn_ref::<HtmlInputElement>()
        && !input.value().is_empty()
    {
        // Preview refresh is cosmetic; a failure leaves the stale image.
        let _ = show_logo(doc, &input.value());
    }
    Ok(restored)
}

pub fn mount(doc: &Document) -> Result<bool, JsValue> {
    // The resolution slider echoes its pixel value, Monkey-style.
    let size = element::<HtmlInputElement>(doc, "size")?;
    let size_value = element::<Element>(doc, "size-value")?;
    let listener = {
        let (size, size_value) = (size.clone(), size_value.clone());
        Closure::<dyn FnMut()>::new(move || {
            size_value.set_text_content(Some(&format!("{} Px", size.value())));
        })
    };
    // Both events: the drag echoes live; a programmatic change (the form
    // restore) re-syncs the readout so it can never disagree.
    size.add_event_listener_with_callback("input", listener.as_ref().unchecked_ref())?;
    size.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    let kind = element::<HtmlSelectElement>(doc, "kind")?;
    for value in content::Kind::all() {
        option(doc, &kind, value.as_ref())?;
        // The option's value is its text, so the rebranded label pins the
        // stable kind string for saves and encoding.
        if value == content::Kind::Twitter {
            let last = kind.last_element_child().ok_or("Missing option")?;
            last.set_attribute("value", "Twitter")?;
            last.set_text_content(Some("Twitter / X"));
        }
    }
    let doc2 = doc.clone();
    let kind2 = kind.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        if let Err(e) = render_fields(&doc2, kind_of(&kind2.value())) {
            web_sys::console::error_1(&e);
        }
    });
    kind.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    render_fields(doc, kind_of(&kind.value()))?;
    for id in ["body", "frame", "ball"] {
        let select = element::<HtmlSelectElement>(doc, id)?;
        let names: Vec<String> = match id {
            "body" => Body::iter().map(|b| b.as_ref().to_owned()).collect(),
            "frame" => Frame::iter().map(|f| f.as_ref().to_owned()).collect(),
            _ => Ball::iter().map(|b| b.as_ref().to_owned()).collect(),
        };
        for name in names {
            option(doc, &select, &name)?;
        }
    }
    // Gradient second color only matters for a gradient fill.
    let gradient = element::<HtmlSelectElement>(doc, "gradient")?;
    let _ = element::<HtmlInputElement>(doc, "ink2")
        .map(|ink2| ink2.set_disabled(gradient.value() == "None"));
    let gradient2 = gradient.clone();
    let doc2 = doc.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let _ = element::<HtmlInputElement>(&doc2, "ink2")
            .map(|ink2| ink2.set_disabled(gradient2.value() == "None"));
    });
    gradient.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    let custom = element::<HtmlInputElement>(doc, "custom-eyes")?;
    let custom2 = custom.clone();
    let doc2 = doc.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let _ = element::<HtmlInputElement>(&doc2, "eye-color")
            .map(|eye| eye.set_disabled(!custom2.checked()));
    });
    custom.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    // Selected logo files become data URLs synchronously readable at generate time.
    let file = element::<HtmlInputElement>(doc, "logo-file")?;
    let file2 = file.clone();
    let doc2 = doc.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let Some(file) = file2.files().and_then(|files| files.get(0)) else {
            return;
        };
        if let Ok(reader) = web_sys::FileReader::new() {
            let doc3 = doc2.clone();
            let reader2 = reader.clone();
            let done = Closure::<dyn FnMut()>::new(move || {
                if let Ok(result) = reader2.result()
                    && let Some(data) = result.as_string()
                {
                    let _ = show_logo(&doc3, &data);
                }
            });
            reader.set_onloadend(Some(done.as_ref().unchecked_ref()));
            // The reader lives until the load event through the forgotten closure.
            done.forget();
            if reader.read_as_data_url(&file).is_err() {
                let _ = element::<Element>(&doc2, "status")
                    .map(|s| s.set_text_content(Some("This logo file cannot be read.")));
            }
        }
    });
    file.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    let gallery = element::<Element>(doc, "gallery")?;
    for (name, path, color) in ICONS {
        let button = doc.create_element("button")?;
        button.set_attribute("type", "button")?;
        button.set_attribute("class", "chip")?;
        let icon = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="{color}"/></svg>"#
        );
        let url = format!("data:image/svg+xml;utf8,{}", encoded(&icon));
        let image = doc.create_element("img")?;
        image.set_attribute("src", &url)?;
        image.set_attribute("alt", name)?;
        button.append_child(&image)?;
        let doc2 = doc.clone();
        let data = url.clone();
        let click = Closure::<dyn FnMut()>::new(move || {
            let _ = show_logo(&doc2, &data);
        });
        button.add_event_listener_with_callback("click", click.as_ref().unchecked_ref())?;
        click.forget();
        gallery.append_child(&button)?;
    }
    let templates = element::<Element>(doc, "templates")?;
    for (name, body, frame, ball, gradient, ink, ink2) in TEMPLATES {
        let button = doc.create_element("button")?;
        button.set_attribute("type", "button")?;
        button.set_attribute("class", "chip")?;
        button.set_text_content(Some(name));
        let doc2 = doc.clone();
        let click = Closure::<dyn FnMut()>::new(move || {
            let apply = (|| -> Result<(), JsValue> {
                set(&doc2, "body", body.as_ref())?;
                set(&doc2, "frame", frame.as_ref())?;
                set(&doc2, "ball", ball.as_ref())?;
                set(&doc2, "gradient", gradient)?;
                set(&doc2, "ink", ink)?;
                set(&doc2, "ink2", ink2)?;
                let _ = element::<HtmlInputElement>(&doc2, "ink2")
                    .map(|ink2| ink2.set_disabled(*gradient == "None"));
                save_form(&doc2)?;
                element::<web_sys::HtmlElement>(&doc2, "generate")?.click();
                Ok(())
            })();
            if let Err(e) = apply {
                web_sys::console::error_1(&e);
            }
        });
        button.add_event_listener_with_callback("click", click.as_ref().unchecked_ref())?;
        click.forget();
        templates.append_child(&button)?;
    }
    let remove = element::<Element>(doc, "logo-remove")?;
    let doc2 = doc.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let _ = show_logo(&doc2, "");
    });
    remove.add_event_listener_with_callback("click", listener.as_ref().unchecked_ref())?;
    listener.forget();

    // Any edit anywhere re-serializes the form into storage; storage refusal
    // (privacy modes) was logged at restore, per-edit it stays silent.
    let save_doc = doc.clone();
    listen(doc, "input", move || {
        let _ = save_form(&save_doc);
    })?;
    let change_doc = doc.clone();
    listen(doc, "change", move || {
        let _ = save_form(&change_doc);
    })?;

    // The reset button drops the saved state and reloads to the defaults.
    let reset = element::<HtmlButtonElement>(doc, "reset-form")?;
    let reset_doc = doc.clone();
    listen(&reset, "click", move || {
        let window = match reset_doc.default_view() {
            Some(window) => window,
            None => return,
        };
        if let Ok(Some(storage)) = window.local_storage() {
            // A storage refusal still resets the live form via the reload.
            let _ = storage.remove_item(FORM_KEY);
        }
        if let Err(e) = window.location().reload() {
            web_sys::console::error_1(&e);
        }
    })?;

    restore_form(doc)
}

pub fn payload(doc: &Document) -> Result<String, JsValue> {
    let kind = kind_of(&element::<HtmlSelectElement>(doc, "kind")?.value());
    let mut fields = Fields::new();
    for (i, spec) in content::fields(kind).iter().enumerate() {
        let name = spec.split('|').next().ok_or("Missing field name")?;
        let id = format!("field-{i}");
        let mut value = if spec.contains('|') {
            element::<HtmlSelectElement>(doc, &id)?.value()
        } else if ["Message", "Notes"].contains(&name) {
            element::<HtmlTextAreaElement>(doc, &id)?.value()
        } else {
            element::<HtmlInputElement>(doc, &id)?.value()
        };
        // The URL kinds encode this field through url(), whose https://
        // smoothing is mirrored here so the field shows what gets encoded.
        if name == "Website URL"
            && matches!(
                kind,
                content::Kind::Website | content::Kind::YouTube | content::Kind::Facebook
            )
        {
            let smoothed = content::smoothed(&value);
            if smoothed != value {
                element::<HtmlInputElement>(doc, &id)?.set_value(&smoothed);
                value = smoothed;
            }
        }
        fields.insert(name.into(), value);
    }
    content::encode(
        kind,
        &element::<HtmlTextAreaElement>(doc, "payload")?.value(),
        &fields,
    )
    .map_err(Into::into)
}

pub fn style(doc: &Document) -> Result<Style, JsValue> {
    let input = |id| element::<HtmlInputElement>(doc, id).map(|e| e.value());
    let checked = |id| element::<HtmlInputElement>(doc, id).map(|e| e.checked());
    let paint = match element::<HtmlSelectElement>(doc, "gradient")?
        .value()
        .as_str()
    {
        "None" => Paint::Solid(input("ink")?),
        "Linear" => Paint::Gradient {
            from: input("ink")?,
            to: input("ink2")?,
            kind: GradientKind::Linear,
        },
        "Radial" => Paint::Gradient {
            from: input("ink")?,
            to: input("ink2")?,
            kind: GradientKind::Radial,
        },
        other => return Err(JsValue::from_str(&format!("Unknown gradient {other}"))),
    };
    let eyes = if checked("custom-eyes")? {
        EyePaint::Solid(input("eye-color")?)
    } else {
        EyePaint::Same
    };
    // QR codes always get a white background; transparency is not offered.
    let paper = Some("#ffffff".to_owned());
    let data = input("logo-data")?;
    let logo = if data.is_empty() {
        None
    } else {
        let fraction = input("logo-size")?
            .parse::<f64>()
            .map_err(|_| JsValue::from_str("Unknown logo size"))?
            / 100.0;
        Some(Logo {
            data,
            fraction,
            mode: if checked("logo-clear")? {
                LogoMode::Excavate
            } else {
                LogoMode::Overlay
            },
            bubble: element::<HtmlSelectElement>(doc, "logo-style")?
                .value()
                .parse()
                .map_err(|_| JsValue::from_str("Unknown logo style"))?,
        })
    };
    Ok(Style {
        paint,
        eyes,
        paper,
        body: element::<HtmlSelectElement>(doc, "body")?
            .value()
            .parse()
            .map_err(|_| JsValue::from_str("Unknown body pattern"))?,
        frame: element::<HtmlSelectElement>(doc, "frame")?
            .value()
            .parse()
            .map_err(|_| JsValue::from_str("Unknown eye frame pattern"))?,
        ball: element::<HtmlSelectElement>(doc, "ball")?
            .value()
            .parse()
            .map_err(|_| JsValue::from_str("Unknown eye center pattern"))?,
        logo,
    })
}

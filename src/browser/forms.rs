use super::element;
use sam_qr_tool::artwork::style::{Ball, Body, EyePaint, Frame, GradientKind, Logo, Paint, Style};
use sam_qr_tool::content::{self, Fields, TYPES};
use strum::IntoEnumIterator;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Document, Element, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement};

fn option(doc: &Document, parent: &Element, value: &str) -> Result<(), JsValue> {
    let opt = doc.create_element("option")?;
    opt.set_text_content(Some(value));
    parent.append_child(&opt)?;
    Ok(())
}

fn render_fields(doc: &Document, kind: &str) -> Result<(), JsValue> {
    let area = element::<Element>(doc, "fields")?;
    area.set_text_content(None);
    let text = element::<web_sys::HtmlElement>(doc, "text-field")?;
    text.set_hidden(kind != "Text");
    for (i, spec) in content::fields(kind)?.iter().enumerate() {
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
const ICONS: &[(&str, &str)] = &[
    (
        "Heart",
        "M12 21C7 16.6 4 13.2 4 9.8 4 7.2 6 5.2 8.6 5.2c1.4 0 2.7.7 3.4 1.8.7-1.1 2-1.8 3.4-1.8C18 5.2 20 7.2 20 9.8c0 3.4-3 6.8-8 11.2z",
    ),
    (
        "Star",
        "M12 2l3 6.5 7 .9-5.1 4.8 1.3 6.9-6.2-3.4-6.2 3.4 1.3-6.9L2 9.4l7-.9z",
    ),
    (
        "Camera",
        "M9 5l1.5-2h3L15 5h5v14H4V5zM12 9a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
    ),
    ("Chat", "M4 4h16v12H9l-5 4z"),
    (
        "Wi-Fi",
        "M12 19.5a1.8 1.8 0 1 0 0-3.6 1.8 1.8 0 0 0 0 3.6zM8.5 14.5a5 5 0 0 1 7 0l-2 2a2.2 2.2 0 0 0-3 0zM4.5 10.5a10.6 10.6 0 0 1 15 0l-2 2a7.7 7.7 0 0 0-11 0z",
    ),
    ("Home", "M4 11.5L12 4l8 7.5V20h-5.5v-5h-5v5H4z"),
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

pub fn mount(doc: &Document) -> Result<(), JsValue> {
    let kind = element::<HtmlSelectElement>(doc, "kind")?;
    for name in TYPES {
        option(doc, &kind, name)?;
    }
    let doc2 = doc.clone();
    let kind2 = kind.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        if let Err(e) = render_fields(&doc2, &kind2.value()) {
            web_sys::console::error_1(&e);
        }
    });
    kind.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    render_fields(doc, &kind.value())?;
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
    for (name, path) in ICONS {
        let button = doc.create_element("button")?;
        button.set_attribute("type", "button")?;
        button.set_attribute("class", "chip")?;
        let icon = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}"/></svg>"#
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
    Ok(())
}

pub fn payload(doc: &Document) -> Result<String, JsValue> {
    let kind = element::<HtmlSelectElement>(doc, "kind")?.value();
    let mut fields = Fields::new();
    for (i, spec) in content::fields(&kind)?.iter().enumerate() {
        let name = spec.split('|').next().ok_or("Missing field name")?;
        let id = format!("field-{i}");
        let value = if spec.contains('|') {
            element::<HtmlSelectElement>(doc, &id)?.value()
        } else if ["Message", "Notes"].contains(&name) {
            element::<HtmlTextAreaElement>(doc, &id)?.value()
        } else {
            element::<HtmlInputElement>(doc, &id)?.value()
        };
        fields.insert(name.into(), value);
    }
    content::encode(
        &kind,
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
            excavate: checked("logo-clear")?,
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

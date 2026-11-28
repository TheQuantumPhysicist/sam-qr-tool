mod forms;
mod scanner;

use sam_qr_tool::artwork::Artwork;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlAnchorElement, HtmlButtonElement,
    HtmlCanvasElement, HtmlElement, HtmlImageElement, HtmlInputElement,
};

fn data_url(mime: &str, data: &str) -> String {
    let encoded: String = js_sys::encode_uri_component(data).into();
    format!("data:{mime};charset=utf-8,{encoded}")
}

fn element<T: JsCast>(doc: &Document, id: &str) -> Result<T, JsValue> {
    doc.get_element_by_id(id)
        .and_then(|e| e.dyn_into().ok())
        .ok_or_else(|| JsValue::from_str(&format!("Missing control: {id}")))
}

fn listen(
    target: &web_sys::EventTarget,
    event: &str,
    callback: impl FnMut() + 'static,
) -> Result<(), JsValue> {
    let cb = Closure::<dyn FnMut()>::new(callback);
    target.add_event_listener_with_callback(event, cb.as_ref().unchecked_ref())?;
    cb.forget();
    Ok(())
}

// Rasterizes the final SVG at the requested pixel size through an image element.
async fn rasterize(doc: &Document, svg: &str, size: u32) -> Result<String, JsValue> {
    let image = HtmlImageElement::new()?;
    image.set_src(&data_url("image/svg+xml", svg));
    let loaded = {
        let image = image.clone();
        let mut executor = move |resolve: js_sys::Function, reject: js_sys::Function| {
            let done = Closure::once(move || {
                // Invariant: the resolver stays callable until the load event fires.
                resolve.call0(&JsValue::NULL).expect("promise resolver");
            });
            let fail = Closure::once(move || {
                let _ = reject.call1(
                    &JsValue::NULL,
                    &"The QR image could not be rendered.".into(),
                );
            });
            image.set_onload(Some(done.as_ref().unchecked_ref()));
            image.set_onerror(Some(fail.as_ref().unchecked_ref()));
            // One-shot handlers must outlive this synchronous executor; the
            // once wrappers release themselves after firing.
            done.forget();
            fail.forget();
        };
        js_sys::Promise::new(&mut executor)
    };
    JsFuture::from(loaded).await?;
    let canvas = doc
        .create_element("canvas")?
        .dyn_into::<HtmlCanvasElement>()?;
    canvas.set_width(size);
    canvas.set_height(size);
    let ctx = canvas
        .get_context("2d")?
        .ok_or("Canvas unavailable")?
        .dyn_into::<CanvasRenderingContext2d>()?;
    let span = f64::from(size);
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&image, 0., 0., span, span)?;
    canvas.to_data_url()
}

// One click produces every export format at the requested resolution.
struct Exports {
    markup: String,
    svg: String,
    png: String,
    pdf: String,
    eps: String,
}

async fn generate(doc: &Document) -> Result<Exports, JsValue> {
    let payload = forms::payload(doc)?;
    let input = |id| element::<HtmlInputElement>(doc, id).map(|e| e.value());
    let size = input("size")?
        .parse()
        .map_err(|_| "Enter a whole-number resolution.")?;
    let style = forms::style(doc)?;
    let art = Artwork::new(&payload)?;
    let svg = art.svg(size, &style)?;
    Ok(Exports {
        markup: svg.clone(),
        svg: data_url("image/svg+xml", &svg),
        png: rasterize(doc, &svg, size).await?,
        // PDF and EPS print the classic code; their ink uses the first paint color.
        pdf: data_url("application/pdf", &art.pdf(size, &style)?),
        eps: data_url("application/postscript", &art.eps(size, &style)?),
    })
}

// Corner theme control: cycles system, light, dark and persists the choice.
// The system mode is the absence of the data-theme attribute.
fn theme(doc: &Document) -> Result<(), JsValue> {
    let button: HtmlElement = element(doc, "theme-toggle")?;
    let root = doc.document_element().ok_or("Document element missing")?;
    let window = doc.default_view().ok_or("Window unavailable")?;
    let storage = window.local_storage()?;
    let saved = storage
        .as_ref()
        .and_then(|s| s.get_item("theme").ok().flatten());
    match saved.as_deref() {
        // Only light and dark are ever applied; a stored system choice (or
        // anything else) means follow the system preference.
        Some(mode @ ("light" | "dark")) => root.set_attribute("data-theme", mode)?,
        _ => root.remove_attribute("data-theme")?,
    }
    tip(&root, &button);
    let target = button.clone();
    let state = (root, button, storage);
    listen(&target, "click", move || {
        let (root, button, storage) = (&state.0, &state.1, &state.2);
        let next = match root.get_attribute("data-theme").as_deref() {
            Some("light") => Some("dark"),
            Some("dark") => None,
            // The attribute is only ever written by this control.
            _ => Some("light"),
        };
        match next {
            // Invariant: literal attribute name on the live root element.
            Some(value) => root
                .set_attribute("data-theme", value)
                .expect("data-theme applies"),
            None => root
                .remove_attribute("data-theme")
                .expect("data-theme removes"),
        }
        // Persist every mode, including system, so a reload restores it.
        // Storage may refuse in privacy modes; the mode still applies live.
        if let Some(s) = storage {
            let _ = s.set_item("theme", next.unwrap_or("system"));
        }
        tip(root, button);
    })?;
    Ok(())
}

// The tooltip persists across states and always names the current mode.
fn tip(root: &Element, button: &HtmlElement) {
    let mode = match root.get_attribute("data-theme").as_deref() {
        Some("light") => "light",
        Some("dark") => "dark",
        // Absent or unrecognized attributes mean the system preference rules.
        _ => "system",
    };
    // The title attribute setter cannot fail.
    button.set_title(&format!("Theme: {mode}"));
}

// Mode tabs: create and scan are mutually exclusive views, and leaving the
// scanner view stops the camera so nothing keeps running hidden.
fn tabs(doc: &Document, stop_camera: Rc<dyn Fn()>) -> Result<(), JsValue> {
    let create_tab: HtmlButtonElement = element(doc, "tab-create")?;
    let scan_tab: HtmlButtonElement = element(doc, "tab-scan")?;
    let create_panel: HtmlElement = element(doc, "panel-create")?;
    let scan_panel: HtmlElement = element(doc, "panel-scan")?;
    let show = {
        let (tab_create, tab_scan, panel_create, panel_scan, stop_camera) = (
            create_tab.clone(),
            scan_tab.clone(),
            create_panel.clone(),
            scan_panel.clone(),
            stop_camera.clone(),
        );
        move |scan_active: bool| {
            // Invariant: literal attribute name on live elements.
            tab_create
                .set_attribute("aria-selected", if scan_active { "false" } else { "true" })
                .expect("tab state applies");
            tab_scan
                .set_attribute("aria-selected", if scan_active { "true" } else { "false" })
                .expect("tab state applies");
            panel_create.set_hidden(scan_active);
            panel_scan.set_hidden(!scan_active);
            if !scan_active {
                stop_camera();
            }
        }
    };
    show(false);
    listen(&create_tab, "click", {
        let show = show.clone();
        move || show(false)
    })?;
    listen(&scan_tab, "click", move || show(true))?;
    Ok(())
}

pub fn start() -> Result<(), JsValue> {
    let doc = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("Document unavailable")?;
    forms::mount(&doc)?;
    let stop_camera = scanner::mount(&doc)?;
    theme(&doc)?;
    tabs(&doc, stop_camera)?;
    let button = element::<Element>(&doc, "generate")?;
    let status = element::<Element>(&doc, "status")?;
    let preview = element::<Element>(&doc, "preview")?;
    let downloads = element::<HtmlElement>(&doc, "downloads")?;
    let svg_link = element::<HtmlAnchorElement>(&doc, "download-svg")?;
    let png_link = element::<HtmlAnchorElement>(&doc, "download-png")?;
    let pdf_link = element::<HtmlAnchorElement>(&doc, "download-pdf")?;
    let eps_link = element::<HtmlAnchorElement>(&doc, "download-eps")?;
    let run: Rc<dyn Fn()> = {
        let (doc, status, preview, downloads) = (
            doc.clone(),
            status.clone(),
            preview.clone(),
            downloads.clone(),
        );
        let (svg_link, png_link, pdf_link, eps_link) = (
            svg_link.clone(),
            png_link.clone(),
            pdf_link.clone(),
            eps_link.clone(),
        );
        Rc::new(move || {
            let (doc, status, preview, downloads) = (
                doc.clone(),
                status.clone(),
                preview.clone(),
                downloads.clone(),
            );
            let (svg_link, png_link, pdf_link, eps_link) = (
                svg_link.clone(),
                png_link.clone(),
                pdf_link.clone(),
                eps_link.clone(),
            );
            spawn_local(async move {
                match generate(&doc).await {
                    Ok(exports) => {
                        // Only validated colors, numeric coordinates, and
                        // validated data-URL images enter this markup.
                        preview.set_inner_html(&exports.markup);
                        svg_link.set_href(&exports.svg);
                        png_link.set_href(&exports.png);
                        pdf_link.set_href(&exports.pdf);
                        eps_link.set_href(&exports.eps);
                        downloads.set_hidden(false);
                        status.set_text_content(Some("QR code ready."));
                    }
                    Err(error) => {
                        preview.set_text_content(None);
                        downloads.set_hidden(true);
                        // DOMException-style errors carry no string; Debug keeps them visible.
                        let message = error
                            .as_string()
                            .unwrap_or_else(|| format!("Render failed: {error:?}"));
                        status.set_text_content(Some(&message));
                    }
                }
            });
        })
    };
    listen(&button, "click", {
        let run = run.clone();
        move || run()
    })?;
    // Releasing the slider refreshes the exports once a QR exists; before
    // that the resolution simply applies to the next Create click.
    let size = element::<HtmlInputElement>(&doc, "size")?;
    listen(&size, "change", {
        let (run, downloads) = (run.clone(), downloads.clone());
        move || {
            if downloads.get_attribute("hidden").is_none() {
                run();
            }
        }
    })?;
    Ok(())
}

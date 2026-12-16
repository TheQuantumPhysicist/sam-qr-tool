mod forms;
mod scanner;

use sam_qr_tool::artwork::Artwork;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Blob, CanvasRenderingContext2d, ClipboardItem, Document, Element, HtmlAnchorElement,
    HtmlButtonElement, HtmlCanvasElement, HtmlElement, HtmlImageElement, HtmlInputElement,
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

// Renders a payload's presentation: the raw text plus its structured info
// box (Type plus labeled fields), shared by the scan and preview panels.
fn fill_payload_info(info: &HtmlElement, doc: &Document, text: &str) {
    let parsed = sam_qr_tool::content::parse::classify(text);
    info.set_text_content(None);
    let row = |class: &str, content: String| {
        // Invariant: "p" is a valid tag on the live document.
        let p = doc.create_element("p").expect("p creates");
        p.set_class_name(class);
        p.set_text_content(Some(&content));
        let _ = info.append_child(&p);
    };
    row("scan-type", format!("Type: {}", parsed.kind));
    for (label, value) in &parsed.fields {
        row("scan-row", format!("{label}: {value}"));
    }
    info.set_hidden(false);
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

// Listener variant whose callback receives the event object.
fn listen_event<E: JsCast + wasm_bindgen::convert::FromWasmAbi>(
    target: &web_sys::EventTarget,
    event: &str,
    callback: impl FnMut(E) + 'static,
) -> Result<(), JsValue> {
    let cb = Closure::<dyn FnMut(E)>::new(callback);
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
    payload: String,
    markup: String,
    svg: String,
    png: String,
    pdf: String,
    eps: String,
}

// The generated PNG rides to the clipboard as a real image blob; the click
// gesture supplies the transient activation the write requires.
async fn copy_png(doc: &Document) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("Window unavailable")?;
    let navigator = window.navigator();
    if !js_sys::Reflect::has(&navigator, &"clipboard".into()).unwrap_or(false) {
        return Err("Copy to clipboard is not supported in this browser.".into());
    }
    let png = element::<HtmlAnchorElement>(doc, "download-png")?;
    // The browser builds the blob itself from the data URL; hand-built
    // blobs fail the clipboard's read-back (DataError).
    let response = JsFuture::from(window.fetch_with_str(&png.href()))
        .await?
        .dyn_into::<web_sys::Response>()?;
    let blob: Blob = JsFuture::from(response.blob()?).await?.dyn_into()?;
    let record = js_sys::Object::new();
    js_sys::Reflect::set(&record, &"image/png".into(), &blob.into())?;
    let item = ClipboardItem::new_with_record_from_str_to_blob_promise(&record)?;
    let seq = js_sys::Array::new();
    seq.push(&item.into());
    JsFuture::from(navigator.clipboard().write(&seq.into())).await?;
    Ok(())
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
        payload: payload.clone(),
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
    let restored = forms::mount(&doc)?;
    let stop_camera = scanner::mount(&doc)?;
    theme(&doc)?;
    tabs(&doc, stop_camera)?;
    let status = element::<Element>(&doc, "status")?;
    let export_status = element::<Element>(&doc, "export-status")?;
    let copy = element::<HtmlButtonElement>(&doc, "copy-image")?;
    let preview = element::<Element>(&doc, "preview")?;
    let export_block = element::<HtmlElement>(&doc, "export-block")?;
    let reveal = element::<HtmlButtonElement>(&doc, "reveal-payload")?;
    let shown = element::<HtmlElement>(&doc, "shown-payload")?;
    let details_wrap = element::<HtmlElement>(&doc, "preview-details")?;
    let preview_info = element::<HtmlElement>(&doc, "preview-info")?;
    let summary = element::<Element>(&doc, "download-summary")?;
    let downloads = element::<HtmlElement>(&doc, "downloads")?;
    let svg_link = element::<HtmlAnchorElement>(&doc, "download-svg")?;
    let png_link = element::<HtmlAnchorElement>(&doc, "download-png")?;
    let pdf_link = element::<HtmlAnchorElement>(&doc, "download-pdf")?;
    let eps_link = element::<HtmlAnchorElement>(&doc, "download-eps")?;
    let last_payload: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let run: Rc<dyn Fn()> = {
        let (
            doc,
            status,
            preview,
            downloads,
            last_payload,
            reveal,
            details_wrap,
            export_block,
            export_status,
            copy,
        ) = (
            doc.clone(),
            status.clone(),
            preview.clone(),
            downloads.clone(),
            last_payload.clone(),
            reveal.clone(),
            details_wrap.clone(),
            export_block.clone(),
            export_status.clone(),
            copy.clone(),
        );
        let (svg_link, png_link, pdf_link, eps_link) = (
            svg_link.clone(),
            png_link.clone(),
            pdf_link.clone(),
            eps_link.clone(),
        );
        Rc::new(move || {
            let (
                doc,
                status,
                preview,
                downloads,
                last_payload,
                reveal,
                details_wrap,
                export_block,
                export_status,
                copy,
            ) = (
                doc.clone(),
                status.clone(),
                preview.clone(),
                downloads.clone(),
                last_payload.clone(),
                reveal.clone(),
                details_wrap.clone(),
                export_block.clone(),
                export_status.clone(),
                copy.clone(),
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
                        // validated data-URL images enter this markup. The
                        // inline SVG stays crisp at any display size, so the
                        // preview never depends on the export resolution.
                        preview.set_inner_html(&exports.markup);
                        svg_link.set_href(&exports.svg);
                        png_link.set_href(&exports.png);
                        pdf_link.set_href(&exports.pdf);
                        eps_link.set_href(&exports.eps);
                        *last_payload.borrow_mut() = exports.payload;
                        reveal.set_hidden(false);
                        copy.set_hidden(false);
                        // A fresh QR collapses the previous reveal.
                        details_wrap.set_hidden(true);
                        // The saved filenames carry the resolution, confirming
                        // what the slider chose is exactly what gets saved.
                        // Invariant: the resolution slider is structural.
                        let size = element::<HtmlInputElement>(&doc, "size")
                            .expect("size control exists")
                            .value();
                        svg_link.set_download(&format!("sam-qr-tool-{size}.svg"));
                        png_link.set_download(&format!("sam-qr-tool-{size}.png"));
                        pdf_link.set_download(&format!("sam-qr-tool-{size}.pdf"));
                        eps_link.set_download(&format!("sam-qr-tool-{size}.eps"));
                        downloads.set_hidden(false);
                        // The export controls exist only while a QR exists.
                        export_block.set_hidden(false);
                        // The export size line lives under the separator,
                        // next to the files it describes; the line above
                        // stays reserved for form errors.
                        status.set_class_name("");
                        status.set_text_content(None);
                        export_status
                            .set_text_content(Some(&format!("Downloads ready at {size} Px.")));
                    }
                    Err(error) => {
                        preview.set_text_content(None);
                        downloads.set_hidden(true);
                        // No QR, no export controls to show for it.
                        export_block.set_hidden(true);
                        export_status.set_text_content(None);
                        // A failed generate leaves no QR: every preview
                        // control collapses with it.
                        reveal.set_hidden(true);
                        details_wrap.set_hidden(true);
                        copy.set_hidden(true);
                        status.set_class_name("error");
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
    // "Show contents": reveals the encoded payload in a subtle line.
    {
        let (doc, last_payload, shown, details_wrap, preview_info, reveal2) = (
            doc.clone(),
            last_payload.clone(),
            shown.clone(),
            details_wrap.clone(),
            preview_info.clone(),
            reveal.clone(),
        );
        listen(&reveal, "click", move || {
            let showing = details_wrap.get_attribute("hidden").is_none();
            if showing {
                details_wrap.set_hidden(true);
                reveal2.set_text_content(Some("View QR contents"));
            } else {
                shown.set_text_content(Some(&last_payload.borrow()));
                fill_payload_info(&preview_info, &doc, &last_payload.borrow());
                details_wrap.set_hidden(false);
                reveal2.set_text_content(Some("Hide QR contents"));
            }
        })?;
    }
    // The single Download control remembers the last chosen format.
    for (id, name) in [
        ("download-svg", "SVG"),
        ("download-png", "PNG"),
        ("download-pdf", "PDF"),
        ("download-eps", "EPS"),
    ] {
        listen(&element::<HtmlAnchorElement>(&doc, id)?.into(), "click", {
            let summary = summary.clone();
            move || {
                summary.set_text_content(Some(&format!("Download {name}")));
            }
        })?;
    }

    // Enter in any field submits the form, exactly like the button click.
    let form = element::<Element>(&doc, "create-form")?;
    listen_event::<web_sys::Event>(&form, "submit", {
        let run = run.clone();
        move |event| {
            event.prevent_default();
            run();
        }
    })?;
    // Cmd+Enter on macOS, Ctrl+Enter on Windows/Linux: generate from any
    // field, but only while the create panel is the one in view.
    let key_doc = doc.clone();
    listen_event::<web_sys::KeyboardEvent>(&doc, "keydown", {
        let run = run.clone();
        move |event| {
            if !(event.meta_key() || event.ctrl_key()) || event.key() != "Enter" {
                return;
            }
            let create_in_view = key_doc
                .get_element_by_id("panel-create")
                .is_some_and(|panel| panel.get_attribute("hidden").is_none());
            if !create_in_view {
                return;
            }
            event.prevent_default();
            run();
        }
    })?;
    // Releasing the slider refreshes the exports once a QR exists; before
    // that the resolution simply applies to the next Create click.
    let size = element::<HtmlInputElement>(&doc, "size")?;
    if restored {
        // The restored form re-generates its QR on first paint.
        run();
    }
    listen(&size, "change", {
        let (run, downloads) = (run.clone(), downloads.clone());
        move || {
            if downloads.get_attribute("hidden").is_none() {
                run();
            }
        }
    })?;

    // The preview is inline SVG, so the browser's own menu has no Copy
    // Copy image: the click gesture gives the clipboard write its required
    // transient activation; the outcome lands in the export status line.
    let copy_doc = doc.clone();
    let copy_status = export_status.clone();
    listen(&copy, "click", move || {
        let (doc, export_status) = (copy_doc.clone(), copy_status.clone());
        spawn_local(async move {
            let message = match copy_png(&doc).await {
                Ok(()) => "PNG copied to the clipboard.".to_owned(),
                // A string error is one of ours; anything else is the
                // browser's own failure and names itself here.
                Err(e) => e
                    .as_string()
                    .unwrap_or_else(|| format!("Copy failed: {e:?}")),
            };
            web_sys::console::log_1(&format!("copy-image: {message}").into());
            export_status.set_text_content(Some(&message));
        });
    })?;
    Ok(())
}

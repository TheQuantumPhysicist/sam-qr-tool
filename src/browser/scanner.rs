use super::{element, listen, listen_event};
use sam_qr_tool::decode::rgba;
use sam_qr_tool::decode::scan::{Attempt, frame_attempts};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlButtonElement, HtmlCanvasElement, HtmlElement,
    HtmlInputElement, HtmlVideoElement, ImageBitmap, MediaStream, MediaStreamConstraints,
    MediaStreamTrack, MediaTrackConstraints, Window,
};

struct Tracks(MediaStream);
impl Drop for Tracks {
    fn drop(&mut self) {
        for track in self.0.get_tracks() {
            track.unchecked_into::<MediaStreamTrack>().stop();
        }
    }
}
struct Live {
    token: Rc<()>,
    _tracks: Tracks,
    window: Window,
    timer: i32,
    _tick: Closure<dyn FnMut()>,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.window.clear_interval_with_handle(self.timer);
    }
}
enum Camera {
    Off,
    Starting(Rc<()>),
    Live(Live),
}
struct View {
    window: Window,
    doc: Document,
    video: HtmlVideoElement,
    status: Element,
    mark: HtmlElement,
    result: Element,
    info: HtmlElement,
    progress: Element,
    toggle: HtmlButtonElement,
    state: RefCell<Camera>,
    frame_logged: RefCell<bool>,
}
impl View {
    // Takes ownership of whatever camera state exists, leaving Off: the
    // single commit point for camera teardown.
    fn release(&self) {
        match self.state.replace(Camera::Off) {
            Camera::Live(live) => drop(live),
            Camera::Starting(_) | Camera::Off => (),
        }
    }
    // The verdict mark beside the status text: a green check on a read,
    // a red cross on a miss, cleared on every new attempt.
    fn mark_pass(&self) {
        self.mark.set_class_name("pass");
        self.mark.set_hidden(false);
    }
    fn mark_fail(&self) {
        self.mark.set_class_name("fail");
        self.mark.set_hidden(false);
    }
    fn mark_clear(&self) {
        self.mark.set_hidden(true);
    }
    // Teardown for stop, cancel, page hide, and errors. The camera button label
    // carries the running state, so a plain stop clears the status line.
    fn end(&self, message: Option<&str>) {
        self.release();
        self.mark_clear();
        self.video.set_src_object(None);
        self.video.set_hidden(true);
        self.video.set_class_name("");
        self.progress.set_class_name("");
        self.toggle.set_text_content(Some("Start camera"));
        self.status.set_text_content(message);
    }
    fn show_result(&self, text: &str) {
        self.result.set_text_content(Some(text));
        super::fill_payload_info(&self.info, &self.doc, text);
    }
    fn clear_result(&self) {
        self.result.set_text_content(None);
        self.info.set_text_content(None);
        self.info.set_hidden(true);
    }
    // A successful read releases the camera but freezes the viewfinder on
    // the last frame with the green flash, so the signal is actually seen.
    fn finish_read(&self, text: &str) {
        self.release();
        self.mark_pass();
        self.show_result(text);
        self.video.set_class_name("caught");
        self.progress.set_class_name("caught");
        // The camera is released: the button must offer starting again.
        self.toggle.set_text_content(Some("Start camera"));
        self.status.set_text_content(Some("QR code found."));
    }
    // Ownership of the video element, checked identically before and after
    // the Camera::Live commit: the session token answers for both phases.
    fn current(&self, id: &Rc<()>) -> bool {
        match &*self.state.borrow() {
            Camera::Starting(token) => Rc::ptr_eq(token, id),
            Camera::Live(live) => Rc::ptr_eq(&live.token, id),
            Camera::Off => false,
        }
    }
    // Shared by the file input and clipboard pastes: decode one image file.
    fn decode_file(self: &Rc<Self>, file: &web_sys::File, source: &str) {
        self.end(Some(&format!("Reading the {source} image…")));
        self.clear_result();
        // Own every handle: the spawned task must not borrow the method frame.
        let v = Rc::clone(self);
        let file = file.clone();
        let source = source.to_owned();
        spawn_local(async move {
            let result = async {
                let bitmap: ImageBitmap =
                    JsFuture::from(v.window.create_image_bitmap_with_blob(&file)?)
                        .await?
                        .dyn_into()?;
                // The same magnified-crop plan as the camera: small codes in
                // large uploaded images decode on the crop attempts.
                let decoded = run_attempts(
                    frame_attempts(bitmap.width(), bitmap.height()),
                    |attempt| {
                        v.scan(attempt, |ctx| {
                            ctx.draw_image_with_image_bitmap_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                                &bitmap,
                                f64::from(attempt.source_x),
                                f64::from(attempt.source_y),
                                f64::from(attempt.source_w),
                                f64::from(attempt.source_h),
                                0.,
                                0.,
                                f64::from(attempt.canvas_w),
                                f64::from(attempt.canvas_h),
                            )
                        })
                    },
                );
                bitmap.close();
                decoded
            }
            .await;
            // The camera was started while decoding: the live session owns
            // the status and result now, so this outcome stands down.
            if !matches!(&*v.state.borrow(), Camera::Off) {
                return;
            }
            // The outcome names its source so a paste or drop is never
            // mistaken for a silent no-op.
            match result {
                Ok(Some(text)) => {
                    v.mark_pass();
                    v.status
                        .set_text_content(Some(&format!("QR code found in the {source} image.")));
                    v.show_result(&text);
                }
                Ok(None) => {
                    v.mark_fail();
                    v.status.set_text_content(Some(&format!(
                        "No QR code found in the {source} image."
                    )));
                }
                Err(e) => {
                    v.mark_fail();
                    v.status.set_text_content(Some(&format!(
                        "Could not read the {source} image: {}",
                        error(&e)
                    )));
                }
            }
        });
    }
    // One decode attempt: draw the plan's source rectangle into its canvas,
    // then decode. The plan itself is pure Rust (decode::scan).
    fn scan(
        &self,
        attempt: &Attempt,
        draw: impl FnOnce(&CanvasRenderingContext2d) -> Result<(), JsValue>,
    ) -> Result<Option<String>, JsValue> {
        if attempt.canvas_w == 0 || attempt.canvas_h == 0 {
            return Err("Empty image".into());
        }
        let canvas = self
            .doc
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        canvas.set_width(attempt.canvas_w);
        canvas.set_height(attempt.canvas_h);
        let ctx = canvas
            .get_context("2d")?
            .ok_or("Canvas unavailable")?
            .dyn_into::<CanvasRenderingContext2d>()?;
        draw(&ctx)?;
        Ok(rgba(
            attempt.canvas_w,
            attempt.canvas_h,
            &ctx.get_image_data(
                0.,
                0.,
                f64::from(attempt.canvas_w),
                f64::from(attempt.canvas_h),
            )?
            .data(),
        )?)
    }
    async fn acquire(self: &Rc<Self>, id: Rc<()>) -> Result<(), JsValue> {
        // A bare facingMode string is an "ideal" hint in the WebRTC spec: the
        // rear camera is preferred where one exists, and the default camera
        // stays fine elsewhere. Decode cost stays bounded by the scan cap.
        let video = MediaTrackConstraints::new();
        video.set_facing_mode(&"environment".into());
        let constraints = MediaStreamConstraints::new();
        constraints.set_video(&video.into());
        let promise = self
            .window
            .navigator()
            .media_devices()?
            .get_user_media_with_constraints(&constraints)?;
        let tracks = Tracks(JsFuture::from(promise).await?.dyn_into()?);
        if !self.current(&id) {
            return Ok(());
        }
        // The resolution log belongs to the session, not to the page.
        *self.frame_logged.borrow_mut() = false;
        self.video.set_src_object(Some(&tracks.0));
        self.video.set_hidden(false);
        let playback = self.video.play()?;
        let weak = Rc::downgrade(self);
        let tick = Closure::new(move || {
            if let Some(v) = weak.upgrade() {
                let video = &v.video;
                if video.ready_state() < 2 {
                    return;
                }
                let (w, h) = (video.video_width(), video.video_height());
                {
                    let mut logged = v.frame_logged.borrow_mut();
                    if !*logged {
                        *logged = true;
                        web_sys::console::info_1(
                            &format!("Sam QR Tool: scanning {w}x{h} camera frames").into(),
                        );
                    }
                }
                // The attempt order (whole frame, then magnified center crops)
                // is pure Rust; this loop only feeds it pixels.
                match run_attempts(frame_attempts(w, h), |attempt| {
                    v.scan(attempt, |ctx| {
                        ctx.draw_image_with_html_video_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                            video,
                            f64::from(attempt.source_x),
                            f64::from(attempt.source_y),
                            f64::from(attempt.source_w),
                            f64::from(attempt.source_h),
                            0.,
                            0.,
                            f64::from(attempt.canvas_w),
                            f64::from(attempt.canvas_h),
                        )
                    })
                }) {
                    Ok(Some(text)) => {
                        v.finish_read(&text);
                    }
                    Ok(None) => {
                        v.video.set_class_name("");
                        v.progress.set_class_name("live");
                    }
                    Err(e) => match e.as_string().as_deref() {
                        Some(text) if text == sam_qr_tool::decode::UNREADABLE => {
                            // A pattern is in view but the read failed: the
                            // user is close, so tell them to hold steady.
                            v.status
                                .set_text_content(Some("QR code detected: hold steady…"));
                            v.video.set_class_name("close");
                            v.progress.set_class_name("close");
                        }
                        _ => {
                            v.status.set_text_content(Some(&error(&e)));
                            v.video.set_class_name("");
                            v.progress.set_class_name("live");
                        }
                    },
                }
            }
        });
        let timer = self
            .window
            .set_interval_with_callback_and_timeout_and_arguments_0(
                tick.as_ref().unchecked_ref(),
                250,
            )?;
        self.state.replace(Camera::Live(Live {
            token: id.clone(),
            _tracks: tracks,
            window: self.window.clone(),
            timer,
            _tick: tick,
        }));
        // The button label and progress bar carry the running state, so the
        // permission note clears once the stream is live.
        self.status.set_text_content(None);
        if let Err(error_value) = JsFuture::from(playback).await
            && self.current(&id)
        {
            self.end(Some(error(&error_value).as_str()));
        }
        Ok(())
    }
}
// Feeds an attempt plan to a draw-and-decode closure: the first successful
// decode wins; otherwise the first error is surfaced; otherwise no code.
fn run_attempts(
    attempts: impl IntoIterator<Item = Attempt>,
    mut draw: impl FnMut(&Attempt) -> Result<Option<String>, JsValue>,
) -> Result<Option<String>, JsValue> {
    let mut last_error = None;
    for attempt in attempts {
        match draw(&attempt) {
            Ok(Some(text)) => return Ok(Some(text)),
            Ok(None) => (),
            Err(e) => {
                last_error.get_or_insert(e);
            }
        }
    }
    match last_error {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

fn error(e: &JsValue) -> String {
    e.as_string()
        .unwrap_or_else(|| format!("Scan failed: {e:?}"))
}
// Returns a stop closure so other controllers can release the camera.
pub fn mount(doc: &Document) -> Result<Rc<dyn Fn()>, JsValue> {
    let v = Rc::new(View {
        window: doc.default_view().ok_or("Window unavailable")?,
        doc: doc.clone(),
        video: element(doc, "camera")?,
        status: element(doc, "scan-status-text")?,
        mark: element::<HtmlElement>(doc, "scan-mark")?,
        result: element(doc, "scan-result")?,
        info: element(doc, "scan-info")?,
        progress: element(doc, "scan-progress")?,
        toggle: element(doc, "camera-toggle")?,
        state: RefCell::new(Camera::Off),
        frame_logged: RefCell::new(false),
    });
    let press = v.clone();
    listen(&v.toggle, "click", move || {
        // Exhaustive over Camera: Off starts, Starting cancels, Live stops.
        if matches!(
            &*press.state.borrow(),
            Camera::Starting(_) | Camera::Live(_)
        ) {
            press.end(None);
        } else {
            press.toggle.set_text_content(Some("Stop camera"));
            press.video.set_class_name("");
            press.progress.set_class_name("live");
            press
                .status
                .set_text_content(Some("Waiting for camera permission…"));
            press.clear_result();
            let id = Rc::new(());
            press.state.replace(Camera::Starting(id.clone()));
            spawn_local({
                let press = press.clone();
                async move {
                    if let Err(e) = press.acquire(id.clone()).await
                        && press.current(&id)
                    {
                        press.end(Some(error(&e).as_str()));
                    }
                }
            });
        }
    })?;
    let hide = v.clone();
    listen(&v.window, "pagehide", move || hide.end(None))?;
    let input: HtmlInputElement = element(doc, "scan-file")?;
    // Reserved before the listener below moves the view, so the caller can
    // release the camera when the scanner view is hidden.
    let stop = v.clone();
    let selection = input.clone();
    let change_view = v.clone();
    listen(&input, "change", move || {
        match selection.files().and_then(|fs| fs.get(0)) {
            Some(file) => change_view.decode_file(&file, "uploaded"),
            None => change_view.end(Some("No file selected.")),
        }
    })?;

    // Drag-and-drop: an image file dropped anywhere scans it too. dragover
    // must be prevented or the browser navigates to the file.
    let over_view = v.clone();
    listen_event::<web_sys::DragEvent>(&v.window, "dragover", move |event| {
        event.prevent_default();
        if let Ok(section) = element::<Element>(&over_view.doc, "scan-block") {
            // Class-only cosmetic failure; the drop still works.
            section.set_class_name("scan drop-target");
        }
    })?;
    let leave_view = v.clone();
    listen_event::<web_sys::DragEvent>(&v.window, "dragleave", move |_event| {
        if let Ok(section) = element::<Element>(&leave_view.doc, "scan-block") {
            section.set_class_name("scan");
        }
    })?;
    let drop_view = v.clone();
    listen_event::<web_sys::DragEvent>(&v.window, "drop", move |event| {
        event.prevent_default();
        if let Ok(section) = element::<Element>(&drop_view.doc, "scan-block") {
            section.set_class_name("scan");
        }
        let Some(data) = event.data_transfer() else {
            return;
        };
        let Some(files) = data.files() else {
            return;
        };
        for i in 0..files.length() {
            let Some(file) = files.get(i) else { continue };
            if !file.type_().starts_with("image/") {
                continue;
            }
            drop_view.decode_file(&file, "dropped");
            if let Ok(tab) = element::<HtmlButtonElement>(&drop_view.doc, "tab-scan") {
                tab.click();
            }
            break;
        }
    })?;

    // Pasting an image anywhere scans it and reveals the result, switching
    // to the scan tab so the field is in view.
    let paste_view = v.clone();
    listen_event::<web_sys::ClipboardEvent>(&v.window, "paste", move |event| {
        let Some(clipboard) = event.clipboard_data() else {
            return;
        };
        let items = clipboard.items();
        for i in 0..items.length() {
            let Some(item) = items.get(i) else { continue };
            if !item.type_().starts_with("image/") {
                continue;
            }
            if let Ok(Some(file)) = item.get_as_file() {
                paste_view.decode_file(&file, "pasted");
                // Structural invariant: the scan tab exists; a missing tab
                // only skips the auto-switch, never the decode.
                if let Ok(tab) = element::<HtmlButtonElement>(&paste_view.doc, "tab-scan") {
                    tab.click();
                }
            }
            break;
        }
    })?;
    Ok(Rc::new(move || stop.end(None)))
}

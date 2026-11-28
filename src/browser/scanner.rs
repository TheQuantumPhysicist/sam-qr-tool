use super::{element, listen};
use sam_qr_tool::decode::rgba;
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlButtonElement, HtmlCanvasElement,
    HtmlInputElement, HtmlVideoElement, ImageBitmap, MediaStream, MediaStreamConstraints,
    MediaStreamTrack, Window,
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
    result: Element,
    toggle: HtmlButtonElement,
    state: RefCell<Camera>,
}
impl View {
    // Teardown for stop, cancel, page hide, and errors. The camera button label
    // carries the running state, so a plain stop clears the status line.
    fn end(&self, message: Option<&str>) {
        match self.state.replace(Camera::Off) {
            Camera::Live(live) => drop(live),
            Camera::Starting(_) | Camera::Off => (),
        }
        self.video.set_src_object(None);
        self.video.set_hidden(true);
        self.toggle.set_text_content(Some("Start camera"));
        self.status.set_text_content(message);
    }
    fn current(&self, id: &Rc<()>) -> bool {
        match &*self.state.borrow() {
            Camera::Starting(token) => Rc::ptr_eq(token, id),
            Camera::Live(_) | Camera::Off => false,
        }
    }
    fn scan(
        &self,
        w: u32,
        h: u32,
        draw: impl FnOnce(&CanvasRenderingContext2d, f64, f64) -> Result<(), JsValue>,
    ) -> Result<Option<String>, JsValue> {
        let max = w.max(h);
        if max == 0 || w == 0 || h == 0 {
            return Err("Empty image".into());
        }
        let dim = |v: u32| {
            u32::try_from(u64::from(v) * u64::from(max.min(2048)) / u64::from(max))
                .map(|n| n.max(1))
                .map_err(|_| JsValue::from_str("Invalid image dimensions"))
        };
        let (w, h) = (dim(w)?, dim(h)?);
        let canvas = self
            .doc
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        canvas.set_width(w);
        canvas.set_height(h);
        let ctx = canvas
            .get_context("2d")?
            .ok_or("Canvas unavailable")?
            .dyn_into::<CanvasRenderingContext2d>()?;
        let (dw, dh) = (f64::from(w), f64::from(h));
        draw(&ctx, dw, dh)?;
        Ok(rgba(w, h, &ctx.get_image_data(0., 0., dw, dh)?.data())?)
    }
    async fn acquire(self: &Rc<Self>, id: Rc<()>) -> Result<(), JsValue> {
        let constraints = MediaStreamConstraints::new();
        constraints.set_video(&JsValue::TRUE);
        let promise = self
            .window
            .navigator()
            .media_devices()?
            .get_user_media_with_constraints(&constraints)?;
        let tracks = Tracks(JsFuture::from(promise).await?.dyn_into()?);
        if !self.current(&id) {
            return Ok(());
        }
        self.video.set_src_object(Some(&tracks.0));
        self.video.set_hidden(false);
        let playback = self.video.play()?;
        let stream = tracks.0.clone();
        let weak = Rc::downgrade(self);
        let tick = Closure::new(move || {
            if let Some(v) = weak.upgrade() {
                let video = &v.video;
                if video.ready_state() < 2 {
                    return;
                }
                match v.scan(video.video_width(), video.video_height(), |ctx, w, h| {
                    ctx.draw_image_with_html_video_element_and_dw_and_dh(video, 0., 0., w, h)
                }) {
                    Ok(Some(text)) => {
                        v.result.set_text_content(Some(&text));
                        v.end(Some("QR code found."));
                    }
                    Ok(None) => (),
                    Err(e) => v.status.set_text_content(Some(&error(&e))),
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
            _tracks: tracks,
            window: self.window.clone(),
            timer,
            _tick: tick,
        }));
        self.status.set_text_content(Some("Scanning…"));
        if let Err(error_value) = JsFuture::from(playback).await
            && self.video.src_object().as_ref() == Some(&stream)
        {
            self.end(Some(error(&error_value).as_str()));
        }
        Ok(())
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
        status: element(doc, "scan-status")?,
        result: element(doc, "scan-result")?,
        toggle: element(doc, "camera-toggle")?,
        state: RefCell::new(Camera::Off),
    });
    let press = v.clone();
    listen(&v.toggle, "click", move || {
        // Exhaustive over Camera: Off starts, Starting cancels, Live stops.
        let running = match &*press.state.borrow() {
            Camera::Off => false,
            Camera::Starting(_) | Camera::Live(_) => true,
        };
        if running {
            press.end(None);
        } else {
            press.toggle.set_text_content(Some("Stop camera"));
            press
                .status
                .set_text_content(Some("Waiting for camera permission…"));
            press.result.set_text_content(None);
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
    listen(&input, "change", move || {
        v.end(Some("Reading image…"));
        v.result.set_text_content(None);
        let Some(file) = selection.files().and_then(|fs| fs.get(0)) else {
            v.status.set_text_content(Some("No file selected."));
            return;
        };
        let v = v.clone();
        spawn_local(async move {
            let result = async {
                let bitmap: ImageBitmap =
                    JsFuture::from(v.window.create_image_bitmap_with_blob(&file)?)
                        .await?
                        .dyn_into()?;
                let res = v.scan(bitmap.width(), bitmap.height(), |ctx, w, h| {
                    ctx.draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, 0., 0., w, h)
                });
                bitmap.close();
                res
            }
            .await;
            match result {
                Ok(Some(text)) => {
                    v.status.set_text_content(Some("QR code found."));
                    v.result.set_text_content(Some(&text));
                }
                Ok(None) => v.status.set_text_content(Some("No QR code found.")),
                Err(e) => v.status.set_text_content(Some(&error(&e))),
            }
        });
    })?;
    Ok(Rc::new(move || stop.end(None)))
}

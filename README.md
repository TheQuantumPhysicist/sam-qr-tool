# Sam QR Tool

A static Rust/WASM QR studio: generate QR codes for 14 content types, customize the design, export PNG, SVG, PDF, or EPS at any resolution, and scan QR codes from an uploaded image or the camera. Everything runs in the browser; nothing is uploaded.

## Build

1. Install Rust through [rustup](https://rustup.rs): `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (run the rustup installer from rustup.rs on Windows).
2. Add the WASM target: `rustup target add wasm32-unknown-unknown`.
3. Install Trunk and the test runner: `cargo install --locked trunk cargo-nextest`. Trunk downloads the wasm-bindgen CLI that matches `Cargo.lock` (0.2.130) on the first build; to preinstall it yourself: `cargo install --locked wasm-bindgen-cli --version 0.2.130`.
4. No application configuration is required.

## Run

- `trunk serve --release`: open the printed local URL, type your text or URL, style the design if you like, then choose Create QR code. Use the release profile for camera scanning; unoptimized wasm decodes slowly.
- `trunk build --release`: build the static site into `dist/`, then serve it over HTTP or HTTPS with any file server, for example `python3 -m http.server -d dist 8080`.
- `cargo nextest run --all`: run the native payload, artwork, decoding, and randomness tests. The PDF and EPS render check additionally needs [ghostscript](https://ghostscript.com) and runs with `cargo nextest run --all -- --ignored`.

## Notes

Scan an uploaded image or start the camera to scan live. Camera access needs localhost or HTTPS and browser permission. Stopping the camera or a successful live decode releases the tracks. Neither frames nor payloads are sent to a service.

PDF and EPS print classic square codes: gradients, patterns, and logos are SVG and PNG features. Very dense patterns, light colors, and non-square eyes can hurt scanability; the interface says so where QRCode Monkey does.

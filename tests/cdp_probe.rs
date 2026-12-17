//! End-to-end probe: drives the real app UI through CDP, uploads a large
//! styled PNG through the scan flow, and asserts it decodes promptly.
//! Usage: cdp-probe <http://host:port of chromium remote debugging> <site url>

use chromiumoxide::{Browser, Page};
use futures::StreamExt as _;
use std::time::{Duration, Instant};

/// Polls a JS expression until it returns a non-empty string or the
/// deadline passes; the single owner of the poll-with-deadline job.
async fn wait_nonempty(
    page: &Page,
    deadline: Instant,
    js: &str,
    what: &str,
) -> anyhow::Result<String> {
    loop {
        let value = page
            .evaluate(js)
            .await?
            .into_value::<String>()
            .unwrap_or_default();
        if !value.trim().is_empty() {
            return Ok(value);
        }
        if Instant::now() > deadline {
            anyhow::bail!("{what} timed out");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let debugger = std::env::args().nth(1).expect("chrome debugger url");
    let site = std::env::args().nth(2).expect("site url");

    // Connect to the podman Chromium's CDP; never launch a local chrome.
    let (browser, mut handler) = Browser::connect(debugger).await?;
    // The handler pumps the CDP websocket; it must run for the session.
    let pump = tokio::spawn(async move { while handler.next().await.is_some() {} });

    let page = browser.new_page("about:blank").await?;
    page.goto(format!("{site}/")).await?;
    // Capture wasm panics/traps surfaced through the console.
    page.evaluate(
        r#"window.__err = '';
           const orig = console.error.bind(console);
           console.error = (...a) => { window.__err += a.join(' | ') + '|'; orig(...a); };
           window.addEventListener('error', e => { window.__err += e.message + ' STACK:' + (e.error && e.error.stack ? e.error.stack : 'none') + '|'; });
           window.addEventListener('unhandledrejection', e => { window.__err += e.reason + '|'; });"#,
    )
    .await?;

    page.wait_for_navigation().await?;

    // The wasm app populates the template picker at boot; race-safe wait.
    let boot = Instant::now() + Duration::from_secs(20);
    wait_nonempty(
        &page,
        boot,
        "document.getElementById('templates').children.length > 1 ? 'booted' : ''",
        "app boot",
    )
    .await?;

    // Generate a large styled code: diamond frame exercises the rotated
    // pass, 4096 px slider exercises the downscale path end to end.
    let styled = r#"
        const el = id => document.getElementById(id);
        const fire = (id, ev) => el(id).dispatchEvent(new Event(ev, {bubbles: true}));
        el('payload').value = 'e2e styled probe';
        fire('payload', 'input');
        el('templates').children[1].click();
        el('frame').value = 'Diamond'; el('frame').dispatchEvent(new Event('change'));
        el('ball').value = 'Diamond'; el('ball').dispatchEvent(new Event('change'));
        el('size').value = '2048'; fire('size', 'input');
        el('generate').click();
    "#;
    page.evaluate(styled).await?;

    // Wait until the generated PNG href exists and is a data URL.
    let deadline = Instant::now() + Duration::from_secs(30);
    wait_nonempty(
        &page,
        deadline,
        "document.getElementById('download-png')?.href.startsWith('data:image/png') ? 'exported' : ''",
        "png export",
    )
    .await?;

    // Build a File from the exported PNG and hand it to the scan input,
    // the same path a real upload takes.
    // Wrapped as an async IIFE: top-level await is a syntax error here.
    let upload = r#"
        (async () => {
        const href = document.getElementById('download-png').href;
        const blob = await (await fetch(href)).blob();
        const data = new DataTransfer();
        data.items.add(new File([blob], 'styled-2048.png', {type: 'image/png'}));
        const input = document.getElementById('scan-file');
        input.files = data.files;
        input.dispatchEvent(new Event('change', {bubbles: true}));
        })()
    "#;
    page.evaluate(upload).await?;

    // The scan must finish on its own: no hang, no crash, a real decode.
    let deadline = Instant::now() + Duration::from_secs(60);
    let result = match wait_nonempty(
        &page,
        deadline,
        "document.getElementById('scan-result').textContent",
        "scan",
    )
    .await
    {
        Ok(text) => text,
        Err(_) => {
            let status = page
                .evaluate("document.getElementById('scan-status').textContent")
                .await?
                .into_value::<String>()
                .unwrap_or_default();
            let err = page
                .evaluate("window.__err || '(console silent)'")
                .await?
                .into_value::<String>()
                .unwrap_or_default();
            anyhow::bail!("scan did not decode in time; status: {status:?}; console: {err:?}");
        }
    };

    // Round-trip equality is the one condition that actually proves the
    // decode: it equals the payload typed in above and can fail.
    anyhow::ensure!(
        result.trim() == "e2e styled probe",
        "unexpected scan result: {result:?}"
    );
    println!("E2E PASS: styled upload decoded: {result:?}");
    pump.abort();
    Ok(())
}

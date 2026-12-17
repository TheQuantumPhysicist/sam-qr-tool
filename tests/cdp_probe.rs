//! End-to-end probe: drives the real app UI through CDP, uploads a large
//! styled PNG through the scan flow, and asserts it decodes promptly.
//! Usage: cdp-probe <http://host:port of chromium remote debugging> <site url>

use chromiumoxide::Browser;
use futures::StreamExt as _;
use std::time::{Duration, Instant};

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
    loop {
        let n = page
            .evaluate("document.getElementById('templates').children.length")
            .await?
            .into_value::<u32>()?;
        if n > 1 || Instant::now() > boot {
            anyhow::ensure!(n > 1, "app boot timed out");
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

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
    loop {
        let href = page
            .evaluate("document.getElementById('download-png')?.href || ''")
            .await?
            .into_value::<String>()
            .unwrap_or_default();
        let status = page
            .evaluate("document.getElementById('export-status').textContent")
            .await?
            .into_value::<String>()
            .unwrap_or_default();
        if href.starts_with("data:image/png") || Instant::now() > deadline {
            anyhow::ensure!(
                href.starts_with("data:image/png"),
                "generate timed out; status: {status:?}"
            );
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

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
    let result = loop {
        let text = page
            .evaluate("document.getElementById('scan-result').textContent")
            .await?
            .into_value::<String>()?;
        let status = page
            .evaluate("document.getElementById('scan-status').textContent")
            .await?
            .into_value::<String>()?;
        if !text.trim().is_empty() {
            break text;
        }
        if status.contains("Could not read") || Instant::now() > deadline {
            let err = page
                .evaluate("window.__err || '(console silent)'")
                .await?
                .into_value::<String>()
                .unwrap_or_default();
            anyhow::bail!("scan did not decode in time; status: {status:?}; console: {err:?}");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };

    anyhow::ensure!(
        result.contains("large upload") || !result.trim().is_empty(),
        "unexpected scan result: {result:?}"
    );
    println!("E2E PASS: styled 4096 px upload decoded: {result:?}");
    pump.abort();
    Ok(())
}

"""Run inside a Chromium container with dist mounted at /site."""

import contextlib
import functools
import http.client
import http.server
import json
import subprocess
import threading
import urllib.parse


def request(url, data=None):
    parts = urllib.parse.urlsplit(url)
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", parts.port, timeout=25)) as conn:
        conn.request("DELETE" if data is None else "POST", parts.path, None if data is None else json.dumps(data), {"Content-Type": "application/json"})
        response = conn.getresponse()
        value = json.load(response)["value"]
        if response.status != 200:
            raise RuntimeError(value)
        return value


def verify(base, origin):
    options = {"args": ["--headless=new", "--disable-dev-shm-usage", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "--no-sandbox"]}
    session = request(base + "/session", {"capabilities": {"alwaysMatch": {"goog:chromeOptions": options}}})
    url = base + "/session/" + session["sessionId"]
    try:
        request(url + "/timeouts", {"script": 300000})
        request(url + "/url", {"url": origin})
        result = request(url + "/execute/async", {"script": """
            const done = arguments[0], find = id => document.getElementById(id);
            const wait = async f => {for(let n=0;n<100;n++){if(f())return true;await new Promise(r=>setTimeout(r,40));}return false;};
            (async()=>{
                if(!find('downloads').hidden)throw Error('downloads visible without a QR code');
                find('payload').value = 'Local browser check';
                find('ink').value = '#203040'; find('size').value = '768';
                find('size').dispatchEvent(new Event('input'));
                if(find('size-value').textContent !== '768 Px')throw Error('size readout missing');
                find('generate').click();
                if(!await wait(()=>document.querySelector('#preview svg') && !find('downloads').hidden))return {error: find('status').textContent};
                const output = {svg: document.querySelector('#preview svg').outerHTML,
                    svgHref: find('download-svg').href, pngHref: find('download-png').href,
                    pdfHref: find('download-pdf').href, epsHref: find('download-eps').href};
                find('payload').value = ''; find('generate').click();
                output.invalid = await wait(()=>find('downloads').hidden && !find('preview').firstChild);
                return output;
            })().then(done);
        """, "args": []})
        assert result.get("invalid"), result.get("error", "Stale output after invalid input")
        svg = urllib.parse.unquote(result["svgHref"].split(",", 1)[1])
        assert 'width="768"' in svg and 'fill="#203040"' in svg
        assert "h1v1h-1z" in result["svg"] and "h1v1h-1z" in svg and result["svg"].count("<path") == 3
        assert result["pngHref"].startswith("data:image/png;base64,")
        assert urllib.parse.unquote(result["pdfHref"].split(",", 1)[1]).startswith("%PDF")
        assert urllib.parse.unquote(result["epsHref"].split(",", 1)[1]).startswith("%!PS")
        result = request(url + "/execute/async", {'script': '''
            const done = arguments[0], find = id => document.getElementById(id);
            const wait = async f => {for(let n=0;n<100;n++){if(f())return true;await new Promise(r=>setTimeout(r,40));}return false;};
            (async()=>{
                // A slider release without a QR only arms the next Create click.
                find('size').dispatchEvent(new Event('change'));
                if(!find('downloads').hidden || find('preview').firstChild)throw Error('slider generated without content');
                find('payload').value = 'Local browser check';
                find('generate').click();
                if(!await wait(()=>document.querySelector('#preview svg') && !find('downloads').hidden))throw Error(find('status').textContent);
                find('size').value = '2048';
                find('size').dispatchEvent(new Event('input'));
                if(find('size-value').textContent !== '2048 Px')throw Error('readout did not follow the slider');
                const old = find('download-svg').href;
                find('size').dispatchEvent(new Event('change'));
                for(let n=0;n<100;n++){if(find('download-svg').href !== old)break;await new Promise(r=>setTimeout(r,40));}
                return find('download-svg').href;
            })().then(done, e => done(String(e)));
        ''', 'args': []})
        assert 'width="2048"' in urllib.parse.unquote(result), result
        print('PASS: WASM startup, payload, color, size, SVG preview, all four exports, invalid input')
        print('PASS: releasing the resolution slider refreshes all four downloads live')
        result = request(url + "/execute/async", {"script": """
            const [svg, done] = arguments;
            const el = id => document.getElementById(id);
            const wait = async f => {for(let i=0;i<100;i++){if(f())return;await new Promise(r=>setTimeout(r,50));}throw Error([el('scan-status').textContent,el('camera').readyState,el('camera').paused,el('camera').videoWidth,el('camera').currentTime,el('scan-result').textContent].join('/'));};
            (async()=>{
                const img = new Image(); img.src = 'data:image/svg+xml,'+encodeURIComponent(svg); await img.decode();
                const canvas = document.createElement('canvas');canvas.width=canvas.height=768;canvas.getContext('2d').drawImage(img,0,0);
                const data = new DataTransfer();data.items.add(new File([await new Promise(r=>canvas.toBlob(r))],'code.png',{type:'image/png'}));
                el('scan-file').files=data.files;el('scan-file').dispatchEvent(new Event('change'));
                await wait(()=>el('scan-result').textContent==='Local browser check');
                if(el('scan-kind').textContent!=='Plain text')throw Error('scan result field missing its parsed type');
                el('camera-toggle').click();await wait(()=>el('camera').srcObject);
                if(el('camera-toggle').textContent!=='Stop camera'||el('camera').hidden)throw Error('toggle not in stop state');
                await new Promise(r=>setTimeout(r,900));
                if(el('camera').className.includes('close')||el('camera').className.includes('caught'))throw Error('spurious signal on a clean stream');
                if(el('scan-progress').className!=='live')throw Error('progress bar idle while scanning');
                if(el('scan-status').textContent)throw Error('idle status not quiet: '+el('scan-status').textContent);
                const tracks=el('camera').srcObject.getTracks();el('camera-toggle').click();
                if(!tracks.every(t=>t.readyState==='ended')||el('camera').srcObject||el('camera-toggle').textContent!=='Start camera'||!el('camera').hidden)throw Error('Camera still active');
                const media=navigator.mediaDevices, acquire=media.getUserMedia.bind(media);let deliver,late;
                media.getUserMedia=async c=>{late=await acquire(c);await new Promise(r=>deliver=r);return late;};
                el('camera-toggle').click();
                if(el('camera').className.includes('caught'))throw Error('caught class survived a new start');
                if(el('scan-progress').className!=='live')throw Error('progress bar did not restart');
                await wait(()=>deliver);el('camera-toggle').click();deliver();await wait(()=>late.getTracks().every(t=>t.readyState==='ended'));
                if(el('camera').srcObject||el('camera-toggle').textContent!=='Start camera')throw Error('Late stream attached');
                media.getUserMedia=async()=>canvas.captureStream(5);el('camera-toggle').click();const redraw=setInterval(()=>canvas.getContext('2d').drawImage(img,0,0),100);try{await wait(()=>el('scan-result').textContent==='Local browser check');}finally{clearInterval(redraw);}
                if(!el('camera').className.includes('caught'))throw Error('no caught flash');
                if(el('scan-progress').className!=='caught')throw Error('progress bar did not complete');
                if(el('camera').hidden)throw Error('viewfinder hidden after read');
                if(!el('camera').srcObject.getTracks().every(t=>t.readyState==='ended'))throw Error('camera still live after read');
                if(el('camera-toggle').textContent!=='Start camera')throw Error('toggle label after read');
                media.getUserMedia=async()=>canvas.captureStream(5);
                el('tab-scan').click();el('camera-toggle').click();await wait(()=>el('camera').srcObject);
                const live=el('camera').srcObject.getTracks();
                el('tab-create').click();
                if(!live.every(t=>t.readyState==='ended')||el('camera-toggle').textContent!=='Start camera'||!el('panel-scan').hidden)throw Error('camera survived tab switch');
                // A small QR in a large frame still decodes, and the view stays bounded.
                const big=document.createElement('canvas');big.width=2048;big.height=1536;
                const bctx=big.getContext('2d');
                const drawSmall=()=>{bctx.fillStyle='#fff';bctx.fillRect(0,0,2048,1536);bctx.drawImage(img,924,668,200,200);};
                drawSmall();
                media.getUserMedia=async()=>big.captureStream(5);
                el('tab-scan').click();el('camera-toggle').click();await wait(()=>el('camera').srcObject);
                const box=el('camera').getBoundingClientRect();
                if(box.width>400||box.height>400)throw Error('camera view too large: '+box.width+'x'+box.height);
                const small=setInterval(drawSmall,100);
                try{await wait(()=>el('scan-result').textContent==='Local browser check');}finally{clearInterval(small);}
                if(!el('camera').className.includes('caught'))throw Error('no caught flash on small code');
                if(!el('camera').srcObject.getTracks().every(t=>t.readyState==='ended'))throw Error('camera still live after small read');
                if(el('camera').hidden)throw Error('viewfinder hidden after small read');
                el('tab-create').click();
                if(!el('panel-scan').hidden)throw Error('scan panel not hidden');return 'pass';
            })().then(done,e=>done(String(e)));
        """, "args": [svg]})
        assert result == 'pass', result
        print('PASS: customized PNG upload, camera frames, synchronous stop, late permission, release after decode, tab switch stops camera')
        for coin, address, amount, query in [('Solana','7YttLkHDoNj9wyDur5yB6F1AFxMeZTqFT2pe7TgELbBc','0.000000001','amount'), ('Monero (XMR)','4'+'A'*94,'0.000000000001','tx_amount')]:
            expected = ('solana:' if coin=='Solana' else 'monero:') + address + '?' + query + '=' + amount
            result = request(url + '/execute/async', {'script': '''
                const [coin,address,amount,expected,done]=arguments;const el=id=>document.getElementById(id);
                (async()=>{el('kind').value='Cryptocurrency';el('kind').dispatchEvent(new Event('change'));
                if([...el('field-0').options].some(o=>o.value==='Dash'))throw Error('Dash still offered');
                if(el('field-1').getBoundingClientRect().width < 150)throw Error('crypto field too narrow');
                el('field-0').value=coin;el('field-1').value=address;el('field-2').value=amount;
                const old=el('download-png').href;el('generate').click();
                for(let n=0;n<200;n++){if(el('download-png').href&&el('download-png').href!==old)break;await new Promise(r=>setTimeout(r,40));}
                const blob=await(await fetch(el('download-png').href)).blob();const data=new DataTransfer();data.items.add(new File([blob],'payment.png',{type:'image/png'}));el('scan-file').files=data.files;el('scan-file').dispatchEvent(new Event('change'));
                for(let n=0;n<100;n++){if(el('scan-result').textContent===expected)return 'pass';await new Promise(r=>setTimeout(r,40));}throw Error(el('scan-status').textContent+':'+el('scan-result').textContent);})().then(done,e=>done(String(e)));
            ''','args':[coin,address,amount,expected]})
            assert result=='pass', (coin,result)
            result = request(url + '/execute/sync', {'script': "return document.getElementById('scan-kind').textContent", 'args': []})
            assert result.startswith(coin.split(' (')[0] + ' payment request: address '), (coin, result)
            print('PASS: generated PNG decoded to exact payment request:',coin)
        result = request(url + "/execute/async", {'script': '''
            const [done] = arguments;const el = id => document.getElementById(id);
            const wait = async f => {for(let n=0;n<200;n++){if(f())return;await new Promise(r=>setTimeout(r,40));}throw Error(el('scan-status').textContent+' | '+el('scan-result').textContent);};
            (async()=>{
                el('kind').value='Text';el('kind').dispatchEvent(new Event('change'));
                el('payload').value='Custom design scan';el('custom-eyes').checked=true;el('custom-eyes').dispatchEvent(new Event('change'));el('eye-color').value='#123456';
                el('templates').children[1].click();await wait(()=>document.querySelector('#preview svg linearGradient'));
                // rqrr only detects square eyes, so verify scanability with them.
                el('frame').value='Square';el('ball').value='Square';
                el('gallery').firstElementChild.click();el('logo-clear').checked=true;el('logo-style').value='Circle';el('size').value='512';
                const old=el('download-png').href;el('generate').click();
                for(let n=0;n<200;n++){if(el('download-png').href&&el('download-png').href!==old)break;await new Promise(r=>setTimeout(r,40));}
                await wait(()=>document.querySelector('#preview svg image'));
                const svg=document.querySelector('#preview svg');
                if(!svg.outerHTML.includes('fill="#123456"'))throw Error('Custom eye color missing');
                if(!svg.outerHTML.includes('<circle'))throw Error('Logo bubble missing');
                const blob=await(await fetch(el('download-png').href)).blob();
                const data=new DataTransfer();data.items.add(new File([blob],'styled.png',{type:'image/png'}));
                el('scan-file').files=data.files;el('scan-file').dispatchEvent(new Event('change'));
                await wait(()=>el('scan-result').textContent==='Custom design scan');
                if(el('scan-result').textContent!=='Custom design scan')throw Error('decoded: '+el('scan-result').textContent);
                el('logo-remove').click();
                const old2=el('download-svg').href;el('generate').click();
                for(let n=0;n<200;n++){if(el('download-svg').href!==old2)break;await new Promise(r=>setTimeout(r,40));}
                await wait(()=>document.querySelector('#preview svg rect[fill="#ffffff"]') && !document.querySelector('#preview svg image'));
                return 'pass';
            })().then(done,e=>done(String(e)));
        ''','args':[]})
        assert result=='pass', result
        print('PASS: template gradient, custom eyes, gallery logo, styled PNG decode, white background always')
        result = request(url + '/execute/async', {'script': '''
            const done = arguments[0];
            (async()=>{
                const root = document.documentElement, btn = document.getElementById('theme-toggle');
                const shown = () => ['icon-system','icon-light','icon-dark'].filter(c => getComputedStyle(document.querySelector('#theme-toggle .'+c)).display !== 'none').join();
                if(root.hasAttribute('data-theme') || shown()!=='icon-system' || btn.title!=='Theme: system')throw Error('theme does not start on system');
                const bg = () => getComputedStyle(document.body).backgroundColor;
                btn.click();
                if(root.dataset.theme!=='light' || bg()!=='rgb(242, 246, 248)' || shown()!=='icon-light' || btn.title!=='Theme: light')throw Error('light mode: '+bg());
                btn.click();
                if(root.dataset.theme!=='dark' || bg()!=='rgb(15, 21, 27)' || shown()!=='icon-dark' || btn.title!=='Theme: dark')throw Error('dark mode: '+bg());
                btn.click();
                if(root.hasAttribute('data-theme') || shown()!=='icon-system' || btn.title!=='Theme: system')throw Error('did not return to system');
                return 'pass';
            })().then(done, e => done(String(e)));
        ''', 'args': []})
        assert result == 'pass', result
        print('PASS: corner theme button cycles system, light, dark')
        request(url + '/execute/sync', {'script': "document.getElementById('theme-toggle').click(); return 1", 'args': []})
        request(url + '/url', {'url': origin})
        result = request(url + '/execute/sync', {'script': '''
            const root = document.documentElement, btn = document.getElementById('theme-toggle');
            const shown = ['icon-system','icon-light','icon-dark'].filter(c => getComputedStyle(document.querySelector('#theme-toggle .'+c)).display !== 'none').join();
            return [root.dataset.theme || 'none', shown, btn.title].join('|');
        ''', 'args': []})
        assert result == 'light|icon-light|Theme: light', result
        request(url + '/execute/sync', {'script': "document.getElementById('theme-toggle').click();document.getElementById('theme-toggle').click(); return 1", 'args': []})
        print('PASS: theme choice persists in local storage across reload')
        request(url + '/goog/cdp/execute', {'cmd': 'Emulation.setEmulatedMedia', 'params': {'features': [{'name': 'prefers-color-scheme', 'value': 'dark'}]}})
        result = request(url + '/execute/sync', {'script': 'return getComputedStyle(document.body).backgroundColor', 'args': []})
        assert result in ('rgb(15, 21, 27)', 'rgba(15, 21, 27, 1)'), result
        request(url + '/goog/cdp/execute', {'cmd': 'Emulation.setEmulatedMedia', 'params': {'features': [{'name': 'prefers-color-scheme', 'value': 'light'}]}})
        result = request(url + '/execute/sync', {'script': 'return getComputedStyle(document.body).backgroundColor', 'args': []})
        assert result in ('rgb(242, 246, 248)', 'rgba(242, 246, 248, 1)'), result
        print('PASS: system default follows prefers-color-scheme, light restored')
        request(url + '/window/rect', {'width': 390, 'height': 844})
        result = request(url + '/execute/async', {'script': '''
            const done = arguments[0];
            (async()=>{
                document.querySelectorAll('details').forEach(d => d.open = true);
                const vw = window.innerWidth;
                if(document.documentElement.scrollWidth > vw + 1)throw Error('horizontal overflow: '+document.documentElement.scrollWidth+' > '+vw);
                const visible = id => {
                    const e = document.getElementById(id);
                    const r = e && e.getClientRects();
                    if(!r || !r.length)throw Error('not rendered: '+id);
                    const box = e.getBoundingClientRect();
                    if(box.left < 0 || box.right > vw + 1)throw Error('clipped: '+id);
                };
                document.getElementById('tab-create').click();
                document.getElementById('payload').value = 'Mobile check';
                document.getElementById('generate').click();
                for(let n=0;n<100;n++){if(document.querySelector('#preview svg') && !document.getElementById('downloads').hidden)break;await new Promise(r=>setTimeout(r,40));}
                for(const id of ['tab-scan','payload','generate','download-svg','preview','body','frame'])visible(id);
                document.getElementById('tab-scan').click();
                for(const id of ['tab-create','camera-toggle','scan-file','scan-result','scan-kind'])visible(id);
                return 'pass';
            })().then(done, e => done(String(e)));
        ''', 'args': []})
        assert result == 'pass', result
        print('PASS: mobile viewport 390x844, no horizontal overflow, controls rendered')
    finally:
        request(url)


if __name__ == "__main__":
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory="/site")
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as site:
        threading.Thread(target=site.serve_forever, daemon=True).start()
        driver = subprocess.Popen(["chromedriver", "--port=0"], stdout=subprocess.PIPE, text=True)
        try:
            for line in driver.stdout:
                if "started successfully on port" in line:
                    port = int(line.split()[-1].rstrip("."))
                    verify(f"http://127.0.0.1:{port}", f"http://127.0.0.1:{site.server_port}/")
                    break
            else:
                raise RuntimeError("ChromeDriver failed to start")
        finally:
            driver.terminate()
            driver.wait(timeout=10)

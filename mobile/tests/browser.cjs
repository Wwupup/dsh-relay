// Run via cargo test -p relay-server mobile_browser -- --ignored --nocapture
const assert = require('node:assert/strict');
const path = require('node:path');
const http = require('node:http');
const { chromium } = require('playwright');
const ip = '192.0.2.111';
// No external DNS, trusted root or device required. The browser sees distinct HTTPS
// origins while this transport replaces the TLS edge with a loopback-only forward.
async function edge(cdp,{requestId,request:req,resourceType},universal=false) {
  const u = new URL(req.url);
  function fulfill(responseCode,headers,bytes) {
    const responseHeaders = Object.entries(headers).map(([name,value]) => ({name,value}));
    return cdp.send('Fetch.fulfillRequest',{requestId,responseCode,responseHeaders,body:bytes.toString('base64')});
  }
  if (u.hostname === 'tauri.localhost') {
    const name = u.pathname === '/' ? 'index.html' : u.pathname.slice(1);
    if (name === 'pin') {
      const headers = new Headers(req.headers);
      assert.equal(headers.get('x-relay-gateway'),ip);
      return fulfill(200,{'content-type':'text/plain'},Buffer.from('ok'));
    }
    if (universal && name === 'gateway.js') {
      // Allow only our TEST-NET fixture in addition to the production policy.
      const script = `const fixedIP = '';
        document.addEventListener('DOMContentLoaded', () => {
          const accepts = publicIPv4;
          publicIPv4 = value => value === '${ip}' || accepts(value);
        });`;
      return fulfill(200,{'content-type':'application/javascript'},Buffer.from(script));
    }
    assert(['index.html', 'board.css','theme.css','gateway.js','keys.js','app.js','jsqr/jsQR.js'].includes(name));
    const mime = {'.html':'text/html','.css':'text/css','.js':'text/javascript','.svg':'image/svg+xml'};
    return fulfill(200,{'content-type':mime[path.extname(name)]},name === 'gateway.js' ? Buffer.from(`const fixedIP = '${ip}';`) : require('node:fs').readFileSync(path.join(__dirname, '../web', name)));
  }
  assert.equal(u.hostname, ip);
  const headers = {...req.headers, host:u.hostname, 'x-real-ip':'192.0.2.1', 'x-forwarded-proto':'https'};
  // CDP pauses before Chromium appends Fetch Metadata headers.
  if (resourceType === 'Document') Object.assign(headers,{'sec-fetch-mode':'navigate','sec-fetch-dest':'document'});
  const response = await new Promise((resolve,reject) => {
    http.request({hostname:'127.0.0.1', port:process.env.TEST_PORT, method:req.method,
      path:u.pathname + u.search, headers}, resolve).on('error',reject).end(req.postData);
  });
  const body = [];
  for await (const part of response) body.push(part);
  if (process.env.TRACE_UI && response.statusCode === 401) console.log('assist:',Buffer.concat(body).includes('start.click()'));
  const h = response.headers;
  if (h['set-cookie']) h['set-cookie'] = h['set-cookie'].join('\n');
  delete h['transfer-encoding'];
  delete h.connection;
  await fulfill(response.statusCode,h,Buffer.concat(body));
}

function consoleCommand(command) {
  const socket = require('node:net').connect(process.env.TEST_SOCKET);
  const lines = require('node:readline').createInterface({input:socket})[Symbol.asyncIterator]();
  socket.write(command+'\n');
  return {send:line=>socket.write(line+'\n'), read:async ()=>(await lines.next()).value};
}
async function universalPair(browser) {
  const page = await browser.newPage({viewport:{width:320,height:680}});
  page.setDefaultTimeout(5000);
  const cdp = await page.context().newCDPSession(page);
  const remote = [];
  page.on('pageerror',err=>console.error(err.message));
  if (process.env.TRACE_UI) page.on('response',r=>console.log('universal',r.status(),r.url()));
  cdp.on('Fetch.requestPaused', event => {
    const url = new URL(event.request.url);
    if (url.hostname !== 'tauri.localhost') remote.push(url.pathname);
    return edge(cdp,event,true);
  });
  await cdp.send('Fetch.enable');
  await page.goto('https://tauri.localhost/');
  await page.waitForSelector('#scan');
  const qr = consoleCommand('PAIR3');
  const payload = (await qr.read()).split(' ')[1];
  const scan = text => page.evaluate(text => enroll(scanPayload(text)),text);
  for (const bad of ['127.0.0.1','10.2.3.4','169.254.169.254','192.168.1.2','100.64.0.1',
    '172.20.1.2','255.0.0.1','0.0.0.0','08.8.8.8','8.8.8.8:443','8.8.8.8@host','8.8.8.256','8.8.8.8/']) {
    assert.equal(await page.evaluate(text => scanPayload(text),payload.replace(ip,bad)),null);
  }
  await scan('DSH2:'+payload.split(':')[2]);
  assert.equal(await page.inputValue('#address'),'');
  await page.fill('#address','127.0.0.1');
  await page.click('#bind button:last-child');
  await page.waitForSelector('#invalid');
  await page.click('#decline');
  await scan(payload);
  assert.equal(await page.inputValue('#address'),ip);
  await page.click('#decline');
  await page.evaluate(()=>dispatchEvent(new Event('online')));
  assert.equal(await page.evaluate(()=>localStorage.relayGateway),undefined);
  assert.deepEqual(remote,[]);
  await scan(payload);
  await page.click('#bind button:last-child');
  await page.waitForSelector('#board').catch(async e => {
    console.error('Pairing failed:',await page.textContent('#notice'),remote);
    throw e;
  });
  assert.equal((await qr.read()).split(' ')[0],'QR');
  assert.equal(await qr.read(),'OK');
  assert.equal(await page.evaluate(()=>localStorage.relayGateway),ip);
  assert(!(await page.evaluate(()=>JSON.stringify(localStorage))).includes(payload.split(':')[2].toLowerCase()));
  // Mock Android's main-frame WebMessage acknowledgement on cold start.
  await page.addInitScript(()=>{
    window.RelayGateway = {postMessage(value) {
      window.pinned = value;
      this.onmessage({data:'ok'});
    }};
  });
  await page.reload();
  await page.waitForSelector('#board');
  assert.equal(await page.evaluate(()=>window.pinned),ip);
  const before = remote.length;
  await scan(payload.replace(ip,'1.1.1.1'));
  assert.match(await page.textContent('#notice'),/已拒绝/);
  assert.equal(remote.length,before);
  await page.close();
  console.log('OK: universal pairing, cancel, legacy QR, cold start and pin mismatch');
}
async function run(browser) {
  const page = await browser.newPage({viewport:{width:390,height:805}, isMobile:true, hasTouch:true, locale:'zh-CN'});
  page.setDefaultTimeout(5000);
  if (process.env.TRACE_UI) {
    page.on('response', r => console.log(r.request().method(), r.url(), r.status()));
    page.on('console', msg => console.log(msg.text()));
    page.on('requestfailed', r => console.log(r.url(),r.failure()));
  }
  if (process.env.TRACE_UI) page.on('pageerror', console.log);
  const errors = [];
  const calls = [];
  page.on('request', r => calls.push(new URL(r.url()).pathname));
  page.on('pageerror', err => errors.push(err.message));
  page.on('console', msg => { if (/Content Security Policy/.test(msg.text())) errors.push(msg.text()); });
  // The local dashboard and the remote device must be different origins.
  const cdp = await page.context().newCDPSession(page);
  cdp.on('Fetch.requestPaused', event => edge(cdp,event));
  await cdp.send('Fetch.enable');
  async function capture(name) {
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    if (process.env.CAPTURE_UI) await page.screenshot({path:path.join(__dirname, '../../docs/images', name + '.png')});
  }
  await page.goto('https://tauri.localhost/');
  await page.waitForSelector('#scan');
  await capture('login');
  await page.click('#manual summary');
  const pc = consoleCommand('PAIR');
  const [pin] = (await pc.read()).split(' ');
  assert.match(pin,/^\d{10}$/);
  await page.fill('#pin',pin);
  await page.click('#pairForm button');
  await page.waitForSelector('#waiting');
  const [mode,id,...label] = (await pc.read()).split(' ');
  assert.equal(mode,'PIN');
  assert(label.join(' ').includes('浏览器'));
  assert.equal(await page.textContent('#security'),id.slice(0,12).toUpperCase());
  assert(!await page.isVisible('#board'));
  pc.send('YES');
  assert.equal(await pc.read(),'OK');
  async function connected(p) {
    if (process.env.DSH_LOGIN_FIXTURE) {
      await p.getByText('ABCD 2345').waitFor();
      assert(!await p.isVisible('#token-form'));
      assert(!await p.isVisible('#auth-pair-request'));
      await p.getByText('请在电脑上确认连接').waitFor();
      if (process.env.CAPTURE_UI && p === page) await p.screenshot({path:path.join(__dirname,'../../target/confirm.png')});
    }
    await p.getByText('DSH fixture').waitFor();
    assert.equal(p.url(),'https://'+ip+'/');
    assert.equal(await p.evaluate(()=>localStorage.relayKey),undefined);
    if (process.env.DSH_TOUCH_TEST) await require('../../desktop/tests/touch.cjs')(p);
    await p.goto('https://tauri.localhost/index.html');
    await p.waitForSelector('#board');
  }
  await connected(page);
  await page.waitForSelector('#timing');
  await capture('board');
  await page.setViewportSize({width:320,height:710});
  await page.emulateMedia({colorScheme:'dark'});
  await capture('board-dark');
  await page.click('#list form:visible button');
  await page.getByText('DSH fixture').waitFor();
  assert.equal(calls.filter(p=>p==='/_relay/open').length,2);
  await page.goto('https://tauri.localhost/index.html');
  await page.click('[aria-label="管理 home"]');
  await page.click('#cancel');
  await page.click('[aria-label="管理 home"]');
  await page.click('#apply');
  await page.getByText('已停用',{exact:true}).waitFor();
  await page.click('[aria-label="管理 home"]');
  await page.click('#apply');
  await page.waitForSelector('#list .online',{state:'detached'});
  await page.waitForFunction(() => document.querySelectorAll('.status')[0].textContent === '离线');
  const admin=consoleCommand('MANAGE');
  assert.equal(JSON.parse(await admin.read())[id],label.join(' '));
  admin.send(id);
  assert.equal(await admin.read(),'OK');
  await page.reload();
  await page.waitForSelector('#scan');
  assert(!await page.isVisible('#board'));
  // Re-enrol a revoked test key with a one-time QR (no camera or real invitation).
  const qr = consoleCommand('PAIR');
  const payload = 'DSH2:' + (await qr.read()).split(' ')[1];
  await page.evaluate(async text => {
    await loadDecoder();
    if (typeof window.jsQR !== 'function') throw Error('missing local decoder');
    return enroll(scanPayload(text));
  }, payload);
  assert.equal((await qr.read()).split(' ')[0], 'QR');
  assert.equal(await qr.read(), 'OK');
  await page.waitForSelector('#board');
  await page.click('#signout');
  await page.waitForSelector('#keyLogin');
  await page.reload();
  await page.waitForSelector('#keyLogin');
  assert.deepEqual(errors,[]);
  await universalPair(browser);
}
(async () => {
  const browser = await chromium.launch({args:['--host-resolver-rules=MAP * ~NOTFOUND']});
  try { await run(browser); } finally { await browser.close(); }
})().catch(err => { console.error(err); process.exit(1); });

// Android signs in the platform keystore. ArkWeb stores a non-extractable
// CryptoKey directly in IndexedDB. LocalStorage contains no bearer secrets.
const scriptNonce = document.currentScript.nonce;
const toHex = data => Array.from(new Uint8Array(data), b => b.toString(16).padStart(2,'0')).join('');
let autoAttempted = false;
function keyView() {
    const known = !!localStorage.relayKey;
    $('pairing').hidden = known;
    $('known').hidden = !known;
    $('waiting').hidden = true;
}
async function browserProof(message, create) {
    const open = indexedDB.open('relay-identity',1);
    const db = await new Promise((resolve,reject) => {
        open.onupgradeneeded = () => open.result.createObjectStore('keys');
        open.onerror = () => reject(open.error);
        open.onsuccess = () => resolve(open.result);
    });
    // A read-write transaction serializes competing tabs. Never replace a key.
    try {
        const alg = {name:'ECDSA', namedCurve:'P-256'};
        const candidate = create ? await crypto.subtle.generateKey(alg,false,['sign','verify']) : null;
        const pair = await new Promise((resolve,reject) => {
            const tx = db.transaction('keys','readwrite');
            const store = tx.objectStore('keys');
            const read = store.get('v1');
            read.onsuccess = () => { if (!read.result && candidate) store.add(candidate,'v1'); };
            tx.oncomplete = () => resolve(read.result || candidate);
            tx.onabort = () => reject(tx.error);
        });
        if (!pair) throw Error('missing');
        const key = await crypto.subtle.exportKey('raw',pair.publicKey);
        const bytes = new TextEncoder().encode(`DSH Relay v1\n${gateway}\n${message}`);
        const signature = await crypto.subtle.sign({name:'ECDSA',hash:'SHA-256'},pair.privateKey,bytes);
        return [toHex(key),toHex(signature)];
    } finally { db.close(); }
}
function nativeProof(message) {
    return new Promise((resolve,reject) => {
        if (!window.RelayKey) return reject(Error('native'));
        const timeout = setTimeout(() => reject(Error('native')),8000);
        window.RelayKey.onmessage = ({data}) => {
            clearTimeout(timeout);
            const proof = /^(04[0-9a-f]{128}):([0-9a-f]+)(?::([\s\S]{0,64}))?$/.exec(data);
            if (proof) resolve(proof.slice(1));
            else reject(Error(data === 'missing' ? 'missing' : 'native'));
        };
        window.RelayKey.postMessage(message);
    });
}
function browserName() {
    const ua = navigator.userAgent;
    if (/Android/i.test(ua)) {
        const model = ua.match(/Android [^;()]+;\s*([^;()]+?)(?: Build\/|;|\))/i)?.[1];
        return model && model !== 'K' ? model : 'Android 浏览器';
    }
    return (/iPhone|iPad|Windows|Mac|Linux/i.exec(ua)?.[0] || '个人') + ' 浏览器';
}
// The QR is data, never a URL. The native policy independently checks the
// address and pins it for the lifetime of the process before any remote I/O.
function publicIPv4(ip) {
    const parts = ip.split('.').map(Number);
    if (parts.length !== 4 || parts.join('.') !== ip || !parts.every(n => Number.isInteger(n) && n >= 0 && n <= 255)) return false;
    const [a,b,c] = parts;
    return !(a === 0 || a === 10 || a === 127 || a >= 224 ||
        (a === 100 && b >= 64 && b <= 127) || (a === 169 && b === 254) ||
        (a === 172 && b >= 16 && b <= 31) || (a === 192 && (b === 168 ||
            (b === 0 && (c === 0 || c === 2)) || (b === 88 && c === 99))) ||
        (a === 198 && (b === 18 || b === 19 || (b === 51 && c === 100))) ||
        (a === 203 && b === 0 && c === 113));
}
function trustedIP() {
    return localStorage.relayGateway || fixedIP;
}
function confirmGateway(ip, code) {
    const field = $('address');
    field.value = ip;
    field.readOnly = !!ip;
    $('invalid').hidden = true;
    $('bind').onsubmit = event => {
        event.preventDefault();
        const address = ip || field.value.trim();
        if (!publicIPv4(address)) { $('invalid').hidden = false; return; }
        $('trust').close();
        keyLogin(code, false, address);
    };
    $('trust').showModal();
    if (!ip) field.focus();
}
$('decline').onclick = () => $('trust').close();
$('trust').onclose = () => { if (!$('trust').open) $('bind').onsubmit = null; };
async function activate(ip) {
    if (gateway) {
        if (gateway !== 'https://'+ip) throw Error('gateway');
        return;
    }
    if (fixedIP ? fixedIP !== ip : !publicIPv4(ip)) throw Error('gateway');
    if (window.RelayGateway) {
        await new Promise((resolve,reject) => {
            const timeout = setTimeout(() => reject(Error('gateway')), 4000);
            window.RelayGateway.onmessage = ({data}) => {
                clearTimeout(timeout);
                if (data === 'ok') resolve(); else reject(Error('gateway'));
            };
            window.RelayGateway.postMessage(ip);
        });
    } else if (!fixedIP) {
        // ArkWeb answers this locally; no JS interface is exposed to DSH.
        const res = await fetch('/pin', {mode:'same-origin', redirect:'error', cache:'no-store',
            headers:{'X-Relay-Gateway':ip}, signal:AbortSignal.timeout(4000)});
        if (!res.ok || await res.text() !== 'ok') throw Error('gateway');
    }
    const policy = document.createElement('meta');
    policy.httpEquiv = 'Content-Security-Policy';
    policy.content = `connect-src https://${ip}; form-action https://${ip}:*`;
    document.head.append(policy);
    localStorage.relayGateway = ip;
    gateway = 'https://'+ip;
}
async function keyLogin(code, autoOpen = false, confirmed = '') {
    if (mutating) return;
    const ip = trustedIP();
    if (!ip && !confirmed) return confirmGateway('',code);
    if (confirmed && ip && confirmed !== ip) return notice('网关地址不一致。');
    mutating = true;
    ++generation;
    let success = false, board;
    notice('');
    $('keyLogin').disabled = true;
    $('pairForm').querySelector('button').disabled = $('scan').disabled = true;
    const scanned = code.length === 64;
    $('foot').textContent = code ? '正在连接…' : '正在验证设备密钥…';
    if (scanned) $('scan').lastChild.textContent = ' 正在连接…';
    try {
        await activate(ip || confirmed);
        const response = await request('/key/challenge',{});
        if (!response.ok) throw Error(String(response.status));
        const nonce = await response.text();
        if (!/^[0-9a-f]{64}$/.test(nonce)) throw Error('nonce');
        const backend = localStorage.relayKey || (window.RelayKey ? 'android' : 'web');
        const message = `${nonce}\n${code}`;
        const [key,signature,label] = backend === 'android' ? await nativeProof(message) : await browserProof(message,!!code);
        const fingerprint = toHex(await crypto.subtle.digest('SHA-256', Uint8Array.from(key.match(/../g), b=>parseInt(b,16)))).slice(0,12).toUpperCase();
        if (code && !scanned) {
            $('security').textContent = fingerprint;
            $('pairing').hidden = true;
            $('waiting').hidden = false;
            $('pin').value = '';
        }
        const name = code ? (label || browserName()).slice(0,64) : '';
        const res = await request('/key/login',{nonce,key,signature,code,name},code && !scanned ? 110000 : 12000);
        if (res.status === 401 && !code) throw Error('missing');
        if (!res.ok) throw Error(String(res.status));
        localStorage.relayKey = backend;
        localStorage.relayFingerprint = fingerprint;
        localStorage.removeItem('relayLogout');
        const result = await res.json();
        bearer = result.session;
        board = {rows:result.rows};
        success = true;
    } catch (e) {
        if (e.message === 'missing') {
            localStorage.removeItem('relayKey');
            localStorage.removeItem('relayFingerprint');
        }
        const reasons = {
            gateway:'无法锁定网关，请检查应用版本和已绑定的地址。',
            missing:'设备未获授权或已被撤销，请重新配对。',
            native:scanned ? '请升级 DSH Relay 后重试，或手动输入配对码。' : '系统密钥暂不可用，请解锁手机后重试。',
            '429':'连续失败过多，当前 IP 已被限制 24 小时。',
            '401':'配对码错误或已过期，请检查电脑上的配对窗口。',
            '403':'本次请求已取消或过期，请重新尝试。'
        };
        if (!code && e.message === 'missing') return;
        notice(reasons[e.message] || '无法验证设备，请检查网络和浏览器存储权限。');
    } finally {
        mutating = $('refresh').disabled = $('keyLogin').disabled = false;
        $('pairForm').querySelector('button').disabled = $('scan').disabled = false;
        $('foot').textContent = 'DSH Relay · 安全中继';
        if (scanned) $('scan').lastChild.textContent = ' 扫码配对';
        keyView();
        if (success) await refresh(!!code || autoOpen,board);
        else show(false);
    }
}
$('pin').oninput = () => { $('pin').value = $('pin').value.replace(/\D/g,''); };
$('pin').onpaste = event => {
    event.preventDefault();
    const code = event.clipboardData.getData('text').replace(/\s/g,'');
    if (/^\d{10}$/.test(code)) $('pin').value = code;
};
$('pairForm').onsubmit = event => {event.preventDefault(); keyLogin($('pin').value);};
$('keyLogin').onclick = () => keyLogin('');

// Camera is active only while this dialog is open; video never leaves this page.
let scanId = 0, decoder;
function stopCamera() {
    ++scanId;
    $('video').srcObject?.getTracks().forEach(t => t.stop());
    $('video').srcObject = null;
    $('scanner').close();
}
function loadDecoder() {
    if (!decoder) decoder = new Promise((resolve,reject) => {
        const script = document.createElement('script');
        script.nonce = scriptNonce;
        script.src = 'jsqr/jsQR.js';
        script.onload = resolve;
        script.onerror = () => {decoder=null; reject(Error('load'));};
        document.head.append(script);
    });
    return decoder;
}
function scanPayload(value) {
    const match = /^DSH3:([0-9.]{7,15}):([A-Fa-f0-9]{64})$/.exec(value);
    if (match && (match[1] === fixedIP || publicIPv4(match[1]))) {
        return {ip:match[1], code:match[2].toLowerCase()};
    }
    if (/^DSH2:[A-F0-9]{64}$/i.test(value) || /^DSH1:\d{10}$/.test(value)) {
        return {ip:'', code:value.slice(5).toLowerCase()};
    }
    return null;
}
function enroll({ip,code}) {
    const pinned = trustedIP();
    if (!pinned) return confirmGateway(ip,code);
    if (ip && ip !== pinned) return notice(`二维码与本机绑定的网关 ${pinned} 不符，已拒绝连接。`);
    return keyLogin(code);
}
async function scan() {
    const current = ++scanId;
    $('scanTitle').textContent = '扫码配对';
    $('scanHint').textContent = '允许使用相机后，对准电脑上的二维码。';
    $('scanner').showModal();
    try {
        // Start the decoder while the OS is asking for permission. Never leak a
        // stream if the download fails or the scanner is dismissed meanwhile.
        const ready = loadDecoder().then(() => true, () => false);
        const stream = await navigator.mediaDevices.getUserMedia({video:{facingMode:{ideal:'environment'}},audio:false});
        if (current !== scanId) return stream.getTracks().forEach(t=>t.stop());
        const video = $('video');
        video.srcObject = stream;
        const [,loaded] = await Promise.all([video.play(), ready]);
        if (!loaded) throw Error('load');
        const canvas = document.createElement('canvas');
        const ctx = canvas.getContext('2d',{willReadFrequently:true});
        while (current === scanId) {
            const size = Math.min(video.videoWidth,video.videoHeight);
            canvas.width = canvas.height = Math.min(size,520);
            ctx.drawImage(video,(video.videoWidth-size)/2,(video.videoHeight-size)/2,size,size,0,0,canvas.width,canvas.height);
            const image = ctx.getImageData(0,0,canvas.width,canvas.height);
            const value = window.jsQR(image.data,image.width,image.height)?.data;
            const payload = value && scanPayload(value);
            if (payload) {
                stopCamera();
                return enroll(payload);
            }
            if (value) $('scanHint').textContent = '不是本次操作所需的二维码。';
            await new Promise(done => setTimeout(done,180));
        }
    } catch {
        if (current !== scanId) return;
        stopCamera();
        notice('无法使用相机，请检查相机权限和网络。' + '也可以手动输入配对码。');
    }
}
$('scan').onclick = () => scan();

'use strict';
let bearer = '', gateway = '';
const $ = id => document.getElementById(id);
const notice = message => $('notice').textContent = message;
// This script only runs in the packaged dashboard, never in a DSH document.
function request(path, data, timeout = 12000, options = {}) {
    if (!gateway) throw Error('gateway');
    return fetch(gateway+'/_relay/v3'+path, {
        method:'POST', credentials:'omit', cache:'no-store', redirect:'error',
        signal:options.signal || AbortSignal.timeout(timeout),
        headers:bearer ? {Authorization:`Bearer ${bearer}`} : {}, body:new URLSearchParams(data || {})
    });
}
let generation = 0, layout, mutating = false, timer, connecting = false, recovery;
let probes, nextProbe = 0;
function stopProbes() {
    probes?.abort();
    probes = undefined;
    nextProbe = 0;
}
// Never await diagnostics on the connection path. Two workers bound bursts when
// multiple computers are online. A cancelled batch cannot write into a new view.
async function measure(rows, force) {
    if (probes || document.hidden || (!force && performance.now() < nextProbe)) return;
    const jobs = rows.flatMap((row,i) => row.online && !row.disabled
        ? [{id:row.id,status:$('list').children[i].querySelector('.status')}] : []);
    if (!jobs.length) return;
    const single = jobs.length === 1;
    const batch = probes = new AbortController();
    nextProbe = performance.now() + 55000;
    async function worker() {
        while (jobs.length && !batch.signal.aborted) {
            const {id,status} = jobs.shift();
            const controller = new AbortController();
            const abort = () => controller.abort();
            batch.signal.addEventListener('abort', abort, {once:true});
            const timeout = setTimeout(abort, 8000);
            const start = performance.now();
            try {
                const res = await request('/latency', {id}, 8000, {signal:controller.signal});
                if (batch.signal.aborted) return;
                if (res.status === 429) { nextProbe = 0; continue; }
                if (res.status !== 204) throw Error(String(res.status));
                const total = Math.round(performance.now() - start);
                const upstream = Number(res.headers.get('x-relay-upstream-ms'));
                status.textContent = `在线 · ${total} ms`;
                if (single && res.headers.has('x-relay-upstream-ms') && upstream >= 0 && upstream <= total) {
                    $('timing').textContent = `本机 ↔ 网关约 ${total-upstream} ms · 网关 ↔ 电脑 ${upstream} ms`;
                    $('timing').hidden = false;
                }
            } catch (e) {
                if (batch.signal.aborted) return;
                const slow = controller.signal.aborted || e.message === '504';
                status.textContent = slow ? '在线 · 测速超时' : '在线 · 测速失败';
                $('timing').hidden = true;
            } finally {
                clearTimeout(timeout);
                batch.signal.removeEventListener('abort',abort);
            }
        }
    }
    await Promise.all([worker(),worker()]);
    if (probes === batch) probes = undefined;
}
function show(connected) {
    $('auth').hidden = connected;
    $('board').hidden = $('signout').hidden = !connected;
    $('retry').hidden = true;
    $('foot').textContent = 'DSH Relay · 安全中继';
    if (!connected) {
        stopProbes();
        $('control').close();
        keyView();
        $('list').replaceChildren();
        layout = undefined;
    }
}
function permitConnection(form, available) {
    const button = form.querySelector('button');
    button.disabled = !available;
    button.textContent = '连接';
}
function render(rows) {
    $('trustInfo').textContent = `网关 ${trustedIP()} · ${localStorage.relayFingerprint || ''}`;
    show(true);
    $('summary').textContent = `${rows.filter(r => r.online).length} / ${rows.length} 台在线 · 中继往返`;
    // Poll without replacing active controls. A redeemed ticket is renewed on return.
    const next = JSON.stringify(rows.map(({id,online,disabled}) => [id,online,disabled]));
    const list = $('list');
    if (layout !== next) {
        stopProbes();
        $('timing').hidden = true;
        layout = next;
        list.replaceChildren();
        for (const {id,online,disabled} of rows) {
            const row = $('device').content.firstElementChild.cloneNode(true);
            row.classList.toggle('online', online && !disabled);
            row.querySelector('strong').textContent = id;
            row.querySelector('.status').textContent = disabled ? '已停用' : online ? '在线' : '离线';
            const more = row.querySelector('.more');
            more.setAttribute('aria-label', `管理 ${id}`);
            more.onclick = () => manage(id, disabled);
            const form = row.querySelector('form');
            form.hidden = !online || disabled;
            form.onsubmit = event => {
                if (connecting || mutating) return false;
                connecting = true;
                ++generation;
                clearTimeout(timer);
                stopProbes();
                list.querySelectorAll('form button').forEach(b => b.disabled = true);
                form.querySelector('button').textContent = '连接中';
                // Recover controls if navigation is cancelled, never replay the POST.
                recovery = setTimeout(resume, 15000);
                // Returning from DSH must leave the board accessible, including on WebView reload.
                history.replaceState({board:true},'');
            };
            list.append(row);
        }
    }
    rows.forEach((r,i) => {
        const form = list.children[i].querySelector('form');
        const port = Number(r.port);
        if (port !== 443 && !(Number.isInteger(port) && port >= 9443 && port <= 9474)) throw Error('port');
        form.action = gateway + (port === 443 ? '' : ':'+port) + '/_relay/open';
        form.elements.ticket.value = r.ticket;
        permitConnection(form, !!r.ticket);
    });
}
function schedule() {
    clearTimeout(timer);
    if (!document.hidden && !$('board').hidden) timer = setTimeout(refresh, 10000);
}
async function refresh(firstPair = false, board, force = false) {
    if (!gateway || mutating || connecting || document.hidden) return;
    clearTimeout(timer);
    const current = ++generation;
    $('refresh').disabled = $('retry').disabled = true;
    try {
        if (board === undefined) {
            const res = await request('/devices');
            if (!res.ok && res.status !== 401) throw Error();
            board = res.ok ? {rows:await res.json()} : null;
        }
        if (current !== generation || document.hidden) return;
        if (!board) {
            bearer = '';
            if (localStorage.relayKey && !localStorage.relayLogout && !autoAttempted) {
                autoAttempted = true;
                show(false);
                return keyLogin('');
            }
            if (!$('board').hidden) notice('登录已过期，请重新登录。');
            else if ($('auth').hidden) notice('');
            return show(false);
        }
        notice('');
        autoAttempted=false;
        const {rows} = board;
        render(rows);
        // A click/pageshow event is not a pairing. Never auto-open again on Back.
        if (firstPair === true && rows.length === 1 && rows[0].ticket) {
            $('list').querySelector('form:not([hidden])').requestSubmit();
        } else {
            void measure(rows,force);
        }
    } catch {
        if (current !== generation) return;
        notice('无法连接网关，请检查网络后重试。');
        $('retry').hidden = !$('board').hidden || !$('auth').hidden;
        if (!$('board').hidden) {
            stopProbes();
            $('timing').hidden = true;
            $('summary').textContent = '上次状态 · 暂时无法更新';
            document.querySelectorAll('#list form').forEach(f => permitConnection(f,false));
        }
    } finally {
        if (current === generation) {
            $('refresh').disabled = $('retry').disabled = false;
            schedule();
        }
    }
}
async function mutate(url, data, button) {
    if (mutating) return;
    clearTimeout(recovery);
    connecting = false;
    generation++;
    stopProbes();
    clearTimeout(timer);
    mutating = button.disabled = true;
    notice('');
    let reload = false;
    try {
        const res = await request(url, data);
        if (res.status === 401) {
            show(false);
            return notice('登录已过期，请重新登录。');
        }
        if (!res.ok) throw Error();
        if (url === '/logout') { bearer=''; localStorage.relayLogout='1'; return show(false); }
        reload = true;
    } catch { notice('未能确认操作结果，请检查网络后刷新。'); }
    finally {
        mutating = button.disabled = $('refresh').disabled = false;
        if (reload) await refresh(); else schedule();
    }
}
function manage(id, disabled) {
    const action = disabled ? '重新启用' : '紧急断开';
    $('question').textContent = `${action} ${id}？`;
    $('detail').textContent = disabled ? '启用后需等待电脑端重新连接。' : '所有设备与这台电脑的连接都会关闭，直到你重新启用。已提交的任务不会停止。';
    $('apply').textContent = action;
    $('apply').className = disabled ? '' : 'danger';
    $('apply').onclick = () => {
        $('control').close();
        mutate(disabled ? '/enable' : '/disable', {id}, $('apply'));
    };
    $('control').showModal();
}
$('cancel').onclick = () => $('control').close();
$('signout').onclick = () => mutate('/logout', {}, $('signout'));
$('refresh').onclick = $('retry').onclick = () => refresh(false, undefined, true);
function resume() {
    clearTimeout(recovery);
    connecting = false;
    if (!bearer && !localStorage.relayKey) return;
    return refresh();
}
window.addEventListener('pageshow', event => {
    if (event.persisted) return resume();
    if (generation) return;
    if (!trustedIP() || localStorage.relayLogout || (!window.RelayKey && !localStorage.relayKey)) return show(false);
    keyLogin('', location.pathname === '/' && !history.state?.board);
});
window.addEventListener('online', () => refresh(false,undefined,true));
document.addEventListener('visibilitychange', () => {
    if (!document.hidden) return resume();
    clearTimeout(recovery);
    stopProbes();
    clearTimeout(timer);
    document.querySelectorAll('#list form').forEach(f => permitConnection(f,false));
});

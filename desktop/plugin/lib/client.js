// Native Harness client-module format. No build step or bundled React copy.
window.__ModuleLoader__.load({
  id: 'dsh-bundle-relay-pairing',
  factory: require => {
    'use strict';
    const React = require('react');
    const h = React.createElement;
    const id = 'relay-pairing';
    const title = '手机连接';
    const decisions = {approved:'已批准连接', denied:'已拒绝连接', unavailable:'申请已失效'};

    // One serialized loop for both views. Access revocation, HMR and disconnect
    // cancel in-flight operations. Never retry a decision on an ambiguous result.
    function controller(remote) {
      let state = {rows:[], busy:false, error:false, notice:'', ready:false};
      let timer, expire, message, active = true, pending;
      const views = new Set();
      function publish(change) {
        state = {...state, ...change};
        views.forEach(update => update());
      }
      function notify(notice) {
        clearTimeout(message);
        publish({notice});
        message = setTimeout(() => publish({notice:''}), 3200);
      }
      function schedule(ms) {
        clearTimeout(timer);
        if (active) timer = setTimeout(refresh, ms);
      }
      function remaining() {
        clearTimeout(expire);
        const rows = state.rows.filter(r => r.until > Date.now());
        if (rows.length !== state.rows.length) publish({rows});
        if (rows.length) expire = setTimeout(remaining, Math.max(1,Math.min(...rows.map(r=>r.until))-Date.now()));
      }
      async function refresh() {
        if (!active || pending || state.busy) return;
        const op = pending = new AbortController();
        const start = Date.now();
        let delay = 5000;
        try {
          const result = await remote.pairingRequests(AbortSignal.any([op.signal, AbortSignal.timeout(8000)]));
          if (!active || pending !== op) return;
          if (!result.ok) throw Error();
          const rows = result.value.requests.filter(row => typeof row.id === 'string' && row.id &&
            /^[23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{8}$/.test(row.code) && Number.isSafeInteger(row.expiresInMs) &&
            start + row.expiresInMs > Date.now()).map(({id,code,expiresInMs}) => ({id,code,until:start+expiresInMs}));
          delay = Math.max(Number(result.value.pollIntervalMs) || 1500, rows.length ? 1000 : document.hidden ? 5000 : 2000);
          publish({ready:true, error:false, rows});
          remaining();
        } catch {
          if (active && pending === op) publish({ready:true,error:true,rows:[]});
        } finally {
          if (pending === op) { pending = undefined; schedule(delay); }
        }
      }
      async function decide(row, decision) {
        if (!active || state.busy || row.until <= Date.now() ||
          !state.rows.some(r=>r.id===row.id && r.code===row.code)) return;
        clearTimeout(timer);
        pending?.abort();
        const op = pending = new AbortController();
        publish({busy:true});
        let text = '未能确认结果，请核对手机状态';
        try {
          const result = await remote.decidePairing(row.id, decision, AbortSignal.any([op.signal, AbortSignal.timeout(8000)]));
          if (result.ok && Object.hasOwn(decisions,result.value)) text = decisions[result.value];
        } catch {}
        if (!active || pending !== op) return;
        pending = undefined;
        publish({busy:false, rows:state.rows.filter(r=>r.id!==row.id)});
        notify(text);
        void refresh();
      }
      const wake = () => { if (!document.hidden) void refresh(); };
      document.addEventListener('visibilitychange',wake);
      void refresh();
      return {
        subscribe(fn) { views.add(fn); return () => views.delete(fn); },
        snapshot: () => state, decide, refresh,
        dispose() {
          active = false;
          clearTimeout(timer); clearTimeout(expire); clearTimeout(message);
          document.removeEventListener('visibilitychange',wake);
          pending?.abort(); pending = undefined;
          publish({rows:[], busy:true, notice:''});
          views.clear();
        }
      };
    }

    function renderViews(store) {
      const useState = () => React.useSyncExternalStore(store.subscribe, store.snapshot);
      const [blue,muted] = ['#3659df', 'color-mix(in srgb, currentColor 72%, transparent)'];
      const button = {border:'none', borderRadius:10, padding:'9px 15px', font:'inherit', fontWeight:600, cursor:'pointer'};
      const card = {padding:18, borderRadius:18, border:'1px solid #8793ad40', lineHeight:1.6, fontSize:14};
      function Requests({state}) {
        return h(React.Fragment,null,
          h('strong',{style:{fontSize:17}}, '设备请求连接'),
          h('div',{style:{color:muted,marginTop:5}},'批准后对方可完整操作此 Harness。仅当手机上的配对码一致时批准。'),
          state.rows.map(row=>h('div',{key:row.id, style:{display:'flex',alignItems:'center',gap:8,flexWrap:'wrap',marginTop:16}},
            h('code',{style:{flex:'1 0 auto',letterSpacing:1,fontSize:20,fontWeight:600}}, row.code.slice(0,4)+' '+row.code.slice(4)),
            [['deny','拒绝'],['allow','批准']].map(([action,label])=>h('button',{
              key:action,type:'button',disabled:state.busy,
              'aria-label':label+' '+row.code,
              style:{...button,background:action==='allow'?blue:'#8793ad25',color:action==='allow'?'white':'inherit',opacity:state.busy?.55:1},
              onClick:e=>{ if (e.isTrusted) void store.decide(row,action); }
            },label)) )));
      }
      function Settings() {
        const state = useState();
        return h('section',{style:{padding:22,maxWidth:680,margin:'0 auto'}},
          h('h2',{style:{fontSize:22,marginBottom:14}},title),
          h('div',{style:card},state.rows.length ? h(Requests,{state}) :
            h('div',null,h('strong',null,!state.ready?'正在检查…':state.error?'暂时无法读取配对申请':'暂时没有配对申请'),
              h('p',{style:{color:muted,margin:'8px 0 14px'}},'在手机的 DSH Relay 中连接这台电脑。收到申请后，这里和桌面窗口右下角会显示配对码。'),
              h('button',{type:'button',style:{...button,background:'#8793ad25',color:'inherit'},onClick:()=>void store.refresh()},'刷新'))));
      }
      function Overlay() {
        const state = useState();
        if (!state.notice && !state.rows.length) return null;
        return h('aside',{'aria-live':'polite',style:{...card,position:'fixed',right:22,bottom:24,
          width:'min(370px, calc(100vw - 44px))',maxHeight:'70vh',overflowY:'auto',zIndex:10010,
          pointerEvents:'auto',boxShadow:'0 10px 44px #10182831',color:'CanvasText',background:'Canvas',colorScheme:'light dark'}},
          state.notice && h('div',{role:'status'},state.notice),
          state.rows.length>0 && h(Requests,{state}));
      }
      return {Settings,Overlay};
    }
    return {
      inject: ['slots','remote','remoteAccess'],
      apply(ctx) {
        if (!('dshDesktop' in globalThis) || window !== window.top) return;
        ctx.inject(['remote.remoteConnection'], scope => {
          scope.remoteAccess.whenAccess('remoteConnection/pairingRequests', function* () {
            const store = controller(scope.remote.remoteConnection);
            yield () => store.dispose();
            const {Settings,Overlay} = renderViews(store);
            yield scope.slots.inject('settings.section', () => scope.slots.register({
              name:'settings.section', id, order:26, label:()=>title
            },Settings));
            yield scope.slots.inject('shell.overlay', () => scope.slots.register({
              name:'shell.overlay', id:'relay-pairing-popup'
            },Overlay));
          });
        });
      }
    };
  },
  meta: () => ({})
});

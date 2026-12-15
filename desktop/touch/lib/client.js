// One listener per mounted DSH composer; no socket, message or fetch interception.
window.__ModuleLoader__.load({
  id:'dsh-bundle-relay-touch',
  factory:require => {
    'use strict';
    const React = require('react');
    const pending = new WeakSet();
    const css = `
      :where(button, [role=button], [role=menuitem], [role=treeitem], a, summary) {
        -webkit-tap-highlight-color: transparent;
        touch-action: manipulation;
      }
      /* Desktop diagnostics float over the lower right of the phone composer. */
      button[aria-label^="NodeJS 诊断与 Host CPU 采样"],
      button[aria-label^="NodeJS inspector and Host CPU captures"] {display:none !important}
      [data-relay-stopping] {opacity:.62}
      [data-relay-notice] {
        position:absolute; right:4px; bottom:8px; z-index:10; max-width:calc(100% - 8px);
        background:#25304b; color:white; padding:8px 13px; border-radius:14px;
        font-size:14px; line-height:1.4; pointer-events:none;
      }`;

    function mount(ctx, id, anchor, label) {
      const card = anchor.closest('[data-composer-card]');
      if (!card) return;
      let active, hide, down;
      const lifetime = new AbortController();
      const capture = {capture:true,signal:lifetime.signal};
      function notice(text, duration = 0) {
        clearTimeout(hide);
        anchor.hidden = false;
        anchor.textContent = text;
        if (duration) hide = setTimeout(() => { anchor.hidden = true; }, duration);
      }
      function target(event) {
        if (!event.isTrusted || !(event.target instanceof Element)) return;
        const button = event.target.closest('button:not(:disabled)');
        if (button?.closest('[data-composer-card]') !== card ||
            button.closest('[data-conversation-session]')?.dataset.conversationSession !== id ||
            button.getAttribute('aria-label') !== label || !button.querySelector('svg rect')) return;
        return button;
      }
      function finish(op, message) {
        if (active !== op) return;
        active = undefined;
        pending.delete(op.session);
        op.button.removeAttribute('data-relay-stopping');
        op.off();
        clearTimeout(op.deadline);
        clearTimeout(op.sync);
        if (message) notice(message, 4000);
      }
      function check(op) {
        if (active !== op) return;
        if (ctx.sessions.binding(id) !== op.binding || op.session.getSnapshot().removed) {
          finish(op, '会话已切换，未确认停止');
        } else if (!op.session.getSnapshot().running) {
          finish(op, '当前会话已停止运行');
        } else if (op.turn !== undefined && op.turns.getSnapshot() !== undefined && op.turns.getSnapshot() !== op.turn) {
          finish(op, '已进入下一轮，未停止新任务');
        }
      }
      async function refresh(op) {
        if (active !== op) return;
        try { await ctx.sessions.refresh(); } catch { /* keep the bounded wait */ }
        check(op);
      }
      async function request(op) {
        try {
          // SessionFace is the same scoped verb used by DSH. It also owns
          // subagent routing and promptError. Never retry an ambiguous cancel.
          const result = await op.session.cancel();
          check(op);
          if (active !== op) return;
          if (!result.ok || result.value?.accepted !== true) {
            await refresh(op);
            finish(op, '停止未获确认，请检查连接或会话权限');
            return;
          }
          notice('电脑已收到，等待当前轮结束…');
          // Acknowledgement is not completion. Reconcile a missing WS update
          // with the Host list, not a second cancel that might hit a new turn.
          op.sync = setTimeout(() => void refresh(op), 850);
        } catch {
          await refresh(op);
          finish(op, '未确认停止，请检查连接');
        }
      }
      card.addEventListener('pointerdown', event => {
        const button = target(event);
        down = undefined;
        if (!button) return;
        const binding = ctx.sessions.binding(id);
        const turns = binding && ctx.uiConversation.binding(binding).openTurn;
        down = {button, binding, turn:turns?.getSnapshot()};
      }, capture);
      card.addEventListener('pointercancel', () => { down = undefined; }, capture);
      // DSH's desktop mousedown handler focuses the editor. Do not raise the
      // IME/reflow the button between a tap and its click. Never stop on down.
      card.addEventListener('mousedown', event => {
        if (target(event)) { event.preventDefault(); event.stopPropagation(); }
      }, capture);
      card.addEventListener('click', event => {
        if (!event.isTrusted) return;
        const button = target(event);
        const start = event.detail ? down : undefined;
        down = undefined;
        if (!button && !start) return;
        event.stopPropagation();
        event.preventDefault();
        if (!button || active) return;
        const binding = ctx.sessions.binding(id);
        if (!binding) return notice('会话已断开，请重新连接', 3500);
        const {session} = binding;
        const turns = ctx.uiConversation.binding(binding).openTurn;
        const turn = turns.getSnapshot();
        if (start && (start.button !== button || start.binding !== binding || start.turn !== turn)) {
          return notice('当前轮已变化，请重新确认', 3500);
        }
        if (pending.has(session)) return;
        const state = session.getSnapshot();
        if (!state.running || state.removed) return notice('当前会话未在运行', 2500);
        if (!ctx.remoteAccess.source('session', id, 'session/cancel').getSnapshot()) {
          return notice('没有停止此会话的权限', 3500);
        }
        const op = active = {binding, session, turns, turn, button};
        pending.add(session);
        op.off = session.subscribe(() => check(op));
        op.deadline = setTimeout(() => finish(op, '尚未确认停止，请检查电脑状态或重新连接'), 12000);
        button.setAttribute('data-relay-stopping','');
        notice('正在请求停止…');
        void request(op);
      }, capture);
      return () => {
        lifetime.abort();
        if (active) finish(active);
        clearTimeout(hide);
      };
    }
    return {
      inject:['slots','sessions','uiConversation','remoteAccess','locale'],
      apply(ctx) {
        if (location.protocol !== 'https:' || 'dshDesktop' in globalThis || window !== window.top ||
            !(navigator.maxTouchPoints || matchMedia('(pointer:coarse)').matches)) return;
        ctx.effect(() => {
          const style = document.createElement('style');
          style.textContent = css;
          document.head.appendChild(style);
          return () => style.remove();
        }, 'relay-touch: phone controls');
        const t = ctx.locale.bind('conversation');
        function StopNotice({relaySessionId}) {
          const ref = React.useRef(null);
          const label = t('input.stop');
          React.useLayoutEffect(() => mount(ctx, relaySessionId, ref.current, label), [relaySessionId,label]);
          return React.createElement('span',{ref,role:'status',hidden:true,'data-relay-notice':''});
        }
        const name = 'conversation.input.overlay';
        ctx.slots.inject(name, () => ctx.slots.register({name, id:'relay-touch-stop',
          inject:sessionId=>({relaySessionId:sessionId})}, StopNotice));
      }
    };
  },
  meta:()=>({})
});

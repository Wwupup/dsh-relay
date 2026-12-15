// Compatibility for older embedded browsers, before the Harness stream client starts.
(() => {
  'use strict';
  if (location.protocol !== 'https:' || 'dshDesktop' in globalThis) return;
  if (!Promise.withResolvers) {
    Object.defineProperty(Promise, 'withResolvers', {configurable:true, writable:true, value() {
      let resolve, reject;
      const promise = new this((ok, fail) => { resolve = ok; reject = fail; });
      return {promise, resolve, reject};
    }});
  }
  if (!AbortSignal.any) {
    Object.defineProperty(AbortSignal, 'any', {configurable:true, writable:true, value(signals) {
      const sources = new Set(signals);
      const controller = new AbortController();
      for (const source of sources) {
        if (!(source instanceof AbortSignal)) throw new TypeError('Expected AbortSignal');
      }
      for (const source of sources) {
        if (source.aborted) { controller.abort(source.reason); return controller.signal; }
      }
      for (const source of sources) {
        source.addEventListener('abort', () => controller.abort(source.reason),
          {once:true, signal:controller.signal});
      }
      return controller.signal;
    }});
  }
  // DSH portals otherwise fall below the viewport without CSS anchors.
  if (!CSS.supports('top: anchor(bottom)') || !CSS.supports('position-try-fallbacks: flip-block')) {
    const style = document.createElement('style');
    style.textContent = `body > [data-anchor-side][data-anchor-align] {
      position:fixed !important; inset:12px !important; margin:auto !important;
      height:fit-content !important; max-height:calc(100dvh - 24px) !important;
      max-width:calc(100vw - 24px) !important; overflow-y:auto;
    }`;
    document.head.appendChild(style);
  }
})();

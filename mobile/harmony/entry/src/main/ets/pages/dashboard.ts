// Only injected at the exact dashboard origin, not into a DSH document. The existing
// classic dashboard script calls browserName() when creating a new WebCrypto pairing.
export function labelScript(origin: string, name: string): string {
  const label = name.trim().slice(0, 64) || 'HarmonyOS';
  return `if (self === top && location.origin === ${JSON.stringify(origin)}) {
    document.addEventListener('DOMContentLoaded', () => {
      if (typeof window.browserName === 'function') window.browserName = () => ${JSON.stringify(label)};
      document.documentElement.style.webkitTapHighlightColor = 'transparent';
    }, {once: true});
  }`;
}

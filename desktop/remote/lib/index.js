// Use the Host's structured boot hooks; no response rewriting in the tunnel.
import {readFileSync} from 'node:fs';
export const inject = ['webServer'];
export function apply(ctx) {
  ctx.on('webserver/index-inject', table => {
    const text = readFileSync(new URL('./compat.js', import.meta.url), 'utf8');
    table.unshift({kind:'script', placement:'head', text});
    // All global advertisements are rendered in <head> before this row.
    table.push({kind:'script', placement:'body', text:`
      if (location.protocol === 'https:' && !('dshDesktop' in globalThis) &&
          globalThis.__DSH_DIRECTORY_PICKER_BACKEND__?.kind === 'native') {
        globalThis.__DSH_DIRECTORY_PICKER_BACKEND__ = {kind:'relay'};
      }`});
  });
}

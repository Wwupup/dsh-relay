// The plugin never publishes an entry URL, token or non-loopback origin.
import fs from 'node:fs';
import {join} from 'node:path';
import {homedir} from 'node:os';
import {createServer} from 'node:net';
import {randomUUID} from 'node:crypto';

export const inject = ['webServer'];
export function apply(ctx) {
  try {
    const win = process.platform === 'win32';
    const root = win ? join(process.env.LOCALAPPDATA, 'DSHRelay') : join(homedir(), '.dsh-relay');
    const dir = fs.lstatSync(root);
    const port = ctx.webServer.port;
    if (!dir.isDirectory() || !Number.isInteger(port) || port < 1 || port > 65535 ||
        ctx.webServer.getOrigin() !== `http://127.0.0.1:${port}`) return;
    if (win) publishMarker(ctx, root, port);
    else if (process.platform === 'linux' && !(dir.mode & 0o077) && dir.uid === process.getuid()) publishSocket(ctx, root, port);
  } catch { /* An unavailable optional agent must not break Harness startup. */ }
}

function publishMarker(ctx, root, port) {
  const file = join(root, 'desktop.endpoint');
  const temp = `${file}.${randomUUID()}`;
  const marker = `${port} ${process.pid} ${randomUUID()}\n`;
  try {
    fs.writeFileSync(temp, marker, {flag:'wx', mode:0o600});
    fs.renameSync(temp, file);
  } finally {
    try { fs.unlinkSync(temp); } catch {}
  }
  ctx.effect(() => () => {
    try { if (fs.readFileSync(file, 'utf8') === marker) fs.unlinkSync(file); } catch {}
  }, 'relay-pairing: loopback endpoint');
}

function publishSocket(ctx, root, port) {
  // Publish atomically. A stale socket after a crash cannot supply a live port.
  const file = join(root, 'desktop.sock');
  const temp = join(root, randomUUID().slice(0, 12));
  if (Buffer.byteLength(temp) >= 104) return;
  const clients = new Set();
  const server = createServer(socket => {
    clients.add(socket);
    socket.on('error', () => socket.destroy());
    socket.once('close', () => clients.delete(socket));
    socket.write(Buffer.from([port >> 8, port & 255]));
  });
  let inode, closed = false;
  function close() {
    closed = true;
    for (const client of clients) client.destroy();
    if (server.listening) server.close();
    try { if (inode && fs.lstatSync(file).ino === inode) fs.unlinkSync(file); } catch {}
  }
  server.on('error', close);
  server.listen(temp, () => {
    if (closed) return close();
    try {
      inode = fs.lstatSync(temp).ino;
      fs.renameSync(temp, file);
    } catch { close(); }
  });
  server.unref();
  ctx.effect(() => close, 'relay-pairing: local port lifetime');
}

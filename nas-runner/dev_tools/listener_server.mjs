import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';

import { Server as SocketIOServer } from 'socket.io';

function debounce(fn, delayMs) {
  let t = null;
  return (...args) => {
    if (t) clearTimeout(t);
    t = setTimeout(() => fn(...args), delayMs);
  };
}

export function startListenerServer({
  port = 6621,
  watchFile = null,
  watchEvent = 'script_iframe_updated',
  watchDebounceMs = 250,
} = {}) {
  const server = http.createServer((req, res) => {
    if (req.url === '/healthz') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }
    res.writeHead(404);
    res.end('not found');
  });

  const io = new SocketIOServer(server, {
    cors: { origin: '*' },
    transports: ['websocket'],
  });

  io.on('connection', socket => {
    // eslint-disable-next-line no-console
    console.log(`[listener] client connected: ${socket.id}`);
    socket.on('disconnect', reason => {
      // eslint-disable-next-line no-console
      console.log(`[listener] client disconnected: ${socket.id} (${reason})`);
    });

    // Optional: allow a test/dev client to ask the server to broadcast.
    socket.on('trigger', payload => {
      const event = typeof payload === 'string' ? payload : payload?.event;
      if (!event || typeof event !== 'string') return;
      io.emit(event);
    });
  });

  const emit = event => {
    io.emit(event);
    // eslint-disable-next-line no-console
    console.log(`[listener] emitted: ${event}`);
  };

  if (watchFile) {
    const abs = path.resolve(watchFile);
    const dir = path.dirname(abs);
    const base = path.basename(abs);
    const onChange = debounce(() => emit(watchEvent), watchDebounceMs);
    try {
      fs.watch(abs, { persistent: true }, () => onChange());
      // eslint-disable-next-line no-console
      console.log(`[listener] watching ${abs} -> ${watchEvent}`);
    } catch (e) {
      // eslint-disable-next-line no-console
      console.warn(`[listener] failed to watch ${abs}: ${e?.message ?? String(e)}`);
      // Fallback: if the file doesn't exist yet, watch the parent directory instead.
      try {
        fs.watch(dir, { persistent: true }, (_eventType, filename) => {
          if (!filename || filename === base) onChange();
        });
        // eslint-disable-next-line no-console
        console.log(`[listener] watching dir ${dir} (for ${base}) -> ${watchEvent}`);
      } catch (e2) {
        // eslint-disable-next-line no-console
        console.warn(`[listener] failed to watch dir ${dir}: ${e2?.message ?? String(e2)}`);
      }
    }
  }

  server.listen(port, () => {
    // eslint-disable-next-line no-console
    console.log(`[listener] socket.io listening on http://127.0.0.1:${port}`);
  });

  return {
    io,
    server,
    emit,
    close: async () => {
      await io.close();
      await new Promise(resolve => server.close(resolve));
    },
  };
}

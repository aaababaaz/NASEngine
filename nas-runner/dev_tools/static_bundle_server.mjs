import http from 'node:http';
import fs from 'node:fs/promises';
import path from 'node:path';

const MIME = new Map([
  ['.js', 'text/javascript; charset=utf-8'],
  ['.mjs', 'text/javascript; charset=utf-8'],
  ['.wasm', 'application/wasm'],
  ['.json', 'application/json; charset=utf-8'],
  ['.map', 'application/json; charset=utf-8'],
  ['.txt', 'text/plain; charset=utf-8'],
  ['.html', 'text/html; charset=utf-8'],
  ['.css', 'text/css; charset=utf-8'],
]);

export function startStaticBundleServer({ port = 6677, rootDir = path.resolve('dist') } = {}) {
  const root = path.resolve(rootDir);

  const server = http.createServer(async (req, res) => {
    try {
      res.setHeader('access-control-allow-origin', '*');
      res.setHeader('access-control-allow-methods', 'GET, OPTIONS');
      res.setHeader('access-control-allow-headers', '*');
      res.setHeader('cross-origin-resource-policy', 'cross-origin');
      if (req.method === 'OPTIONS') {
        res.writeHead(204);
        res.end();
        return;
      }

      if (!req.url) {
        res.writeHead(400);
        res.end('bad request');
        return;
      }
      if (req.url === '/healthz') {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ ok: true, root }));
        return;
      }

      const url = new URL(req.url, `http://${req.headers.host ?? '127.0.0.1'}`);
      const pathname = decodeURIComponent(url.pathname);
      const rel = pathname.startsWith('/') ? pathname.slice(1) : pathname;
      const filePath = path.resolve(root, rel);
      if (!filePath.startsWith(root + path.sep) && filePath !== root) {
        res.writeHead(403);
        res.end('forbidden');
        return;
      }

      const stat = await fs.stat(filePath).catch(() => null);
      if (!stat || !stat.isFile()) {
        res.writeHead(404);
        res.end('not found');
        return;
      }

      const ext = path.extname(filePath);
      res.setHeader('content-type', MIME.get(ext) ?? 'application/octet-stream');
      res.setHeader('cache-control', 'no-store');
      res.writeHead(200);
      res.end(await fs.readFile(filePath));
    } catch (e) {
      res.writeHead(500);
      res.end(String(e?.stack ?? e));
    }
  });

  server.listen(port, () => {
    // eslint-disable-next-line no-console
    console.log(`[static] serving ${root} at http://127.0.0.1:${port}/`);
  });

  return {
    server,
    close: async () => {
      await new Promise(resolve => server.close(resolve));
    },
  };
}

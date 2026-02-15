import path from 'node:path';
import fs from 'node:fs';
import { spawn } from 'node:child_process';

import { startListenerServer } from './listener_server.mjs';
import { startStaticBundleServer } from './static_bundle_server.mjs';

const staticPort = Number(process.env.NAS_STATIC_PORT ?? '6677');
const listenerPort = Number(process.env.NAS_LISTENER_PORT ?? '6621');

const distBundle = path.resolve('dist/nas_runner.bundle.js');

startStaticBundleServer({ port: staticPort, rootDir: path.resolve('dist') });
startListenerServer({
  port: listenerPort,
  watchFile: distBundle,
  watchEvent: 'script_iframe_updated',
});

if (process.env.NAS_DEV_NO_REBUILD !== '1') {
  const sourcesToWatch = [
    path.resolve('nas_runner.js'),
    path.resolve('../nas-wasm-bridge/pkg/nas_wasm_bridge.js'),
    path.resolve('../nas-wasm-bridge/pkg/nas_wasm_bridge_bg.wasm'),
  ];

  let buildRunning = false;
  let buildQueued = false;

  const runBuild = () =>
    new Promise((resolve, reject) => {
      const child = spawn(process.execPath, [path.resolve('build.js')], {
        stdio: 'inherit',
      });
      child.on('exit', code => {
        if (code === 0) resolve();
        else reject(new Error(`build.js exited with code ${code}`));
      });
    });

  const requestBuild = async () => {
    if (buildRunning) {
      buildQueued = true;
      return;
    }
    buildRunning = true;
    try {
      // eslint-disable-next-line no-console
      console.log('[dev] rebuilding nas_runner.bundle.js...');
      await runBuild();
    } catch (e) {
      // eslint-disable-next-line no-console
      console.error('[dev] rebuild failed:', e?.message ?? String(e));
    } finally {
      buildRunning = false;
      if (buildQueued) {
        buildQueued = false;
        void requestBuild();
      }
    }
  };

  const debounce = (fn, delayMs) => {
    let t = null;
    return () => {
      if (t) clearTimeout(t);
      t = setTimeout(fn, delayMs);
    };
  };
  const onSourceChange = debounce(() => void requestBuild(), 150);

  for (const filePath of sourcesToWatch) {
    try {
      fs.watch(filePath, { persistent: true }, () => onSourceChange());
      // eslint-disable-next-line no-console
      console.log(`[dev] watching: ${filePath}`);
    } catch (e) {
      // eslint-disable-next-line no-console
      console.warn(`[dev] failed to watch ${filePath}: ${e?.message ?? String(e)}`);
    }
  }

  // Initial build so `dist/nas_runner.bundle.js` exists and is fresh.
  void requestBuild();
}

// eslint-disable-next-line no-console
console.log('[dev] tip: in JS-Slash-Runner script iframe, use a loader like:');
// eslint-disable-next-line no-console
console.log(
  `await import('http://127.0.0.1:${staticPort}/nas_runner.bundle.js?ts=' + Date.now());`,
);

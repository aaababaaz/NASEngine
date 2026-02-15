import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { createRequire } from 'node:module';

import puppeteer from 'puppeteer-core';

const require = createRequire(import.meta.url);

function getChromiumPath() {
  // Arch container already has chromium at /usr/bin/chromium.
  return process.env.CHROMIUM_PATH || '/usr/bin/chromium';
}

const jsSlashRunnerRoot = path.resolve(process.cwd(), '../JS-Slash-Runner');
const parentJqueryPath = path.resolve(jsSlashRunnerRoot, 'src/iframe/parent_jquery.js');
const predefinePath = path.resolve(jsSlashRunnerRoot, 'src/iframe/predefine.js');
const hasJsSlashRunner =
  (await fs.stat(parentJqueryPath).catch(() => null)) && (await fs.stat(predefinePath).catch(() => null));

test(
  'nas_runner.bundle.js runs inside JS-Slash-Runner iframe bootstrap (predefine.js)',
  {
    skip: hasJsSlashRunner ? undefined : 'requires a JS-Slash-Runner checkout at ../JS-Slash-Runner',
  },
  async () => {
  const chromiumPath = getChromiumPath();

  const lodashPath = require.resolve('lodash');
  const parentJqueryCode = await fs.readFile(
    parentJqueryPath,
    'utf8',
  );
  const predefineCode = await fs.readFile(
    predefinePath,
    'utf8',
  );
  const bundleCode = await fs.readFile(path.resolve(process.cwd(), 'dist/nas_runner.bundle.js'), 'utf8');

  const browser = await puppeteer.launch({
    executablePath: chromiumPath,
    headless: 'new',
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage'],
  });

  const page = await browser.newPage();
  try {
    page.on('console', msg => {
      // Forward browser logs into test output to make failures diagnosable.
      // eslint-disable-next-line no-console
      console.log(`[browser:${msg.type()}] ${msg.text()}`);
    });
    page.on('pageerror', err => {
      // eslint-disable-next-line no-console
      console.log(`[browser:error] ${err.toString()}`);
    });
    page.on('requestfailed', req => {
      // eslint-disable-next-line no-console
      console.log(`[browser:requestfailed] ${req.url()} ${req.failure()?.errorText ?? ''}`);
    });

    await page.setContent('<!doctype html><html><head></head><body></body></html>', { waitUntil: 'domcontentloaded' });
    await page.addScriptTag({ path: lodashPath });
    await page.waitForFunction(() => typeof window._ === 'function');

    await page.evaluate(
      async ({ parentJqueryCode, predefineCode, bundleCode }) => {
        window.__toastr_calls__ = [];
        window.__ready__ = false;

        // Minimal jQuery stub: only $(window).on(...) is needed by predefine.js.
        window.$ = target => ({
          on: (event, handler) => {
            if (target === window) window.addEventListener(event, handler);
          },
        });
        window.jQuery = window.$;

        const events = new Map();
        const on = (eventType, listener) => {
          const set = events.get(eventType) ?? new Set();
          set.add(listener);
          events.set(eventType, set);
          return { stop: () => set.delete(listener) };
        };
        const clearAll = () => events.clear();
        window.__emit__ = async (eventType, ...args) => {
          const set = events.get(eventType);
          if (!set) return;
          for (const listener of Array.from(set)) {
            await listener(...args);
          }
        };

        // Fake SillyTavern-ish stores.
        window.__chat__ = [
          {
            mes: 'hello\n```nas\nfoo = 1\n```',
            swipe_id: 0,
            swipes: ['hello\n```nas\nfoo = 1\n```'],
            variables: [{}],
            is_system: false,
            is_user: true,
            extra: {},
          },
        ];
        window.__chat_metadata__ = { variables: {} };

        // toastr stub (shared into iframe via predefine.js merge).
        window.toastr = {
          success: (message, title) => {
            window.__toastr_calls__.push({ level: 'success', message, title });
            if (String(message).includes('NAS Runner is active and initialized.')) window.__ready__ = true;
          },
          warning: (message, title) => window.__toastr_calls__.push({ level: 'warning', message, title }),
          error: (message, title) => window.__toastr_calls__.push({ level: 'error', message, title }),
        };

        // JS-Slash-Runner exposes these to iframe scripts.
        const getChatMessages = (messageId, _options = {}) => {
          const parsed =
            typeof messageId === 'string' && messageId.trim().match(/^(-?\d+)$/)
              ? Number(messageId.trim())
              : messageId;
          const idx = typeof parsed === 'number' && Number.isInteger(parsed) ? parsed : null;
          if (idx === null) return [];
          const resolvedIdx = idx < 0 ? window.__chat__.length + idx : idx;
          const msg = window.__chat__[resolvedIdx];
          if (!msg) return [];
          const swipeId = msg.swipe_id ?? 0;
          const role = msg.role ?? (msg.is_system ? 'system' : msg.is_user ? 'user' : 'assistant');
          return [
            {
              message_id: resolvedIdx,
              role,
              message: msg.mes ?? '',
              data: msg.variables?.[swipeId] ?? {},
            },
          ];
        };

        const getVariables = option => {
          if (option?.type === 'chat') return structuredClone(window.__chat_metadata__.variables);
          if (option?.type === 'message') {
            const msg = window.__chat__[option.message_id];
            const swipeId = msg?.swipe_id ?? 0;
            return structuredClone(msg?.variables?.[swipeId] ?? {});
          }
          throw new Error(`Unsupported option: ${JSON.stringify(option)}`);
        };
        const replaceVariables = (next, option) => {
          if (option?.type === 'chat') {
            window.__chat_metadata__.variables = next;
            return;
          }
          if (option?.type === 'message') {
            const msg = window.__chat__[option.message_id];
            if (!msg) throw new Error(`message_id out of range: ${option.message_id}`);
            const swipeId = msg.swipe_id ?? 0;
            if (!Array.isArray(msg.variables)) msg.variables = [];
            msg.variables[swipeId] = next;
            return;
          }
          throw new Error(`Unsupported option: ${JSON.stringify(option)}`);
        };
        const updateVariablesWith = async (updater, option = { type: 'chat' }) => {
          const variables = getVariables(option);
          const result = await updater(variables);
          replaceVariables(result, option);
          return result;
        };

        const getLorebookSettings = async () => ({ selected_global_lorebooks: [] });
        const getCurrentCharPrimaryLorebook = async () => null;
        const getLorebookEntries = async () => [];

        const tavern_events = {
          MESSAGE_SENT: 'message_sent',
          MESSAGE_RECEIVED: 'message_received',
          MESSAGE_SWIPED: 'message_swiped',
          MESSAGE_EDITED: 'message_edited',
          GENERATION_STARTED: 'generation_started',
        };

        window.TavernHelper = {
          tavern_events,
          getChatMessages,
          updateVariablesWith,
          getLorebookSettings,
          getCurrentCharPrimaryLorebook,
          getLorebookEntries,
          _bind: {
            _eventOn: function (eventType, listener) {
              return on(eventType, listener);
            },
            _eventClearAll: function () {
              clearAll();
            },
          },
        };

        const iframe = document.createElement('iframe');
        iframe.id = 'TH-script--nas_runner--test';
        iframe.name = 'TH-script--nas_runner--test';
        document.body.appendChild(iframe);

        const bundleUrl = URL.createObjectURL(new Blob([bundleCode], { type: 'text/javascript' }));
        iframe.srcdoc = `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<script>${parentJqueryCode}</script>
<script>${predefineCode}</script>
</head>
<body>
<script type="module" src="${bundleUrl}"></script>
</body>
</html>`;
      },
      { parentJqueryCode, predefineCode, bundleCode },
    );

    await page.waitForFunction(() => window.__ready__ === true, { timeout: 60_000 });
    await page.evaluate(async () => {
      await window.__emit__(window.TavernHelper.tavern_events.MESSAGE_RECEIVED, 0);
    });
    await page.waitForFunction(() => window.__chat__[0].variables?.[0]?.__nas_state__?.foo === 1, { timeout: 60_000 });

    const snapshot = await page.evaluate(() => ({
      msgVars: window.__chat__[0].variables?.[0] ?? null,
      chatVars: window.__chat_metadata__.variables ?? null,
      toastrCalls: window.__toastr_calls__,
    }));

    assert.equal(snapshot.msgVars.__nas_state__.foo, 1);
    assert.equal(snapshot.chatVars.nas_error, null);
    assert.match(snapshot.chatVars.nas_output, /"foo"\s*:\s*1(?:\.0+)?/);
    assert.ok(typeof snapshot.chatVars.nas_engine?.build_id === 'string');
    assert.ok(snapshot.toastrCalls.some(c => c.level === 'success'));
  } finally {
    await page.close().catch(() => {});
    await browser.close().catch(() => {});
  }
  },
);

test(
  'runner rollback + swipe: GENERATION_STARTED rolls back state before assistant, MESSAGE_SWIPED writes to new swipe slot',
  {
    skip: hasJsSlashRunner ? undefined : 'requires a JS-Slash-Runner checkout at ../JS-Slash-Runner',
  },
  async () => {
    const chromiumPath = getChromiumPath();

    const lodashPath = require.resolve('lodash');
    const parentJqueryCode = await fs.readFile(parentJqueryPath, 'utf8');
    const predefineCode = await fs.readFile(predefinePath, 'utf8');
    const bundleCode = await fs.readFile(path.resolve(process.cwd(), 'dist/nas_runner.bundle.js'), 'utf8');

    const browser = await puppeteer.launch({
      executablePath: chromiumPath,
      headless: 'new',
      args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage'],
    });

    const page = await browser.newPage();
    try {
      page.on('console', msg => {
        // eslint-disable-next-line no-console
        console.log(`[browser:${msg.type()}] ${msg.text()}`);
      });
      page.on('pageerror', err => {
        // eslint-disable-next-line no-console
        console.log(`[browser:error] ${err.toString()}`);
      });

      await page.setContent('<!doctype html><html><head></head><body></body></html>', { waitUntil: 'domcontentloaded' });
      await page.addScriptTag({ path: lodashPath });
      await page.waitForFunction(() => typeof window._ === 'function');

      await page.evaluate(
        async ({ parentJqueryCode, predefineCode, bundleCode }) => {
          window.__toastr_calls__ = [];
          window.__ready__ = false;

          window.$ = target => ({
            on: (event, handler) => {
              if (target === window) window.addEventListener(event, handler);
            },
          });
          window.jQuery = window.$;

          const events = new Map();
          const on = (eventType, listener) => {
            const set = events.get(eventType) ?? new Set();
            set.add(listener);
            events.set(eventType, set);
            return { stop: () => set.delete(listener) };
          };
          const clearAll = () => events.clear();
          window.__emit__ = async (eventType, ...args) => {
            const set = events.get(eventType);
            if (!set) return;
            for (const listener of Array.from(set)) {
              await listener(...args);
            }
          };

          // Two messages: user then assistant.
          window.__chat__ = [
            {
              mes: 'u\n```nas\nfoo = 1\n```',
              swipe_id: 0,
              swipes: ['u\n```nas\nfoo = 1\n```'],
              variables: [{}],
              is_system: false,
              is_user: true,
              extra: {},
            },
            {
              mes: 'a0\n```nas\nfoo += 1\n```',
              swipe_id: 0,
              swipes: ['a0\n```nas\nfoo += 1\n```'],
              variables: [{}],
              is_system: false,
              is_user: false,
              extra: {},
            },
          ];
          window.__chat_metadata__ = { variables: {} };

          window.toastr = {
            success: (message, title) => {
              window.__toastr_calls__.push({ level: 'success', message, title });
              if (String(message).includes('NAS Runner is active and initialized.')) window.__ready__ = true;
            },
            warning: (message, title) => window.__toastr_calls__.push({ level: 'warning', message, title }),
            error: (message, title) => window.__toastr_calls__.push({ level: 'error', message, title }),
          };

          const getChatMessages = (messageId, _options = {}) => {
            const parsed =
              typeof messageId === 'string' && messageId.trim().match(/^(-?\d+)$/)
                ? Number(messageId.trim())
                : messageId;
            const idx = typeof parsed === 'number' && Number.isInteger(parsed) ? parsed : null;
            if (idx === null) return [];
            const resolvedIdx = idx < 0 ? window.__chat__.length + idx : idx;
            const msg = window.__chat__[resolvedIdx];
            if (!msg) return [];
            const swipeId = msg.swipe_id ?? 0;
            const role = msg.role ?? (msg.is_system ? 'system' : msg.is_user ? 'user' : 'assistant');
            return [
              {
                message_id: resolvedIdx,
                role,
                message: msg.mes ?? '',
                data: msg.variables?.[swipeId] ?? {},
              },
            ];
          };

          const getVariables = option => {
            if (option?.type === 'chat') return structuredClone(window.__chat_metadata__.variables);
            if (option?.type === 'message') {
              const msg = window.__chat__[option.message_id];
              const swipeId = msg?.swipe_id ?? 0;
              return structuredClone(msg?.variables?.[swipeId] ?? {});
            }
            throw new Error(`Unsupported option: ${JSON.stringify(option)}`);
          };
          const replaceVariables = (next, option) => {
            if (option?.type === 'chat') {
              window.__chat_metadata__.variables = next;
              return;
            }
            if (option?.type === 'message') {
              const msg = window.__chat__[option.message_id];
              if (!msg) throw new Error(`message_id out of range: ${option.message_id}`);
              const swipeId = msg.swipe_id ?? 0;
              if (!Array.isArray(msg.variables)) msg.variables = [];
              msg.variables[swipeId] = next;
              return;
            }
            throw new Error(`Unsupported option: ${JSON.stringify(option)}`);
          };
          const updateVariablesWith = async (updater, option = { type: 'chat' }) => {
            const variables = getVariables(option);
            const result = await updater(variables);
            replaceVariables(result, option);
            return result;
          };

          const getLorebookSettings = async () => ({ selected_global_lorebooks: [] });
          const getCurrentCharPrimaryLorebook = async () => null;
          const getLorebookEntries = async () => [];

          const tavern_events = {
            MESSAGE_SENT: 'message_sent',
            MESSAGE_RECEIVED: 'message_received',
            MESSAGE_SWIPED: 'message_swiped',
            MESSAGE_EDITED: 'message_edited',
            GENERATION_STARTED: 'generation_started',
          };

          window.TavernHelper = {
            tavern_events,
            getChatMessages,
            updateVariablesWith,
            getLorebookSettings,
            getCurrentCharPrimaryLorebook,
            getLorebookEntries,
            _bind: {
              _eventOn: function (eventType, listener) {
                return on(eventType, listener);
              },
              _eventClearAll: function () {
                clearAll();
              },
            },
          };

          const iframe = document.createElement('iframe');
          iframe.id = 'TH-script--nas_runner--test';
          iframe.name = 'TH-script--nas_runner--test';
          document.body.appendChild(iframe);

          const bundleUrl = URL.createObjectURL(new Blob([bundleCode], { type: 'text/javascript' }));
          iframe.srcdoc = `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<script>${parentJqueryCode}</script>
<script>${predefineCode}</script>
</head>
<body>
<script type="module" src="${bundleUrl}"></script>
</body>
</html>`;
        },
        { parentJqueryCode, predefineCode, bundleCode },
      );

      await page.waitForFunction(() => window.__ready__ === true, { timeout: 60_000 });

      await page.evaluate(async () => {
        await window.__emit__(window.TavernHelper.tavern_events.MESSAGE_SENT, 0);
        await window.__emit__(window.TavernHelper.tavern_events.MESSAGE_RECEIVED, 1);
      });
      await page.waitForFunction(() => window.__chat__[1].variables?.[0]?.__nas_state__?.foo === 2, { timeout: 60_000 });

      await page.evaluate(async () => {
        await window.__emit__(window.TavernHelper.tavern_events.GENERATION_STARTED);
      });
      await page.waitForFunction(() => {
        try {
          const s = window.__chat_metadata__.variables?.nas_output;
          if (typeof s !== 'string' || s.length === 0) return false;
          return JSON.parse(s).foo === 1;
        } catch {
          return false;
        }
      }, { timeout: 60_000 });

      await page.evaluate(async () => {
        const msg = window.__chat__[1];
        const next = 'a1 (swipe)\n```nas\nfoo += 10\n```';
        msg.swipe_id = 1;
        msg.swipes = [msg.swipes?.[0] ?? msg.mes ?? '', next];
        msg.mes = next;
        if (!Array.isArray(msg.variables)) msg.variables = [];
        msg.variables[1] = {};
        await window.__emit__(window.TavernHelper.tavern_events.MESSAGE_SWIPED, 1);
      });
      await page.waitForFunction(() => window.__chat__[1].variables?.[1]?.__nas_state__?.foo === 11, { timeout: 60_000 });

      const snapshot = await page.evaluate(() => ({
        swipe0: window.__chat__[1].variables?.[0]?.__nas_state__?.foo ?? null,
        swipe1: window.__chat__[1].variables?.[1]?.__nas_state__?.foo ?? null,
        chatVars: window.__chat_metadata__.variables ?? null,
      }));

      assert.equal(snapshot.swipe0, 2);
      assert.equal(snapshot.swipe1, 11);
      assert.match(snapshot.chatVars.nas_output, /"foo"\s*:\s*11(?:\.0+)?/);
      assert.ok(typeof snapshot.chatVars.nas_engine?.build_id === 'string');
    } finally {
      await page.close().catch(() => {});
      await browser.close().catch(() => {});
    }
  },
);

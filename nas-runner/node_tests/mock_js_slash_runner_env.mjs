import vm from 'node:vm';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

function atobPolyfill(base64) {
  return Buffer.from(base64, 'base64').toString('binary');
}

function hasOwn(obj, key) {
  return Object.prototype.hasOwnProperty.call(obj, key);
}

function isPromiseLike(value) {
  return Boolean(value) && typeof value === 'object' && typeof value.then === 'function';
}

export function createMockJsSlashRunnerEnv({
  chatMessages = [],
  initialChatVariables = {},
  lorebooks = {},
} = {}) {
  const chat = chatMessages.map(entry => {
    if (typeof entry === 'string') return { message: entry, role: 'assistant', data: {} };
    return {
      message: entry?.message ?? '',
      role: entry?.role ?? 'assistant',
      data: entry?.data ?? {},
    };
  });
  const chat_metadata = { variables: initialChatVariables };

  const toastrCalls = [];
  const toastr = {
    success: (...args) => toastrCalls.push({ level: 'success', args }),
    warning: (...args) => toastrCalls.push({ level: 'warning', args }),
    error: (...args) => toastrCalls.push({ level: 'error', args }),
  };

  const tavern_events = {
    MESSAGE_SENT: 'message_sent',
    MESSAGE_RECEIVED: 'message_received',
    MESSAGE_SWIPED: 'message_swiped',
    MESSAGE_EDITED: 'message_edited',
    GENERATE_BEFORE_COMBINE_PROMPTS: 'generate_before_combine_prompts',
    GENERATION_STARTED: 'generation_started',
  };

  const listeners = new Map();
  let resolveReady;
  const ready = new Promise(resolve => {
    resolveReady = resolve;
  });
  let disposeGlobals = null;

  function eventOn(eventType, listener) {
    let set = listeners.get(eventType);
    if (!set) {
      set = new Set();
      listeners.set(eventType, set);
    }
    set.add(listener);
    if (eventType === tavern_events.MESSAGE_RECEIVED || eventType === tavern_events.MESSAGE_SENT) {
      resolveReady?.();
      resolveReady = undefined;
    }
    return {
      stop: () => set.delete(listener),
    };
  }

  async function emit(eventType, ...args) {
    const set = listeners.get(eventType);
    if (!set) return;
    for (const listener of Array.from(set)) {
      await listener(...args);
    }
  }

  function getChatMessages(range, _options = {}) {
    const parseRange = value => {
      if (typeof value === 'number' && Number.isInteger(value)) return value;
      if (typeof value === 'string' && value.trim().match(/^(-?\d+)$/)) return Number(value.trim());
      return null;
    };
    const idxRaw = parseRange(range);
    if (idxRaw === null) return [];

    const idx = idxRaw < 0 ? chat.length + idxRaw : idxRaw;
    const msg = chat[idx];
    if (!msg) return [];
    return [
      {
        message_id: idx,
        role: msg.role,
        message: msg.message ?? '',
        data: structuredClone(hasOwn(msg, 'data') ? msg.data : {}),
      },
    ];
  }

  function getVariables(option) {
    if (option?.type === 'chat') {
      const raw = hasOwn(chat_metadata, 'variables') ? chat_metadata.variables : {};
      return structuredClone(raw === undefined ? {} : raw);
    }
    if (option?.type === 'message') {
      const messageId = option.message_id;
      const msg = chat[messageId];
      const raw = msg && hasOwn(msg, 'data') ? msg.data : {};
      return structuredClone(raw === undefined ? {} : raw);
    }
    throw new Error(`Unsupported variable option: ${JSON.stringify(option)}`);
  }

  function replaceVariables(next, option) {
    if (option?.type === 'chat') {
      chat_metadata.variables = next;
      return;
    }
    if (option?.type === 'message') {
      const messageId = option.message_id;
      const msg = chat[messageId];
      if (!msg) {
        throw new Error(`message_id out of range: ${messageId}`);
      }
      msg.data = next;
      return;
    }
    throw new Error(`Unsupported variable option: ${JSON.stringify(option)}`);
  }

  async function updateVariablesWith(updater, option = { type: 'chat' }) {
    const variables = getVariables(option);
    const result = updater(variables);
    const resolved = isPromiseLike(result) ? await result : result;
    replaceVariables(resolved, option);
    return resolved;
  }

  async function getLorebookSettings() {
    return {
      selected_global_lorebooks: Object.keys(lorebooks),
    };
  }

  async function getCurrentCharPrimaryLorebook() {
    return null;
  }

  async function getLorebookEntries(bookName) {
    return lorebooks[bookName] ?? [];
  }

  function makeVmContext() {
    const context = {
      console,
      setTimeout,
      clearTimeout,
      setInterval,
      clearInterval,
      queueMicrotask,
      structuredClone,
      TextEncoder,
      TextDecoder,
      URL,
      Uint8Array,
      ArrayBuffer,
      WebAssembly,
      Buffer,
      atob: atobPolyfill,

      toastr,
      tavern_events,
      eventOn,
      getChatMessages,
      updateVariablesWith,
      getLorebookSettings,
      getCurrentCharPrimaryLorebook,
      getLorebookEntries,

      // Exposed state for assertions/debug.
      __mock__: {
        chat,
        chat_metadata,
        toastrCalls,
      },
    };

    context.window = context;
    context.globalThis = context;
    context.self = context;

    return vm.createContext(context);
  }

  async function loadScriptFromFile(urlOrPath, { timeoutMs = 10_000 } = {}) {
    const code =
      urlOrPath instanceof URL ? await fs.readFile(urlOrPath, 'utf8') : await fs.readFile(urlOrPath, 'utf8');
    const identifier = String(urlOrPath instanceof URL ? urlOrPath.href : urlOrPath);

    if (typeof vm.SourceTextModule === 'function') {
      const context = makeVmContext();
      const mod = new vm.SourceTextModule(code, {
        context,
        identifier,
        initializeImportMeta(meta) {
          meta.url = identifier;
        },
      });
      await mod.link(() => {
        throw new Error('Unexpected import in nas-runner bundle');
      });
      await mod.evaluate();
      await Promise.race([
        ready,
        new Promise((_, reject) =>
          setTimeout(() => reject(new Error('Timed out waiting for NAS Runner init')), timeoutMs),
        ),
      ]);
      return { context };
    }

    // Fallback: import as a real ESM module (needed for `import.meta.url` in the bundle).
    // We write to a temp `.mjs` file to force ESM parsing without touching `nas-runner/dist/`.
    if (disposeGlobals) {
      throw new Error('Global mock env already installed; call dispose() before loading another bundle');
    }
    const originalGlobals = {};
    const globalKeys = [
      'window',
      'self',
      'atob',
      'toastr',
      'tavern_events',
      'eventOn',
      'getChatMessages',
      'updateVariablesWith',
      'getLorebookSettings',
      'getCurrentCharPrimaryLorebook',
      'getLorebookEntries',
      '__mock__',
    ];
    for (const key of globalKeys) {
      if (hasOwn(globalThis, key)) originalGlobals[key] = globalThis[key];
      else originalGlobals[key] = undefined;
    }

    Object.assign(globalThis, {
      atob: atobPolyfill,
      toastr,
      tavern_events,
      eventOn,
      getChatMessages,
      updateVariablesWith,
      getLorebookSettings,
      getCurrentCharPrimaryLorebook,
      getLorebookEntries,
      __mock__: { chat, chat_metadata, toastrCalls },
    });
    globalThis.window = globalThis;
    globalThis.self = globalThis;

    const tmpFile = path.join(os.tmpdir(), `nas_runner.bundle.${Date.now()}.${Math.random()}.mjs`);
    await fs.writeFile(tmpFile, code, 'utf8');

    const fileUrl = pathToFileURL(tmpFile);
    // Cache-bust so each test can get a fresh evaluation.
    await import(`${fileUrl.href}?run=${Date.now()}_${Math.random()}`);
    await fs.unlink(tmpFile).catch(() => {});

    await Promise.race([
      ready,
      new Promise((_, reject) =>
        setTimeout(() => reject(new Error('Timed out waiting for NAS Runner init')), timeoutMs),
      ),
    ]);

    disposeGlobals = () => {
      for (const key of globalKeys) {
        if (originalGlobals[key] === undefined) {
          delete globalThis[key];
        } else {
          globalThis[key] = originalGlobals[key];
        }
      }
      disposeGlobals = null;
    };

    return { context: null };
  }

  return {
    chat,
    chat_metadata,
    toastrCalls,
    tavern_events,
    eventOn,
    emit,
    ready,
    loadScriptFromFile,
    dispose: () => disposeGlobals?.(),
  };
}

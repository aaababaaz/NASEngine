import test from 'node:test';
import assert from 'node:assert/strict';

import { createMockJsSlashRunnerEnv } from './mock_js_slash_runner_env.mjs';

test('NAS Runner updates message __nas_state__ and chat variables', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: ['hello\n```nas\nfoo = 1\n```'],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 0);

    assert.equal(env.chat[0].data?.__nas_state__?.foo, 1.0);
    assert.equal(env.chat_metadata.variables?.nas_error, null);
    assert.ok(typeof env.chat_metadata.variables?.nas_output === 'string');
    assert.match(env.chat_metadata.variables.nas_output, /"foo"\s*:\s*1/);
    assert.doesNotMatch(env.chat_metadata.variables.nas_output, /"__nas__"\s*:/);
    assert.ok(env.chat_metadata.variables?.nas_meta_info && typeof env.chat_metadata.variables.nas_meta_info === 'object');
    assert.ok(env.chat_metadata.variables.nas_meta_info.schema && typeof env.chat_metadata.variables.nas_meta_info.schema === 'object');
    assert.ok(typeof env.chat_metadata.variables?.nas_report === 'string');
    assert.match(env.chat_metadata.variables.nas_report, /^=== Annotated Script ===/);
    assert.doesNotMatch(env.chat_metadata.variables.nas_report, /=== Execution Trace ===/);
    assert.ok(typeof env.chat_metadata.variables?.nas_engine?.build_id === 'string');
  } finally {
    env.dispose();
  }
});

test('NAS Runner executes on MESSAGE_SENT (user role) as well', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [{ role: 'user', message: 'hello\n```nas\nfoo = 1\n```' }],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_SENT, 0);

    assert.equal(env.chat[0].data?.__nas_state__?.foo, 1.0);
    assert.equal(env.chat_metadata.variables?.nas_error, null);
    assert.match(env.chat_metadata.variables.nas_output, /"foo"\s*:\s*1/);
  } finally {
    env.dispose();
  }
});

test('Without <UpdateVariable>, only the last ```nas fence is executed', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [
      [
        'draft',
        '```nas',
        'foo = 0',
        '```',
        'final',
        '```nas',
        'foo = 2',
        '```',
      ].join('\n'),
    ],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 0);

    assert.equal(env.chat[0].data?.__nas_state__?.foo, 2.0);
  } finally {
    env.dispose();
  }
});

test('With <UpdateVariable>, only fenced blocks inside are executed (all of them, in order)', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [
      [
        'outside',
        '```nas',
        'foo = 0',
        '```',
        '<UpdateVariable>',
        '```nas',
        'foo = 2',
        '```',
        '```nas',
        'foo += 3',
        '```',
        '</UpdateVariable>',
      ].join('\n'),
    ],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 0);

    assert.equal(env.chat[0].data?.__nas_state__?.foo, 5.0);
  } finally {
    env.dispose();
  }
});

test('NAS Runner propagates last state forward on messages without NAS scripts', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [
      'm0\n```nas\nfoo = 1\n```',
      'm1 (no script)',
      'm2\n```nas\nfoo += 1\n```',
    ],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 0);
    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 1);
    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 2);

    assert.equal(env.chat[1].data?.__nas_state__?.foo, 1.0);
    assert.equal(env.chat[2].data?.__nas_state__?.foo, 2.0);
  } finally {
    env.dispose();
  }
});

test('Swiping/regeneration reruns from the state before the assistant message (not the prior swipe state)', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [
      { role: 'user', message: 'u\n```nas\nfoo = 1\n```' },
      { role: 'assistant', message: 'a0\n```nas\nfoo += 1\n```' },
    ],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_SENT, 0);
    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 1);

    // Swipe/regenerate the last assistant message.
    await env.emit(env.tavern_events.GENERATE_BEFORE_COMBINE_PROMPTS, 'swipe', { depth: 0 }, false);
    // After rollback, prompt-time variables should reflect state before the assistant,
    // and volatile outputs must reflect the last executed snapshot (not leak "future" info).
    assert.match(env.chat_metadata.variables?.nas_output ?? '', /"foo"\s*:\s*1/);
    assert.equal(env.chat_metadata.variables?.nas_error ?? null, null);
    assert.ok(typeof env.chat_metadata.variables?.nas_report === 'string');
    assert.match(env.chat_metadata.variables.nas_report, /^=== Annotated Script ===/);
    assert.ok(env.chat_metadata.variables?.nas_meta_info && typeof env.chat_metadata.variables.nas_meta_info === 'object');
    assert.match(env.chat_metadata.variables.nas_report, /foo\s*=\s*1/);
    assert.ok(env.chat_metadata.variables?.nas_delta_output && typeof env.chat_metadata.variables.nas_delta_output === 'object');
    await env.emit(env.tavern_events.GENERATION_STARTED, 'swipe', { depth: 0 }, false);
    env.chat[1].message = 'a1 (swipe)\n```nas\nfoo += 10\n```';
    await env.emit(env.tavern_events.MESSAGE_SWIPED, 1);

    // Base should be foo=1 (from msg#0), not foo=2 (old msg#1 state).
    assert.equal(env.chat[1].data?.__nas_state__?.foo, 11.0);
    assert.match(env.chat_metadata.variables?.nas_output ?? '', /"foo"\s*:\s*11/);
  } finally {
    env.dispose();
  }
});

test('MESSAGE_EDITED replays forward to keep state chain consistent', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [
      { role: 'user', message: 'm0\n```nas\nfoo = 1\n```' },
      { role: 'assistant', message: 'm1\n```nas\nfoo += 1\n```' },
      { role: 'assistant', message: 'm2\n```nas\nfoo += 1\n```' },
    ],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_SENT, 0);
    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 1);
    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 2);

    assert.equal(env.chat[2].data?.__nas_state__?.foo, 3.0);

    // Edit message #1 and replay forward.
    env.chat[1].message = 'm1 edited\n```nas\nfoo += 10\n```';
    await env.emit(env.tavern_events.MESSAGE_EDITED, 1);

    assert.equal(env.chat[1].data?.__nas_state__?.foo, 11.0);
    assert.equal(env.chat[2].data?.__nas_state__?.foo, 12.0);
    assert.match(env.chat_metadata.variables?.nas_output ?? '', /"foo"\s*:\s*12/);
  } finally {
    env.dispose();
  }
});

test('nas_output respects __nas__.settings.report.format = "toon"', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: [
      [
        'hello',
        '```nas',
        '__nas__.settings.report.format = "toon"',
        'foo = 1',
        '```',
      ].join('\n'),
    ],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 0);

    assert.equal(env.chat[0].data?.__nas_state__?.foo, 1.0);
    assert.equal(env.chat_metadata.variables?.nas_error, null);

    const out = env.chat_metadata.variables?.nas_output ?? '';
    assert.ok(typeof out === 'string' && out.length > 0);
    // TOON should look like `foo: 1` (no JSON braces).
    assert.match(out, /\bfoo:\s*1(\.0+)?\b/);
    assert.doesNotMatch(out, /^\s*\{/);
  } finally {
    env.dispose();
  }
});

test('nas_report is Annotated Script and includes Ariadne appendix on errors', async () => {
  const env = createMockJsSlashRunnerEnv({
    chatMessages: ['```nas\nfoo = {\n```'],
  });

  try {
    await env.loadScriptFromFile(new URL('../dist/nas_runner.bundle.js', import.meta.url));

    await env.emit(env.tavern_events.MESSAGE_RECEIVED, 0);

    assert.ok(env.chat_metadata.variables?.nas_error && typeof env.chat_metadata.variables.nas_error === 'object');
    assert.ok(env.chat_metadata.variables?.nas_meta_info && typeof env.chat_metadata.variables.nas_meta_info === 'object');
    assert.ok(env.chat_metadata.variables.nas_meta_info.schema && typeof env.chat_metadata.variables.nas_meta_info.schema === 'object');
    assert.ok(typeof env.chat_metadata.variables?.nas_report === 'string');
    assert.match(env.chat_metadata.variables.nas_report, /^=== Annotated Script ===/);
    assert.match(env.chat_metadata.variables.nas_report, /^=== Ariadne Error Report ===/m);
    assert.doesNotMatch(env.chat_metadata.variables.nas_report, /=== Execution Trace ===/);
  } finally {
    env.dispose();
  }
});

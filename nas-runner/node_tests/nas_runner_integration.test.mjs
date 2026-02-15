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
    await env.emit(env.tavern_events.GENERATION_STARTED);
    env.chat[1].message = 'a1 (swipe)\n```nas\nfoo += 10\n```';
    await env.emit(env.tavern_events.MESSAGE_SWIPED, 1);

    // Base should be foo=1 (from msg#0), not foo=2 (old msg#1 state).
    assert.equal(env.chat[1].data?.__nas_state__?.foo, 11.0);
    assert.match(env.chat_metadata.variables?.nas_output ?? '', /"foo"\s*:\s*11/);
  } finally {
    env.dispose();
  }
});

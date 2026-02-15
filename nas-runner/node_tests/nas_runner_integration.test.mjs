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

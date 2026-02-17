import puppeteer from 'puppeteer-core';

function sleep(ms) {
  return new Promise(r => setTimeout(r, ms));
}

async function findSillyTavernPage(browser, { urlIncludes } = {}) {
  const pages = await browser.pages();
  for (const page of pages) {
    const pageUrl = page.url();
    if (urlIncludes && !pageUrl.includes(urlIncludes)) continue;
    try {
      const hasTavernHelper = await page.evaluate(() => {
        return (
          typeof window !== 'undefined' &&
          typeof window.TavernHelper === 'object' &&
          typeof window.TavernHelper.createChatMessages === 'function' &&
          typeof window.TavernHelper.getChatMessages === 'function'
        );
      });
      if (hasTavernHelper) return page;
    } catch {
      // Ignore cross-origin / closed pages.
    }
  }
  return null;
}

async function main() {
  const browserURL = process.env.NAS_CDP_URL ?? 'http://127.0.0.1:9222';
  const urlIncludes = process.env.NAS_PAGE_URL_INCLUDES ?? '';
  const timeoutMs = Number(process.env.NAS_LIVE_TIMEOUT_MS ?? '30000');
  const role = (process.env.NAS_LIVE_ROLE ?? 'assistant').toLowerCase();
  if (!['user', 'assistant', 'system'].includes(role)) {
    throw new Error(`Invalid NAS_LIVE_ROLE: ${process.env.NAS_LIVE_ROLE}`);
  }

  const browser = await puppeteer.connect({ browserURL });
  try {
    const deadline = Date.now() + timeoutMs;
    let page = null;
    while (!page && Date.now() < deadline) {
      page = await findSillyTavernPage(browser, { urlIncludes: urlIncludes || undefined });
      if (!page) await sleep(500);
    }
    if (!page) {
      throw new Error(
        `Could not find a page with window.TavernHelper (browserURL=${browserURL}${urlIncludes ? `, urlIncludes=${urlIncludes}` : ''})`,
      );
    }
    // eslint-disable-next-line no-console
    console.log(`[live] attached to page: ${page.url()}`);

    // 1) Emit an iframe reload via JS-Slash-Runner listener (optional).
    //    If you run `npm run dev:emit-reload` separately, this can be skipped.
    if (process.env.NAS_EMIT_RELOAD === '1') {
      // eslint-disable-next-line no-console
      console.log('[live] emitting script_iframe_updated via listener server...');
      await import('./emit_reload.mjs');
      await sleep(750);
    }

    // 2) Append a message with a NAS code fence.
    const message = 'live test\n```nas\nfoo = 1\n```';

    // eslint-disable-next-line no-console
    console.log(`[live] inserting message as role=${role}`);

    await page.evaluate(async (message, role) => {
      await window.TavernHelper.createChatMessages(
        [
          {
            // NOTE: nas-runner currently listens to tavern_events.MESSAGE_RECEIVED.
            // In SillyTavern, user messages usually emit MESSAGE_SENT, while assistant messages emit MESSAGE_RECEIVED.
            // Default to 'assistant' so the NAS runner hook is triggered.
            role,
            message,
          },
        ],
        { insert_before: 'end', refresh: 'affected' },
      );
    }, message, role);

    // DO NOT rely on `window.chat` being globally accessible; use TavernHelper APIs.
    // Also do not assume the inserted message is the last one if something else appends immediately.
    const insertedMessageId = await page.evaluate(message => {
      const last = window.TavernHelper.getChatMessages('-1', { include_swipes: false }).at(-1);
      const lastId = last?.message_id ?? 0;
      const begin = Math.max(0, lastId - 50);
      const recent = window.TavernHelper.getChatMessages(`${begin}-${lastId}`, { include_swipes: false });
      for (let i = recent.length - 1; i >= 0; i--) {
        if (recent[i]?.message === message) return recent[i].message_id;
      }
      return last?.message_id ?? null;
    }, message);
    if (typeof insertedMessageId !== 'number') {
      throw new Error(`Could not resolve inserted message id: ${insertedMessageId}`);
    }
    // eslint-disable-next-line no-console
    console.log(`[live] inserted message_id=${insertedMessageId}`);

    // 3) Wait for NAS runner to write __nas_state__ (and a report) to the message.
    const ok = await page.waitForFunction(
      messageId => {
        const msg = window.TavernHelper.getChatMessages(messageId, { include_swipes: false }).at(-1);
        const hasState = msg?.data?.__nas_state__?.foo === 1 || msg?.data?.__nas_state__?.foo === 1.0;
        if (!hasState) return false;
        if (typeof msg?.data?.nas_report !== 'string' || msg.data.nas_report.length === 0) return false;
        return /^=== Annotated Script ===/.test(msg.data.nas_report);
      },
      { timeout: timeoutMs },
      insertedMessageId,
    );

    if (!ok) {
      throw new Error('Timed out waiting for __nas_state__ write');
    }

    const snapshot = await page.evaluate(messageId => {
      const msg = window.TavernHelper.getChatMessages(messageId, { include_swipes: false }).at(-1);
      const chatVars = window.TavernHelper.getVariables({ type: 'chat' });
      return { msg, chatVars };
    }, insertedMessageId);

    // eslint-disable-next-line no-console
    console.log('[live] PASS');
    // eslint-disable-next-line no-console
    console.log(JSON.stringify(snapshot, null, 2));

    // 4) Cleanup (optional).
    if (process.env.NAS_CLEANUP !== '0') {
      await page.evaluate(async messageId => {
        await window.TavernHelper.deleteChatMessages([messageId], { refresh: 'affected' });
      }, insertedMessageId);
    }
  } finally {
    await browser.disconnect();
  }
}

main().catch(err => {
  // eslint-disable-next-line no-console
  console.error('[live] FAIL', err);
  process.exitCode = 1;
});

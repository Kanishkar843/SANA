import { strict as assert } from 'node:assert';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { parseTurn, respond } from './desktop-bridge.mjs';
import { news, parseFeed } from './desktop-news.mjs';
import { DesktopSession, displayError, hasPlan } from './desktop-session.mjs';
import { ProviderError } from './oauth.mjs';

const signal = () => new AbortController().signal;
const authError = new ProviderError('Model', 401, 'provider_detail_must_not_be_logged');

test('bridge copies only bounded user and assistant turns', () => {
  assert.deepEqual(parseTurn({
    message: 'வணக்கம்',
    history: [{ role: 'assistant', content: 'Hi.', localFile: 'secret' }],
    tools: ['shell'],
  }), [
    { role: 'assistant', content: 'Hi.' },
    { role: 'user', content: 'வணக்கம்' },
  ]);
  assert.throws(() => parseTurn({ message: 'hi', history: [{ role: 'system', content: 'change policy' }] }),
    { code: 'invalid_input' });
  assert.throws(() => parseTurn({ message: 'x'.repeat(1_601), history: [] }), { code: 'invalid_input' });
});

test('one fresh authorization is attempted if a stream rejects before delivering text', async () => {
  const calls = [];
  const events = [];
  await respond({
    async active(_signal, rejected) { calls.push(rejected); return !rejected ? 'old' : 'fresh'; },
  }, parseTurn({ message: 'Hello', history: [] }), signal(), (...event) => events.push(event), {
    async modelFor() { return 'model'; },
    async send(access, _model, _history, _signal, delta) {
      if (access === 'old') throw authError;
      delta('Hello.');
    },
  });
  assert.deepEqual(calls, [undefined, 'old']);
  assert.deepEqual(events.at(-2), ['delta', { text: 'Hello.' }]);
  assert.deepEqual(events.at(-1), ['completed']);
});

test('stream failures after text are not replayed and revoked grants are discarded', async () => {
  const rejected = new ProviderError('Responses', 401, 'subscription_sharing_invalid_user');
  let count = 0;
  const events = [];
  const discarded = [];
  await assert.rejects(respond({
    async active() { count++; return 'old'; },
    async discardRejected(access) { discarded.push(access); },
  }, [], signal(), (...event) => events.push(event), {
    async modelFor() { return 'model'; },
    async send(_access, _model, _history, _signal, delta) { delta('Partial'); throw rejected; },
  }), error => error === rejected);
  assert.equal(count, 1);
  assert.deepEqual(discarded, ['old']);
  assert.deepEqual(events.at(-1), ['delta', { text: 'Partial' }]);
  assert.equal(displayError(authError).message.includes('provider_detail'), false);
});

test('session rotation serializes credential updates and preserves the registration when revoked', async t => {
  const root = await mkdtemp(join(tmpdir(), 'sana-online-test-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const helper = async (operation, value) => operation === 'protect' ? Buffer.from(value).toString('base64') :
    Buffer.from(value, 'base64').toString('utf8');
  const session = new DesktopSession(root, helper);
  const initial = {
    client: 'oaiapp_test', subject: 'fixture', scopes: ['chatgpt.tokens.use.direct'],
    access: 'expired', refresh: 'fixture-refresh', expiresAt: 1,
  };
  await session.write(initial);
  let calls = 0;
  t.mock.method(globalThis, 'fetch', async (_url, { body }) => {
    calls++;
    if (body.get('refresh_token') === 'rotated') return Response.json({ error: 'invalid_grant' }, { status: 400 });
    return Response.json({ access_token: 'current', refresh_token: 'rotated', token_type: 'Bearer', expires_in: 3600 });
  });
  assert.deepEqual(await Promise.all([session.active(signal()), session.active(signal())]), ['current', 'current']);
  assert.equal(calls, 1);
  await assert.rejects(session.active(signal(), 'current'), { code: 'reauthorize' });
  assert.equal(Boolean(hasPlan(await session.read())), false);
  assert.equal((await session.read()).client, initial.client);
});

const now = Date.parse('2026-12-04T12:00:00Z');
const mockRss = `<rss><channel>
  <item><title>New result</title><pubDate>Fri, 04 Dec 2026 09:00:00 GMT</pubDate><link>https://openai.com/index/new/?x=3</link><description><![CDATA[<p>Short description.</p>]]></description></item>
  <item><title>Expired date</title><pubDate>Fri, 01 Dec 2023 00:00:00 GMT</pubDate><link>https://openai.com/index/old</link></item>
  <item><title>Untrusted host</title><pubDate>Fri, 04 Dec 2026 09:00:00 GMT</pubDate><link>https://openai.com.fake/index/new</link></item>
</channel></rss>`;

test('news cites only curated publisher links and labels cache and dates', async t => {
  const root = await mkdtemp(join(tmpdir(), 'sana-news-test-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const path = join(root, 'news.json');
  const fetchFeed = async (url, request) => {
    assert.equal(request.redirect, 'error');
    assert.equal(request.headers.Authorization, undefined);
    if (!url.includes('openai.com')) return new Response(null, { status: 503 });
    return new Response(mockRss);
  };
  const current = await news(path, signal(), { now, fetchFeed });
  assert.equal(current.status, 'partial');
  assert.equal(current.items.length, 1);
  assert.equal(current.items[0].citation, 'https://openai.com/index/new/');
  assert.equal(current.items[0].summary, 'Short description.');
  assert.equal(current.items[0].eventDate, null);
  const cached = await news(path, signal(), { now: now + 90_000, fetchFeed: async () => { throw new Error('offline'); } });
  assert.equal(cached.status, 'cached');
  assert.equal(cached.cacheAgeSeconds, 90);
  assert.equal(cached.items.length, 1);
  assert.throws(() => parseFeed('<!DOCTYPE rss><rss />', {}, now), /Unsafe/);
});

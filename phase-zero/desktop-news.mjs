import { mkdir } from 'node:fs/promises';
import { dirname } from 'node:path';
import { XMLParser } from 'fast-xml-parser';
import { atomicWrite, readOptional } from './desktop-session.mjs';

const hour = 60 * 60 * 1000;
const refreshInterval = 4 * hour;
const recentWindow = 14 * 24 * hour;
const maxFeedBytes = 2 * 1024 * 1024;
const maxCacheBytes = 64 * 1024;
const aiTopics = /\b(?:ai|agi|llms?|artificial intelligence|machine learning|deep learning|generative|robot(?:ic|ics|s)?|neural|model training|inference)\b/iu;

const sources = [
  { name: 'OpenAI', url: 'https://openai.com/news/rss.xml', hosts: ['openai.com'], path: '/index/' },
  { name: 'Google DeepMind', url: 'https://deepmind.google/blog/rss.xml', hosts: ['deepmind.google'], path: '/blog/' },
  {
    name: 'NVIDIA Developer Blog', url: 'https://developer.nvidia.com/blog/feed/',
    hosts: ['developer.nvidia.com'], path: '/blog/', topical: true,
  },
];

const parser = new XMLParser({
  ignoreAttributes: false,
  parseTagValue: false,
  processEntities: true,
  trimValues: true,
});

function array(value) {
  return value == null ? [] : Array.isArray(value) ? value : [value];
}

function plain(value, maxLength) {
  const input = typeof value === 'string' ? value : value?.['#text'];
  if (typeof input !== 'string') return '';
  const cleaned = input.replace(/<[^>]{0,1024}>/gu, ' ').replace(/[\p{Cc}\p{Cf}\s]+/gu, ' ').trim();
  if (cleaned.length <= maxLength) return cleaned;
  const shortened = cleaned.slice(0, maxLength);
  const boundary = shortened.lastIndexOf(' ');
  return `${boundary >= maxLength * 0.75 ? shortened.slice(0, boundary) : shortened}…`;
}

function citation(value, source) {
  try {
    const url = new URL(value);
    if (url.protocol !== 'https:' || url.port || url.username || url.password ||
        !source.hosts.includes(url.hostname) || !url.pathname.startsWith(source.path) ||
        url.pathname === source.path || url.pathname.endsWith('/feed/')) return null;
    url.search = '';
    url.hash = '';
    return url.href;
  } catch {
    return null;
  }
}

function entryFrom(fields, source, retrievedAt, now) {
  const publication = Date.parse(fields.publicationDate);
  const fetched = Date.parse(retrievedAt);
  const link = citation(fields.citation, source);
  const headline = plain(fields.headline, 180);
  if (!link || !headline || !Number.isFinite(publication) || !Number.isFinite(fetched) ||
      publication > now || publication < now - recentWindow || fetched > now) return null;
  return {
    headline,
    summary: plain(fields.summary, 250),
    source: source.name,
    publicationDate: new Date(publication).toISOString(),
    eventDate: null,
    retrievedAt: new Date(fetched).toISOString(),
    citation: link,
    cacheExpiry: new Date(fetched + refreshInterval).toISOString(),
  };
}

export function parseFeed(xml, source, now) {
  if (/<!\s*(?:DOCTYPE|ENTITY)\b/iu.test(xml)) throw new Error('Unsafe feed declaration.');
  const parsed = parser.parse(xml);
  const entries = array(parsed.rss?.channel?.item ?? parsed.feed?.entry);
  if (!entries.length) throw new Error('Expected RSS or Atom entries.');
  const retrievedAt = new Date(now).toISOString();
  return entries.slice(0, 250).flatMap(item => {
    if (!item || typeof item !== 'object') return [];
    if (source.topical) {
      const categories = array(item.category).map(category =>
        typeof category === 'string' ? category : category?.['@_term']);
      const labels = [plain(item.title, 180), ...categories];
      if (!labels.some(label => typeof label === 'string' && aiTopics.test(label))) return [];
    }
    const links = array(item.link);
    const link = links.find(value => typeof value === 'string') ??
      links.find(value => typeof value === 'object' && (!value['@_rel'] || value['@_rel'] === 'alternate'))?.['@_href'];
    const result = entryFrom({
      headline: item.title,
      summary: item.description ?? item.summary,
      publicationDate: item.pubDate ?? item.published ?? item['dc:date'],
      citation: link,
    }, source, retrievedAt, now);
    return result ? [result] : [];
  });
}

async function boundedText(body) {
  if (!body) throw new Error('Feed response was empty.');
  const chunks = [];
  let size = 0;
  for await (const chunk of body) {
    size += chunk.length;
    if (size > maxFeedBytes) throw new Error('Feed was too large.');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks).toString('utf8');
}

async function loadFeed(source, signal, now, fetchFeed) {
  const response = await fetchFeed(source.url, {
    signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
    redirect: 'error',
    headers: { Accept: 'application/rss+xml, application/atom+xml, text/xml' },
  });
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error('Feed did not return articles.');
  }
  return parseFeed(await boundedText(response.body), source, now);
}

async function loadCache(path, now) {
  try {
    const text = await readOptional(path);
    if (!text || text.length > maxCacheBytes) return [];
    return array(JSON.parse(text).items).slice(0, 50).flatMap(item => {
      const source = sources.find(candidate => candidate.name === item.source);
      const entry = source && entryFrom(item, source, item.retrievedAt, now);
      return entry ? [entry] : [];
    });
  } catch {
    return [];
  }
}

function result(status, entries, now) {
  const unique = new Map();
  for (const item of entries) {
    if (!unique.has(item.citation)) unique.set(item.citation, item);
  }
  const items = [...unique.values()].sort((a, b) => b.publicationDate.localeCompare(a.publicationDate)).slice(0, 10);
  const oldest = Math.min(...items.map(item => Date.parse(item.retrievedAt)));
  return {
    status,
    retrievedAt: items.length ? new Date(oldest).toISOString() : null,
    cacheAgeSeconds: items.length ? Math.floor((now - oldest) / 1000) : null,
    items,
  };
}

export async function news(cachePath, signal, { now = Date.now(), fetchFeed = fetch } = {}) {
  const cached = await loadCache(cachePath, now);
  const pages = await Promise.allSettled(sources.map(source => loadFeed(source, signal, now, fetchFeed)));
  signal.throwIfAborted();
  const fresh = pages.flatMap(page => page.status === 'fulfilled' ? page.value : []);
  if (!fresh.length) return result(cached.length ? 'cached' : 'unavailable', cached, now);
  const failed = sources.filter((_source, index) => pages[index].status === 'rejected');
  const fallback = cached.filter(item => failed.some(source => source.name === item.source));
  const payload = result(failed.length ? 'partial' : 'fresh', [...fresh, ...fallback], now);
  try {
    await mkdir(dirname(cachePath), { recursive: true });
    await atomicWrite(cachePath, JSON.stringify(payload));
  } catch {
    // A read-only Windows profile can still show current feed results.
  }
  return payload;
}

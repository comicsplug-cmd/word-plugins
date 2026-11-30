import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';

const require = createRequire(import.meta.url);
const cheerio = require('cheerio');
const dayjs = require('dayjs');
const { Parser } = require('htmlparser2');
const urlencode = require('urlencode');

const argv = process.argv.slice(2);
const requestPath = argv[argv.indexOf('--request') + 1];
const outPath = argv[argv.indexOf('--out') + 1];
if (!requestPath || !outPath || requestPath === 'undefined' || outPath === 'undefined') {
  console.error('usage: node run-plugin.mjs --request <json> --out <json>');
  process.exit(2);
}

const request = JSON.parse(readFileSync(requestPath, 'utf8'));
const DEBUG = process.env.WORD_DEBUG === '1';
const startedAt = Date.now();

if (!DEBUG) {
  console.log = () => {};
  console.info = () => {};
  console.debug = () => {};
}

const USER_AGENT =
  'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36';

const STRONG_MARKERS = [
  'just a moment...',
  'attention required! | cloudflare',
  'enable javascript and cookies to continue',
  'checking your browser',
  'verify you are human',
  'cf-chl',
  'cf_chl',
  'anubis',
  'bot verification',
  'access denied',
  'you are being redirected...',
  'one moment...',
  'unusual traffic',
];

const WEAK_MARKERS = ['captcha', 'cloudflare'];

const CHALLENGE_TITLES = [
  'bot verification',
  'you are being redirected...',
  'un instant...',
  'one moment...',
  'just a moment...',
  'redirecting...',
  'attention required! | cloudflare',
];

const NETWORK_TIMEOUT_MS = Math.max(
  15000,
  Math.min(45000, Number(request.timeoutMs) || 45000),
);
const SEARCH_TIMEOUT_MS = Math.max(
  15000,
  Math.min(40000, Number(request.timeoutMs) || 40000),
);
const NOVEL_TIMEOUT_MS = Math.max(
  15000,
  Math.min(50000, Number(request.timeoutMs) || 50000),
);
const CHAPTER_TIMEOUT_MS = Math.max(
  15000,
  Math.min(50000, Number(request.timeoutMs) || 50000),
);

const networkLog = [];

function detectMarkers(html) {
  const lower = String(html || '').toLowerCase();
  const found = [];
  for (const marker of [...STRONG_MARKERS, ...WEAK_MARKERS]) {
    if (lower.includes(marker) && !found.includes(marker)) {
      found.push(marker);
    }
  }
  return found;
}

function titleOf(html) {
  const match = String(html || '').match(/<title[^>]*>([\s\S]*?)<\/title>/i);
  if (!match) return null;
  const title = match[1].replace(/\s+/g, ' ').trim().slice(0, 200);
  return title || null;
}

function errText(error) {
  if (!error) return 'unknown error';
  const parts = [];
  if (error.code) parts.push(String(error.code));
  if (error.status) parts.push(String(error.status));
  if (error.message) parts.push(String(error.message));
  if (!parts.length) parts.push(String(error));
  return parts.join(' | ').slice(0, 500);
}

function sleep(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}

async function fetchWithTimeout(url, init = {}, timeoutMs = NETWORK_TIMEOUT_MS) {
  const controller = new AbortController();
  const timer = setTimeout(
    () => controller.abort(new Error(`timeout: ${url}`)),
    timeoutMs,
  );
  try {
    return await fetch(url, { ...init, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

function recordResponse(requestUrl, response, html) {
  if (networkLog.length >= 40) networkLog.shift();
  networkLog.push({
    url: String(requestUrl),
    finalUrl: response.url || String(requestUrl),
    status: response.status,
    redirected: Boolean(response.redirected) || response.url !== requestUrl,
    length: String(html || '').length,
    markers: detectMarkers(html),
  });
}

async function fetchApi(url, init = {}) {
  const headers = new Headers(init.headers || {});
  if (!headers.has('user-agent')) headers.set('user-agent', USER_AGENT);
  const response = await fetchWithTimeout(
    url,
    { ...init, headers },
    NETWORK_TIMEOUT_MS,
  );
  response
    .clone()
    .text()
    .then(html => recordResponse(url, response, html))
    .catch(() => {});
  return response;
}

async function fetchText(url, init = {}, encoding = 'utf-8') {
  try {
    const headers = new Headers(init.headers || {});
    if (!headers.has('user-agent')) headers.set('user-agent', USER_AGENT);
    const response = await fetchWithTimeout(
      url,
      { ...init, headers },
      NETWORK_TIMEOUT_MS,
    );
    const buffer = await response.arrayBuffer();
    const html = new TextDecoder(encoding).decode(buffer);
    recordResponse(url, response, html);
    return response.ok ? html : '';
  } catch {
    return '';
  }
}

async function fetchFile(url, init = {}) {
  try {
    const headers = new Headers(init.headers || {});
    if (!headers.has('user-agent')) headers.set('user-agent', USER_AGENT);
    const response = await fetchWithTimeout(
      url,
      { ...init, headers },
      NETWORK_TIMEOUT_MS,
    );
    if (!response.ok) return '';
    const buffer = await response.arrayBuffer();
    return Buffer.from(buffer).toString('base64');
  } catch {
    return '';
  }
}

async function fetchProto() {
  throw new Error('fetchProto is not supported by the WORD probe runner');
}

async function fetchViaWebview() {
  return { ok: false, html: '' };
}

class Storage {
  constructor() {
    this.db = new Map();
  }
  set(key, value, expires) {
    this.db.set(key, {
      created: new Date(),
      value,
      expires: expires instanceof Date ? expires.getTime() : expires,
    });
  }
  get(key, raw = false) {
    const item = this.db.get(key);
    if (!item) return undefined;
    if (item.expires && Date.now() > item.expires) {
      this.db.delete(key);
      return undefined;
    }
    return raw ? item : item.value;
  }
  getAllKeys() {
    return [...this.db.keys()];
  }
  delete(key) {
    this.db.delete(key);
  }
  clearAll() {
    this.db.clear();
  }
}

class LocalStorage {
  constructor() {
    this.db = {};
  }
  get() {
    return this.db;
  }
}

const storage = new Storage();
const localStorage = new LocalStorage();
const sessionStorage = new LocalStorage();

const NovelStatus = {
  Unknown: 'Unknown',
  Ongoing: 'Ongoing',
  Completed: 'Completed',
  Licensed: 'Licensed',
  PublishingFinished: 'Publishing Finished',
  Cancelled: 'Cancelled',
  OnHiatus: 'On Hiatus',
  STUB: 'STUB',
  Inactive: 'Inactive',
};

const PluginError = {
  Captcha: 'Captcha error, please open in webview',
  Cloudflare: 'Cloudflare is blocking requests. Try again later.',
  RateLimited: 'Too many requests (429). Please try again later.',
  NotFound: 'Content not found (404), it may have been removed from this source.',
  NovelNotFound: 'Novel not found (404), it may have been removed from this source.',
  ChapterNotFound: 'Chapter not found (404), it may have been removed from this source.',
  AuthRequired: 'Authentication required. Please log in via WebView.',
  EmptyContent: 'No readable content was found.',
  InvalidResponse: 'Invalid response from source.',
  NetworkError: 'Could not reach site, please try to open in webview.',
};

const PLUGIN_ERROR_CODES = Object.values(PluginError);

function createPluginError(code, options = {}) {
  const error = new Error(options.message || code);
  error.name = 'PluginError';
  error.code = code;
  if (options.status !== undefined) error.status = options.status;
  if (options.url) error.url = options.url;
  return error;
}

const STATUS_TO_CODE = {
  401: PluginError.AuthRequired,
  403: PluginError.Cloudflare,
  404: PluginError.NotFound,
  429: PluginError.RateLimited,
  503: PluginError.Cloudflare,
};

function httpError(status, message, url) {
  const code = STATUS_TO_CODE[status] || PluginError.NetworkError;
  return createPluginError(code, {
    status,
    message:
      message ||
      (code === PluginError.NetworkError && status
        ? `Could not reach site (${status}), please try to open in webview.`
        : code),
    url,
  });
}

function checkResponse(response, options = {}) {
  if (response.ok || (options.search && response.status === 404)) {
    return response;
  }
  if (response.status === 404 && options.notFoundCode) {
    throw createPluginError(options.notFoundCode, {
      status: 404,
      message: options.message,
      url: response.url || undefined,
    });
  }
  throw httpError(response.status, options.message, response.url || undefined);
}

function hostBase(url) {
  const match = String(url || '').match(/^https?:\/\/([^/?#]+)/i);
  if (!match) return '';
  const parts = match[1].toLowerCase().replace(/^www\./, '').split('.');
  if (parts.length > 1) parts.pop();
  return parts.join('.');
}

function isChallengeHtml(html, requestUrl, responseUrl) {
  if (requestUrl && responseUrl) {
    const requestHost = hostBase(requestUrl);
    const responseHost = hostBase(responseUrl);
    if (requestHost && responseHost && requestHost !== responseHost) return true;
  }
  const match = String(html || '').match(/<title[^>]*>([^<]*)<\/title>/i);
  const title = match ? match[1].trim().toLowerCase() : '';
  if (!title) return false;
  return CHALLENGE_TITLES.includes(title) || /\bcloudflare\b/i.test(title);
}

function assertNoChallenge(html, requestUrl, responseUrl, message) {
  if (isChallengeHtml(html, requestUrl, responseUrl)) {
    throw createPluginError(PluginError.Captcha, {
      status: 403,
      message,
      url: responseUrl || requestUrl,
    });
  }
}

function isPluginError(error) {
  return (
    error instanceof Error &&
    typeof error.code === 'string' &&
    PLUGIN_ERROR_CODES.includes(error.code)
  );
}

const FilterTypes = {
  TextInput: 'Text',
  Picker: 'Picker',
  CheckboxGroup: 'Checkbox',
  Switch: 'Switch',
  ExcludableCheckboxGroup: 'XCheckbox',
  MultiText: 'MultiText',
};

function isUrlAbsolute(url) {
  if (url) {
    if (url.indexOf('//') === 0) return true;
    if (url.indexOf('://') === -1) return false;
    if (url.indexOf('.') === -1) return false;
    if (url.indexOf('/') === -1) return false;
    if (url.indexOf(':') > url.indexOf('/')) return false;
    if (url.indexOf('://') < url.indexOf('.')) return true;
  }
  return false;
}

const packages = {
  cheerio: { load: cheerio.load },
  htmlparser2: { Parser },
  dayjs,
  urlencode,
  '@libs/novelStatus': { NovelStatus },
  '@libs/pluginError': {
    PluginError,
    createPluginError,
    httpError,
    checkResponse,
    isChallengeHtml,
    assertNoChallenge,
    isPluginError,
  },
  '@libs/fetch': {
    fetchApi,
    fetchText,
    fetchProto,
    fetchFile,
    fetchViaWebview,
  },
  '@libs/storage': { storage, localStorage, sessionStorage },
  '@libs/isAbsoluteUrl': { isUrlAbsolute },
  '@libs/filterInputs': { FilterTypes },
  '@libs/defaultCover': {
    defaultCover:
      'https://github.com/lnreader/lnreader-plugins/blob/master/public/static/coverNotAvailable.webp?raw=true',
  },
  '@libs/aes': {
    gcm: () => {
      throw new Error('AES-GCM is not available in the WORD probe runner');
    },
  },
  '@libs/utils': {
    utf8ToBytes: value => new TextEncoder().encode(String(value)),
    bytesToUtf8: value => new TextDecoder().decode(value),
  },
};

function requireShim(name) {
  const pkg = packages[name];
  if (!pkg) throw new Error(`unsupported require('${name}')`);
  return pkg;
}

function loadPlugin(code) {
  const module = { exports: {} };
  const factory = Function(
    'require',
    'module',
    `const exports = module.exports = {};
${code}
return exports.default;`,
  );
  const exported = factory(requireShim, module);
  let plugin = exported || module.exports.default || module.exports;
  if (typeof plugin === 'function') plugin = new plugin();
  return plugin;
}

function withTimeout(promise, ms, label) {
  let timer;
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(
      () => reject(new Error(`timeout: ${label}`)),
      Math.max(1000, ms),
    );
  });
  const wrapped = Promise.resolve(promise);
  wrapped.catch(() => {});
  return Promise.race([wrapped, timeout]).finally(() => clearTimeout(timer));
}

async function checkSite(site) {
  const started = Date.now();
  if (!site) {
    return {
      ok: false,
      status: null,
      finalUrl: null,
      redirected: false,
      title: null,
      markers: [],
      error: 'source has no site url',
      latencyMs: 0,
    };
  }
  try {
    const response = await fetchWithTimeout(
      site,
      {
        redirect: 'follow',
        headers: {
          'user-agent': USER_AGENT,
          accept: 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8',
        },
      },
      25000,
    );
    const html = await response.text();
    return {
      ok: response.ok,
      status: response.status,
      finalUrl: response.url,
      redirected: Boolean(response.redirected) || response.url !== site,
      title: titleOf(html),
      markers: detectMarkers(html),
      error: null,
      latencyMs: Date.now() - started,
    };
  } catch (error) {
    return {
      ok: false,
      status: null,
      finalUrl: null,
      redirected: false,
      title: null,
      markers: [],
      error: errText(error),
      latencyMs: Date.now() - started,
    };
  }
}

function chapterRefs(novel) {
  if (!Array.isArray(novel?.chapters)) return [];
  return novel.chapters
    .filter(chapter => chapter && chapter.path)
    .map(chapter => ({
      name: String(chapter.name || ''),
      path: String(chapter.path),
    }));
}

const result = {
  id: String(request.id || ''),
  name: String(request.name || request.id || ''),
  site: String(request.site || ''),
  bundleUrl: String(request.bundleUrl || ''),
  plugin: null,
  siteCheck: {
    ok: false,
    status: null,
    finalUrl: null,
    redirected: false,
    title: null,
    markers: [],
    error: null,
    latencyMs: 0,
  },
  search: { ok: false, queries: [], results: [], error: null },
  novel: {
    ok: false,
    name: null,
    author: null,
    status: null,
    genres: null,
    summaryLength: 0,
    chapterCount: 0,
    chapters: [],
    word: null,
    error: null,
  },
  chapter: {
    ok: false,
    htmlLength: 0,
    textLength: 0,
    paragraphs: 0,
    sample: null,
    error: null,
  },
  network: [],
  latencyMs: 0,
  errors: [],
};

function finish() {
  result.network = networkLog.slice(-30);
  result.latencyMs = Date.now() - startedAt;
  try {
    writeFileSync(outPath, JSON.stringify(result, null, 2));
    process.exit(0);
  } catch (error) {
    console.error(error);
    process.exit(1);
  }
}

try {
  result.siteCheck = await checkSite(result.site);

  let code;
  if (request.bundlePath) {
    code = readFileSync(String(request.bundlePath), 'utf8');
  } else {
    const codeResponse = await fetchWithTimeout(
      result.bundleUrl,
      { headers: { 'user-agent': USER_AGENT } },
      30000,
    );
    if (!codeResponse.ok) {
      throw new Error(`bundle download returned ${codeResponse.status}`);
    }
    code = await codeResponse.text();
  }

  let plugin;
  try {
    plugin = loadPlugin(code);
  } catch (error) {
    result.errors.push(`load: ${errText(error)}`);
    finish();
  }

  result.plugin = {
    id: String(plugin.id || ''),
    name: String(plugin.name || result.name || ''),
    version: String(plugin.version || ''),
    site: String(plugin.site || result.site || ''),
  };

  const queries =
    Array.isArray(request.queries) && request.queries.length
      ? request.queries
      : ['reincarnation', 'romance', 'system'];

  let firstNovel = null;
  for (const query of queries) {
    const queryStarted = Date.now();
    try {
      const items = await withTimeout(
        plugin.searchNovels(String(query), 1),
        SEARCH_TIMEOUT_MS,
        `search ${query}`,
      );
      const list = Array.isArray(items)
        ? items.filter(item => item && item.path)
        : [];
      result.search.queries.push({
        query: String(query),
        count: list.length,
        latencyMs: Date.now() - queryStarted,
        error: null,
      });
      if (!firstNovel && list.length) {
        firstNovel = list[0];
        result.search.results = list.slice(0, 5).map(item => ({
          name: String(item.name || ''),
          path: String(item.path),
          cover: item.cover ? String(item.cover) : null,
        }));
      }
      if (list.length) break;
    } catch (error) {
      result.search.queries.push({
        query: String(query),
        count: 0,
        latencyMs: Date.now() - queryStarted,
        error: errText(error),
      });
    }
    await sleep(400);
  }
  result.search.ok =
    result.search.queries.length > 0 &&
    result.search.queries.every(item => item.error === null);
  result.search.error =
    result.search.queries.find(item => item.error)?.error || null;

  if (firstNovel) {
    try {
      const novel = await withTimeout(
        plugin.parseNovel(String(firstNovel.path)),
        NOVEL_TIMEOUT_MS,
        'parseNovel',
      );
      if (novel && typeof novel === 'object') {
        result.novel.name = novel.name ? String(novel.name) : null;
        result.novel.author = novel.author ? String(novel.author) : null;
        result.novel.status = novel.status ? String(novel.status) : null;
        result.novel.genres = novel.genres ? String(novel.genres) : null;
        result.novel.summaryLength = novel.summary
          ? String(novel.summary).length
          : 0;
        result.novel.chapters = chapterRefs(novel).slice(0, 5);
        result.novel.chapterCount = Array.isArray(novel.chapters)
          ? novel.chapters.length
          : 0;
        result.novel.word = novel.word ?? null;
        result.novel.ok = Boolean(
          result.novel.name || result.novel.chapterCount > 0,
        );
      }
    } catch (error) {
      result.novel.error = errText(error);
      result.errors.push(`parseNovel: ${result.novel.error}`);
    }
  }

  if (result.novel.ok && result.novel.chapters.length) {
    for (const chapter of result.novel.chapters.slice(0, 3)) {
      try {
        const html = await withTimeout(
          plugin.parseChapter(chapter.path),
          CHAPTER_TIMEOUT_MS,
          'parseChapter',
        );
        const htmlString = typeof html === 'string' ? html : String(html ?? '');
        const $ = cheerio.load(htmlString);
        $('script,style,noscript').remove();
        const text = $.text().replace(/\s+/g, ' ').trim();
        const paragraphs = Math.max($('p').length, $('br').length);
        if (text.length > result.chapter.textLength) {
          result.chapter.htmlLength = htmlString.length;
          result.chapter.textLength = text.length;
          result.chapter.paragraphs = paragraphs;
          result.chapter.sample = text.slice(0, 300);
        }
        result.chapter.ok = result.chapter.htmlLength > 0;
        if (text.length >= 500 && paragraphs >= 3) break;
      } catch (error) {
        result.chapter.error = errText(error);
        result.errors.push(`parseChapter: ${result.chapter.error}`);
      }
    }
  }
} catch (error) {
  result.errors.push(errText(error));
}

finish();

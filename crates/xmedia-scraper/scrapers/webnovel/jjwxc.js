/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'jjwxc';
const PROVIDER_NAME = '晋江文学城';

const MOBILE_BROWSER_UA =
  'Mozilla/5.0 (Linux; Android 13; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_DATE_YMD = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/;
const RE_YEAR_ONLY = /\b((?:19|20)\d{2})\b/;

const RE_JJ_BOOK_LINK = /<a[^>]+href="\/book2\/(\d+)"[^>]*>([\s\S]*?)<\/a>/i;
const RE_JJ_AUTHOR_LINK = /<a[^>]+href="\/wapauthor\/\d+"[^>]*>([\s\S]*?)<\/a>/i;
const RE_LEADING_FLOAT = /([0-9]+(?:\.[0-9]+)?)/;

function resolveUserAgent(creds) {
  const custom = creds && typeof creds.userAgent === 'string' ? creds.userAgent.trim() : '';
  return custom || MOBILE_BROWSER_UA;
}

function decodeHtmlEntities(raw) {
  const named = String(raw == null ? '' : raw)
    .replaceAll('&nbsp;', ' ')
    .replaceAll('&#160;', ' ')
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&quot;', '"')
    .replaceAll('&apos;', "'")
    .replaceAll('&#39;', "'")
    .replaceAll('&ldquo;', '“')
    .replaceAll('&rdquo;', '”')
    .replaceAll('&lsquo;', '‘')
    .replaceAll('&rsquo;', '’')
    .replaceAll('&hellip;', '…')
    .replaceAll('&mdash;', '—')
    .replaceAll('&middot;', '·')
    .replaceAll('&amp;', '&');

  return named.replace(RE_NUMERIC_ENTITY, (_, token) => {
    const code =
      token.startsWith('x') || token.startsWith('X')
        ? parseInt(token.slice(1), 16)
        : parseInt(token, 10);
    if (!Number.isInteger(code) || code < 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
      return '';
    }
    return String.fromCodePoint(code);
  });
}

function stripHtmlToText(raw) {
  const s = String(raw == null ? '' : raw);
  if (!s.trim()) return '';
  const unescapedOnce = decodeHtmlEntities(s)
    .replaceAll('\\r\\n', '\n')
    .replaceAll('\\n', '\n')
    .replaceAll('\r\n', '\n')
    .replaceAll('\r', '\n');
  const withBreaks = unescapedOnce.replace(RE_BLOCK_BREAKS, '\n');
  const noTags = withBreaks.replace(RE_ANY_TAG, '');
  const decoded = decodeHtmlEntities(noTags);

  const lines = [];
  let prevEmpty = false;
  for (const line of decoded.split('\n')) {
    const trimmed = line.replace(/^[\s\u3000]+|[\s\u3000]+$/g, '');
    if (!trimmed) {
      if (lines.length > 0 && !prevEmpty) {
        lines.push('');
        prevEmpty = true;
      }
    } else {
      lines.push(trimmed);
      prevEmpty = false;
    }
  }
  while (lines.length > 0 && lines[lines.length - 1] === '') {
    lines.pop();
  }
  return lines.join('\n');
}

function stripInlineHtml(raw) {
  const unescaped = decodeHtmlEntities(raw == null ? '' : String(raw));
  const noTags = unescaped.replace(RE_ANY_TAG, '');
  const decoded = decodeHtmlEntities(noTags);
  return decoded
    .split(/\s+/)
    .filter(Boolean)
    .join(' ')
    .replace(/^[\s\u3000]+|[\s\u3000]+$/g, '');
}

function normalizeCoverUrl(raw) {
  if (raw == null) return null;
  const trimmed = String(raw).trim().replaceAll('\\/', '/');
  if (
    !trimmed ||
    trimmed.includes('nocover') ||
    trimmed.includes('default_cover') ||
    trimmed.includes('defaultNew')
  ) {
    return null;
  }
  if (trimmed.startsWith('//')) {
    return `https://${trimmed.slice(2)}`;
  }
  if (trimmed.startsWith('http://')) {
    return `https://${trimmed.slice(7)}`;
  }
  if (trimmed.startsWith('https://')) {
    return trimmed;
  }
  return null;
}

function parseYearAndDate(raw) {
  const trimmed = String(raw == null ? '' : raw).trim();
  if (!trimmed) return [null, null];
  const ymd = RE_DATE_YMD.exec(trimmed);
  if (ymd) {
    const y = parseInt(ymd[1], 10);
    const m = parseInt(ymd[2], 10);
    const d = parseInt(ymd[3], 10);
    if (y >= 1900 && y <= 2100 && m >= 1 && m <= 12 && d >= 1 && d <= 31) {
      const formatted = `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
      return [y, formatted];
    }
  }
  const yr = RE_YEAR_ONLY.exec(trimmed);
  if (yr) {
    const y = parseInt(yr[1], 10);
    if (y >= 1900 && y <= 2100) {
      return [y, String(y)];
    }
  }
  return [null, null];
}

function isAntibotOrCaptchaHtml(html) {
  const trimmed = String(html == null ? '' : html).trim();
  if (!trimmed) return true;
  return (
    trimmed.includes('<title>验证码') ||
    trimmed.includes('<title>验证</title>') ||
    trimmed.includes('acw_sc__v2') ||
    (trimmed.length < 8000 && trimmed.includes('geetest') && !trimmed.includes('og:novel'))
  );
}

function extractNumericIdFromQuery(raw, urlMarkers) {
  const trimmed = String(raw == null ? '' : raw).trim();
  if (trimmed.length >= 4 && trimmed.length <= 22 && /^\d+$/.test(trimmed)) {
    return trimmed;
  }
  for (const marker of urlMarkers) {
    const idx = trimmed.indexOf(marker);
    if (idx >= 0) {
      const after = trimmed.slice(idx + marker.length);
      const m = /^(\d+)/.exec(after);
      if (m && m[1].length >= 4) {
        return m[1];
      }
    }
  }
  return null;
}

function extractDigitsBookId(externalId, siteLabel) {
  const digits = String(externalId == null ? '' : externalId)
    .trim()
    .replace(/\D+/g, '');
  if (!digits) {
    throw new Error(`empty ${siteLabel} book id`);
  }
  return digits;
}

function normalizeTitleForMatch(raw) {
  return String(raw == null ? '' : raw)
    .replace(/[^\p{L}\p{N}]+/gu, '')
    .toLowerCase();
}

function scoreCandidateRelevance(keyword, yearHint, primaryTitle, altTitle, candYear, popularityVotes) {
  const kwTrim = String(keyword == null ? '' : keyword).trim().toLowerCase();
  const kwNorm = normalizeTitleForMatch(keyword);
  if (!kwNorm) return 0;

  const priTrim = String(primaryTitle == null ? '' : primaryTitle).trim().toLowerCase();
  const priNorm = normalizeTitleForMatch(primaryTitle);
  const altTrim = altTitle ? String(altTitle).trim().toLowerCase() : '';
  const altNorm = altTitle ? normalizeTitleForMatch(altTitle) : '';

  let score = 0;

  if (priTrim === kwTrim || (altTrim && altTrim === kwTrim)) {
    score += 1200;
  } else if (priNorm === kwNorm || (altNorm && altNorm === kwNorm)) {
    score += 950;
  } else if (priNorm.startsWith(kwNorm) || (altNorm && altNorm.startsWith(kwNorm))) {
    const extraChars = Math.max(0, [...priNorm].length - [...kwNorm].length);
    score += Math.max(80, 420 - extraChars * 18);
  } else if (priNorm.includes(kwNorm) || (altNorm && altNorm.includes(kwNorm))) {
    score += 120;
  }

  const spinoffMarkers = ['～', '~', 'ミニ', '小剧场', '总集篇', 'ova', 'oad', '特典', 'sp'];
  for (const marker of spinoffMarkers) {
    if ((priTrim.includes(marker) || altTrim.includes(marker)) && !kwTrim.includes(marker)) {
      score -= 260;
      break;
    }
  }

  if (typeof yearHint === 'number' && typeof candYear === 'number') {
    if (yearHint === candYear) {
      score += 280;
    } else if (Math.abs(yearHint - candYear) === 1) {
      score += 90;
    }
  }

  const votes = Math.max(0, Math.min(15000, Math.floor(Number(popularityVotes) || 0)));
  score += Math.floor(votes / 50);
  return score;
}

function scoreNovelCandidate(query, title, author, year, popularityVotes) {
  const titleStr = String(title == null ? '' : title);
  const parenIdx = titleStr.search(/[(（【]/);
  let baseBeforeParens = null;
  if (parenIdx >= 0) {
    const candidate = titleStr.slice(0, parenIdx).trim();
    if (candidate && candidate !== titleStr.trim()) {
      baseBeforeParens = candidate;
    }
  }
  let score = scoreCandidateRelevance(
    query.keyword,
    typeof query.year === 'number' ? query.year : null,
    titleStr,
    baseBeforeParens,
    typeof year === 'number' ? year : null,
    popularityVotes || 0,
  );
  const wantAuthor = query.artistOrAuthor ? String(query.artistOrAuthor).trim() : '';
  const candAuthor = author ? String(author).trim() : '';
  if (wantAuthor && candAuthor) {
    const w = wantAuthor.toLowerCase();
    const c = candAuthor.toLowerCase();
    if (w === c) {
      score += 500;
    } else if (c.includes(w) || w.includes(c)) {
      score += 220;
    }
  }
  return score;
}

function buildNovelSubtitle(author, category) {
  const parts = [];
  const a = author ? String(author).trim() : '';
  if (a) parts.push(a);
  const c = category ? String(category).trim() : '';
  if (c) parts.push(c);
  return parts.length > 0 ? parts.join(' · ') : null;
}

function rankNovelCandidates(query, drafts, limit) {
  const scored = [];
  for (let idx = 0; idx < drafts.length; idx += 1) {
    const d = drafts[idx];
    const extId = d.externalId ? String(d.externalId) : '';
    const title = d.title ? String(d.title) : '';
    if (!extId.trim() || !title.trim()) continue;
    const author = d.author && String(d.author).trim() ? String(d.author).trim() : null;
    const category = d.category && String(d.category).trim() ? String(d.category).trim() : null;
    const summary = d.summary && String(d.summary).trim() ? String(d.summary) : null;
    const score = scoreNovelCandidate(query, title, author, d.year ?? null, d.popularityVotes || 0);
    scored.push({
      score,
      idx,
      candidate: {
        externalId: extId,
        target: 'book',
        title,
        subtitle: buildNovelSubtitle(author, category),
        year: d.year ?? null,
        summary,
        coverUrl: d.coverUrl ?? null,
      },
    });
  }
  scored.sort((a, b) => (b.score !== a.score ? b.score - a.score : a.idx - b.idx));
  return scored.slice(0, limit).map((item) => item.candidate);
}

function novelCandidateFromDetail(externalId, detail) {
  if (!detail || !detail.title) return null;
  const firstCreator = Array.isArray(detail.creators) && detail.creators.length > 0 ? detail.creators[0] : null;
  const firstGenre = Array.isArray(detail.genres) && detail.genres.length > 0 ? detail.genres[0] : null;
  return {
    externalId,
    target: 'book',
    title: detail.title,
    subtitle: buildNovelSubtitle(firstCreator, firstGenre),
    year: detail.year ?? null,
    summary: detail.summary ?? null,
    coverUrl: detail.coverUrl ?? null,
  };
}

function buildNovelMetadata(externalId, draft) {
  const extId = String(externalId);
  const author = draft.author && String(draft.author).trim() ? String(draft.author).trim() : null;
  return {
    externalId: extId,
    target: 'book',
    title: draft.title,
    seriesOrAlbum: draft.seriesOrAlbum ?? null,
    creators: author ? [author] : [],
    publisherOrStudio: PROVIDER_NAME,
    year: draft.year ?? null,
    publishedDate: draft.publishedDate ?? null,
    language: 'zh-CN',
    rating: draft.rating ?? null,
    summary: draft.summary ?? null,
    genres: Array.isArray(draft.genres) ? draft.genres : [],
    tags: Array.isArray(draft.tags) ? draft.tags : [],
    coverUrl: draft.coverUrl ?? null,
    externalIds: { [PROVIDER_ID]: extId },
  };
}

function parseJjwxcWapSearchHtml(html, query) {
  if (isAntibotOrCaptchaHtml(html)) {
    return [];
  }

  const seenIds = new Set();
  const drafts = [];
  const chunks = String(html).split('<li');

  for (let i = 1; i < chunks.length; i += 1) {
    const chunk = chunks[i];
    const bCap = RE_JJ_BOOK_LINK.exec(chunk);
    if (!bCap) continue;
    const novelId = bCap[1].trim();
    const title = stripInlineHtml(bCap[2]);
    if (!novelId || !title || seenIds.has(novelId)) continue;
    seenIds.add(novelId);

    const aCap = RE_JJ_AUTHOR_LINK.exec(chunk);
    const author = (aCap ? stripInlineHtml(aCap[1]) : '') || null;

    drafts.push({
      externalId: novelId,
      title,
      author,
      category: null,
      year: null,
      summary: null,
      coverUrl: null,
      popularityVotes: 0,
    });
  }

  return rankNovelCandidates(query, drafts, 12);
}

function mapJjwxcDetail(fallbackId, d) {
  if (!d || typeof d !== 'object') {
    throw new Error(`JJWXC novel '${fallbackId}' invalid payload`);
  }
  const title = stripInlineHtml(d.novelName || '');
  if (!title) {
    throw new Error(`JJWXC novel '${fallbackId}' not found`);
  }
  const rawNovelId = String(d.novelId == null ? '' : d.novelId).trim();
  const extId = rawNovelId || fallbackId;

  const author = stripInlineHtml(d.authorName || '') || null;
  const fullIntro = stripHtmlToText(d.novelIntro || '');
  const summary = fullIntro || stripHtmlToText(d.novelIntroShort || '') || null;

  const isSystemCover = String(d.isSystemCover == null ? '' : d.isSystemCover).trim() === '1';
  const origCoverRaw = String(d.originalCover == null ? '' : d.originalCover);
  const coverUrl =
    isSystemCover && !origCoverRaw.trim()
      ? null
      : normalizeCoverUrl(origCoverRaw) || normalizeCoverUrl(d.novelCover || '');

  const genres = String(d.novelClass || '')
    .split('-')
    .map((s) => stripInlineHtml(s))
    .filter(Boolean);

  const tags = [];
  for (const rawT of String(d.novelTags || '').split(/[,， ]/)) {
    const t = stripInlineHtml(rawT);
    if (t && !tags.includes(t)) {
      tags.push(t);
    }
  }

  const rawSeries = stripInlineHtml(d.series || '');
  const seriesOrAlbum = rawSeries && rawSeries !== '无所属系列' ? rawSeries : null;

  const [year, publishedDate] = parseYearAndDate(d.renewDate || '');

  let rating = null;
  const scoreMatch = RE_LEADING_FLOAT.exec(String(d.novelReviewScore || ''));
  if (scoreMatch) {
    const r = parseFloat(scoreMatch[1]);
    if (Number.isFinite(r) && r > 0 && r <= 10) {
      rating = r;
    }
  }

  return buildNovelMetadata(extId, {
    title,
    seriesOrAlbum,
    author,
    year,
    publishedDate,
    rating,
    summary,
    genres,
    tags,
    coverUrl,
  });
}

function fetchJjwxcDetail(ctx, externalId, creds) {
  const novelId = extractDigitsBookId(externalId, 'JJWXC');
  const resp = ctx.http.get('https://app-cdn.jjwxc.net/androidapi/novelbasicinfo', {
    query: { novelId },
    headers: {
      'User-Agent': resolveUserAgent(creds),
    },
  });
  if (!resp.ok) {
    throw new Error(`JJWXC novel '${novelId}' returned HTTP ${resp.status}`);
  }
  let parsed;
  try {
    parsed = resp.json();
  } catch (err) {
    throw new Error(`JJWXC novel '${novelId}' invalid payload: ${err && err.message ? err.message : String(err)}`);
  }
  return mapJjwxcDetail(novelId, parsed);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description: '晋江文学城小说书名、作者、所属系列、原图封面、题材标签与文案公开刮削',
  website: 'https://www.jjwxc.net',
  version: '1.0.0',
  supportedTargets: ['book'],
  requiresApiKey: false,
  webnovelSerialOnly: true,

  search(ctx, query) {
    const kw = String(query.keyword || '').trim();
    if (!kw) return [];

    const directId = extractNumericIdFromQuery(kw, ['novelid=', 'novelId=', 'jjwxc.net/book2/']);
    if (directId && (kw.includes('jjwxc') || kw.includes('novel') || directId.length >= 5)) {
      try {
        const detail = fetchJjwxcDetail(ctx, directId, query.creds);
        const cand = novelCandidateFromDetail(directId, detail);
        if (cand) return [cand];
      } catch {
        // Fall through to keyword search
      }
    }

    const url = `https://m.jjwxc.net/search?kw=${ctx.encoding.percentEncode(kw, 'gb18030')}&t=1`;
    const resp = ctx.http.get(url, {
      charset: 'gb18030',
      headers: {
        'User-Agent': resolveUserAgent(query.creds),
        Referer: 'https://m.jjwxc.net/',
      },
    });
    if (!resp.ok) return [];
    return parseJjwxcWapSearchHtml(resp.text, query);
  },

  fetchDetail(ctx, req) {
    return fetchJjwxcDetail(ctx, req.externalId, req.creds);
  },
});

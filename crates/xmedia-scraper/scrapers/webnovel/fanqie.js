/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'fanqie';
const PROVIDER_NAME = '番茄小说';

const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';
const MOBILE_BROWSER_UA =
  'Mozilla/5.0 (Linux; Android 13; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_DATE_YMD = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/;
const RE_YEAR_ONLY = /\b((?:19|20)\d{2})\b/;

const RE_LD_JSON = /<script[^>]+type="application\/ld\+json"[^>]*>([\s\S]*?)<\/script>/i;
const RE_FQ_TITLE = /<div[^>]+class="[^"]*info-name[^"]*"[^>]*>\s*<h1[^>]*>([\s\S]*?)<\/h1>/i;
const RE_FQ_AUTHOR = /<span[^>]+class="[^"]*author-name-text[^"]*"[^>]*>([\s\S]*?)<\/span>/i;
const RE_FQ_ABSTRACT = /<div[^>]+class="[^"]*page-abstract-content[^"]*"[^>]*>([\s\S]*?)<\/div>/i;
const RE_FQ_LABELS_BLOCK = /<div[^>]+class="[^"]*info-label[^"]*"[^>]*>([\s\S]*?)<\/div>/i;
const RE_FQ_LABEL_GREY = /<span[^>]+class="[^"]*info-label-grey[^"]*"[^>]*>([\s\S]*?)<\/span>/gi;
const RE_FQ_COVER = /<img[^>]+class="[^"]*book-cover-img[^"]*"[^>]+src="([^"]+)"/i;

function resolveUserAgent(creds, mobile) {
  const custom = creds && typeof creds.userAgent === 'string' ? creds.userAgent.trim() : '';
  if (custom) return custom;
  return mobile ? MOBILE_BROWSER_UA : DESKTOP_BROWSER_UA;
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

function mapFanqieSearchItems(items, query) {
  const list = Array.isArray(items) ? items : [];
  const drafts = list.map((item) => {
    const rec = item && typeof item === 'object' ? item : {};
    const author = stripInlineHtml(rec.author || '');
    const category = stripInlineHtml(rec.category || '');
    const summary = stripHtmlToText(rec.abstract || '');
    const rawCount = parseInt(String(rec.add_bookshelf_count || '').trim(), 10);
    const popularityVotes = Number.isInteger(rawCount) && rawCount > 0 ? Math.min(50000, rawCount) : 0;
    return {
      externalId: String(rec.book_id || '').trim(),
      title: stripInlineHtml(rec.title || ''),
      author: author || null,
      category: category || null,
      year: null,
      summary: summary || null,
      coverUrl: normalizeCoverUrl(rec.thumb_url || ''),
      popularityVotes,
    };
  });
  return rankNovelCandidates(query, drafts, 12);
}

function parseFanqieDetailHtml(bookId, html) {
  if (isAntibotOrCaptchaHtml(html)) {
    throw new Error(`Fanqie book '${bookId}' unavailable`);
  }

  let ldAuthor = null;
  let ldCover = null;
  let ldDate = null;

  const ldMatch = RE_LD_JSON.exec(html);
  if (ldMatch) {
    try {
      const val = JSON.parse(ldMatch[1].trim());
      if (val && typeof val === 'object') {
        const rawAuthor = Array.isArray(val.author) ? val.author[0]?.name : null;
        if (typeof rawAuthor === 'string') {
          ldAuthor = stripInlineHtml(rawAuthor) || null;
        }
        const rawImg = Array.isArray(val.image) ? val.image[0] : null;
        if (typeof rawImg === 'string') {
          ldCover = normalizeCoverUrl(rawImg);
        }
        const rawDate =
          typeof val.datePublished === 'string'
            ? val.datePublished
            : typeof val.dateModified === 'string'
              ? val.dateModified
              : null;
        if (rawDate) {
          ldDate = rawDate;
        }
      }
    } catch {
      // Ignore malformed JSON-LD
    }
  }

  const titleMatch = RE_FQ_TITLE.exec(html);
  const title = titleMatch ? stripInlineHtml(titleMatch[1]) : '';
  if (!title) {
    throw new Error(`Fanqie book '${bookId}' not found`);
  }

  const authorMatch = RE_FQ_AUTHOR.exec(html);
  const author = (authorMatch ? stripInlineHtml(authorMatch[1]) : '') || ldAuthor;

  const absMatch = RE_FQ_ABSTRACT.exec(html);
  const summary = (absMatch ? stripHtmlToText(absMatch[1]) : '') || null;

  const genres = [];
  const tags = [];
  const blockMatch = RE_FQ_LABELS_BLOCK.exec(html);
  if (blockMatch) {
    const blockHtml = blockMatch[1];
    RE_FQ_LABEL_GREY.lastIndex = 0;
    let idx = 0;
    let labelMatch;
    while ((labelMatch = RE_FQ_LABEL_GREY.exec(blockHtml)) !== null) {
      const lbl = stripInlineHtml(labelMatch[1]);
      if (lbl) {
        if (idx === 0) {
          genres.push(lbl);
        }
        if (!tags.includes(lbl)) {
          tags.push(lbl);
        }
      }
      idx += 1;
    }
  }

  const coverMatch = RE_FQ_COVER.exec(html);
  const coverUrl = (coverMatch ? normalizeCoverUrl(coverMatch[1]) : null) || ldCover;

  const [year, publishedDate] = ldDate ? parseYearAndDate(ldDate) : [null, null];

  return buildNovelMetadata(bookId, {
    title,
    author,
    year,
    publishedDate,
    summary,
    genres,
    tags,
    coverUrl,
  });
}

function parseFanqieMobileDetailJson(bookId, body) {
  let root;
  try {
    root = JSON.parse(String(body || ''));
  } catch {
    throw new Error(`Fanqie mobile book '${bookId}' invalid JSON`);
  }
  const data = root && typeof root === 'object' ? root.data : null;
  if (!data || typeof data !== 'object' || Array.isArray(data)) {
    throw new Error(`Fanqie mobile book '${bookId}' not found`);
  }

  const rawTitle =
    typeof data.book_name === 'string' ? data.book_name : typeof data.title === 'string' ? data.title : '';
  const title = stripInlineHtml(rawTitle);
  if (!title) {
    throw new Error(`Fanqie mobile book '${bookId}' not found`);
  }

  const author = typeof data.author === 'string' ? stripInlineHtml(data.author) || null : null;

  const rawAbstract =
    typeof data.abstract === 'string'
      ? data.abstract
      : typeof data.book_abstract_v2 === 'string'
        ? data.book_abstract_v2
        : '';
  const summary = stripHtmlToText(rawAbstract) || null;

  const category = typeof data.category === 'string' ? stripInlineHtml(data.category) || null : null;
  const genres = category ? [category] : [];
  const tags = category ? [category] : [];

  if (typeof data.tags === 'string') {
    for (const part of data.tags.split(/[,，;；、·]/)) {
      const t = stripInlineHtml(part);
      if (t) {
        if (genres.length === 0) {
          genres.push(t);
        }
        if (!tags.includes(t)) {
          tags.push(t);
        }
      }
    }
  }

  const rawCover =
    typeof data.expand_thumb_url === 'string'
      ? data.expand_thumb_url
      : typeof data.thumb_url === 'string'
        ? data.thumb_url
        : typeof data.audio_thumb_uri === 'string'
          ? data.audio_thumb_uri
          : '';
  const coverUrl = normalizeCoverUrl(rawCover);

  let rating = null;
  if (typeof data.score === 'number' && Number.isFinite(data.score) && data.score > 0) {
    rating = data.score;
  } else if (typeof data.score === 'string') {
    const parsedScore = parseFloat(data.score.trim());
    if (Number.isFinite(parsedScore) && parsedScore > 0) {
      rating = parsedScore;
    }
  }

  const rawDate =
    typeof data.create_time === 'string'
      ? data.create_time
      : typeof data.last_publish_time === 'string'
        ? data.last_publish_time
        : '';
  const [year, publishedDate] = rawDate ? parseYearAndDate(rawDate) : [null, null];

  return buildNovelMetadata(bookId, {
    title,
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

function fetchFanqieDetail(ctx, externalId, creds) {
  const bookId = extractDigitsBookId(externalId, 'Fanqie');
  const url = `https://fanqienovel.com/page/${bookId}`;
  let lastErr = null;

  try {
    const resp = ctx.http.get(url, {
      headers: {
        'User-Agent': resolveUserAgent(creds, false),
        Referer: 'https://fanqienovel.com/',
      },
    });
    if (resp.ok) {
      try {
        return parseFanqieDetailHtml(bookId, resp.text);
      } catch (err) {
        lastErr = err;
      }
    } else {
      lastErr = new Error(`Fanqie book '${bookId}' returned HTTP ${resp.status}`);
    }
  } catch (err) {
    lastErr = new Error(`Fanqie detail failed: ${err && err.message ? err.message : String(err)}`);
  }

  // Fallback to Fanqie mobile book info API (covers app-only / copyright / non-web books that 404 on fanqienovel.com)
  try {
    const resp = ctx.http.get('https://novel.snssdk.com/api/novel/book/info/v1/', {
      query: {
        book_id: bookId,
        aid: '13',
        device_platform: 'android',
      },
      headers: {
        'User-Agent': resolveUserAgent(creds, true),
      },
    });
    if (resp.ok) {
      return parseFanqieMobileDetailJson(bookId, resp.text);
    }
  } catch {
    // Ignore fallback failure and surface primary error
  }

  throw lastErr || new Error(`Fanqie book '${bookId}' not found`);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description: '番茄免费小说公开搜索与详情页书名、作者、原图封面、题材标签与简介刮削',
  website: 'https://fanqienovel.com',
  version: '1.0.0',
  supportedTargets: ['book'],
  requiresApiKey: false,
  webnovelSerialOnly: true,

  search(ctx, query) {
    const kw = String(query.keyword || '').trim();
    if (!kw) return [];

    const directId = extractNumericIdFromQuery(kw, ['fanqienovel.com/page/']);
    if (directId && (kw.includes('fanqienovel.com') || directId.length >= 15)) {
      try {
        const detail = fetchFanqieDetail(ctx, directId, query.creds);
        const cand = novelCandidateFromDetail(directId, detail);
        if (cand) return [cand];
      } catch {
        // Fall through to keyword search
      }
    }

    const resp = ctx.http.get('https://novel.snssdk.com/api/novel/channel/homepage/search/search/v1/', {
      query: {
        device_platform: 'android',
        parent_enterfrom: 'novel_channel_search.tab.',
        offset: '0',
        aid: '13',
        q: kw,
      },
      headers: {
        'User-Agent': resolveUserAgent(query.creds, true),
      },
    });
    if (!resp.ok) {
      throw new Error(`Fanqie search returned HTTP ${resp.status}`);
    }
    let env;
    try {
      env = resp.json();
    } catch (err) {
      throw new Error(`invalid Fanqie search JSON: ${err && err.message ? err.message : String(err)}`);
    }
    if (!env || typeof env !== 'object') {
      throw new Error('invalid Fanqie search JSON: empty payload');
    }
    const code = Number(env.code || 0);
    if (code !== 0) {
      throw new Error(`Fanqie search returned error code ${code}`);
    }
    const items = Array.isArray(env.data?.ret_data) ? env.data.ret_data : [];
    return mapFanqieSearchItems(items, query);
  },

  fetchDetail(ctx, req) {
    return fetchFanqieDetail(ctx, req.externalId, req.creds);
  },
});

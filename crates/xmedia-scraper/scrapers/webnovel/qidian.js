/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'qidian';
const PROVIDER_NAME = '起点中文网';

const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';
const MOBILE_BROWSER_UA =
  'Mozilla/5.0 (Linux; Android 13; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_META_TAG = /<meta\b[^>]*>/gi;
const RE_ATTR_PAIR = /([a-zA-Z_:][-a-zA-Z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_DATE_YMD = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/;
const RE_YEAR_ONLY = /\b((?:19|20)\d{2})\b/;

const RE_PAGE_CONTEXT = /<script[^>]+id="vite-plugin-ssr_pageContext"[^>]*>([\s\S]*?)<\/script>/i;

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

function extractMetaMap(html) {
  const out = Object.create(null);
  const src = String(html || '');
  RE_META_TAG.lastIndex = 0;
  let tagMatch;
  while ((tagMatch = RE_META_TAG.exec(src)) !== null) {
    const tag = tagMatch[0];
    let key = null;
    let content = null;
    RE_ATTR_PAIR.lastIndex = 0;
    let attrMatch;
    while ((attrMatch = RE_ATTR_PAIR.exec(tag)) !== null) {
      const attrName = attrMatch[1].toLowerCase();
      const attrVal = attrMatch[2] !== undefined ? attrMatch[2] : attrMatch[3] || '';
      if (attrName === 'property' || attrName === 'name') {
        if (key === null && attrVal.trim()) {
          key = attrVal.trim().toLowerCase();
        }
      } else if (attrName === 'content') {
        content = attrVal;
      }
    }
    if (key !== null && content !== null) {
      const cleaned = content.trim();
      if (cleaned && !(key in out)) {
        out[key] = cleaned;
      }
    }
  }
  return out;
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

function upgradeQidianCover(raw, bid) {
  const normalized = normalizeCoverUrl(raw);
  if (normalized) {
    let url = normalized;
    for (const suffix of ['/180', '/150', '/90']) {
      if (url.endsWith(suffix)) {
        url = `${url.slice(0, url.length - suffix.length)}/600`;
        break;
      }
    }
    return url;
  }
  const bidStr = String(bid == null ? '' : bid).trim();
  if (/^\d+$/.test(bidStr) && bidStr !== '0') {
    return `https://bookcover.yuewen.com/qdbimg/349573/${bidStr}/600`;
  }
  return null;
}

function parseQidianSearchHtml(html, query) {
  if (isAntibotOrCaptchaHtml(html)) {
    return [];
  }
  const m = RE_PAGE_CONTEXT.exec(html);
  if (!m) return [];

  let root;
  try {
    root = JSON.parse(m[1]);
  } catch {
    return [];
  }

  const records = root?.pageContext?.pageProps?.pageData?.bookInfo?.records;
  if (!Array.isArray(records)) return [];

  const drafts = [];
  for (const rec of records) {
    if (!rec || typeof rec !== 'object') continue;
    const bidNum = Number(rec.bid || 0);
    if (!Number.isFinite(bidNum) || bidNum <= 0) continue;
    const bidStr = String(rec.bid).trim();

    const title = stripInlineHtml(rec.bName || '');
    const author = stripInlineHtml(rec.bAuth || '');
    const subCate = typeof rec.subCateName === 'string' ? rec.subCateName.trim() : '';
    const cat = subCate || (typeof rec.cat === 'string' ? rec.cat.trim() : '');
    const lastUpd = typeof rec.lastUpdateTime === 'string' ? rec.lastUpdateTime.trim() : '';
    const dateSrc = lastUpd || (typeof rec.updateTime === 'string' ? rec.updateTime : '');
    const [year] = parseYearAndDate(dateSrc);
    const summary = stripHtmlToText(rec.desc || '');
    const recCnt = Number(rec.recomendCnt || 0);
    const popularityVotes = Number.isFinite(recCnt) && recCnt > 0 ? Math.min(100000, Math.floor(recCnt)) : 0;

    drafts.push({
      externalId: bidStr,
      title,
      author: author || null,
      category: cat || null,
      year,
      summary: summary || null,
      coverUrl: upgradeQidianCover(rec.imgUrl || '', bidStr),
      popularityVotes,
    });
  }

  return rankNovelCandidates(query, drafts, 12);
}

function parseQidianDetailHtml(bidStr, html) {
  if (isAntibotOrCaptchaHtml(html)) {
    throw new Error(`Qidian book '${bidStr}' unavailable`);
  }

  const m = RE_PAGE_CONTEXT.exec(html);
  if (m) {
    try {
      const root = JSON.parse(m[1]);
      const bi = root?.pageContext?.pageProps?.pageData?.bookInfo;
      if (bi && typeof bi === 'object') {
        const rawTitle = typeof bi.bName === 'string' ? bi.bName : typeof bi.bookName === 'string' ? bi.bookName : '';
        const title = stripInlineHtml(rawTitle);
        if (title) {
          const rawAuthor =
            typeof bi.authorName === 'string' ? bi.authorName : typeof bi.bAuth === 'string' ? bi.bAuth : '';
          const author = stripInlineHtml(rawAuthor) || null;
          const desc = typeof bi.desc === 'string' ? stripHtmlToText(bi.desc) || null : null;
          const updTime = typeof bi.updTime === 'string' ? bi.updTime : '';
          const [year, publishedDate] = parseYearAndDate(updTime);
          const rawImg = typeof bi.imgUrl === 'string' ? bi.imgUrl : '';
          const coverUrl = upgradeQidianCover(rawImg, bidStr);

          const genres = [];
          const tags = [];
          const chan = typeof bi.chanName === 'string' ? bi.chanName.trim() : '';
          if (chan) genres.push(chan);
          const subCat = typeof bi.subCateName === 'string' ? bi.subCateName.trim() : '';
          if (subCat) tags.push(subCat);
          const tagName = typeof bi.bookTag?.tagName === 'string' ? bi.bookTag.tagName.trim() : '';
          if (tagName) {
            for (const part of tagName.split(/[-·,， ]/)) {
              const t = part.trim();
              if (t && !tags.includes(t)) {
                tags.push(t);
              }
            }
          }

          return buildNovelMetadata(bidStr, {
            title,
            author,
            year,
            publishedDate,
            summary: desc,
            genres,
            tags,
            coverUrl,
          });
        }
      }
    } catch {
      // Fall through to OpenGraph meta fallback
    }
  }

  const meta = extractMetaMap(html);
  const title = stripInlineHtml(meta['og:novel:book_name'] || meta['og:title'] || '');
  if (!title) {
    throw new Error(`Qidian book '${bidStr}' not found`);
  }
  const author = stripInlineHtml(meta['og:novel:author'] || '') || null;
  const category = stripInlineHtml(meta['og:novel:category'] || '') || null;
  const summary = stripHtmlToText(meta['og:description'] || meta['description'] || '') || null;
  const [year, publishedDate] = meta['og:novel:update_time']
    ? parseYearAndDate(meta['og:novel:update_time'])
    : [null, null];
  const coverUrl =
    (meta['og:image'] ? upgradeQidianCover(meta['og:image'], bidStr) : null) ||
    upgradeQidianCover('', bidStr);

  return buildNovelMetadata(bidStr, {
    title,
    author,
    year,
    publishedDate,
    summary,
    genres: category ? [category] : [],
    tags: [],
    coverUrl,
  });
}

function fetchQidianDetail(ctx, externalId, creds) {
  const bid = extractDigitsBookId(externalId, 'Qidian');
  const mobileUrl = `https://m.qidian.com/book/${bid}.html`;
  let lastErr = null;

  try {
    const resp = ctx.http.get(mobileUrl, {
      headers: {
        'User-Agent': resolveUserAgent(creds, true),
        Referer: 'https://m.qidian.com/',
      },
    });
    if (resp.ok) {
      try {
        return parseQidianDetailHtml(bid, resp.text);
      } catch (err) {
        lastErr = err;
      }
    } else {
      lastErr = new Error(`Qidian book '${bid}' returned HTTP ${resp.status}`);
    }
  } catch (err) {
    lastErr = new Error(`Qidian detail failed: ${err && err.message ? err.message : String(err)}`);
  }

  // Fallback to PC book page (serves OpenGraph og:novel:* tags and works for books missing on m.qidian.com)
  try {
    const desktopUrl = `https://www.qidian.com/book/${bid}/`;
    const resp = ctx.http.get(desktopUrl, {
      headers: {
        'User-Agent': resolveUserAgent(creds, false),
        Referer: 'https://www.qidian.com/',
      },
    });
    if (resp.ok) {
      return parseQidianDetailHtml(bid, resp.text);
    }
  } catch {
    // Ignore fallback failure and surface primary error
  }

  throw lastErr || new Error(`Qidian book '${bid}' not found`);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description: '阅文起点中文网原创小说书名、作者、封面、分类标签与简介公开刮削',
  website: 'https://www.qidian.com',
  version: '1.0.0',
  supportedTargets: ['book'],
  requiresApiKey: false,
  webnovelSerialOnly: true,

  search(ctx, query) {
    const kw = String(query.keyword || '').trim();
    if (!kw) return [];

    const directId = extractNumericIdFromQuery(kw, ['qidian.com/info/', 'qidian.com/book/']);
    if (directId && (kw.includes('qidian.com') || directId.length >= 6)) {
      try {
        const detail = fetchQidianDetail(ctx, directId, query.creds);
        const cand = novelCandidateFromDetail(directId, detail);
        if (cand) return [cand];
      } catch {
        // Fall through to keyword search
      }
    }

    const url = `https://m.qidian.com/so/${ctx.encoding.percentEncode(kw, 'utf-8')}.html`;
    const resp = ctx.http.get(url, {
      headers: {
        'User-Agent': resolveUserAgent(query.creds, true),
        Referer: 'https://m.qidian.com/',
      },
    });
    if (!resp.ok) return [];
    return parseQidianSearchHtml(resp.text, query);
  },

  fetchDetail(ctx, req) {
    return fetchQidianDetail(ctx, req.externalId, req.creds);
  },
});

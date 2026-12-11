/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const NEODB_SEARCH_URL = 'https://neodb.social/api/catalog/search';
const NEODB_BOOK_PREFIX = 'https://neodb.social/api/book/';

function buildHeaders(creds) {
  const customUa =
    creds && typeof creds.userAgent === 'string' ? creds.userAgent.trim() : '';
  return {
    'User-Agent': customUa || DESKTOP_BROWSER_UA,
  };
}

function decodeHtmlEntities(raw) {
  const named = String(raw ?? '')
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

  return named.replace(/&#(x[0-9a-fA-F]+|\d+);/g, (_m, token) => {
    const code =
      token[0] === 'x' || token[0] === 'X'
        ? parseInt(token.slice(1), 16)
        : parseInt(token, 10);
    if (
      !Number.isFinite(code) ||
      code < 0 ||
      code > 0x10ffff ||
      (code >= 0xd800 && code <= 0xdfff)
    ) {
      return '';
    }
    try {
      return String.fromCodePoint(code);
    } catch {
      return '';
    }
  });
}

function stripHtmlToText(raw) {
  const str = String(raw ?? '');
  if (!str.trim()) return '';
  const unescapedOnce = decodeHtmlEntities(str)
    .replaceAll('\\r\\n', '\n')
    .replaceAll('\\n', '\n')
    .replaceAll('\r\n', '\n')
    .replaceAll('\r', '\n');
  const withBreaks = unescapedOnce.replace(/<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi, '\n');
  const noTags = withBreaks.replace(/<[^>]+>/g, '');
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
  const unescaped = decodeHtmlEntities(String(raw ?? ''));
  const noTags = unescaped.replace(/<[^>]+>/g, '');
  const decoded = decodeHtmlEntities(noTags);
  return decoded
    .trim()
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

function normalizeTitleForMatch(raw) {
  return String(raw ?? '')
    .replace(/[^\p{L}\p{N}]+/gu, '')
    .toLowerCase();
}

function scoreCandidateRelevance(
  keyword,
  yearHint,
  primaryTitle,
  altTitle,
  candYear,
  popularityVotes,
) {
  const kwTrim = String(keyword ?? '').trim().toLowerCase();
  const kwNorm = normalizeTitleForMatch(keyword);
  if (!kwNorm) return 0;

  const priTrim = String(primaryTitle ?? '').trim().toLowerCase();
  const priNorm = normalizeTitleForMatch(primaryTitle);
  const altTrim = altTitle ? String(altTitle).trim().toLowerCase() : '';
  const altNorm = altTitle ? normalizeTitleForMatch(altTitle) : '';

  let score = 0;

  if (priTrim === kwTrim || (altTrim && altTrim === kwTrim)) {
    score += 1200;
  } else if (priNorm === kwNorm || (altNorm && altNorm === kwNorm)) {
    score += 950;
  } else if (priNorm.startsWith(kwNorm) || (altNorm && altNorm.startsWith(kwNorm))) {
    const extraChars = Math.max(0, Array.from(priNorm).length - Array.from(kwNorm).length);
    score += Math.max(420 - extraChars * 18, 80);
  } else if (priNorm.includes(kwNorm) || (altNorm && altNorm.includes(kwNorm))) {
    score += 120;
  }

  const spinoffMarkers = [
    '～',
    '~',
    'ミニ',
    '小剧场',
    '总集篇',
    'ova',
    'oad',
    '特典',
    'sp',
  ];
  for (const marker of spinoffMarkers) {
    if (
      (priTrim.includes(marker) || altTrim.includes(marker)) &&
      !kwTrim.includes(marker)
    ) {
      score -= 260;
      break;
    }
  }

  if (yearHint != null && candYear != null) {
    if (yearHint === candYear) {
      score += 280;
    } else if (Math.abs(yearHint - candYear) === 1) {
      score += 90;
    }
  }

  const votes = Math.max(0, Math.min(Math.trunc(popularityVotes || 0), 15000));
  score += Math.trunc(votes / 50);
  return score;
}

function extractNeodbUuid(raw) {
  const trimmed = String(raw ?? '').trim();
  const marker = 'neodb.social/book/';
  const idx = trimmed.indexOf(marker);
  if (idx !== -1) {
    const after = trimmed.slice(idx + marker.length);
    const m = /^([A-Za-z0-9]+)/.exec(after);
    if (m && m[1].length >= 16) {
      return m[1];
    }
  }
  if (
    trimmed.length === 22 &&
    /^[A-Za-z0-9]+$/.test(trimmed) &&
    /[A-Za-z]/.test(trimmed) &&
    /\d/.test(trimmed)
  ) {
    return trimmed;
  }
  return null;
}

function valFirstStr(val) {
  if (typeof val === 'string') {
    const t = val.trim();
    return t || null;
  }
  if (Array.isArray(val)) {
    for (const v of val) {
      if (typeof v === 'string') {
        const t = v.trim();
        if (t) return t;
      }
    }
  }
  return null;
}

function valStrVec(val) {
  if (Array.isArray(val)) {
    const out = [];
    for (const v of val) {
      if (typeof v === 'string') {
        const cleaned = stripInlineHtml(v);
        if (cleaned) out.push(cleaned);
      }
    }
    return out;
  }
  if (typeof val === 'string') {
    const t = stripInlineHtml(val);
    return t ? [t] : [];
  }
  return [];
}

function mapNeodbDetail(item, target) {
  const disp = valFirstStr(item.display_title);
  const baseTitle = disp && disp.trim() ? disp : String(item.title ?? '');
  let title = stripInlineHtml(baseTitle);

  const subRaw = valFirstStr(item.subtitle);
  const sub = subRaw ? stripInlineHtml(subRaw) : '';
  if (sub && !title.includes(sub)) {
    title = `${title}：${sub}`;
  }

  const origRaw = valFirstStr(item.orig_title);
  const originalTitle = origRaw ? stripInlineHtml(origRaw) || null : null;

  const creators = valStrVec(item.author);
  for (const t of valStrVec(item.translator)) {
    const labeled = `${t} (译)`;
    if (!creators.includes(labeled) && !creators.includes(t)) {
      creators.push(labeled);
    }
  }

  const pubRaw = valFirstStr(item.pub_house) ?? valFirstStr(item.publisher);
  const publisher = pubRaw ? stripInlineHtml(pubRaw) || null : null;

  const year =
    typeof item.pub_year === 'number' &&
    Number.isInteger(item.pub_year) &&
    item.pub_year >= 1000 &&
    item.pub_year <= 2100
      ? item.pub_year
      : null;

  const pubMonth =
    typeof item.pub_month === 'number' &&
    Number.isInteger(item.pub_month) &&
    item.pub_month >= 1 &&
    item.pub_month <= 12
      ? item.pub_month
      : null;

  let publishedDate = null;
  if (year != null && pubMonth != null) {
    publishedDate = `${String(year).padStart(4, '0')}-${String(pubMonth).padStart(2, '0')}-01`;
  } else if (year != null) {
    publishedDate = String(year);
  }

  const seriesRaw = valFirstStr(item.series);
  const seriesClean = seriesRaw ? stripInlineHtml(seriesRaw) || null : null;
  const seriesOrAlbum = seriesClean ?? (target === 'comic' && title ? title : null);

  const summaryRaw =
    (typeof item.description === 'string' ? item.description : null) ??
    (typeof item.brief === 'string' ? item.brief : null);
  const summary = summaryRaw != null ? stripHtmlToText(summaryRaw) || null : null;

  const tags = [];
  if (Array.isArray(item.tags)) {
    for (const rawTag of item.tags) {
      if (typeof rawTag !== 'string') continue;
      const cleaned = stripInlineHtml(rawTag);
      if (cleaned) {
        tags.push(cleaned);
        if (tags.length >= 15) break;
      }
    }
  }
  const genres = tags.slice(0, 3);

  const coverUrl =
    typeof item.cover_image_url === 'string'
      ? normalizeCoverUrl(item.cover_image_url)
      : null;
  const isbn = valFirstStr(item.isbn);
  const language = valFirstStr(item.language);
  const rating =
    typeof item.rating === 'number' && Number.isFinite(item.rating) && item.rating > 0
      ? item.rating
      : null;

  return {
    externalId: String(item.uuid ?? ''),
    target,
    title: title || null,
    originalTitle,
    seriesOrAlbum,
    creators,
    publisherOrStudio: publisher,
    year,
    publishedDate,
    language,
    isbn,
    rating,
    summary,
    genres,
    tags,
    coverUrl,
  };
}

function fetchNeodbDetail(ctx, externalId, target, creds) {
  const uuid = String(externalId ?? '').trim();
  if (!uuid || uuid.length > 64 || !/^[A-Za-z0-9_-]+$/.test(uuid)) {
    throw new Error('invalid NeoDB uuid');
  }
  const url = `${NEODB_BOOK_PREFIX}${uuid}`;
  const resp = ctx.http.get(url, { headers: buildHeaders(creds) });
  if (!resp.ok) {
    throw new Error(`NeoDB book '${uuid}' not found (HTTP ${resp.status})`);
  }
  const item = resp.json();
  if (!item || typeof item !== 'object') {
    throw new Error('invalid NeoDB detail JSON');
  }
  return mapNeodbDetail(item, target);
}

export default defineScraper({
  id: 'neodb',
  name: 'NeoDB',
  description:
    '联邦宇宙开放书影音资料库（免密钥 JSON 接口，覆盖中文出版图书、译作、漫画单行本、ISBN、丛书与无防盗链高清封面）',
  website: 'https://neodb.social',
  version: '1.0.0',
  supportedTargets: ['book', 'comic'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'book';
    const keyword = String(query.keyword ?? '');
    const creds = query.creds || ctx.settings || {};
    const headers = buildHeaders(creds);

    // 0. Direct UUID / URL lookup
    const directUuid = extractNeodbUuid(keyword);
    if (directUuid) {
      try {
        const detail = fetchNeodbDetail(ctx, directUuid, target, creds);
        if (detail && detail.title) {
          return [
            {
              externalId: detail.externalId || directUuid,
              target,
              title: detail.title,
              subtitle: detail.creators.length ? detail.creators.join(' / ') : null,
              year: detail.year,
              summary: detail.summary,
              coverUrl: detail.coverUrl,
            },
          ];
        }
      } catch {
        // fall through to catalog search
      }
    }

    const isbnClean = query.isbn
      ? String(query.isbn).replaceAll('-', '').trim() || null
      : null;

    let items = [];
    // 1. ISBN catalog search
    if (isbnClean) {
      try {
        const resp = ctx.http.get(NEODB_SEARCH_URL, {
          headers,
          query: { query: isbnClean, category: 'book' },
        });
        if (resp.ok) {
          const env = resp.json();
          if (env && Array.isArray(env.data)) {
            items = env.data;
          }
        }
      } catch {
        // fall through to keyword search
      }
    }

    // 2. Keyword (+ optional author) search when ISBN search yielded no items
    if (items.length === 0 && keyword.trim()) {
      let kw = keyword.trim();
      const author = query.artistOrAuthor ? String(query.artistOrAuthor).trim() : '';
      if (author && !kw.toLowerCase().includes(author.toLowerCase())) {
        kw = `${kw} ${author}`;
      }
      const resp = ctx.http.get(NEODB_SEARCH_URL, {
        headers,
        query: { query: kw, category: 'book' },
      });
      if (resp.ok) {
        const env = resp.json();
        items = env && Array.isArray(env.data) ? env.data : [];
      }
    }

    const scoreKw = keyword.trim() || isbnClean || '';
    const scored = [];

    for (let idx = 0; idx < items.length; idx++) {
      const item = items[idx] || {};
      const uuid = String(item.uuid ?? '').trim();
      if (!uuid) continue;

      const disp = valFirstStr(item.display_title);
      const title = stripInlineHtml(
        disp && disp.trim() ? disp : String(item.title ?? ''),
      );
      if (!title) continue;

      const year =
        typeof item.pub_year === 'number' &&
        Number.isInteger(item.pub_year) &&
        item.pub_year >= 1000 &&
        item.pub_year <= 2100
          ? item.pub_year
          : null;
      const votes =
        typeof item.rating_count === 'number' && item.rating_count > 0
          ? Math.trunc(item.rating_count)
          : 0;
      const origT = valFirstStr(item.orig_title);
      const itemIsbn = valFirstStr(item.isbn);

      let score = scoreCandidateRelevance(
        scoreKw,
        query.year ?? null,
        title,
        origT,
        year,
        votes,
      );
      if (
        isbnClean &&
        itemIsbn &&
        itemIsbn.replaceAll('-', '').toLowerCase() === isbnClean.toLowerCase()
      ) {
        score += 1500;
      }

      const authorsList = valStrVec(item.author);
      const subParts = [];
      if (authorsList.length) {
        subParts.push(authorsList.join(' / '));
      }
      const pubRaw = valFirstStr(item.pub_house) ?? valFirstStr(item.publisher);
      const pubH = pubRaw ? stripInlineHtml(pubRaw) : '';
      if (pubH) {
        subParts.push(pubH);
      }

      const summaryRaw =
        (typeof item.brief === 'string' ? item.brief : null) ??
        (typeof item.description === 'string' ? item.description : null);
      const summary = summaryRaw != null ? stripInlineHtml(summaryRaw) || null : null;

      scored.push({
        score,
        order: idx,
        candidate: {
          externalId: uuid,
          target,
          title,
          subtitle: subParts.length ? subParts.join(' · ') : null,
          year,
          summary,
          coverUrl:
            typeof item.cover_image_url === 'string'
              ? normalizeCoverUrl(item.cover_image_url)
              : null,
        },
      });
    }

    scored.sort((a, b) => b.score - a.score || a.order - b.order);
    return scored.slice(0, 15).map((entry) => entry.candidate);
  },

  fetchDetail(ctx, req) {
    const creds = req.creds || ctx.settings || {};
    return fetchNeodbDetail(ctx, req.externalId, req.target || 'book', creds);
  },
});

/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const XHSD_SEARCH_URL = 'https://search.xhsd.com/search';
const XHSD_ITEM_PREFIX = 'https://item.xhsd.com/items/';
const XHSD_REFERER = 'https://search.xhsd.com/';

const RE_PRODUCT_LI = /<li[^>]+class="[^"]*\bproduct\b[^"]*"[^>]*>([\s\S]*?)<\/li>/gi;
const RE_ITEM_LINK = /href="(?:https?:)?\/\/item\.xhsd\.com\/items\/(\d+)[^"]*"/i;
const RE_PRODUCT_DESC_A =
  /<p[^>]+class="[^"]*\bproduct-desc\b[^"]*"[^>]*>[\s\S]*?<a[^>]*>([\s\S]*?)<\/a>/i;
const RE_PRODUCT_AUTHOR = /<p[^>]+class="[^"]*\bproduct-author\b[^"]*"[^>]*>([\s\S]*?)<\/p>/i;
const RE_XINHUA_IMG =
  /(?:data-original|src)="((?:https?:)?\/\/img\d\.xinhuashudian\.com\/[^"]+)"/i;
const RE_DATA_ITEM_ATTR =
  /<div[^>]+class="[^"]*\bitem-title\b[^"]*"[^>]+data-item="([^"]+)"/i;
const RE_DATA_DETAIL_ATTR =
  /<div[^>]+class="[^"]*\bspu-tab-item-detail\b[^"]*"[^>]+data-detail="([^"]+)"/i;
const RE_ATTR_LI =
  /<li[^>]+class="[^"]*\battribute-li\b[^"]*"[^>]*>[\s\S]*?<span[^>]+class="[^"]*\battr-label\b[^"]*"[^>]*>([\s\S]*?)<\/span>[\s\S]*?<span[^>]+class="[^"]*\battr-val\b[^"]*"[^>]*>([\s\S]*?)<\/span>/gi;
const RE_H1 = /<h1[^>]*>([\s\S]*?)<\/h1>/i;

const CLC_TOP_GENRES = {
  A: '马克思主义·哲学',
  B: '哲学·宗教',
  C: '社会科学',
  D: '政治·法律',
  E: '军事',
  F: '经济',
  G: '文化·教育·体育',
  H: '语言·文字',
  I: '文学',
  J: '艺术',
  K: '历史·地理',
  N: '自然科学',
  O: '数理科学和化学',
  P: '天文学·地球科学',
  Q: '生物科学',
  R: '医药·卫生',
  S: '农业科学',
  T: '工业技术',
  U: '交通运输',
  V: '航空·航天',
  X: '环境科学',
  Z: '综合性图书',
};

function buildHeaders(creds) {
  const customUa =
    creds && typeof creds.userAgent === 'string' ? creds.userAgent.trim() : '';
  return {
    'User-Agent': customUa || DESKTOP_BROWSER_UA,
    Referer: XHSD_REFERER,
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

function normalizeXinhuaCoverUrl(raw) {
  const decoded = decodeHtmlEntities(raw);
  const qIdx = decoded.indexOf('?');
  const clean = qIdx === -1 ? decoded : decoded.slice(0, qIdx);
  return normalizeCoverUrl(clean);
}

function parseYearAndDate(raw) {
  const trimmed = String(raw ?? '').trim();
  if (!trimmed) return { year: null, publishedDate: null };
  const ymd = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/.exec(trimmed);
  if (ymd) {
    const y = parseInt(ymd[1], 10);
    const m = parseInt(ymd[2], 10);
    const d = parseInt(ymd[3], 10);
    if (y >= 1900 && y <= 2100 && m >= 1 && m <= 12 && d >= 1 && d <= 31) {
      return {
        year: y,
        publishedDate: `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
      };
    }
  }
  const yOnly = /\b((?:19|20)\d{2})\b/.exec(trimmed);
  if (yOnly) {
    const y = parseInt(yOnly[1], 10);
    if (y >= 1900 && y <= 2100) {
      return { year: y, publishedDate: String(y) };
    }
  }
  return { year: null, publishedDate: null };
}

function extractNumericIdFromQuery(raw, urlMarkers) {
  const trimmed = String(raw ?? '').trim();
  if (trimmed.length >= 4 && trimmed.length <= 22 && /^\d+$/.test(trimmed)) {
    return trimmed;
  }
  for (const marker of urlMarkers) {
    const idx = trimmed.indexOf(marker);
    if (idx !== -1) {
      const after = trimmed.slice(idx + marker.length);
      const m = /^(\d+)/.exec(after);
      if (m && m[1].length >= 4) {
        return m[1];
      }
    }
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

/**
 * Maps Chinese Library Classification (中图分类号) code prefixes to readable book genres.
 */
function mapClcCodeToGenres(code) {
  const upper = String(code ?? '').trim().toUpperCase();
  if (!upper) return [];
  const out = [];
  const top = CLC_TOP_GENRES[upper[0]];
  if (top) {
    out.push(top);
  }
  if (upper.startsWith('I247')) {
    out.push('中国当代小说');
  } else if (upper.startsWith('I242')) {
    out.push('中国古典小说');
  } else if (upper.startsWith('TP3') || upper.startsWith('TP18')) {
    out.push('计算机与人工智能');
  } else if (upper.startsWith('K8')) {
    out.push('人物传记');
  } else if (upper.startsWith('B84')) {
    out.push('心理学');
  }
  return out;
}

function parseXinhuaDetailHtml(itemId, html) {
  if (!html) return null;

  let title = null;
  let coverUrl = null;
  let author = null;
  let publisher = null;
  let pubDateRaw = null;
  let isbn = null;
  let clcCode = null;

  const dataItemMatch = RE_DATA_ITEM_ATTR.exec(html);
  if (dataItemMatch) {
    const unescaped = decodeHtmlEntities(dataItemMatch[1]).replaceAll('&quot;', '"');
    try {
      const data = JSON.parse(unescaped);
      if (data && typeof data === 'object') {
        const t = stripInlineHtml(data.name ?? '');
        if (t) title = t;
        coverUrl = normalizeXinhuaCoverUrl(data.mainImage ?? '');

        const groups = [
          ...(Array.isArray(data.otherAttributes) ? data.otherAttributes : []),
          ...(Array.isArray(data.otherAttrs) ? data.otherAttrs : []),
        ];
        for (const grp of groups) {
          const kvs =
            grp && Array.isArray(grp.otherAttributes) ? grp.otherAttributes : [];
          for (const kv of kvs) {
            const k = String(kv?.attrKey ?? '').trim();
            const v = stripInlineHtml(kv?.attrVal ?? '');
            if (!v) continue;
            if (k === '作者' && !author) {
              author = v;
            } else if (k === '出版社' && !publisher) {
              publisher = v;
            } else if ((k === '出版时间' || k === '出版日期') && !pubDateRaw) {
              pubDateRaw = v;
            }
          }
        }
        if (!author && data.extra && typeof data.extra.author === 'string') {
          const a = stripInlineHtml(data.extra.author);
          if (a) author = a;
        }
      }
    } catch {
      // ignore malformed embedded JSON
    }
  }

  for (const m of html.matchAll(RE_ATTR_LI)) {
    const label = stripInlineHtml(m[1]);
    const val = stripInlineHtml(m[2]);
    if (!val) continue;
    if (label.includes('ISBN') && !isbn) {
      isbn = val.replaceAll('-', '');
    } else if (label.includes('出版') && label.includes('社') && !publisher) {
      publisher = val;
    } else if (label.includes('出版') && label.includes('时间') && !pubDateRaw) {
      pubDateRaw = val;
    } else if (label.includes('作者') && !author) {
      author = val;
    } else if (label.includes('中图分类') && !clcCode) {
      clcCode = val;
    }
  }

  if (!title) {
    const h1Match = RE_H1.exec(html);
    if (h1Match) {
      title = stripInlineHtml(h1Match[1]) || null;
    }
  }
  if (!coverUrl) {
    const imgMatch = RE_XINHUA_IMG.exec(html);
    if (imgMatch) {
      coverUrl = normalizeXinhuaCoverUrl(imgMatch[1]);
    }
  }

  if (!title) return null;

  let summary = null;
  const detailMatch = RE_DATA_DETAIL_ATTR.exec(html);
  if (detailMatch) {
    const unescaped = decodeHtmlEntities(detailMatch[1]).replaceAll('&quot;', '"');
    try {
      const tabs = JSON.parse(unescaped);
      if (Array.isArray(tabs)) {
        for (const tab of tabs) {
          if (typeof tab?.title === 'string' && tab.title.includes('内容')) {
            let cleaned = stripHtmlToText(tab.content ?? '');
            while (cleaned.startsWith('【内容简介】：')) {
              cleaned = cleaned.slice('【内容简介】：'.length);
            }
            while (cleaned.startsWith('【内容简介】:')) {
              cleaned = cleaned.slice('【内容简介】:'.length);
            }
            cleaned = cleaned.trim();
            if (cleaned) {
              summary = cleaned;
              break;
            }
          }
        }
      }
    } catch {
      // ignore malformed embedded JSON
    }
  }

  const creators = author
    ? author
        .split(/[/、，,]/)
        .map((s) => s.trim())
        .filter(Boolean)
    : [];

  const { year, publishedDate } = pubDateRaw
    ? parseYearAndDate(pubDateRaw)
    : { year: null, publishedDate: null };

  const genres = clcCode ? mapClcCodeToGenres(clcCode) : [];

  return {
    externalId: itemId,
    target: 'book',
    title,
    creators,
    publisherOrStudio: publisher,
    year,
    publishedDate,
    language: 'zh-CN',
    isbn,
    summary,
    genres,
    tags: [...genres],
    coverUrl,
  };
}

function fetchXinhuaDetail(ctx, externalId, creds) {
  const id = String(externalId ?? '').trim();
  if (!id || !/^\d+$/.test(id)) {
    throw new Error(`invalid 新华书店 ID '${id}'`);
  }
  const url = `${XHSD_ITEM_PREFIX}${id}`;
  const resp = ctx.http.get(url, { headers: buildHeaders(creds) });
  if (!resp.ok) {
    throw new Error(`新华书店 item '${id}' HTTP ${resp.status}`);
  }
  const parsed = parseXinhuaDetailHtml(id, resp.text || '');
  if (!parsed) {
    throw new Error(`新华书店 item '${id}' parse empty`);
  }
  return parsed;
}

export default defineScraper({
  id: 'xinhua',
  name: '新华书店',
  description:
    '新华书店网上商城正版图书库（擅长中文出版物 ISBN 精准核验、中图分类号映射与官方无水印封面）',
  website: 'https://www.xhsd.com',
  version: '1.0.0',
  supportedTargets: ['book'],
  requiresApiKey: false,

  search(ctx, query) {
    const keyword = String(query.keyword ?? '');
    const creds = query.creds || ctx.settings || {};
    const headers = buildHeaders(creds);

    // 0. Direct item URL lookup
    if (keyword.includes('xhsd.com')) {
      const itemId = extractNumericIdFromQuery(keyword, [
        'item.xhsd.com/items/',
        'items/',
      ]);
      if (itemId) {
        try {
          const detail = fetchXinhuaDetail(ctx, itemId, creds);
          if (detail && detail.title) {
            return [
              {
                externalId: detail.externalId || itemId,
                target: 'book',
                title: detail.title,
                subtitle: detail.publisherOrStudio,
                year: detail.year,
                summary: detail.summary,
                coverUrl: detail.coverUrl,
              },
            ];
          }
        } catch {
          // fall through to search
        }
      }
    }

    const isbnRaw = query.isbn ? String(query.isbn).replaceAll('-', '').trim() : '';
    const isbnClean =
      isbnRaw.length >= 10 && /^[0-9A-Za-z]+$/.test(isbnRaw) ? isbnRaw : null;

    let searchKw = '';
    if (isbnClean) {
      searchKw = isbnClean;
    } else if (keyword.trim()) {
      searchKw = keyword.trim();
      const author = query.artistOrAuthor ? String(query.artistOrAuthor).trim() : '';
      if (author && !searchKw.toLowerCase().includes(author.toLowerCase())) {
        searchKw = `${searchKw} ${author}`;
      }
    } else {
      return [];
    }

    const resp = ctx.http.get(XHSD_SEARCH_URL, {
      headers,
      query: { keyword: searchKw },
    });
    if (!resp.ok) {
      return [];
    }
    const html = resp.text || '';
    const scoreKw = keyword.trim() || searchKw;

    const scored = [];
    const seen = new Set();
    let idx = 0;

    for (const m of html.matchAll(RE_PRODUCT_LI)) {
      const curIdx = idx++;
      const block = m[1];
      const linkMatch = RE_ITEM_LINK.exec(block);
      if (!linkMatch) continue;
      const itemId = linkMatch[1];
      if (seen.has(itemId)) continue;
      seen.add(itemId);

      const descMatch = RE_PRODUCT_DESC_A.exec(block);
      const title = descMatch ? stripInlineHtml(descMatch[1]) : '';
      if (!title) continue;

      const authorMatch = RE_PRODUCT_AUTHOR.exec(block);
      const sub = authorMatch ? stripInlineHtml(authorMatch[1]) || null : null;

      const imgMatch = RE_XINHUA_IMG.exec(block);
      const coverUrl = imgMatch ? normalizeXinhuaCoverUrl(imgMatch[1]) : null;

      let score = scoreCandidateRelevance(
        scoreKw,
        query.year ?? null,
        title,
        null,
        null,
        0,
      );
      if (isbnClean && curIdx === 0) {
        score += 800;
      }

      scored.push({
        score,
        order: curIdx,
        candidate: {
          externalId: itemId,
          target: 'book',
          title,
          subtitle: sub,
          year: null,
          summary: null,
          coverUrl,
        },
      });
    }

    scored.sort((a, b) => b.score - a.score || a.order - b.order);
    return scored.slice(0, 12).map((entry) => entry.candidate);
  },

  fetchDetail(ctx, req) {
    const creds = req.creds || ctx.settings || {};
    return fetchXinhuaDetail(ctx, req.externalId, creds);
  },
});

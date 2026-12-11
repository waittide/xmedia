/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const DOUBAN_SUGGEST_URL = 'https://book.douban.com/j/subject_suggest';
const DOUBAN_WEB_SEARCH_URL = 'https://www.douban.com/search';
const DOUBAN_SUBJECT_PREFIX = 'https://book.douban.com/subject/';
const DOUBAN_ISBN_PREFIX = 'https://book.douban.com/isbn/';
const DOUBAN_REFERER = 'https://book.douban.com/';

const RE_LD_JSON = /<script[^>]+type="application\/ld\+json"[^>]*>([\s\S]*?)<\/script>/i;
const RE_INFO_BLOCK = /<div[^>]+id="info"[^>]*>([\s\S]*?)<\/div>/i;
const RE_RATING_AVG = /<strong[^>]+property="v:average"[^>]*>([\s\S]*?)<\/strong>/i;
const RE_NBG_COVER = /<a[^>]+class="[^"]*\bnbg\b[^"]*"[^>]+href="([^"]+)"/i;
const RE_MAINPIC_IMG = /<div[^>]+id="mainpic"[^>]*>[\s\S]*?<img[^>]+src="([^"]+)"/i;
const RE_SINGLE_INTRO = /<div[^>]+class="[^"]*\bintro\b[^"]*"[^>]*>([\s\S]*?)<\/div>/gi;
const RE_TAG_CRITERIA = /criteria\s*=\s*'([^']+)'/;
const RE_V_ITEM = /<span[^>]+property="v:itemreviewed"[^>]*>([\s\S]*?)<\/span>/i;
const RE_SEARCH_CARD = /<div[^>]+class="result"[^>]*>([\s\S]*?)<\/div>\s*<\/div>/gi;
const RE_SUBJECT_ID_IN_TEXT = /subject[/%2F]+(\d{5,12})/;
const RE_CARD_TITLE = /<h3[^>]*>[\s\S]*?<a[^>]*>([\s\S]*?)<\/a>/i;
const RE_CARD_SUB = /<span[^>]+class="subject-cast"[^>]*>([\s\S]*?)<\/span>/i;
const RE_CARD_IMG = /<img[^>]+src="([^"]*doubanio\.com[^"]+)"/i;

function buildHeaders(creds) {
  const customUa =
    creds && typeof creds.userAgent === 'string' ? creds.userAgent.trim() : '';
  return {
    'User-Agent': customUa || DESKTOP_BROWSER_UA,
    Referer: DOUBAN_REFERER,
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

function upgradeDoubanCover(raw) {
  const u = normalizeCoverUrl(raw);
  if (!u || u.includes('update_image') || u.includes('book-default')) {
    return null;
  }
  return u
    .replaceAll('/view/subject/s/public/', '/view/subject/l/public/')
    .replaceAll('/view/subject/m/public/', '/view/subject/l/public/')
    .replaceAll('/spic/', '/lpic/')
    .replaceAll('/mpic/', '/lpic/');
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

function parseDbYearAndDate(raw) {
  const base = parseYearAndDate(raw);
  if (base.year != null && base.publishedDate && base.publishedDate.length >= 8) {
    return base;
  }
  const ym = /\b((?:19|20)\d{2})[-/.年](\d{1,2})\b/.exec(String(raw ?? ''));
  if (ym) {
    const yr = parseInt(ym[1], 10);
    const mo = parseInt(ym[2], 10);
    if (yr >= 1900 && yr <= 2100 && mo >= 1 && mo <= 12) {
      return {
        year: yr,
        publishedDate: `${String(yr).padStart(4, '0')}-${String(mo).padStart(2, '0')}-01`,
      };
    }
  }
  return base;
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

function splitOnce(str, sep) {
  const idx = str.indexOf(sep);
  if (idx === -1) return null;
  return [str.slice(0, idx), str.slice(idx + sep.length)];
}

function sliceSafely(text, maxUnits) {
  if (text.length <= maxUnits) return text;
  let limit = maxUnits;
  if (limit > 0) {
    const prev = text.charCodeAt(limit - 1);
    if (prev >= 0xd800 && prev <= 0xdbff) {
      limit -= 1;
    }
  }
  return text.slice(0, limit);
}

function parseDoubanSubjectHtml(subjectId, html, target) {
  if (!html || html.includes('sec.douban.com') || html.includes('页面不存在')) {
    return null;
  }

  let ldBook = null;
  const ldMatch = RE_LD_JSON.exec(html);
  if (ldMatch) {
    const cleaned = ldMatch[1].replace(/[\x00-\x08\x0b\x0c\x0e-\x1f]/g, '');
    try {
      const parsed = JSON.parse(cleaned);
      if (parsed && typeof parsed === 'object') {
        ldBook = parsed;
      }
    } catch {
      ldBook = null;
    }
  }

  let title =
    ldBook && typeof ldBook.name === 'string'
      ? stripInlineHtml(ldBook.name) || null
      : null;

  const creators = [];
  if (ldBook && Array.isArray(ldBook.author)) {
    for (const a of ldBook.author) {
      if (a && typeof a.name === 'string') {
        const name = stripInlineHtml(a.name);
        if (name) creators.push(name);
      }
    }
  }

  let isbn =
    ldBook && typeof ldBook.isbn === 'string' ? ldBook.isbn.trim() || null : null;

  let subtitle = null;
  let originalTitle = null;
  let publisher = null;
  let pubDateRaw = null;
  let series = null;

  if (!title) {
    const vItem = RE_V_ITEM.exec(html);
    if (vItem) {
      title = stripInlineHtml(vItem[1]) || null;
    }
  }

  const infoMatch = RE_INFO_BLOCK.exec(html);
  if (infoMatch) {
    const infoText = stripHtmlToText(infoMatch[1]);
    for (const rawLine of infoText.split('\n')) {
      const pair = splitOnce(rawLine, ':') || splitOnce(rawLine, '：');
      if (!pair) continue;
      const k = pair[0].trim();
      const v = pair[1].trim();
      if (!v) continue;

      if (k === '作者') {
        if (creators.length === 0) {
          for (const part of v.split(/[/、]/)) {
            const a = part.trim();
            if (a && !creators.includes(a)) {
              creators.push(a);
            }
          }
        }
      } else if (k === '译者') {
        for (const part of v.split(/[/、]/)) {
          const t = part.trim();
          if (t) {
            const labeled = `${t} (译)`;
            if (!creators.includes(labeled) && !creators.includes(t)) {
              creators.push(labeled);
            }
          }
        }
      } else if (k === '出版社') {
        publisher = v;
      } else if (k === '出品方') {
        if (!publisher) publisher = v;
      } else if (k === '副标题') {
        subtitle = v;
      } else if (k === '原作名') {
        originalTitle = v;
      } else if (k === '出版年' || k === '出版时间') {
        pubDateRaw = v;
      } else if (k === '丛书') {
        series = v;
      } else if (k === 'ISBN') {
        if (!isbn) isbn = v.replaceAll('-', '');
      }
    }
  }

  if (!title) return null;

  let fullTitle = title;
  if (subtitle && !fullTitle.includes(subtitle)) {
    fullTitle = `${fullTitle}：${subtitle}`;
  }

  const { year, publishedDate } = pubDateRaw
    ? parseDbYearAndDate(pubDateRaw)
    : { year: null, publishedDate: null };

  let rating = null;
  const ratingMatch = RE_RATING_AVG.exec(html);
  if (ratingMatch) {
    const r = parseFloat(stripInlineHtml(ratingMatch[1]));
    if (Number.isFinite(r) && r > 0) {
      rating = r;
    }
  }

  let coverUrl = null;
  const nbgMatch = RE_NBG_COVER.exec(html);
  if (nbgMatch) {
    coverUrl = upgradeDoubanCover(nbgMatch[1]);
  }
  if (!coverUrl) {
    const mainPicMatch = RE_MAINPIC_IMG.exec(html);
    if (mainPicMatch) {
      coverUrl = upgradeDoubanCover(mainPicMatch[1]);
    }
  }

  // Prefer the last `.intro` inside `#link-report` (which holds the unfolded `.all.hidden` text)
  let reportSlice = html;
  const reportIdx = html.indexOf('id="link-report"');
  if (reportIdx !== -1) {
    const tail = html.slice(reportIdx);
    const authorIntroIdx = tail.indexOf('id="author-intro"');
    reportSlice =
      authorIntroIdx !== -1 ? tail.slice(0, authorIntroIdx) : sliceSafely(tail, 25000);
  }

  let summary = null;
  for (const m of reportSlice.matchAll(RE_SINGLE_INTRO)) {
    const txt = stripHtmlToText(m[1]);
    if (txt && !txt.includes('(展开全部)')) {
      summary = txt;
    }
  }

  const tags = [];
  const tagMatch = RE_TAG_CRITERIA.exec(html);
  if (tagMatch) {
    for (const part of tagMatch[1].split('|')) {
      if (part.startsWith('7:')) {
        const t = stripInlineHtml(part.slice(2));
        if (t && !tags.includes(t)) {
          tags.push(t);
        }
      }
    }
  }
  const genres = tags.slice(0, 3);
  const seriesOrAlbum = series || (target === 'comic' ? fullTitle : null);

  return {
    externalId: subjectId,
    target,
    title: fullTitle,
    originalTitle,
    seriesOrAlbum,
    creators,
    publisherOrStudio: publisher,
    year,
    publishedDate,
    language: 'zh-CN',
    isbn,
    rating,
    summary,
    genres,
    tags,
    coverUrl,
  };
}

function fetchDoubanDetail(ctx, externalId, target, creds) {
  const id = String(externalId ?? '').trim();
  if (!id || !/^\d+$/.test(id)) {
    throw new Error(`invalid 豆瓣读书 ID '${id}'`);
  }
  const url = `${DOUBAN_SUBJECT_PREFIX}${id}/`;
  const resp = ctx.http.get(url, { headers: buildHeaders(creds) });
  if (!resp.ok) {
    throw new Error(`豆瓣读书 subject '${id}' HTTP ${resp.status}`);
  }
  const parsed = parseDoubanSubjectHtml(id, resp.text || '', target);
  if (!parsed) {
    throw new Error(`豆瓣读书 subject '${id}' blocked or missing`);
  }
  return parsed;
}

export default defineScraper({
  id: 'douban',
  name: '豆瓣读书',
  description:
    '豆瓣读书中文出版物与漫画单行本权威资料库（支持 ISBN/书名检索、丛书、译者、评分、简介与代理高清封面）',
  website: 'https://book.douban.com',
  version: '1.0.0',
  supportedTargets: ['book', 'comic'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'book';
    const keyword = String(query.keyword ?? '');
    const creds = query.creds || ctx.settings || {};
    const headers = buildHeaders(creds);

    // 0. Direct subject URL lookup
    if (keyword.includes('douban.com')) {
      const directId = extractNumericIdFromQuery(keyword, [
        'book.douban.com/subject/',
        'subject/',
      ]);
      if (directId) {
        try {
          const detail = fetchDoubanDetail(ctx, directId, target, creds);
          if (detail && detail.title) {
            return [
              {
                externalId: detail.externalId || directId,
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
          // fall through to normal search
        }
      }
    }

    const isbnRaw = query.isbn ? String(query.isbn).replaceAll('-', '').trim() : '';
    const isbnClean =
      isbnRaw.length >= 10 && /^[0-9A-Za-z]+$/.test(isbnRaw) ? isbnRaw : null;

    // 1. Direct ISBN lookup via `/isbn/{isbn}/` -> `/subject/{id}/`
    if (isbnClean) {
      try {
        const resp = ctx.http.get(`${DOUBAN_ISBN_PREFIX}${isbnClean}/`, { headers });
        if (resp.ok) {
          const subId = extractNumericIdFromQuery(resp.url || '', ['subject/']);
          if (subId) {
            const detail = parseDoubanSubjectHtml(subId, resp.text || '', target);
            if (detail && detail.title) {
              const sub = [];
              if (detail.creators.length) {
                sub.push(detail.creators.join(' / '));
              }
              if (detail.publisherOrStudio) {
                sub.push(detail.publisherOrStudio);
              }
              return [
                {
                  externalId: subId,
                  target,
                  title: detail.title,
                  subtitle: sub.length ? sub.join(' · ') : null,
                  year: detail.year,
                  summary: detail.summary,
                  coverUrl: detail.coverUrl,
                },
              ];
            }
          }
        }
      } catch {
        // fall through to suggest / web search
      }
    }

    let searchKw = keyword.trim() || isbnClean || '';
    if (!searchKw) {
      return [];
    }
    const author = query.artistOrAuthor ? String(query.artistOrAuthor).trim() : '';
    if (author && !searchKw.toLowerCase().includes(author.toLowerCase())) {
      searchKw = `${searchKw} ${author}`;
    }

    const candidates = [];
    const seenIds = new Set();

    // 2. Fast JSON `subject_suggest`
    try {
      const resp = ctx.http.get(DOUBAN_SUGGEST_URL, {
        headers,
        query: { q: searchKw },
      });
      if (resp.ok) {
        const items = resp.json();
        if (Array.isArray(items)) {
          for (let idx = 0; idx < items.length; idx++) {
            const it = items[idx] || {};
            const id = String(it.id ?? '').trim();
            const itemType = String(it.type ?? '');
            if (!id || (itemType && itemType !== 'b')) {
              continue;
            }
            const title = stripInlineHtml(it.title ?? '');
            if (!title || seenIds.has(id)) {
              continue;
            }
            seenIds.add(id);
            const { year } = parseYearAndDate(it.year ?? '');
            const authorName = stripInlineHtml(it.author_name ?? '');
            const score = scoreCandidateRelevance(
              keyword.trim(),
              query.year ?? null,
              title,
              null,
              year,
              0,
            );
            candidates.push({
              score,
              order: idx,
              candidate: {
                externalId: id,
                target,
                title,
                subtitle: authorName || null,
                year,
                summary: null,
                coverUrl: upgradeDoubanCover(it.pic ?? ''),
              },
            });
          }
        }
      }
    } catch {
      // fall through to web search
    }

    // 3. Supplement via web search (`cat=1001`) if suggest had few results
    if (candidates.length < 3) {
      try {
        const resp = ctx.http.get(DOUBAN_WEB_SEARCH_URL, {
          headers,
          query: { cat: '1001', q: searchKw },
        });
        if (resp.ok) {
          const html = resp.text || '';
          if (!html.includes('sec.douban.com')) {
            let idx = 0;
            for (const m of html.matchAll(RE_SEARCH_CARD)) {
              const curIdx = idx++;
              const block = m[1];
              const idMatch = RE_SUBJECT_ID_IN_TEXT.exec(block);
              if (!idMatch) continue;
              const sid = idMatch[1];
              if (seenIds.has(sid)) continue;
              seenIds.add(sid);

              const tMatch = RE_CARD_TITLE.exec(block);
              if (!tMatch) continue;
              const title = stripInlineHtml(tMatch[1]);
              if (!title) continue;

              const subMatch = RE_CARD_SUB.exec(block);
              const sub = subMatch ? stripInlineHtml(subMatch[1]) || null : null;
              const year = sub ? parseYearAndDate(sub).year : null;
              const imgMatch = RE_CARD_IMG.exec(block);
              const coverUrl = imgMatch ? upgradeDoubanCover(imgMatch[1]) : null;
              const score = scoreCandidateRelevance(
                keyword.trim(),
                query.year ?? null,
                title,
                null,
                year,
                0,
              );
              candidates.push({
                score,
                order: 100 + curIdx,
                candidate: {
                  externalId: sid,
                  target,
                  title,
                  subtitle: sub,
                  year,
                  summary: null,
                  coverUrl,
                },
              });
            }
          }
        }
      } catch {
        // return what we have
      }
    }

    candidates.sort((a, b) => b.score - a.score || a.order - b.order);
    return candidates.slice(0, 15).map((entry) => entry.candidate);
  },

  fetchDetail(ctx, req) {
    const creds = req.creds || ctx.settings || {};
    return fetchDoubanDetail(ctx, req.externalId, req.target || 'book', creds);
  },
});

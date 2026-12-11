/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const HANIME1_WEB_BASE = 'https://hanime1.me';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const RE_WATCH_ID_URL = /hanime1\.me\/watch\?[^#\s]*\bv=(\d{1,10})/i;
const RE_ANCHOR_WATCH =
  /<a[^>]+href="(?:https?:\/\/hanime1\.me)?\/watch\?v=(\d{1,10})[^"]*"[^>]*>([\s\S]*?)<\/a>/gi;
const RE_CARD_TITLE_DIV = /<div[^>]+class="[^"]*card-mobile-title[^"]*"[^>]*>([\s\S]*?)<\/div>/i;
const RE_ATTR_TITLE = /\btitle="([^"]{2,300})"/i;
const RE_IMG_SRC = /<img[^>]+(?:data-src|src)="(https?:\/\/[^"]+)"[^>]*>/gi;
const RE_IMG_ALT = /<img[^>]+alt="([^"]{2,300})"/i;
const RE_META_PROP = /<meta[^>]+(?:property|name)="([^"]+)"[^>]+content="([^"]*)"[^>]*>/gi;
const RE_META_PROP_REV = /<meta[^>]+content="([^"]*)"[^>]+(?:property|name)="([^"]+)"[^>]*>/gi;
const RE_SHARE_TITLE_H3 = /<h3[^>]+id="shareBtn-title"[^>]*>([\s\S]*?)<\/h3>/i;
const RE_H1_TITLE = /<h1[^>]*>([\s\S]*?)<\/h1>/i;
const RE_HTML_TITLE = /<title[^>]*>([\s\S]*?)<\/title>/i;
const RE_ARTIST_LINK = /<a[^>]+id="video-artist-name"[^>]*>([\s\S]*?)<\/a>/i;
const RE_BRAND_LINK = /<a[^>]+href="[^"]*[?&]brand=[^"]*"[^>]*>([\s\S]*?)<\/a>/i;
const RE_GENRE_LINK = /<a[^>]+href="[^"]*[?&]genre=[^"]*"[^>]*>([\s\S]*?)<\/a>/gi;
const RE_TAG_LINK = /<a[^>]+href="[^"]*[?&]tags(?:\[\]|%5B%5D)=[^"]*"[^>]*>([\s\S]*?)<\/a>/gi;
const RE_CAPTION_DIV = /<div[^>]+class="[^"]*video-caption-text[^"]*"[^>]*>([\s\S]*?)<\/div>/i;
const RE_VIDEO_POSTER = /<video[^>]+poster="([^"]+)"/i;
const RE_ISO_DATE = /\b((?:19|20)\d{2}[-/]\d{1,2}[-/]\d{1,2})\b/;
const RE_EPISODE_NUM = /(?:第\s*0*(\d{1,3})\s*[集話话]|(?:\bEP?|\s#|\[)\s*0*(\d{1,3})(?:\]|\b))/i;

function buildHeaders(creds) {
  const ua =
    creds && typeof creds.userAgent === 'string' && creds.userAgent.trim()
      ? creds.userAgent.trim()
      : DESKTOP_BROWSER_UA;
  return {
    'User-Agent': ua,
    Referer: `${HANIME1_WEB_BASE}/`,
    Accept: 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8',
  };
}

function decodeHtmlEntities(raw) {
  const named = String(raw || '')
    .replace(/&nbsp;/g, ' ')
    .replace(/&#160;/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&#39;/g, "'")
    .replace(/&ldquo;/g, '“')
    .replace(/&rdquo;/g, '”')
    .replace(/&lsquo;/g, '‘')
    .replace(/&rsquo;/g, '’')
    .replace(/&hellip;/g, '…')
    .replace(/&mdash;/g, '—')
    .replace(/&middot;/g, '·')
    .replace(/&amp;/g, '&');

  return named.replace(/&#(x[0-9a-fA-F]+|\d+);/g, (_m, token) => {
    const code =
      token[0] === 'x' || token[0] === 'X'
        ? parseInt(token.slice(1), 16)
        : parseInt(token, 10);
    if (!Number.isInteger(code) || code < 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
      return '';
    }
    try {
      return String.fromCodePoint(code);
    } catch (_e) {
      return '';
    }
  });
}

function stripHtmlToText(raw) {
  if (!raw || !String(raw).trim()) return '';
  const unescapedOnce = decodeHtmlEntities(raw)
    .replace(/\\r\\n/g, '\n')
    .replace(/\\n/g, '\n')
    .replace(/\r\n/g, '\n')
    .replace(/\r/g, '\n');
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
  if (!raw) return '';
  const unescaped = decodeHtmlEntities(raw);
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
  if (!raw) return null;
  const trimmed = String(raw).trim().replace(/\\\//g, '/');
  if (
    !trimmed ||
    trimmed.includes('nocover') ||
    trimmed.includes('default_cover') ||
    trimmed.includes('defaultNew')
  ) {
    return null;
  }
  if (trimmed.startsWith('//')) {
    return 'https://' + trimmed.slice(2);
  }
  if (trimmed.startsWith('http://')) {
    return 'https://' + trimmed.slice(7);
  }
  if (trimmed.startsWith('https://')) {
    return trimmed;
  }
  return null;
}

function parseYearAndDate(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return [null, null];

  const ymd = trimmed.match(/\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/);
  if (ymd) {
    const y = Number(ymd[1]);
    const m = Number(ymd[2]);
    const d = Number(ymd[3]);
    if (y >= 1900 && y <= 2100 && m >= 1 && m <= 12 && d >= 1 && d <= 31) {
      return [y, `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`];
    }
  }

  const yr = trimmed.match(/\b((?:19|20)\d{2})\b/);
  if (yr) {
    const y = Number(yr[1]);
    if (y >= 1900 && y <= 2100) {
      return [y, String(y)];
    }
  }

  return [null, null];
}

function normalizeTitleForMatch(raw) {
  return String(raw || '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '');
}

function scoreCandidateRelevance(keyword, yearHint, primaryTitle, altTitle, candYear, popularityVotes) {
  const kwTrim = String(keyword || '').trim().toLowerCase();
  const kwNorm = normalizeTitleForMatch(keyword);
  if (!kwNorm) return 0;

  const priTrim = String(primaryTitle || '').trim().toLowerCase();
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

  const votes = Math.min(Math.max(0, Number(popularityVotes) || 0), 15000);
  score += Math.trunc(votes / 50);
  return score;
}

function extractHanime1VideoId(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return null;
  if (/^\d{2,10}$/.test(trimmed)) {
    return trimmed;
  }
  const m = trimmed.match(RE_WATCH_ID_URL);
  return m ? m[1] : null;
}

function cleanHanime1Title(raw) {
  let t = stripInlineHtml(raw);
  const suffixes = [
    ' - H動漫/裏番/線上看 - Hanime1.me',
    ' - H动漫/里番/在线看 - Hanime1.me',
    ' - Hanime1.me',
    ' | Hanime1.me',
  ];
  for (const suffix of suffixes) {
    if (t.endsWith(suffix)) {
      t = t.slice(0, t.length - suffix.length).trim();
    }
  }
  return t;
}

function isValidThumbnail(url) {
  const lower = String(url || '').toLowerCase();
  return (
    !lower.includes('avatar') &&
    !lower.includes('favicon') &&
    !lower.includes('logo') &&
    !lower.includes('banner') &&
    !lower.endsWith('.svg')
  );
}

function extractMetaTag(html, key) {
  const keyLower = key.toLowerCase();
  RE_META_PROP.lastIndex = 0;
  let m;
  while ((m = RE_META_PROP.exec(html)) !== null) {
    if (m[1].toLowerCase() === keyLower) {
      const val = stripInlineHtml(m[2]);
      if (val) return val;
    }
  }
  RE_META_PROP_REV.lastIndex = 0;
  while ((m = RE_META_PROP_REV.exec(html)) !== null) {
    if (m[2].toLowerCase() === keyLower) {
      const val = stripInlineHtml(m[1]);
      if (val) return val;
    }
  }
  return null;
}

function parseHanime1SearchHtml(html, target) {
  const seenIds = new Set();
  const out = [];
  RE_ANCHOR_WATCH.lastIndex = 0;
  let cap;
  while ((cap = RE_ANCHOR_WATCH.exec(html)) !== null) {
    const vid = cap[1].trim();
    if (!vid || seenIds.has(vid)) continue;
    seenIds.add(vid);

    const whole = cap[0] || '';
    const inner = cap[2] || '';

    let title = null;
    const cardMatch = inner.match(RE_CARD_TITLE_DIV);
    if (cardMatch) {
      const t = cleanHanime1Title(cardMatch[1]);
      if (t) title = t;
    }
    if (!title) {
      const attrMatch = whole.match(RE_ATTR_TITLE);
      if (attrMatch) {
        const t = cleanHanime1Title(attrMatch[1]);
        if (t) title = t;
      }
    }
    if (!title) {
      const altMatch = inner.match(RE_IMG_ALT);
      if (altMatch) {
        const t = cleanHanime1Title(altMatch[1]);
        if (t) title = t;
      }
    }
    if (!title) {
      const plain = cleanHanime1Title(inner);
      if (plain) title = plain;
    }
    if (!title) continue;

    let coverUrl = null;
    RE_IMG_SRC.lastIndex = 0;
    let imgMatch;
    while ((imgMatch = RE_IMG_SRC.exec(inner)) !== null) {
      const norm = normalizeCoverUrl(imgMatch[1]);
      if (norm && isValidThumbnail(norm)) {
        coverUrl = norm;
        break;
      }
    }

    out.push({
      externalId: vid,
      target,
      title,
      subtitle: null,
      year: null,
      summary: null,
      coverUrl,
    });
  }
  return out;
}

function parseHanime1WatchHtml(videoId, html, target) {
  let title = null;
  const h3Match = html.match(RE_SHARE_TITLE_H3);
  if (h3Match) {
    const t = cleanHanime1Title(h3Match[1]);
    if (t) title = t;
  }
  if (!title) {
    const ogTitle = extractMetaTag(html, 'og:title');
    if (ogTitle) {
      const t = cleanHanime1Title(ogTitle);
      if (t) title = t;
    }
  }
  if (!title) {
    const h1Match = html.match(RE_H1_TITLE);
    if (h1Match) {
      const t = cleanHanime1Title(h1Match[1]);
      if (t) title = t;
    }
  }
  if (!title) {
    const htmlTitleMatch = html.match(RE_HTML_TITLE);
    if (htmlTitleMatch) {
      const t = cleanHanime1Title(htmlTitleMatch[1]);
      if (t) title = t;
    }
  }
  if (!title) return null;

  let coverUrl = null;
  const ogImage = extractMetaTag(html, 'og:image');
  if (ogImage) {
    coverUrl = normalizeCoverUrl(ogImage);
  }
  if (!coverUrl) {
    const posterMatch = html.match(RE_VIDEO_POSTER);
    if (posterMatch) {
      coverUrl = normalizeCoverUrl(posterMatch[1]);
    }
  }

  let studio = null;
  const artistMatch = html.match(RE_ARTIST_LINK);
  if (artistMatch) {
    const s = stripInlineHtml(artistMatch[1]);
    if (s) studio = s;
  }
  if (!studio) {
    const brandMatch = html.match(RE_BRAND_LINK);
    if (brandMatch) {
      const s = stripInlineHtml(brandMatch[1]);
      if (s) studio = s;
    }
  }

  const captionMatch = html.match(RE_CAPTION_DIV);
  const captionSummary = captionMatch ? stripHtmlToText(captionMatch[1]) || null : null;
  const ogDesc = extractMetaTag(html, 'og:description') || extractMetaTag(html, 'description');

  let summary = null;
  if (captionSummary && ogDesc) {
    summary = captionSummary.length >= ogDesc.length ? captionSummary : ogDesc;
  } else {
    summary = captionSummary || ogDesc || null;
  }

  const isoMatch = html.match(RE_ISO_DATE);
  const rawDate =
    extractMetaTag(html, 'video:release_date') ||
    extractMetaTag(html, 'article:published_time') ||
    (isoMatch ? isoMatch[1] : null);
  const [year, publishedDate] = rawDate ? parseYearAndDate(rawDate) : [null, null];

  const genres = [];
  const seenGenres = new Set();
  RE_GENRE_LINK.lastIndex = 0;
  let gCap;
  while ((gCap = RE_GENRE_LINK.exec(html)) !== null) {
    const g = stripInlineHtml(gCap[1]);
    if (g && !seenGenres.has(g.toLowerCase())) {
      seenGenres.add(g.toLowerCase());
      genres.push(g);
    }
  }

  const tags = [];
  const seenTags = new Set();
  RE_TAG_LINK.lastIndex = 0;
  let tCap;
  while ((tCap = RE_TAG_LINK.exec(html)) !== null) {
    const rawT = stripInlineHtml(tCap[1]);
    const cleaned = rawT.replace(/^#+/, '').trim();
    if (cleaned && !seenTags.has(cleaned.toLowerCase())) {
      seenTags.add(cleaned.toLowerCase());
      tags.push(cleaned);
    }
  }

  let episodeNumber = null;
  if (target === 'tv_show') {
    const epMatch = title.match(RE_EPISODE_NUM);
    if (epMatch) {
      const numStr = epMatch[1] || epMatch[2];
      if (numStr) {
        const parsed = parseInt(numStr, 10);
        if (Number.isInteger(parsed) && parsed >= 0) {
          episodeNumber = parsed;
        }
      }
    }
  }

  return {
    externalId: String(videoId),
    target,
    title,
    publisherOrStudio: studio,
    year,
    publishedDate,
    trackOrEpisodeNumber: episodeNumber,
    summary,
    genres,
    tags,
    coverUrl,
    externalIds: { hanime1: String(videoId) },
  };
}

function checkHanime1Response(status, ok, body) {
  const lower = String(body || '').toLowerCase();
  const looksCf =
    status === 403 ||
    status === 503 ||
    lower.includes('just a moment') ||
    lower.includes('cf-browser-verification') ||
    lower.includes('challenge-platform');
  if (!ok) {
    if (looksCf) {
      throw new Error(
        `Hanime1 触发了 Cloudflare 访问限制 (HTTP ${status})，请检查设置中的 HTTP 代理出口后重试`,
      );
    }
    throw new Error(`Hanime1 返回 HTTP ${status}`);
  }
  if (lower.includes('just a moment') && lower.includes('cloudflare')) {
    throw new Error('Hanime1 返回了 Cloudflare 人机校验页，请更换可用代理出口后重试');
  }
}

function fetchWatchPage(ctx, videoId, target, creds) {
  const resp = ctx.http.get(`${HANIME1_WEB_BASE}/watch?v=${videoId}`, {
    headers: buildHeaders(creds),
  });
  const html = resp.text || '';
  checkHanime1Response(resp.status, resp.ok, html);

  const meta = parseHanime1WatchHtml(videoId, html, target);
  if (!meta) {
    throw new Error(`未能从 Hanime1 页面解析视频 #${videoId} 元数据`);
  }
  return meta;
}

export default defineScraper({
  id: 'hanime1',
  name: 'Hanime1',
  description: '成人向动漫/里番元数据、社团与封面（支持关键词或视频 ID，需开启 R18 刮削源）',
  website: HANIME1_WEB_BASE,
  version: '1.0.0',
  supportedTargets: ['movie', 'tv_show'],
  requiresApiKey: false,
  adult: true,

  isConfigured(ctx, creds) {
    return Boolean(creds && creds.enableAdultScrapers);
  },

  search(ctx, query) {
    if (!query.creds || !query.creds.enableAdultScrapers) {
      return [];
    }
    const target = query.target || 'movie';
    if (target !== 'movie' && target !== 'tv_show') {
      return [];
    }
    const kw = String(query.keyword || '').trim();
    if (!kw) return [];

    const directVid = extractHanime1VideoId(kw);
    if (directVid) {
      try {
        const meta = fetchWatchPage(ctx, directVid, target, query.creds);
        return [
          {
            externalId: directVid,
            target,
            title: meta.title || kw,
            subtitle: meta.publisherOrStudio || null,
            year: meta.year,
            summary: meta.summary,
            coverUrl: meta.coverUrl,
          },
        ];
      } catch (_e) {
        // fall through to search page
      }
    }

    const resp = ctx.http.get(`${HANIME1_WEB_BASE}/search`, {
      query: { query: kw },
      headers: buildHeaders(query.creds),
    });
    const html = resp.text || '';
    checkHanime1Response(resp.status, resp.ok, html);

    const parsed = parseHanime1SearchHtml(html, target).slice(0, 20);
    const scored = parsed.map((cand, idx) => ({
      score: scoreCandidateRelevance(kw, query.year, cand.title, cand.subtitle, cand.year, 0),
      idx,
      candidate: cand,
    }));
    scored.sort((a, b) => b.score - a.score || a.idx - b.idx);
    return scored.slice(0, 12).map((x) => x.candidate);
  },

  fetchDetail(ctx, req) {
    if (!req.creds || !req.creds.enableAdultScrapers) {
      throw new Error('尚未开启 R18 / 成人向刮削源，请在设置页启用后重试');
    }
    const vid = extractHanime1VideoId(req.externalId);
    if (!vid) {
      throw new Error(`无效的 Hanime1 视频 ID: '${req.externalId}'`);
    }
    return fetchWatchPage(ctx, vid, req.target, req.creds);
  },
});

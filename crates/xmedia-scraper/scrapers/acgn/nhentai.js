/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const NHENTAI_API_BASE = 'https://nhentai.net/api';
const NHENTAI_WEB_BASE = 'https://nhentai.net';
const NHENTAI_THUMB_BASE = 'https://t.nhentai.net/galleries';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const RE_GALLERY_ID_QUERY = /(?:nhentai\.net\/g\/|#)?(\d{1,8})(?:\/|\s*$)/i;
const RE_WINDOW_GALLERY_PARSED = /window\._gallery\s*=\s*JSON\.parse\(\s*"((?:[^"\\]|\\.)*)"\s*\)/;
const RE_WINDOW_GALLERY_OBJ = /window\._gallery\s*=\s*(\{[\s\S]*?\})\s*;/;

function buildHeaders(creds, accept) {
  const ua =
    creds && typeof creds.userAgent === 'string' && creds.userAgent.trim()
      ? creds.userAgent.trim()
      : DESKTOP_BROWSER_UA;
  return {
    'User-Agent': ua,
    Referer: `${NHENTAI_WEB_BASE}/`,
    Accept: accept || 'application/json',
  };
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

function extractNhentaiGalleryId(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return null;
  if (/^\d{1,8}$/.test(trimmed)) {
    return trimmed;
  }
  if (trimmed.startsWith('#') && trimmed.length >= 2 && /^\d+$/.test(trimmed.slice(1))) {
    return trimmed.slice(1);
  }
  if (trimmed.toLowerCase().includes('nhentai.net/g/')) {
    const m = trimmed.match(RE_GALLERY_ID_QUERY);
    return m ? m[1] : null;
  }
  return null;
}

function imageExtFromCode(code) {
  const lower = String(code || '').trim().toLowerCase();
  if (lower === 'p' || lower === 'png') return 'png';
  if (lower === 'g' || lower === 'gif') return 'gif';
  if (lower === 'w' || lower === 'webp') return 'webp';
  return 'jpg';
}

function mapLanguageIso(langName) {
  const lower = String(langName || '').trim().toLowerCase();
  if (lower === 'chinese') return 'zh';
  if (lower === 'japanese') return 'ja';
  if (lower === 'english') return 'en';
  if (lower === 'korean') return 'ko';
  return null;
}

function formatUploadDate(unixSecs) {
  if (typeof unixSecs !== 'number' || !Number.isFinite(unixSecs) || unixSecs <= 0) {
    return [null, null];
  }
  const dt = new Date(unixSecs * 1000);
  if (Number.isNaN(dt.getTime())) {
    return [null, null];
  }
  const year = dt.getUTCFullYear();
  const month = String(dt.getUTCMonth() + 1).padStart(2, '0');
  const day = String(dt.getUTCDate()).padStart(2, '0');
  return [year, `${String(year).padStart(4, '0')}-${month}-${day}`];
}

function pickPrimaryAndOriginalTitle(titleObj) {
  const t = titleObj || {};
  const jp = typeof t.japanese === 'string' && t.japanese.trim() ? t.japanese.trim() : null;
  const pretty = typeof t.pretty === 'string' && t.pretty.trim() ? t.pretty.trim() : null;
  const en = typeof t.english === 'string' && t.english.trim() ? t.english.trim() : null;

  const primary = jp || pretty || en || 'Untitled Gallery';

  let secondary = null;
  if (jp) {
    secondary = en || pretty;
  } else if (en && en !== pretty) {
    secondary = en;
  }
  if (secondary === primary) {
    secondary = null;
  }

  return [primary, secondary];
}

function galleryIdString(gallery) {
  if (!gallery || gallery.id == null) return '';
  if (typeof gallery.id === 'number') return String(gallery.id);
  if (typeof gallery.id === 'string') return gallery.id.trim();
  return '';
}

function galleryCoverUrl(gallery) {
  const mediaId = String((gallery && gallery.media_id) || '').trim();
  if (!mediaId || !/^\d+$/.test(mediaId)) {
    return null;
  }
  const images = (gallery && gallery.images) || {};
  const spec = images.cover || images.thumbnail;
  const ext = spec ? imageExtFromCode(spec.t) : 'jpg';
  return `${NHENTAI_THUMB_BASE}/${mediaId}/cover.${ext}`;
}

function galleryToCandidate(gallery) {
  const [title] = pickPrimaryAndOriginalTitle(gallery.title);
  const [year] = formatUploadDate(gallery.upload_date);

  const artists = [];
  const groups = [];
  const langs = [];
  const tags = Array.isArray(gallery.tags) ? gallery.tags : [];
  for (const tag of tags) {
    if (!tag) continue;
    const name = String(tag.name || '').trim();
    if (!name) continue;
    if (tag.type === 'artist') artists.push(name);
    else if (tag.type === 'group') groups.push(name);
    else if (tag.type === 'language' && name !== 'translated') langs.push(name);
  }

  const subParts = [];
  if (artists.length > 0) {
    subParts.push(artists.join(', '));
  } else if (groups.length > 0) {
    subParts.push(groups.join(', '));
  }
  if (langs.length > 0) {
    subParts.push(langs.join('/'));
  }
  if (typeof gallery.num_pages === 'number' && gallery.num_pages > 0) {
    subParts.push(`${gallery.num_pages}P`);
  }

  return {
    externalId: galleryIdString(gallery),
    target: 'comic',
    title,
    subtitle: subParts.length > 0 ? subParts.join(' · ') : null,
    year,
    summary: null,
    coverUrl: galleryCoverUrl(gallery),
  };
}

function galleryToDetail(gallery) {
  const [title, originalTitle] = pickPrimaryAndOriginalTitle(gallery.title);
  const [year, publishedDate] = formatUploadDate(gallery.upload_date);

  const artists = [];
  const groups = [];
  const parodies = [];
  const characters = [];
  const categories = [];
  const rawTags = [];
  let language = null;

  const galleryTags = Array.isArray(gallery.tags) ? gallery.tags : [];
  for (const tag of galleryTags) {
    if (!tag) continue;
    const name = String(tag.name || '').trim();
    if (!name) continue;
    if (tag.type === 'artist') {
      artists.push(name);
    } else if (tag.type === 'group') {
      groups.push(name);
    } else if (tag.type === 'parody') {
      if (name.toLowerCase() !== 'original') parodies.push(name);
    } else if (tag.type === 'character') {
      characters.push(name);
    } else if (tag.type === 'category') {
      categories.push(name);
    } else if (tag.type === 'language') {
      if (name.toLowerCase() !== 'translated' && language === null) {
        language = mapLanguageIso(name) || name;
      }
    } else if (tag.type === 'tag') {
      rawTags.push({ name, count: typeof tag.count === 'number' ? tag.count : 0 });
    }
  }

  rawTags.sort((a, b) => b.count - a.count);

  const creators = artists.length > 0 ? artists.slice() : groups.slice();

  const genreSet = new Set();
  for (const c of categories) genreSet.add(c);
  for (const p of parodies) genreSet.add(p);
  const genres = Array.from(genreSet).sort();

  const tags = [];
  const seenTags = new Set();
  for (const ch of characters) {
    const key = ch.toLowerCase();
    if (!seenTags.has(key)) {
      seenTags.add(key);
      tags.push(ch);
    }
  }
  for (const item of rawTags.slice(0, 24)) {
    const key = item.name.toLowerCase();
    if (!seenTags.has(key)) {
      seenTags.add(key);
      tags.push(item.name);
    }
  }

  const summaryParts = [];
  if (typeof gallery.num_pages === 'number' && gallery.num_pages > 0) {
    summaryParts.push(`页数: ${gallery.num_pages}`);
  }
  if (parodies.length > 0) {
    summaryParts.push(`原作: ${parodies.join(', ')}`);
  }
  if (characters.length > 0) {
    summaryParts.push(`角色: ${characters.join(', ')}`);
  }
  const scanlator =
    typeof gallery.scanlator === 'string' && gallery.scanlator.trim()
      ? gallery.scanlator.trim()
      : null;
  if (scanlator) {
    summaryParts.push(`汉化/扫描: ${scanlator}`);
  }
  if (typeof gallery.num_favorites === 'number' && gallery.num_favorites > 0) {
    summaryParts.push(`收藏: ${gallery.num_favorites}`);
  }

  const idStr = galleryIdString(gallery);
  const externalIds = {};
  if (idStr) {
    externalIds.nhentai = idStr;
  }

  return {
    externalId: idStr,
    target: 'comic',
    title,
    originalTitle,
    seriesOrAlbum: parodies.length > 0 ? parodies[0] : null,
    creators,
    illustratorsOrDirectors: artists,
    publisherOrStudio: groups.length > 0 ? groups.join(', ') : null,
    year,
    publishedDate,
    language,
    summary: summaryParts.length > 0 ? summaryParts.join(' · ') : null,
    genres,
    tags,
    coverUrl: galleryCoverUrl(gallery),
    externalIds,
  };
}

function checkCloudflareChallenge(status, ok, body) {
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
        `nhentai 触发了 Cloudflare 访问限制 (HTTP ${status})，请检查设置中的 HTTP 代理出口后重试`,
      );
    }
    throw new Error(`nhentai API 返回 HTTP ${status}`);
  }
  if (lower.includes('just a moment') && lower.includes('cloudflare')) {
    throw new Error('nhentai 返回了 Cloudflare 人机校验页，请更换可用代理出口后重试');
  }
}

function parseGalleryFromHtml(html) {
  const parsedMatch = String(html || '').match(RE_WINDOW_GALLERY_PARSED);
  if (parsedMatch) {
    try {
      const unescaped = JSON.parse(`"${parsedMatch[1]}"`);
      const obj = JSON.parse(unescaped);
      if (obj && typeof obj === 'object') return obj;
    } catch (_e) {
      // ignore and try direct object match
    }
  }
  const objMatch = String(html || '').match(RE_WINDOW_GALLERY_OBJ);
  if (objMatch) {
    try {
      const obj = JSON.parse(objMatch[1]);
      if (obj && typeof obj === 'object') return obj;
    } catch (_e) {
      // ignore
    }
  }
  return null;
}

function fetchGalleryById(ctx, galleryId, creds) {
  let apiError = null;
  try {
    const resp = ctx.http.get(`${NHENTAI_API_BASE}/gallery/${galleryId}`, {
      headers: buildHeaders(creds, 'application/json'),
    });
    const body = resp.text || '';
    checkCloudflareChallenge(resp.status, resp.ok, body);
    try {
      const parsed = JSON.parse(body);
      if (parsed && typeof parsed === 'object') {
        return parsed;
      }
      apiError = new Error('解析 nhentai 画廊 JSON 失败: empty object');
    } catch (e) {
      apiError = new Error(`解析 nhentai 画廊 JSON 失败: ${e}`);
    }
  } catch (e) {
    apiError = e;
  }

  // HTML page fallback (extracts embedded window._gallery JSON)
  try {
    const htmlResp = ctx.http.get(`${NHENTAI_WEB_BASE}/g/${galleryId}/`, {
      headers: buildHeaders(
        creds,
        'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8',
      ),
    });
    const html = htmlResp.text || '';
    if (htmlResp.ok) {
      const fallbackGallery = parseGalleryFromHtml(html);
      if (fallbackGallery) {
        return fallbackGallery;
      }
    }
  } catch (_e) {
    // preserve primary API error
  }

  throw apiError || new Error(`请求 nhentai 画廊 #${galleryId} 失败`);
}

export default defineScraper({
  id: 'nhentai',
  name: 'nhentai',
  description: '成人向同人志/漫画元数据与封面（支持关键词或数字画廊 ID，需开启 R18 刮削源）',
  website: NHENTAI_WEB_BASE,
  version: '1.0.0',
  supportedTargets: ['comic'],
  requiresApiKey: false,
  adult: true,

  isConfigured(ctx, creds) {
    return Boolean(creds && creds.enableAdultScrapers);
  },

  search(ctx, query) {
    if (!query.creds || !query.creds.enableAdultScrapers) {
      return [];
    }
    const target = query.target || 'comic';
    if (target !== 'comic') {
      return [];
    }
    const kw = String(query.keyword || '').trim();
    if (!kw) return [];

    const directId = extractNhentaiGalleryId(kw);
    if (directId) {
      try {
        const gallery = fetchGalleryById(ctx, directId, query.creds);
        return [galleryToCandidate(gallery)];
      } catch (_e) {
        // fall through to keyword search
      }
    }

    const resp = ctx.http.get(`${NHENTAI_API_BASE}/galleries/search`, {
      query: { query: kw, sort: 'popular', page: '1' },
      headers: buildHeaders(query.creds, 'application/json'),
    });
    const body = resp.text || '';
    checkCloudflareChallenge(resp.status, resp.ok, body);

    let parsed;
    try {
      parsed = JSON.parse(body);
    } catch (e) {
      throw new Error(`解析 nhentai 搜索结果失败: ${e}`);
    }

    const list = Array.isArray(parsed && parsed.result) ? parsed.result : [];
    const scored = list.slice(0, 16).map((g, idx) => {
      const cand = galleryToCandidate(g);
      const favs = typeof g.num_favorites === 'number' ? g.num_favorites : 0;
      const score = scoreCandidateRelevance(kw, query.year, cand.title, cand.subtitle, cand.year, favs);
      return { score, idx, candidate: cand };
    });

    scored.sort((a, b) => b.score - a.score || a.idx - b.idx);
    return scored.slice(0, 12).map((x) => x.candidate);
  },

  fetchDetail(ctx, req) {
    if (!req.creds || !req.creds.enableAdultScrapers) {
      throw new Error('尚未开启 R18 / 成人向刮削源，请在设置页启用后重试');
    }
    const gid = extractNhentaiGalleryId(req.externalId);
    if (!gid) {
      throw new Error(`无效的 nhentai 画廊 ID: '${req.externalId}'`);
    }
    const gallery = fetchGalleryById(ctx, gid, req.creds);
    return galleryToDetail(gallery);
  },
});

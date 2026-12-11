/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const MANGADEX_API_BASE = 'https://api.mangadex.org';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';
const RE_UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function buildHeaders(creds) {
  const ua =
    creds && typeof creds.userAgent === 'string' && creds.userAgent.trim()
      ? creds.userAgent.trim()
      : DESKTOP_BROWSER_UA;
  return {
    'User-Agent': ua,
    Accept: 'application/json',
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

function pickLocalized(map, preferred) {
  if (!map || typeof map !== 'object') return null;
  for (const key of preferred) {
    if (Object.prototype.hasOwnProperty.call(map, key) && typeof map[key] === 'string') {
      const trimmed = map[key].trim();
      if (trimmed) return trimmed;
    }
  }
  for (const val of Object.values(map)) {
    if (typeof val === 'string') {
      const trimmed = val.trim();
      if (trimmed) return trimmed;
    }
  }
  return null;
}

function pickTitleFromEntity(attrs) {
  const merged = {};
  if (attrs && attrs.title && typeof attrs.title === 'object') {
    for (const [k, v] of Object.entries(attrs.title)) {
      if (typeof v === 'string') merged[k] = v;
    }
  }
  const altTitles = Array.isArray(attrs && attrs.altTitles) ? attrs.altTitles : [];
  for (const alt of altTitles) {
    if (!alt || typeof alt !== 'object') continue;
    for (const [k, v] of Object.entries(alt)) {
      if (!Object.prototype.hasOwnProperty.call(merged, k) && typeof v === 'string') {
        merged[k] = v;
      }
    }
  }

  const display = pickLocalized(merged, ['zh', 'zh-hk', 'en', 'ja-ro', 'ja', 'fr', 'ko']);
  const origLang = (attrs && attrs.originalLanguage) || 'ja';
  const origCandidate = pickLocalized(merged, [origLang, 'ja', 'ko', 'fr', 'en']);
  const original = origCandidate && origCandidate !== display ? origCandidate : null;
  return [display, original];
}

function coverUrlFromEntity(entity) {
  const rels = Array.isArray(entity && entity.relationships) ? entity.relationships : [];
  let fileName = null;
  for (const r of rels) {
    if (r && r.type === 'cover_art' && r.attributes && typeof r.attributes.fileName === 'string') {
      fileName = r.attributes.fileName.trim();
      if (fileName) break;
    }
  }
  const id = String((entity && entity.id) || '').trim();
  if (!fileName || !id) return null;
  return `https://uploads.mangadex.org/covers/${id}/${fileName}.512.jpg`;
}

function authorsAndArtists(entity) {
  const authors = [];
  const artists = [];
  const rels = Array.isArray(entity && entity.relationships) ? entity.relationships : [];
  for (const rel of rels) {
    const rawName = rel && rel.attributes && typeof rel.attributes.name === 'string'
      ? rel.attributes.name.trim()
      : '';
    if (!rawName) continue;
    if (rel.type === 'author' && !authors.includes(rawName)) {
      authors.push(rawName);
    } else if (rel.type === 'artist' && !artists.includes(rawName)) {
      artists.push(rawName);
    }
  }
  if (authors.length === 0 && artists.length > 0) {
    return [artists.slice(), artists];
  }
  return [authors, artists];
}

function mapMangadexDetail(entity) {
  const attrs = (entity && entity.attributes) || {};
  const [title, originalTitle] = pickTitleFromEntity(attrs);
  const [creators, illustratorsOrDirectors] = authorsAndArtists(entity);
  const coverUrl = coverUrlFromEntity(entity);
  const summary = pickLocalized(attrs.description, ['zh', 'zh-hk', 'en', 'ja']);

  const genres = [];
  const tags = [];
  const rawTags = Array.isArray(attrs.tags) ? attrs.tags : [];
  for (const tag of rawTags) {
    const tagAttrs = (tag && tag.attributes) || {};
    const name = pickLocalized(tagAttrs.name, ['zh', 'en']);
    if (!name) continue;
    if (tagAttrs.group === 'genre') {
      if (!genres.includes(name)) genres.push(name);
    } else if (!tags.includes(name)) {
      tags.push(name);
    }
  }

  return {
    externalId: String(entity.id || ''),
    target: 'comic',
    title,
    originalTitle,
    seriesOrAlbum: title,
    summary,
    creators,
    illustratorsOrDirectors,
    genres,
    tags,
    year: typeof attrs.year === 'number' ? attrs.year : null,
    language: attrs.originalLanguage || null,
    coverUrl,
  };
}

export default defineScraper({
  id: 'mangadex',
  name: 'MangaDex',
  description:
    '全球开源漫画数据库，覆盖日漫/韩漫/欧美漫多语言标题、作者、标签与高清封面（无需 Key）',
  website: 'https://mangadex.org',
  version: '1.0.0',
  supportedTargets: ['comic'],
  requiresApiKey: false,

  isConfigured() {
    return true;
  },

  search(ctx, query) {
    const kw = String(query.keyword || '').trim();
    if (!kw) return [];

    const url =
      `${MANGADEX_API_BASE}/manga?title=${encodeURIComponent(kw)}` +
      '&limit=12' +
      '&includes[]=cover_art&includes[]=author&includes[]=artist' +
      '&contentRating[]=safe&contentRating[]=suggestive&contentRating[]=erotica';

    const resp = ctx.http.get(url, {
      headers: buildHeaders(query.creds),
    });
    if (!resp.ok) {
      throw new Error(`mangadex search returned HTTP ${resp.status}`);
    }

    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`invalid mangadex JSON: ${e}`);
    }

    const list = Array.isArray(body && body.data) ? body.data : [];
    const scored = [];
    for (let idx = 0; idx < list.length; idx++) {
      const entity = list[idx];
      if (!entity) continue;
      const attrs = entity.attributes || {};
      const [title, orig] = pickTitleFromEntity(attrs);
      if (!title) continue;

      const [authors, artists] = authorsAndArtists(entity);
      let subtitle;
      if (authors.length > 0) {
        subtitle = authors.join(' / ');
      } else if (artists.length > 0) {
        subtitle = artists.join(' / ');
      } else {
        subtitle = orig;
      }

      const summary = pickLocalized(attrs.description, ['zh', 'zh-hk', 'en', 'ja']);
      const coverUrl = coverUrlFromEntity(entity);
      const year = typeof attrs.year === 'number' ? attrs.year : null;
      const score = scoreCandidateRelevance(kw, query.year, title, orig, year, 0);

      scored.push({
        score,
        idx,
        candidate: {
          externalId: String(entity.id || ''),
          target: 'comic',
          title,
          subtitle,
          year,
          summary,
          coverUrl,
        },
      });
    }

    scored.sort((a, b) => b.score - a.score || a.idx - b.idx);
    return scored.map((item) => item.candidate);
  },

  fetchDetail(ctx, req) {
    const id = String(req.externalId || '').trim();
    if (!RE_UUID.test(id)) {
      throw new Error('invalid mangadex uuid');
    }

    const url =
      `${MANGADEX_API_BASE}/manga/${id}` +
      '?includes[]=cover_art&includes[]=author&includes[]=artist';
    const resp = ctx.http.get(url, {
      headers: buildHeaders(req.creds),
    });
    if (!resp.ok) {
      throw new Error(`mangadex detail returned HTTP ${resp.status}`);
    }

    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`invalid mangadex JSON: ${e}`);
    }

    if (!body || !body.data) {
      throw new Error(`mangadex manga ${id} not found`);
    }
    return mapMangadexDetail(body.data);
  },
});

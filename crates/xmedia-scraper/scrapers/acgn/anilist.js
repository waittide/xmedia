/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const ANILIST_GRAPHQL_URL = 'https://graphql.anilist.co';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const SEARCH_GQL = `
query ($search: String, $formats: [MediaFormat]) {
  Page(page: 1, perPage: 15) {
    media(search: $search, type: MANGA, format_in: $formats, sort: [SEARCH_MATCH, POPULARITY_DESC]) {
      id
      title { romaji english native }
      synonyms
      startDate { year month day }
      averageScore
      popularity
      description(asHtml: false)
      coverImage { extraLarge large }
      genres
    }
  }
}
`;

const DETAIL_GQL = `
query ($id: Int) {
  Media(id: $id, type: MANGA) {
    id
    countryOfOrigin
    title { romaji english native }
    synonyms
    startDate { year month day }
    averageScore
    description(asHtml: false)
    coverImage { extraLarge large }
    bannerImage
    genres
    tags { name rank isMediaSpoiler }
    staff(perPage: 16) {
      edges {
        role
        node { name { full native } }
      }
    }
  }
}
`;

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

function extractNumericIdFromQuery(raw, urlMarkers) {
  const trimmed = String(raw || '').trim();
  if (/^\d{4,22}$/.test(trimmed)) {
    return trimmed;
  }
  for (const marker of urlMarkers) {
    const idx = trimmed.indexOf(marker);
    if (idx >= 0) {
      const after = trimmed.slice(idx + marker.length);
      const match = after.match(/^(\d+)/);
      if (match && match[1].length >= 4) {
        return match[1];
      }
    }
  }
  return null;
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

function hasHanziWithoutKana(s) {
  let sawHanzi = false;
  for (const ch of String(s || '')) {
    const code = ch.codePointAt(0);
    if (code >= 0x3040 && code <= 0x30ff) {
      return false;
    }
    if (code >= 0x4e00 && code <= 0x9fff) {
      sawHanzi = true;
    }
  }
  return sawHanzi;
}

function cleanNonEmpty(raw) {
  if (!raw) return null;
  const cleaned = stripInlineHtml(raw);
  return cleaned || null;
}

function chooseAnilistTitles(m, locale) {
  const titleObj = (m && m.title) || {};
  const native = cleanNonEmpty(titleObj.native);
  const english = cleanNonEmpty(titleObj.english);
  const romaji = cleanNonEmpty(titleObj.romaji);
  const synonyms = Array.isArray(m && m.synonyms) ? m.synonyms : [];
  let zhSynonym = null;
  for (const syn of synonyms) {
    const cleaned = stripInlineHtml(syn);
    if (cleaned && hasHanziWithoutKana(cleaned)) {
      zhSynonym = cleaned;
      break;
    }
  }

  const loc = String(locale || 'zh-CN');
  let primary;
  if (loc.startsWith('en')) {
    primary = english || romaji || native || null;
  } else if (loc.startsWith('zh')) {
    primary = zhSynonym || native || english || romaji || null;
  } else {
    primary = native || romaji || english || null;
  }

  const orig = native || romaji || english || null;
  return [primary, orig];
}

function pad2(n) {
  return String(n).padStart(2, '0');
}

function pad4(n) {
  return String(n).padStart(4, '0');
}

function mapAnilistDetail(m, target, locale) {
  const [title, originalTitle] = chooseAnilistTitles(m, locale);
  const creators = [];
  const illustrators = [];
  const loc = String(locale || 'zh-CN');

  const edges = m && m.staff && Array.isArray(m.staff.edges) ? m.staff.edges : [];
  for (const edge of edges) {
    const roleLow = String((edge && edge.role) || '').toLowerCase();
    const nameObj = (edge && edge.node && edge.node.name) || {};
    const person = loc.startsWith('en')
      ? nameObj.full || nameObj.native
      : nameObj.native || nameObj.full;
    const name = cleanNonEmpty(person);
    if (!name) continue;

    const isStory =
      roleLow.includes('story') ||
      roleLow.includes('original creator') ||
      roleLow.includes('author');
    const isArt = roleLow.includes('art') || roleLow.includes('illustrat');

    if (isStory && !creators.includes(name)) {
      creators.push(name);
    }
    if (isArt && !illustrators.includes(name)) {
      illustrators.push(name);
    }
  }

  const startDate = m && m.startDate ? m.startDate : null;
  const rawYear = startDate && typeof startDate.year === 'number' ? startDate.year : null;
  const year = rawYear !== null && rawYear >= 1800 && rawYear <= 2100 ? rawYear : null;
  let publishedDate = null;
  if (year !== null) {
    const rawMo = startDate && typeof startDate.month === 'number' ? startDate.month : 1;
    const rawDy = startDate && typeof startDate.day === 'number' ? startDate.day : 1;
    const mo = rawMo >= 1 && rawMo <= 12 ? rawMo : 1;
    const dy = rawDy >= 1 && rawDy <= 31 ? rawDy : 1;
    publishedDate = `${pad4(year)}-${pad2(mo)}-${pad2(dy)}`;
  }

  const coverObj = (m && m.coverImage) || {};
  const coverUrl = normalizeCoverUrl(coverObj.extraLarge || coverObj.large);
  const backdropUrl = normalizeCoverUrl(m && m.bannerImage);

  const genres = (Array.isArray(m && m.genres) ? m.genres : [])
    .map((g) => stripInlineHtml(g))
    .filter(Boolean);

  const tags = (Array.isArray(m && m.tags) ? m.tags : [])
    .filter((t) => {
      if (!t || t.isMediaSpoiler) return false;
      const rank = typeof t.rank === 'number' ? t.rank : 100;
      return rank >= 50;
    })
    .map((t) => stripInlineHtml(t.name))
    .filter(Boolean)
    .slice(0, 12);

  const summaryRaw = m && m.description ? stripHtmlToText(m.description) : '';
  const summary = summaryRaw || null;

  let language = null;
  const origin = m && m.countryOfOrigin;
  if (origin === 'JP') language = 'ja';
  else if (origin === 'KR') language = 'ko';
  else if (origin === 'CN' || origin === 'TW') language = 'zh';

  const seriesOrAlbum = target === 'comic' ? title : null;
  const rating =
    typeof (m && m.averageScore) === 'number' && m.averageScore > 0 ? m.averageScore / 10.0 : null;

  return {
    externalId: String(m.id),
    target,
    title,
    originalTitle,
    seriesOrAlbum,
    creators,
    illustratorsOrDirectors: illustrators,
    year,
    publishedDate,
    language,
    rating,
    summary,
    genres,
    tags,
    coverUrl,
    backdropUrl,
  };
}

function fetchDetailById(ctx, externalId, target, locale, creds) {
  const trimmed = String(externalId || '').trim();
  if (!/^\d+$/.test(trimmed)) {
    throw new Error(`invalid AniList ID '${externalId}'`);
  }
  const idNum = Number(trimmed);
  if (!Number.isSafeInteger(idNum)) {
    throw new Error(`invalid AniList ID '${externalId}'`);
  }

  const resp = ctx.http.post(ANILIST_GRAPHQL_URL, {
    headers: buildHeaders(creds),
    json: {
      query: DETAIL_GQL,
      variables: { id: idNum },
    },
  });

  if (!resp.ok) {
    throw new Error(`AniList media '${idNum}' HTTP ${resp.status}`);
  }

  let env;
  try {
    env = resp.json();
  } catch (e) {
    throw new Error(`invalid AniList detail JSON: ${e}`);
  }

  const media = env && env.data && env.data.Media ? env.data.Media : null;
  if (!media) {
    throw new Error(`AniList media '${idNum}' not found`);
  }

  return mapAnilistDetail(media, target, locale);
}

export default defineScraper({
  id: 'anilist',
  name: 'AniList',
  description:
    '全球 ACGN 权威 GraphQL 资料库（免密钥支持日漫/韩漫/轻小说，提供超清竖版封面、原作/作画分离、多语别名与流派标签）',
  website: 'https://anilist.co',
  version: '1.0.0',
  supportedTargets: ['comic', 'book'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'comic';
    const locale = query.locale || 'zh-CN';
    const rawKw = String(query.keyword || '');

    if (rawKw.includes('anilist.co')) {
      const directId = extractNumericIdFromQuery(rawKw, ['anilist.co/manga/']);
      if (directId) {
        try {
          const detail = fetchDetailById(ctx, directId, target, locale, query.creds);
          if (detail && detail.title) {
            return [
              {
                externalId: detail.externalId,
                target,
                title: detail.title,
                subtitle: detail.originalTitle || null,
                year: detail.year,
                summary: detail.summary,
                coverUrl: detail.coverUrl,
              },
            ];
          }
        } catch (_e) {
          // fall through to GraphQL search
        }
      }
    }

    const kw = rawKw.trim();
    if (!kw) return [];

    const formats = target === 'book' ? ['NOVEL'] : ['MANGA', 'ONE_SHOT'];
    const resp = ctx.http.post(ANILIST_GRAPHQL_URL, {
      headers: buildHeaders(query.creds),
      json: {
        query: SEARCH_GQL,
        variables: {
          search: kw,
          formats,
        },
      },
    });

    if (!resp.ok) {
      return [];
    }

    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid AniList search JSON: ${e}`);
    }

    const list =
      env && env.data && env.data.Page && Array.isArray(env.data.Page.media)
        ? env.data.Page.media
        : [];

    const scored = [];
    for (let idx = 0; idx < list.length; idx++) {
      const m = list[idx];
      if (!m || !m.id) continue;
      const [primary, orig] = chooseAnilistTitles(m, locale);
      if (!primary) continue;

      const rawYear = m.startDate && typeof m.startDate.year === 'number' ? m.startDate.year : null;
      const year = rawYear !== null && rawYear >= 1800 && rawYear <= 2100 ? rawYear : null;
      const votes = typeof m.popularity === 'number' ? m.popularity : 0;
      const score = scoreCandidateRelevance(kw, query.year, primary, orig, year, votes);
      const subtitle = orig && orig !== primary ? orig : null;
      const coverObj = m.coverImage || {};
      const coverUrl = normalizeCoverUrl(coverObj.extraLarge || coverObj.large);
      const summaryRaw = m.description ? stripHtmlToText(m.description) : '';
      const summary = summaryRaw || null;

      scored.push({
        score,
        idx,
        candidate: {
          externalId: String(m.id),
          target,
          title: primary,
          subtitle,
          year,
          summary,
          coverUrl,
        },
      });
    }

    scored.sort((a, b) => b.score - a.score || a.idx - b.idx);
    return scored.slice(0, 15).map((item) => item.candidate);
  },

  fetchDetail(ctx, req) {
    return fetchDetailById(ctx, req.externalId, req.target, req.locale, req.creds);
  },
});

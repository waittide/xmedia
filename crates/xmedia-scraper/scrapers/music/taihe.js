/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'taihe';
const PROVIDER_NAME = '千千音乐';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';
const DEFAULT_TOOL_UA = 'xmedia/0.1.0 (https://github.com/xmedia-org/xmedia)';

const TAIHE_BASE_URL = 'https://music.91q.com';
const TAIHE_REFERER = 'https://music.91q.com/';
const TAIHE_APPID = '16073360';
const TAIHE_SECRET = '0b50b02fd0d73a9c4c8c3a781c30845f';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_DATE_YMD = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/;
const RE_YEAR_ONLY = /\b((?:19|20)\d{2})\b/;
const RE_LRC_TIME_TAG = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
const RE_LRC_META_LINE =
  /^\[(ti|ar|al|by|offset|kana|total|sign|qq|hash|id|language|uche|ve):[^\]]*\]\s*$/i;

function resolveHeaders(ctx, creds, extra) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DESKTOP_BROWSER_UA;
  return Object.assign(
    {
      'User-Agent': ua,
      Referer: TAIHE_REFERER,
    },
    extra || {},
  );
}

function resolveLrcHeaders(ctx, creds) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DEFAULT_TOOL_UA;
  return { 'User-Agent': ua };
}

function decodeHtmlEntities(raw) {
  if (!raw) return '';
  const named = String(raw)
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
  return named.replace(RE_NUMERIC_ENTITY, (_m, token) => {
    const code =
      token[0] === 'x' || token[0] === 'X'
        ? Number.parseInt(token.slice(1), 16)
        : Number.parseInt(token, 10);
    if (
      !Number.isFinite(code) ||
      code < 0 ||
      code > 0x10ffff ||
      (code >= 0xd800 && code <= 0xdfff)
    ) {
      return '';
    }
    return String.fromCodePoint(code);
  });
}

function unescapeMusicText(raw) {
  if (!raw) return '';
  const first = decodeHtmlEntities(raw).replaceAll('&apos;', "'");
  return decodeHtmlEntities(first).replaceAll('&apos;', "'");
}

function stripInlineHtml(raw) {
  if (!raw) return '';
  const unescaped = decodeHtmlEntities(raw);
  const noTags = unescaped.replace(RE_ANY_TAG, '');
  const decoded = decodeHtmlEntities(noTags);
  return decoded
    .trim()
    .split(/\s+/)
    .filter(Boolean)
    .join(' ')
    .replace(/^[\s\u3000]+|[\s\u3000]+$/g, '');
}

function stripHtmlToText(raw) {
  if (!raw || !String(raw).trim()) return '';
  const unescapedOnce = decodeHtmlEntities(raw)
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

function normalizeCoverUrl(raw) {
  if (typeof raw !== 'string') return null;
  const trimmed = raw.trim().replaceAll('\\/', '/');
  if (
    !trimmed ||
    trimmed.includes('nocover') ||
    trimmed.includes('default_cover') ||
    trimmed.includes('defaultNew')
  ) {
    return null;
  }
  if (trimmed.startsWith('//')) return `https://${trimmed.slice(2)}`;
  if (trimmed.startsWith('http://')) return `https://${trimmed.slice(7)}`;
  if (trimmed.startsWith('https://')) return trimmed;
  return null;
}

function parseYearAndDate(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return [null, null];
  const mYmd = RE_DATE_YMD.exec(trimmed);
  if (mYmd) {
    const y = Number.parseInt(mYmd[1], 10);
    const m = Number.parseInt(mYmd[2], 10);
    const d = Number.parseInt(mYmd[3], 10);
    if (y >= 1900 && y <= 2100 && m >= 1 && m <= 12 && d >= 1 && d <= 31) {
      return [
        y,
        `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
      ];
    }
  }
  const mYear = RE_YEAR_ONLY.exec(trimmed);
  if (mYear) {
    const y = Number.parseInt(mYear[1], 10);
    if (y >= 1900 && y <= 2100) return [y, String(y)];
  }
  return [null, null];
}

function buildMusicSearchKeyword(query) {
  const kw = String(query.keyword || '').trim();
  const parts = [];
  if (kw) parts.push(kw);
  const artist = typeof query.artistOrAuthor === 'string' ? query.artistOrAuthor.trim() : '';
  if (artist && !kw.toLowerCase().includes(artist.toLowerCase())) {
    parts.push(artist);
  }
  return parts.join(' ');
}

function formatDurationMmss(secs) {
  if (!secs || secs <= 0) return null;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

function parseTimeTagMs(minStr, secStr, fracStr) {
  const mins = Number.parseInt(minStr, 10) || 0;
  const secs = Number.parseInt(secStr, 10) || 0;
  let fracMs = 0;
  if (typeof fracStr === 'string' && fracStr.length > 0) {
    if (fracStr.length === 1) fracMs = (Number.parseInt(fracStr, 10) || 0) * 100;
    else if (fracStr.length === 2) fracMs = (Number.parseInt(fracStr, 10) || 0) * 10;
    else fracMs = Number.parseInt(fracStr.slice(0, 3), 10) || 0;
  }
  return mins * 60000 + secs * 1000 + fracMs;
}

function isInstrumentalOrPlaceholder(text) {
  const t = String(text || '').trim();
  return (
    !t ||
    t.includes('此歌曲为没有填词的纯音乐') ||
    t.includes('纯音乐，请欣赏') ||
    t.includes('纯音乐,请欣赏') ||
    t === '暂无歌词' ||
    t === '纯音乐'
  );
}

function parseTimestampedLines(text) {
  const entries = [];
  for (const rawLine of text.split('\n')) {
    const line = rawLine.trim();
    if (!line || RE_LRC_META_LINE.test(line)) continue;
    const tags = [];
    RE_LRC_TIME_TAG.lastIndex = 0;
    let m;
    while ((m = RE_LRC_TIME_TAG.exec(line)) !== null) {
      tags.push([parseTimeTagMs(m[1], m[2], m[3]), m[0]]);
    }
    if (tags.length === 0) continue;
    const body = line.replace(RE_LRC_TIME_TAG, '').trim();
    for (const [ms, rawTag] of tags) {
      entries.push([ms, rawTag, body]);
    }
  }
  entries.sort((a, b) => a[0] - b[0]);
  return entries;
}

function normalizeLrcAndExtractPlain(rawLrc, rawTrans) {
  const decoded = unescapeMusicText(rawLrc || '')
    .replaceAll('\r\n', '\n')
    .replaceAll('\r', '\n');
  if (isInstrumentalOrPlaceholder(decoded)) return [null, null];

  const origTimed = parseTimestampedLines(decoded);
  if (origTimed.length === 0) {
    const plainLines = decoded
      .split('\n')
      .map((l) => l.trim())
      .filter((l) => l && !RE_LRC_META_LINE.test(l));
    if (plainLines.length === 0) return [null, null];
    const plain = plainLines.join('\n');
    if (isInstrumentalOrPlaceholder(plain)) return [null, null];
    return [null, plain];
  }

  const nonEmptyBodies = origTimed.map((e) => e[2]).filter(Boolean);
  if (
    nonEmptyBodies.length === 0 ||
    (nonEmptyBodies.length <= 2 && nonEmptyBodies.every((b) => isInstrumentalOrPlaceholder(b)))
  ) {
    return [null, null];
  }

  const transTimed = [];
  if (typeof rawTrans === 'string' && rawTrans) {
    const tNorm = unescapeMusicText(rawTrans)
      .replaceAll('\r\n', '\n')
      .replaceAll('\r', '\n');
    for (const [ms, _tag, body] of parseTimestampedLines(tNorm)) {
      const b = body.trim();
      if (b && b !== '//' && b !== '/') transTimed.push([ms, body]);
    }
  }

  const syncedLines = [];
  const plainLines = [];
  const usedTrans = new Array(transTimed.length).fill(false);

  for (const [ms, rawTag, body] of origTimed) {
    syncedLines.push(`${rawTag}${body}`);
    if (body) plainLines.push(body);
    if (body && transTimed.length > 0) {
      let bestIdx = -1;
      let bestDiff = Infinity;
      for (let i = 0; i < transTimed.length; i++) {
        if (usedTrans[i]) continue;
        const diff = Math.abs(ms - transTimed[i][0]);
        if (diff < bestDiff) {
          bestDiff = diff;
          bestIdx = i;
        }
      }
      if (bestIdx >= 0 && bestDiff <= 120) {
        usedTrans[bestIdx] = true;
        const tBody = transTimed[bestIdx][1];
        if (tBody.trim() !== body.trim()) {
          syncedLines.push(`${rawTag}${tBody}`);
          plainLines.push(tBody);
        }
      }
    }
  }

  return [
    syncedLines.length > 0 ? syncedLines.join('\n') : null,
    plainLines.length > 0 ? plainLines.join('\n') : null,
  ];
}

function normMatch(raw) {
  return String(raw || '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '');
}

function isCjkChar(ch) {
  const code = ch.codePointAt(0);
  return (code >= 0x4e00 && code <= 0x9fff) || (code >= 0x3400 && code <= 0x4dbf);
}

function hasSpacedCjkImpersonation(name) {
  const chars = Array.from(String(name || '').trim());
  for (let i = 0; i + 2 < chars.length; i++) {
    if (isCjkChar(chars[i]) && /\s/.test(chars[i + 1]) && isCjkChar(chars[i + 2])) {
      return true;
    }
  }
  return false;
}

function scoreCandidateRelevance(
  keyword,
  yearHint,
  primaryTitle,
  altTitle,
  candYear,
  popularityVotes,
) {
  const kwTrim = String(keyword || '').trim().toLowerCase();
  const kwNorm = normMatch(keyword);
  if (!kwNorm) return 0;

  const priTrim = String(primaryTitle || '').trim().toLowerCase();
  const priNorm = normMatch(primaryTitle);
  const altTrim = altTitle ? String(altTitle).trim().toLowerCase() : '';
  const altNorm = altTitle ? normMatch(altTitle) : '';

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
    if (yearHint === candYear) score += 280;
    else if (Math.abs(yearHint - candYear) === 1) score += 90;
  }

  score += Math.floor(Math.min(popularityVotes || 0, 15000) / 50);
  return score;
}

function scoreMusicCandidate(
  query,
  title,
  artists,
  album,
  year,
  durationSecs,
  popularityVotes,
) {
  const parenIdx = title.search(/[（(【]/);
  let baseBeforeParens = null;
  if (parenIdx >= 0) {
    const sub = title.slice(0, parenIdx).trim();
    if (sub && sub !== title.trim()) baseBeforeParens = sub;
  }

  let score = scoreCandidateRelevance(
    query.keyword,
    query.year,
    title,
    baseBeforeParens,
    year,
    popularityVotes,
  );

  const kwLower = String(query.keyword || '').toLowerCase();
  const titleLower = title.toLowerCase();

  const heavyNoiseMarkers = [
    '伴奏',
    'ktv',
    '翻唱',
    '原唱',
    '铃声',
    '彩铃',
    '消音',
    '纯享版',
    'cover',
    'karaoke',
    'instrumental',
  ];
  for (const marker of heavyNoiseMarkers) {
    if (titleLower.includes(marker) && !kwLower.includes(marker)) {
      score -= 480;
      break;
    }
  }

  const mildVariantMarkers = ['live', '现场', '演唱会', 'dj', 'remix', '串烧'];
  for (const marker of mildVariantMarkers) {
    if (titleLower.includes(marker) && !kwLower.includes(marker)) {
      score -= 180;
      break;
    }
  }

  if (artists.some((a) => hasSpacedCjkImpersonation(a))) {
    score -= 550;
  }

  const wantArtist = normMatch(query.artistOrAuthor);
  if (wantArtist) {
    const cleanNorms = [];
    for (let i = 0; i < artists.length; i++) {
      if (!hasSpacedCjkImpersonation(artists[i])) {
        const nm = normMatch(artists[i]);
        if (nm) cleanNorms.push([i, nm]);
      }
    }
    const exactMatch = cleanNorms.find(([, c]) => c === wantArtist);
    const partialMatch = !exactMatch
      ? cleanNorms.find(([, c]) => c.includes(wantArtist) || wantArtist.includes(c))
      : null;
    if (exactMatch) {
      score += exactMatch[0] === 0 ? 560 : 420;
    } else if (partialMatch) {
      score += partialMatch[0] === 0 ? 460 : 280;
    } else if (artists.length > 0) {
      score -= 320;
    }
  }

  const wantAlbum = normMatch(query.albumOrSeries);
  const gotAlbum = normMatch(album);
  if (wantAlbum && gotAlbum) {
    if (gotAlbum === wantAlbum) score += 260;
    else if (gotAlbum.includes(wantAlbum) || wantAlbum.includes(gotAlbum)) score += 120;
  }

  if (
    typeof query.durationSecs === 'number' &&
    query.durationSecs > 0 &&
    typeof durationSecs === 'number' &&
    durationSecs > 0
  ) {
    const diff = Math.abs(query.durationSecs - durationSecs);
    if (diff <= 2) score += 180;
    else if (diff <= 6) score += 80;
    else if (diff > 25) score -= 140;
  }

  return score;
}

function buildMusicSubtitle(target, artists, album, durationSecs, songCount) {
  const sub = [];
  if (artists && artists.length > 0) sub.push(artists.join(' / '));
  if (target === 'music_album') {
    if (songCount && songCount > 0) sub.push(`${songCount} 首`);
  } else {
    const alb = typeof album === 'string' ? album.trim() : '';
    if (alb) sub.push(alb);
    const dur = formatDurationMmss(durationSecs);
    if (dur) sub.push(dur);
  }
  return sub.length > 0 ? sub.join(' · ') : null;
}

function rankMusicCandidates(target, query, drafts, limit) {
  const isAlbum = target === 'music_album';
  const scored = [];
  for (let idx = 0; idx < drafts.length; idx++) {
    const d = drafts[idx];
    if (!d || !String(d.externalId || '').trim() || !String(d.title || '').trim()) continue;
    const albumForScore = isAlbum ? (d.album || d.title) : d.album;
    const score = scoreMusicCandidate(
      query,
      d.title,
      d.artists || [],
      albumForScore,
      d.year ?? null,
      d.durationSecs ?? null,
      d.popularityVotes || 0,
    );
    const subtitle = buildMusicSubtitle(
      target,
      d.artists || [],
      d.album || null,
      d.durationSecs ?? null,
      d.songCount ?? null,
    );
    scored.push({
      score,
      idx,
      cand: {
        externalId: d.externalId,
        target,
        title: d.title,
        subtitle,
        year: d.year ?? null,
        summary: d.summary && String(d.summary).trim() ? d.summary : null,
        coverUrl: d.coverUrl ?? null,
        syncedLyrics: null,
        plainLyrics: null,
      },
    });
  }
  scored.sort((a, b) => (b.score - a.score) || (a.idx - b.idx));
  return scored.slice(0, limit).map((s) => s.cand);
}

function musicCandidateFromDetail(target, detail) {
  if (!detail || !detail.title) return null;
  const isAlbum = target === 'music_album';
  return {
    externalId: detail.externalId,
    target,
    title: detail.title,
    subtitle: buildMusicSubtitle(target, detail.creators || [], detail.seriesOrAlbum || null, null, null),
    year: detail.year ?? null,
    summary: detail.summary ?? null,
    coverUrl: detail.coverUrl ?? null,
    syncedLyrics: isAlbum ? null : (detail.syncedLyrics ?? null),
    plainLyrics: isAlbum ? null : (detail.plainLyrics ?? null),
  };
}

function buildTaiheSignedParams(ctx, pairs, timestamp) {
  const map = new Map();
  for (const [k, v] of pairs) {
    map.set(String(k), String(v));
  }
  map.set('appid', TAIHE_APPID);
  map.set('timestamp', String(timestamp));

  const sortedKeys = Array.from(map.keys()).sort();
  const canonical = sortedKeys.map((k) => `${k}=${map.get(k)}`).join('&');
  const sign = ctx.crypto.md5(`${canonical}${TAIHE_SECRET}`);

  const out = {};
  for (const k of sortedKeys) {
    out[k] = map.get(k);
  }
  out.sign = sign;
  return out;
}

function currentUnixSecs() {
  return Math.floor(Date.now() / 1000);
}

function collectTaiheSingers(artists) {
  if (!Array.isArray(artists)) return [];
  const primary = [];
  const fallback = [];
  for (const a of artists) {
    if (!a || typeof a !== 'object') continue;
    const n = stripInlineHtml(unescapeMusicText(a.name || ''));
    if (!n) continue;
    const at = typeof a.artistType === 'number' ? a.artistType : 0;
    const atn = String(a.artistTypeName || '').trim();
    if ((at === 38 || atn === '歌手' || at === 0) && !primary.includes(n)) {
      primary.push(n);
    }
    if (!fallback.includes(n)) {
      fallback.push(n);
    }
  }
  return primary.length > 0 ? primary : fallback;
}

function extractTaiheCode(raw, prefix, urlMarker) {
  const trimmed = String(raw || '').trim();
  if (trimmed.length >= 8 && trimmed.startsWith(prefix) && /^\d+$/.test(trimmed.slice(1))) {
    return trimmed;
  }
  const idx = trimmed.indexOf(urlMarker);
  if (idx >= 0) {
    const after = trimmed.slice(idx + urlMarker.length);
    const m = /^[A-Za-z0-9]+/.exec(after);
    if (m && m[0].length >= 8 && m[0].startsWith(prefix)) {
      return m[0];
    }
  }
  return null;
}

function mapTaiheAlbumDetail(alb, externalId) {
  const titleStr = stripInlineHtml(unescapeMusicText(alb.title || ''));
  const title = titleStr || null;
  const creators = collectTaiheSingers(alb.artist);
  const [year, publishedDate] = parseYearAndDate(alb.releaseDate || '');
  const summary = stripHtmlToText(alb.introduce || '') || null;
  const genreStr = stripInlineHtml(alb.genre || '');
  const genres = genreStr ? [genreStr] : [];
  const language = stripInlineHtml(alb.lang || '') || null;
  const coverUrl = normalizeCoverUrl(alb.pic);
  const resolvedId = String(alb.albumAssetCode || '').trim() || externalId;

  return {
    externalId: resolvedId,
    target: 'music_album',
    title,
    seriesOrAlbum: title,
    creators,
    year,
    publishedDate,
    language,
    summary,
    genres,
    coverUrl,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function mapTaiheSongDetail(song, externalId, target, rawLrc) {
  const titleStr = stripInlineHtml(unescapeMusicText(song.title || ''));
  const title = titleStr || null;
  const creators = collectTaiheSingers(song.artist);
  const seriesOrAlbum = stripInlineHtml(unescapeMusicText(song.albumTitle || '')) || null;
  const [year, publishedDate] = parseYearAndDate(song.releaseDate || '');
  const trackNo = typeof song.sort === 'number' && song.sort > 0 ? Math.trunc(song.sort) : null;
  const genreStr = stripInlineHtml(song.genre || '');
  const genres = genreStr ? [genreStr] : [];
  const language = stripInlineHtml(song.lang || '') || null;
  const coverUrl = normalizeCoverUrl(song.pic);
  const [syncedLyrics, plainLyrics] = rawLrc
    ? normalizeLrcAndExtractPlain(rawLrc, null)
    : [null, null];
  const resolvedId =
    String(song.TSID || '').trim() || String(song.assetId || '').trim() || externalId;

  return {
    externalId: resolvedId,
    target,
    title,
    seriesOrAlbum,
    creators,
    year,
    publishedDate,
    language,
    trackOrEpisodeNumber: trackNo,
    genres,
    coverUrl,
    syncedLyrics,
    plainLyrics,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function fetchDetailImpl(ctx, req) {
  const id = String(req.externalId || '').trim();
  if (!id) throw new Error('empty 千千音乐 ID');
  const headers = resolveHeaders(ctx, req.creds);

  if (req.target === 'music_album') {
    const signed = buildTaiheSignedParams(ctx, [['albumAssetCode', id]], currentUnixSecs());
    let resp;
    try {
      resp = ctx.http.get(`${TAIHE_BASE_URL}/v1/album/info`, {
        headers,
        query: signed,
      });
    } catch (e) {
      throw new Error(`千千音乐 album detail failed: ${e && e.message ? e.message : e}`);
    }
    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid 千千音乐 album JSON: ${e && e.message ? e.message : e}`);
    }
    if (!env || !env.data) {
      throw new Error(`千千音乐 album '${id}' not found`);
    }
    return mapTaiheAlbumDetail(env.data, id);
  }

  const signed = buildTaiheSignedParams(ctx, [['TSID', id]], currentUnixSecs());
  let resp;
  try {
    resp = ctx.http.get(`${TAIHE_BASE_URL}/v1/song/info`, {
      headers,
      query: signed,
    });
  } catch (e) {
    throw new Error(`千千音乐 song detail failed: ${e && e.message ? e.message : e}`);
  }
  let env;
  try {
    env = resp.json();
  } catch (e) {
    throw new Error(`invalid 千千音乐 song JSON: ${e && e.message ? e.message : e}`);
  }
  const song = env && Array.isArray(env.data) ? env.data[0] : null;
  if (!song) {
    throw new Error(`千千音乐 song '${id}' not found`);
  }

  let lrcRaw = null;
  const lrcUrl = normalizeCoverUrl(song.lyric);
  if (lrcUrl) {
    try {
      const r = ctx.http.get(lrcUrl, {
        headers: resolveLrcHeaders(ctx, req.creds),
      });
      if (r && r.ok && r.text) {
        lrcRaw = r.text;
      }
    } catch (_e) {
      lrcRaw = null;
    }
  }

  return mapTaiheSongDetail(song, id, req.target, lrcRaw);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '太合千千音乐（原百度音乐）免登录公开曲库（提供海蝶/太合厂牌流行、民谣、OST 单曲专辑与标准 LRC 歌词）',
  website: 'https://music.91q.com',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';

    const directCode = isAlbum
      ? extractTaiheCode(query.keyword, 'P', 'album/')
      : extractTaiheCode(query.keyword, 'T', 'song/');
    if (directCode) {
      try {
        const detail = fetchDetailImpl(ctx, {
          externalId: directCode,
          target,
          locale: 'zh-CN',
          creds: query.creds,
        });
        const cand = musicCandidateFromDetail(target, detail);
        if (cand) return [cand];
      } catch (_e) {
        // fallback to search
      }
    }

    const searchKw = buildMusicSearchKeyword(query);
    if (!searchKw) return [];

    const headers = resolveHeaders(ctx, query.creds);
    const searchType = isAlbum ? '0' : '1';
    const signed = buildTaiheSignedParams(
      ctx,
      [
        ['pageNo', '1'],
        ['pageSize', '20'],
        ['type', searchType],
        ['word', searchKw],
      ],
      currentUnixSecs(),
    );

    let resp;
    try {
      resp = ctx.http.get(`${TAIHE_BASE_URL}/v1/search`, {
        headers,
        query: signed,
      });
    } catch (e) {
      throw new Error(`千千音乐 search failed: ${e && e.message ? e.message : e}`);
    }

    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid 千千音乐 search JSON: ${e && e.message ? e.message : e}`);
    }
    if (!env || !env.state || !env.data) return [];

    if (isAlbum) {
      const list = Array.isArray(env.data.typeAlbum) ? env.data.typeAlbum : [];
      const drafts = list.map((alb) => {
        const title = stripInlineHtml(unescapeMusicText(alb.title || ''));
        const artists = collectTaiheSingers(alb.artist);
        const [year] = parseYearAndDate(alb.releaseDate || '');
        const sumStr = stripInlineHtml(alb.introduce || '');
        const trackCount = Array.isArray(alb.trackList) ? alb.trackList.length : 0;
        return {
          externalId: String(alb.albumAssetCode || '').trim(),
          title,
          artists,
          year,
          summary: sumStr || null,
          coverUrl: normalizeCoverUrl(alb.pic),
          popularityVotes: trackCount * 15,
        };
      });
      return rankMusicCandidates(target, query, drafts, 15);
    }

    const list = Array.isArray(env.data.typeTrack) ? env.data.typeTrack : [];
    const drafts = list.map((item) => {
      const tsid = String(item.TSID || '').trim() || String(item.assetId || '').trim();
      const title = stripInlineHtml(unescapeMusicText(item.title || ''));
      const artists = collectTaiheSingers(item.artist);
      const albStr = stripInlineHtml(unescapeMusicText(item.albumTitle || ''));
      const [year] = parseYearAndDate(item.releaseDate || '');
      const durationSecs =
        typeof item.duration === 'number' && item.duration > 0 ? Math.trunc(item.duration) : null;
      return {
        externalId: tsid,
        title,
        artists,
        album: albStr || null,
        year,
        durationSecs,
        coverUrl: normalizeCoverUrl(item.pic),
      };
    });

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'netease';
const PROVIDER_NAME = '网易云音乐';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const SEARCH_URL = 'https://music.163.com/api/cloudsearch/pc';
const SONG_DETAIL_URL = 'https://music.163.com/api/song/detail/';
const LYRIC_URL = 'https://music.163.com/api/song/lyric';
const ALBUM_V1_PREFIX = 'https://interface.music.163.com/api/v1/album/';
const ALBUM_FALLBACK_PREFIX = 'https://music.163.com/api/album/';
const NE_REFERER = 'https://music.163.com/';
const NE_COOKIE = 'os=pc; appver=2.9.7';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_LRC_TIME_TAG = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
const RE_LRC_META_LINE =
  /^\[(ti|ar|al|by|offset|kana|total|sign|qq|hash|id|language|uche|ve):[^\]]*\]\s*$/i;

function resolveHeaders(ctx, creds, extra) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DESKTOP_BROWSER_UA;
  return Object.assign(
    {
      'User-Agent': ua,
      Referer: NE_REFERER,
      Cookie: NE_COOKIE,
    },
    extra || {},
  );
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

function extractNumericIdFromQuery(raw, urlMarkers) {
  const trimmed = String(raw || '').trim();
  if (trimmed.length >= 4 && trimmed.length <= 22 && /^\d+$/.test(trimmed)) {
    return trimmed;
  }
  for (const marker of urlMarkers) {
    const idx = trimmed.indexOf(marker);
    if (idx >= 0) {
      const after = trimmed.slice(idx + marker.length);
      const m = /^\d+/.exec(after);
      if (m && m[0].length >= 4) {
        return m[0];
      }
    }
  }
  return null;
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

function parseEpochMsYearAndDate(ms) {
  if (typeof ms !== 'number' || !Number.isFinite(ms) || ms <= 0) {
    return [null, null];
  }
  const secs = ms > 100_000_000_000 ? Math.floor(ms / 1000) : Math.trunc(ms);
  const d = new Date((secs + 8 * 3600) * 1000);
  const y = d.getUTCFullYear();
  if (!Number.isFinite(y) || y < 1900 || y > 2100) {
    return [null, null];
  }
  const m = String(d.getUTCMonth() + 1).padStart(2, '0');
  const day = String(d.getUTCDate()).padStart(2, '0');
  return [y, `${String(y).padStart(4, '0')}-${m}-${day}`];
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
  if (isInstrumentalOrPlaceholder(decoded)) {
    return [null, null];
  }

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
      if (b && b !== '//' && b !== '/') {
        transTimed.push([ms, body]);
      }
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
  if (artists && artists.length > 0) {
    sub.push(artists.join(' / '));
  }
  if (target === 'music_album') {
    if (songCount && songCount > 0) {
      sub.push(`${songCount} 首`);
    }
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

function upgradeNeteaseCover(raw, size) {
  const base = normalizeCoverUrl(raw);
  if (!base) return null;
  const qIdx = base.indexOf('?');
  const clean = qIdx >= 0 ? base.slice(0, qIdx) : base;
  return `${clean}?param=${size}y${size}`;
}

function collectNeArtists(primary, fallback, single) {
  const out = [];
  const src = Array.isArray(primary) && primary.length > 0
    ? primary
    : (Array.isArray(fallback) ? fallback : []);
  for (const a of src) {
    if (!a || typeof a.name !== 'string') continue;
    const n = stripInlineHtml(unescapeMusicText(a.name));
    if (n && !out.includes(n)) out.push(n);
  }
  if (out.length === 0 && single && typeof single.name === 'string') {
    const n = stripInlineHtml(unescapeMusicText(single.name));
    if (n) out.push(n);
  }
  return out;
}

function parseDiscNumber(cdOrDisc) {
  if (typeof cdOrDisc !== 'string') return null;
  const raw = cdOrDisc.trim();
  if (!raw) return null;
  const n = Number.parseInt(raw, 10);
  return Number.isFinite(n) && n > 0 ? n : null;
}

function mapNeteaseSongDetail(song, externalId, target, lyricEnv) {
  const rawTitle = stripInlineHtml(unescapeMusicText(song.name || ''));
  const title = rawTitle || null;
  const creators = collectNeArtists(song.artists, song.ar, null);
  const alb = song.album || song.al || null;
  const albName = alb ? stripInlineHtml(unescapeMusicText(alb.name || '')) : '';
  const seriesOrAlbum = albName || null;
  const compRaw = alb && typeof alb.company === 'string'
    ? stripInlineHtml(unescapeMusicText(alb.company))
    : '';
  const publisherOrStudio = compRaw || null;

  const songPub = typeof song.publishTime === 'number' && song.publishTime !== 0 ? song.publishTime : null;
  const albPub = alb && typeof alb.publishTime === 'number' && alb.publishTime !== 0 ? alb.publishTime : null;
  const pubMs = songPub ?? albPub;
  const [year, publishedDate] = pubMs != null ? parseEpochMsYearAndDate(pubMs) : [null, null];

  const coverUrl = upgradeNeteaseCover(alb && alb.picUrl, 1000);
  const trackNo = typeof song.no === 'number' && song.no > 0 ? Math.trunc(song.no) : null;
  const discNo = parseDiscNumber(song.disc ?? song.cd);

  let syncedLyrics = null;
  let plainLyrics = null;
  if (lyricEnv && lyricEnv.lrc && typeof lyricEnv.lrc.lyric === 'string') {
    const trans = lyricEnv.tlyric && typeof lyricEnv.tlyric.lyric === 'string'
      ? lyricEnv.tlyric.lyric
      : null;
    [syncedLyrics, plainLyrics] = normalizeLrcAndExtractPlain(lyricEnv.lrc.lyric, trans);
  }

  const resolvedId = typeof song.id === 'number' && song.id > 0 ? String(song.id) : externalId;

  return {
    externalId: resolvedId,
    target,
    title,
    seriesOrAlbum,
    creators,
    publisherOrStudio,
    year,
    publishedDate,
    trackOrEpisodeNumber: trackNo,
    discOrSeasonNumber: discNo,
    coverUrl,
    syncedLyrics,
    plainLyrics,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function mapNeteaseAlbumDetail(alb, externalId) {
  const rawTitle = stripInlineHtml(unescapeMusicText(alb.name || ''));
  const title = rawTitle || null;
  const creators = collectNeArtists(alb.artists, [], alb.artist || null);
  const compRaw = typeof alb.company === 'string'
    ? stripInlineHtml(unescapeMusicText(alb.company))
    : '';
  const publisherOrStudio = compRaw || null;
  const [year, publishedDate] =
    typeof alb.publishTime === 'number' ? parseEpochMsYearAndDate(alb.publishTime) : [null, null];
  const summaryRaw = typeof alb.description === 'string' ? stripHtmlToText(alb.description) : '';
  const summary = summaryRaw || null;
  const tags = typeof alb.tags === 'string'
    ? alb.tags
        .split(/[,，;；]/)
        .map((s) => stripInlineHtml(s))
        .filter(Boolean)
    : [];
  const subType = typeof alb.subType === 'string' ? stripInlineHtml(alb.subType) : '';
  const genres = subType ? [subType] : [];
  const coverUrl = upgradeNeteaseCover(alb.picUrl, 1000);
  const resolvedId = typeof alb.id === 'number' && alb.id > 0 ? String(alb.id) : externalId;

  return {
    externalId: resolvedId,
    target: 'music_album',
    title,
    seriesOrAlbum: title,
    creators,
    publisherOrStudio,
    year,
    publishedDate,
    summary,
    genres,
    tags,
    coverUrl,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function fetchDetailImpl(ctx, req) {
  const id = String(req.externalId || '').trim();
  if (!id || !/^\d+$/.test(id)) {
    throw new Error(`invalid 网易云音乐 ID '${id}'`);
  }
  const headers = resolveHeaders(ctx, req.creds);

  if (req.target === 'music_album') {
    let resp;
    try {
      resp = ctx.http.get(`${ALBUM_V1_PREFIX}${id}`, { headers });
    } catch (e) {
      throw new Error(`网易云音乐 album detail failed: ${e && e.message ? e.message : e}`);
    }
    try {
      const env = resp.json();
      if (env && env.code === 200 && env.album) {
        return mapNeteaseAlbumDetail(env.album, id);
      }
    } catch (_e) {
      // fallback below
    }

    let respFb;
    try {
      respFb = ctx.http.get(`${ALBUM_FALLBACK_PREFIX}${id}`, { headers });
    } catch (e) {
      throw new Error(`网易云音乐 album fallback failed: ${e && e.message ? e.message : e}`);
    }
    let envFb;
    try {
      envFb = respFb.json();
    } catch (e) {
      throw new Error(`invalid 网易云音乐 album JSON: ${e && e.message ? e.message : e}`);
    }
    if (!envFb || !envFb.album) {
      throw new Error(`网易云音乐 album '${id}' not found`);
    }
    return mapNeteaseAlbumDetail(envFb.album, id);
  }

  let detailResp;
  try {
    detailResp = ctx.http.get(SONG_DETAIL_URL, {
      headers,
      query: { id, ids: `[${id}]` },
    });
  } catch (e) {
    throw new Error(`网易云音乐 song detail failed: ${e && e.message ? e.message : e}`);
  }
  let detailEnv;
  try {
    detailEnv = detailResp.json();
  } catch (e) {
    throw new Error(`invalid 网易云音乐 song JSON: ${e && e.message ? e.message : e}`);
  }
  const song = detailEnv && Array.isArray(detailEnv.songs) ? detailEnv.songs[0] : null;
  if (!song) {
    throw new Error(`网易云音乐 song '${id}' not found`);
  }

  let lyricEnv = null;
  try {
    const lyricResp = ctx.http.get(LYRIC_URL, {
      headers,
      query: { id, lv: '1', kv: '1', tv: '-1' },
    });
    if (lyricResp.ok) {
      lyricEnv = lyricResp.json();
    }
  } catch (_e) {
    lyricEnv = null;
  }

  return mapNeteaseSongDetail(song, id, req.target, lyricEnv);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '网易云音乐免登录公开接口（支持独立音乐人/二次元/流行单曲、专辑、1000px 封面与双语 LRC 歌词）',
  website: 'https://music.163.com',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';

    const urlMarkers = isAlbum ? ['album?id=', 'album/'] : ['song?id=', 'song/'];
    const rawKw = String(query.keyword || '');
    const directId = extractNumericIdFromQuery(rawKw, urlMarkers);
    if (directId && (rawKw.includes('163.com') || rawKw.trim().length >= 6)) {
      try {
        const detail = fetchDetailImpl(ctx, {
          externalId: directId,
          target,
          locale: 'zh-CN',
          creds: query.creds,
        });
        const cand = musicCandidateFromDetail(target, detail);
        if (cand) return [cand];
      } catch (_e) {
        // fallback to keyword search
      }
    }

    const searchKw = buildMusicSearchKeyword(query);
    if (!searchKw) return [];

    const headers = resolveHeaders(ctx, query.creds);
    const searchType = isAlbum ? '10' : '1';

    let resp;
    try {
      resp = ctx.http.post(SEARCH_URL, {
        headers,
        form: {
          s: searchKw,
          type: searchType,
          offset: '0',
          limit: '20',
        },
      });
    } catch (e) {
      throw new Error(`网易云音乐 search failed: ${e && e.message ? e.message : e}`);
    }

    if (!resp.ok) {
      throw new Error(`网易云音乐 search returned HTTP ${resp.status}`);
    }

    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid 网易云音乐 search JSON: ${e && e.message ? e.message : e}`);
    }

    if (!env || env.code !== 200 || !env.result) {
      return [];
    }

    if (isAlbum) {
      const albums = Array.isArray(env.result.albums) ? env.result.albums : [];
      const drafts = [];
      for (const alb of albums) {
        if (!alb || typeof alb.id !== 'number' || alb.id <= 0) continue;
        const title = stripInlineHtml(unescapeMusicText(alb.name || ''));
        const artists = collectNeArtists(alb.artists, [], alb.artist || null);
        const [year] =
          typeof alb.publishTime === 'number'
            ? parseEpochMsYearAndDate(alb.publishTime)
            : [null, null];
        const songCount = typeof alb.size === 'number' && alb.size > 0 ? Math.trunc(alb.size) : null;
        const comp = typeof alb.company === 'string' ? stripInlineHtml(alb.company) : '';
        drafts.push({
          externalId: String(alb.id),
          title,
          artists,
          year,
          songCount,
          summary: comp || null,
          coverUrl: upgradeNeteaseCover(alb.picUrl, 500),
          popularityVotes: (songCount || 0) * 15,
        });
      }
      return rankMusicCandidates(target, query, drafts, 15);
    }

    const songs = Array.isArray(env.result.songs) ? env.result.songs : [];
    const drafts = [];
    for (const song of songs) {
      if (!song || typeof song.id !== 'number' || song.id <= 0) continue;
      const title = stripInlineHtml(unescapeMusicText(song.name || ''));
      const artists = collectNeArtists(song.ar, song.artists, null);
      const alb = song.al || song.album || null;
      const albumName = alb ? stripInlineHtml(unescapeMusicText(alb.name || '')) : '';
      const songPub =
        typeof song.publishTime === 'number' && song.publishTime !== 0 ? song.publishTime : null;
      const albPub =
        alb && typeof alb.publishTime === 'number' && alb.publishTime !== 0
          ? alb.publishTime
          : null;
      const pubMs = songPub ?? albPub;
      const [year] = pubMs != null ? parseEpochMsYearAndDate(pubMs) : [null, null];
      const durMs = song.dt ?? song.duration;
      const durationSecs = typeof durMs === 'number' && durMs > 0 ? Math.floor(durMs / 1000) : null;
      const pop = typeof song.pop === 'number' && song.pop > 0 ? Math.floor(song.pop) : 0;
      drafts.push({
        externalId: String(song.id),
        title,
        artists,
        album: albumName || null,
        year,
        durationSecs,
        coverUrl: upgradeNeteaseCover(alb && alb.picUrl, 500),
        popularityVotes: pop * 25,
      });
    }

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

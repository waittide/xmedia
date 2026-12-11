/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'migu';
const PROVIDER_NAME = '咪咕音乐';
const DEFAULT_TOOL_UA = 'xmedia/0.1.0 (https://github.com/xmedia-org/xmedia)';

const MIGU_SEARCH_URL = 'https://pd.musicapp.migu.cn/MIGUM3.0/v1.0/content/search_all.do';
const MIGU_RESOURCE_URL = 'https://c.musicapp.migu.cn/MIGUM2.0/v1.0/content/resourceinfo.do';
const MIGU_UA = 'okhttp/3.12.0';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_DATE_YMD = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/;
const RE_YEAR_ONLY = /\b((?:19|20)\d{2})\b/;
const RE_LRC_TIME_TAG = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
const RE_LRC_META_LINE =
  /^\[(ti|ar|al|by|offset|kana|total|sign|qq|hash|id|language|uche|ve):[^\]]*\]\s*$/i;

function miguApiHeaders() {
  return { 'User-Agent': MIGU_UA };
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
      if (m && m[0].length >= 4) return m[0];
    }
  }
  return null;
}

function splitMusicArtists(raw) {
  const cleaned = stripInlineHtml(unescapeMusicText(raw || ''));
  if (!cleaned) return [];
  const normalized = cleaned.replaceAll(' / ', '、').replaceAll('；', '、');
  const out = [];
  for (const seg of normalized.split(/[、&]/)) {
    const name = seg.trim();
    if (name && !out.some((e) => e.toLowerCase() === name.toLowerCase())) {
      out.push(name);
    }
  }
  if (out.length === 0) out.push(cleaned);
  return out;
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

function pickBestMiguCover(items) {
  if (!Array.isArray(items) || items.length === 0) return null;
  for (const pref of ['03', '02', '01']) {
    const found = items.find((it) => it && String(it.imgSizeType || '').trim() === pref);
    if (found) {
      const raw = String(found.img || '').trim() ? found.img : (found.webpImg || '');
      const u = normalizeCoverUrl(raw);
      if (u) return u;
    }
  }
  for (const it of items) {
    if (!it) continue;
    const raw = String(it.img || '').trim() ? it.img : (it.webpImg || '');
    const u = normalizeCoverUrl(raw);
    if (u) return u;
  }
  return null;
}

function parsePositiveU32(val) {
  if (typeof val === 'number' && Number.isFinite(val) && val > 0) {
    return Math.trunc(val);
  }
  if (typeof val === 'string') {
    const n = Number.parseInt(val.trim(), 10);
    if (Number.isFinite(n) && n > 0) return n;
  }
  return null;
}

function parseMiguExternalId(raw) {
  const trimmed = String(raw || '').trim();
  const idx = trimmed.indexOf(':');
  if (idx >= 0) {
    const s = trimmed.slice(0, idx).trim();
    const a = trimmed.slice(idx + 1).trim();
    return [s, a && a !== '0' ? a : null];
  }
  return [trimmed, null];
}

function mapMiguAlbumDetail(alb, externalId) {
  const titleStr = stripInlineHtml(unescapeMusicText(alb.title || ''));
  const title = titleStr || null;
  const creators = splitMusicArtists(alb.singer || '');
  const dateRaw = String(alb.publishDate || '').trim() ? alb.publishDate : (alb.publishTime || '');
  const [year, publishedDate] = parseYearAndDate(dateRaw);
  const compRaw = String(alb.publishCompany || '').trim()
    ? alb.publishCompany
    : (alb.publishCorp || '');
  const pubStr = stripInlineHtml(unescapeMusicText(compRaw));
  const publisherOrStudio = pubStr || null;
  const langStr = stripInlineHtml(alb.language || '');
  const language = langStr || null;
  const sumStr = stripHtmlToText(alb.summary || '');
  const summary = sumStr || null;
  const coverUrl = pickBestMiguCover(alb.imgItems);
  const resolvedId = String(alb.albumId || '').trim() || externalId;

  return {
    externalId: resolvedId,
    target: 'music_album',
    title,
    seriesOrAlbum: title,
    creators,
    publisherOrStudio,
    year,
    publishedDate,
    language,
    summary,
    coverUrl,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function mapMiguSongDetail(externalId, target, song, albumOpt, rawLrc) {
  const titleStr = stripInlineHtml(unescapeMusicText(song.songName || ''));
  const title = titleStr || null;
  let creators = splitMusicArtists(song.singer || '');
  if (creators.length === 0 && albumOpt) {
    creators = splitMusicArtists(albumOpt.singer || '');
  }

  let seriesOrAlbum = stripInlineHtml(unescapeMusicText(song.album || '')) || null;
  if (!seriesOrAlbum && albumOpt) {
    seriesOrAlbum = stripInlineHtml(unescapeMusicText(albumOpt.title || '')) || null;
  }

  const [year, publishedDate] = albumOpt
    ? parseYearAndDate(
        String(albumOpt.publishDate || '').trim()
          ? albumOpt.publishDate
          : (albumOpt.publishTime || ''),
      )
    : [null, null];

  let publisherOrStudio = null;
  if (albumOpt) {
    const raw = String(albumOpt.publishCompany || '').trim()
      ? albumOpt.publishCompany
      : (albumOpt.publishCorp || '');
    publisherOrStudio = stripInlineHtml(unescapeMusicText(raw)) || null;
  }

  const language = albumOpt ? (stripInlineHtml(albumOpt.language || '') || null) : null;
  const trackNo = parsePositiveU32(song.trackNumber);
  const discNo = parsePositiveU32(song.disc);
  const summary = stripHtmlToText(song.songDescs || '') || null;

  const coverUrl =
    pickBestMiguCover(song.albumImgs) || (albumOpt && pickBestMiguCover(albumOpt.imgItems)) || null;

  const [syncedLyrics, plainLyrics] = rawLrc
    ? normalizeLrcAndExtractPlain(rawLrc, null)
    : [null, null];

  return {
    externalId,
    target,
    title,
    seriesOrAlbum,
    creators,
    publisherOrStudio,
    year,
    publishedDate,
    language,
    trackOrEpisodeNumber: trackNo,
    discOrSeasonNumber: discNo,
    summary,
    coverUrl,
    syncedLyrics,
    plainLyrics,
    externalIds: { [PROVIDER_ID]: externalId },
  };
}

function fetchDetailImpl(ctx, req) {
  if (req.target === 'music_album') {
    const id = String(req.externalId || '').trim();
    if (!id) throw new Error('empty 咪咕音乐 album ID');
    let resp;
    try {
      resp = ctx.http.get(MIGU_RESOURCE_URL, {
        headers: miguApiHeaders(),
        query: {
          needSimple: '00',
          resourceId: id,
          resourceType: '2003',
        },
      });
    } catch (e) {
      throw new Error(`咪咕音乐 album detail failed: ${e && e.message ? e.message : e}`);
    }
    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid 咪咕音乐 album JSON: ${e && e.message ? e.message : e}`);
    }
    const alb = env && Array.isArray(env.resource) ? env.resource[0] : null;
    if (!alb) throw new Error(`咪咕音乐 album '${id}' not found`);
    return mapMiguAlbumDetail(alb, id);
  }

  const [songId, hintedAlbumId] = parseMiguExternalId(req.externalId);
  if (!songId) throw new Error('empty 咪咕音乐 song ID');

  let resp;
  try {
    resp = ctx.http.get(MIGU_RESOURCE_URL, {
      headers: miguApiHeaders(),
      query: {
        needSimple: '00',
        resourceId: songId,
        resourceType: '2',
      },
    });
  } catch (e) {
    throw new Error(`咪咕音乐 song detail failed: ${e && e.message ? e.message : e}`);
  }
  let env;
  try {
    env = resp.json();
  } catch (e) {
    throw new Error(`invalid 咪咕音乐 song JSON: ${e && e.message ? e.message : e}`);
  }
  const song = env && Array.isArray(env.resource) ? env.resource[0] : null;
  if (!song) throw new Error(`咪咕音乐 song '${songId}' not found`);

  const songAlbumId = String(song.albumId || '').trim();
  const resolvedAlbumId = songAlbumId && songAlbumId !== '0' ? songAlbumId : hintedAlbumId;

  let albumOpt = null;
  if (req.target !== 'lyrics' && resolvedAlbumId) {
    try {
      const r = ctx.http.get(MIGU_RESOURCE_URL, {
        headers: miguApiHeaders(),
        query: {
          needSimple: '00',
          resourceId: resolvedAlbumId,
          resourceType: '2003',
        },
      });
      const albEnv = r.json();
      if (albEnv && Array.isArray(albEnv.resource) && albEnv.resource.length > 0) {
        albumOpt = albEnv.resource[0];
      }
    } catch (_e) {
      albumOpt = null;
    }
  }

  let lrcRaw = null;
  const lrcUrl = normalizeCoverUrl(song.lrcUrl);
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

  return mapMiguSongDetail(req.externalId, req.target, song, albumOpt, lrcRaw);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '中国移动咪咕音乐免登录公开曲库（擅长华语港台经典老唱片、原版专辑归属、高清 WebP 封面与标准 LRC 歌词）',
  website: 'https://music.migu.cn',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';
    const rawKw = String(query.keyword || '');

    const urlMarkers = isAlbum ? ['music/album/', 'albumId='] : ['music/song/', 'songId='];
    const directId = extractNumericIdFromQuery(rawKw, urlMarkers);
    if (directId && (rawKw.includes('migu.cn') || rawKw.trim().length >= 6)) {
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
        // fallback to search
      }
    }

    const searchKw = buildMusicSearchKeyword(query);
    if (!searchKw) return [];

    const switchJson = isAlbum ? '{"song":0,"album":1}' : '{"song":1,"album":0}';
    let resp;
    try {
      resp = ctx.http.get(MIGU_SEARCH_URL, {
        headers: miguApiHeaders(),
        query: {
          ua: 'Android_migu',
          version: '5.0.1',
          text: searchKw,
          pageNo: '1',
          pageSize: '20',
          searchSwitch: switchJson,
        },
      });
    } catch (e) {
      throw new Error(`咪咕音乐 search failed: ${e && e.message ? e.message : e}`);
    }

    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid 咪咕音乐 search JSON: ${e && e.message ? e.message : e}`);
    }
    if (!env || env.code !== '000000') return [];

    if (isAlbum) {
      const list =
        env.albumResultData && Array.isArray(env.albumResultData.result)
          ? env.albumResultData.result
          : [];
      const drafts = list.map((alb) => {
        const title = stripInlineHtml(unescapeMusicText(alb.name || ''));
        const artists = splitMusicArtists(alb.singer || '');
        const [year] = parseYearAndDate(alb.publishDate || '');
        return {
          externalId: String(alb.id || '').trim(),
          title,
          artists,
          year,
          coverUrl: pickBestMiguCover(alb.imgItems),
        };
      });
      return rankMusicCandidates(target, query, drafts, 15);
    }

    const list =
      env.songResultData && Array.isArray(env.songResultData.result)
        ? env.songResultData.result
        : [];
    const drafts = [];
    for (const item of list) {
      if (!item || typeof item !== 'object') continue;
      const sid = String(item.id || '').trim();
      if (!sid) continue;
      const title = stripInlineHtml(unescapeMusicText(item.name || ''));
      const artists = Array.isArray(item.singers)
        ? item.singers
            .map((s) => stripInlineHtml(unescapeMusicText((s && s.name) || '')))
            .filter(Boolean)
        : [];
      const firstAlbum = Array.isArray(item.albums) ? item.albums[0] : null;
      const albumStr = firstAlbum
        ? stripInlineHtml(unescapeMusicText(firstAlbum.name || ''))
        : '';
      const aid = firstAlbum ? String(firstAlbum.id || '').trim() : '';
      const extId = aid ? `${sid}:${aid}` : sid;
      const tags = Array.isArray(item.tags) ? item.tags.filter(Boolean) : [];
      drafts.push({
        externalId: extId,
        title,
        artists,
        album: albumStr || null,
        summary: tags.length > 0 ? tags.join(' · ') : null,
        coverUrl: pickBestMiguCover(item.imgItems),
      });
    }

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

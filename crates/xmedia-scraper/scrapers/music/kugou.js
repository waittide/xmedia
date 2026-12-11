/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'kugou';
const PROVIDER_NAME = '酷狗音乐';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const KG_SONG_SEARCH_URL = 'https://mobilecdn.kugou.com/api/v3/search/song';
const KG_ALBUM_SEARCH_URL = 'https://mobilecdn.kugou.com/api/v3/search/album';
const KG_ALBUM_INFO_URL = 'https://mobilecdn.kugou.com/api/v3/album/info';
const KG_ALBUM_SONG_URL = 'https://mobilecdn.kugou.com/api/v3/album/song';
const KG_SONG_INFO_URL = 'https://m.kugou.com/app/i/getSongInfo.php';
const KG_LYRIC_SEARCH_URL = 'https://krcs.kugou.com/search';
const KG_LYRIC_DOWNLOAD_URL = 'https://lyrics.kugou.com/download';

const RE_BLOCK_BREAKS = /<(?:br\s*\/?|\/p|\/div|\/li)\s*>/gi;
const RE_ANY_TAG = /<[^>]+>/g;
const RE_NUMERIC_ENTITY = /&#(x[0-9a-fA-F]+|\d+);/g;
const RE_DATE_YMD = /\b((?:19|20)\d{2})[-/.](\d{1,2})[-/.](\d{1,2})\b/;
const RE_YEAR_ONLY = /\b((?:19|20)\d{2})\b/;
const RE_LRC_TIME_TAG = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
const RE_LRC_META_LINE =
  /^\[(ti|ar|al|by|offset|kana|total|sign|qq|hash|id|language|uche|ve):[^\]]*\]\s*$/i;
const RE_JSONP = /^[A-Za-z_$][A-Za-z0-9_$.]*\s*\(([\s\S]*)\)\s*;?$/;

function resolveHeaders(ctx, creds, extra) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DESKTOP_BROWSER_UA;
  return Object.assign({ 'User-Agent': ua }, extra || {});
}

function parseJsonOrJsonp(rawText) {
  const trimmed = String(rawText || '').replace(/^\uFEFF/, '').trim();
  if (!trimmed) throw new Error('empty JSON response');
  try {
    return JSON.parse(trimmed);
  } catch (firstErr) {
    const m = RE_JSONP.exec(trimmed);
    if (m && m[1]) {
      return JSON.parse(m[1].trim());
    }
    throw firstErr;
  }
}

function decodeBase64Utf8(ctx, raw) {
  if (typeof raw !== 'string') return null;
  const compact = raw.replace(/\s+/g, '');
  if (!compact) return null;
  try {
    const text = ctx.crypto.base64Decode(compact);
    return text && text.trim() ? text : null;
  } catch (_e) {
    return null;
  }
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

function jsonValToId(v) {
  if (typeof v === 'string') {
    const t = v.trim();
    return t && t !== '0' ? t : null;
  }
  if (typeof v === 'number' && Number.isFinite(v)) {
    const s = String(v);
    return s !== '0' ? s : null;
  }
  return null;
}

function upgradeKugouCover(raw, size) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return null;
  return normalizeCoverUrl(trimmed.replaceAll('{size}', size));
}

function parseKugouExternalId(raw) {
  const trimmed = String(raw || '').trim();
  const idx = trimmed.indexOf(':');
  if (idx >= 0) {
    const h = trimmed.slice(0, idx).trim();
    const a = trimmed.slice(idx + 1).trim();
    return [h, a && a !== '0' ? a : null];
  }
  return [trimmed, null];
}

function extractKugouDirectHash(raw) {
  const t = String(raw || '').trim();
  if (t.length === 32 && /^[0-9a-fA-F]{32}$/.test(t)) {
    return t.toLowerCase();
  }
  const idx = t.toLowerCase().indexOf('hash=');
  if (idx >= 0) {
    const after = t.slice(idx + 5);
    const m = /^[0-9a-fA-F]+/.exec(after);
    if (m && m[0].length === 32) return m[0].toLowerCase();
  }
  return null;
}

function mapKugouAlbumDetail(alb, externalId) {
  const titleStr = stripInlineHtml(unescapeMusicText(alb.albumname || ''));
  const title = titleStr || null;
  const creators = splitMusicArtists(alb.singername || '');
  const [year, publishedDate] = parseYearAndDate(alb.publishtime || '');
  const pubStr = typeof alb.company === 'string'
    ? stripInlineHtml(unescapeMusicText(alb.company))
    : '';
  const publisherOrStudio = pubStr || null;
  const introStr = typeof alb.intro === 'string'
    ? stripHtmlToText(alb.intro.trim().replace(/^"+|"+$/g, ''))
    : '';
  const summary = introStr || null;
  const coverUrl = upgradeKugouCover(alb.imgurl, '1000');
  const resolvedId = jsonValToId(alb.albumid) || externalId;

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
    coverUrl,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function mapKugouSongDetail(externalId, target, playInfo, albumInfo, trackNumber, lrcContent) {
  const titleStr = stripInlineHtml(unescapeMusicText((playInfo && playInfo.songName) || ''));
  const title = titleStr || null;
  let creators = splitMusicArtists((playInfo && playInfo.singerName) || '');
  if (creators.length === 0 && albumInfo) {
    creators = splitMusicArtists(albumInfo.singername || '');
  }

  const seriesOrAlbum = albumInfo
    ? (stripInlineHtml(unescapeMusicText(albumInfo.albumname || '')) || null)
    : null;
  const [year, publishedDate] = albumInfo
    ? parseYearAndDate(albumInfo.publishtime || '')
    : [null, null];
  const publisherOrStudio =
    albumInfo && typeof albumInfo.company === 'string'
      ? (stripInlineHtml(unescapeMusicText(albumInfo.company)) || null)
      : null;

  const coverUrl =
    (albumInfo && upgradeKugouCover(albumInfo.imgurl, '1000')) ||
    upgradeKugouCover(playInfo && playInfo.album_img, '1000') ||
    upgradeKugouCover(playInfo && playInfo.imgUrl, '400');

  const [syncedLyrics, plainLyrics] = lrcContent
    ? normalizeLrcAndExtractPlain(lrcContent, null)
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
    trackOrEpisodeNumber: trackNumber,
    coverUrl,
    syncedLyrics,
    plainLyrics,
    externalIds: { [PROVIDER_ID]: externalId },
  };
}

function fetchKugouLyricText(ctx, headers, hash) {
  try {
    const resp = ctx.http.get(KG_LYRIC_SEARCH_URL, {
      headers,
      query: {
        ver: '1',
        man: 'yes',
        client: 'mobi',
        keyword: '',
        duration: '',
        hash,
        album_audio_id: '',
      },
    });
    const searchData = parseJsonOrJsonp(resp.text);
    const cand =
      searchData && Array.isArray(searchData.candidates) ? searchData.candidates[0] : null;
    if (!cand) return null;
    const candId = jsonValToId(cand.id);
    const accesskey = String(cand.accesskey || '').trim();
    if (!candId || !accesskey) return null;

    const dlResp = ctx.http.get(KG_LYRIC_DOWNLOAD_URL, {
      headers,
      query: {
        ver: '1',
        client: 'pc',
        id: candId,
        accesskey,
        fmt: 'lrc',
        charset: 'utf8',
      },
    });
    const dlData = parseJsonOrJsonp(dlResp.text);
    if (!dlData || typeof dlData.content !== 'string') return null;
    return decodeBase64Utf8(ctx, dlData.content);
  } catch (_e) {
    return null;
  }
}

function fetchDetailImpl(ctx, req) {
  const headers = resolveHeaders(ctx, req.creds);

  if (req.target === 'music_album') {
    const albId = String(req.externalId || '').trim();
    let resp;
    try {
      resp = ctx.http.get(KG_ALBUM_INFO_URL, {
        headers,
        query: { albumid: albId },
      });
    } catch (e) {
      throw new Error(`酷狗音乐 album detail failed: ${e && e.message ? e.message : e}`);
    }
    let env;
    try {
      env = parseJsonOrJsonp(resp.text);
    } catch (e) {
      throw new Error(`invalid 酷狗音乐 album detail JSON: ${e && e.message ? e.message : e}`);
    }
    if (!env || !env.data) {
      throw new Error(`酷狗音乐 album '${albId}' not found`);
    }
    return mapKugouAlbumDetail(env.data, albId);
  }

  const [hash, hintedAlbumId] = parseKugouExternalId(req.externalId);
  if (!hash) throw new Error('empty 酷狗音乐 song hash');

  let playInfo = {};
  try {
    const playResp = ctx.http.get(KG_SONG_INFO_URL, {
      headers: resolveHeaders(ctx, req.creds, { Referer: 'http://m.kugou.com/' }),
      query: { cmd: 'playInfo', hash },
    });
    if (playResp.ok) {
      playInfo = parseJsonOrJsonp(playResp.text) || {};
    }
  } catch (_e) {
    playInfo = {};
  }

  const lrcText = fetchKugouLyricText(ctx, headers, hash);
  const resolvedAlbumId = hintedAlbumId || jsonValToId(playInfo.albumid);

  let albumInfo = null;
  let trackNumber = null;

  if (req.target !== 'lyrics' && resolvedAlbumId) {
    try {
      const infoResp = ctx.http.get(KG_ALBUM_INFO_URL, {
        headers,
        query: { albumid: resolvedAlbumId },
      });
      const env = parseJsonOrJsonp(infoResp.text);
      if (env && env.data) albumInfo = env.data;
    } catch (_e) {
      albumInfo = null;
    }

    try {
      const tracksResp = ctx.http.get(KG_ALBUM_SONG_URL, {
        headers,
        query: {
          version: '9108',
          albumid: resolvedAlbumId,
          plat: '0',
          pagesize: '100',
          area_code: '1',
          page: '1',
        },
      });
      const env = parseJsonOrJsonp(tracksResp.text);
      const list = env && env.data && Array.isArray(env.data.info) ? env.data.info : [];
      const hashLower = hash.toLowerCase();
      const idx = list.findIndex((t) => {
        if (!t || typeof t !== 'object') return false;
        return (
          String(t.hash || '').toLowerCase() === hashLower ||
          String(t['320hash'] || '').toLowerCase() === hashLower ||
          String(t.sqhash || '').toLowerCase() === hashLower
        );
      });
      if (idx >= 0) trackNumber = idx + 1;
    } catch (_e) {
      trackNumber = null;
    }
  }

  if (!String(playInfo.songName || '').trim() && !lrcText && !albumInfo) {
    throw new Error(`酷狗音乐 song '${hash}' not found`);
  }

  return mapKugouSongDetail(req.externalId, req.target, playInfo, albumInfo, trackNumber, lrcText);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '酷狗音乐免登录公开曲库（提供华语海量单曲、专辑简介、1000px 专辑封面与精准时间轴 LRC 歌词）',
  website: 'https://www.kugou.com',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';
    const rawKw = String(query.keyword || '');

    let directId = null;
    if (isAlbum) {
      const numId = extractNumericIdFromQuery(rawKw, ['album/info/', 'album/']);
      if (numId && (rawKw.includes('kugou.com') || rawKw.trim().length >= 5)) {
        directId = numId;
      }
    } else {
      directId = extractKugouDirectHash(rawKw);
    }

    if (directId) {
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

    const headers = resolveHeaders(ctx, query.creds);

    if (isAlbum) {
      let resp;
      try {
        resp = ctx.http.get(KG_ALBUM_SEARCH_URL, {
          headers,
          query: {
            format: 'json',
            keyword: searchKw,
            page: '1',
            pagesize: '15',
          },
        });
      } catch (e) {
        throw new Error(`酷狗音乐 album search failed: ${e && e.message ? e.message : e}`);
      }
      let env;
      try {
        env = parseJsonOrJsonp(resp.text);
      } catch (e) {
        throw new Error(`invalid 酷狗音乐 album search JSON: ${e && e.message ? e.message : e}`);
      }
      const list = env && env.data && Array.isArray(env.data.info) ? env.data.info : [];
      const drafts = [];
      for (const alb of list) {
        if (!alb || typeof alb !== 'object') continue;
        const albId = jsonValToId(alb.albumid);
        if (!albId) continue;
        const title = stripInlineHtml(unescapeMusicText(alb.albumname || ''));
        const artists = splitMusicArtists(alb.singername || '');
        const [year] = parseYearAndDate(alb.publishtime || '');
        const songCount =
          typeof alb.songcount === 'number' && alb.songcount > 0 ? Math.trunc(alb.songcount) : null;
        drafts.push({
          externalId: albId,
          title,
          artists,
          year,
          songCount,
          coverUrl: upgradeKugouCover(alb.imgurl, '400'),
          popularityVotes: (songCount || 0) * 15,
        });
      }
      return rankMusicCandidates(target, query, drafts, 15);
    }

    let resp;
    try {
      resp = ctx.http.get(KG_SONG_SEARCH_URL, {
        headers,
        query: {
          format: 'json',
          keyword: searchKw,
          page: '1',
          pagesize: '20',
          showtype: '1',
        },
      });
    } catch (e) {
      throw new Error(`酷狗音乐 song search failed: ${e && e.message ? e.message : e}`);
    }
    let env;
    try {
      env = parseJsonOrJsonp(resp.text);
    } catch (e) {
      throw new Error(`invalid 酷狗音乐 song search JSON: ${e && e.message ? e.message : e}`);
    }
    const list = env && env.data && Array.isArray(env.data.info) ? env.data.info : [];
    const drafts = [];
    for (const item of list) {
      if (!item || typeof item !== 'object') continue;
      const hash = String(item.hash || '').trim().toLowerCase();
      if (!hash) continue;
      const title = stripInlineHtml(unescapeMusicText(item.songname || ''));
      const artists = splitMusicArtists(item.singername || '');
      const albumStr = stripInlineHtml(unescapeMusicText(item.album_name || ''));
      const aid = jsonValToId(item.album_id);
      const extId = aid ? `${hash}:${aid}` : hash;
      const durationSecs =
        typeof item.duration === 'number' && item.duration > 0 ? Math.trunc(item.duration) : null;
      drafts.push({
        externalId: extId,
        title,
        artists,
        album: albumStr || null,
        durationSecs,
      });
    }

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

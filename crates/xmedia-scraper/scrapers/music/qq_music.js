/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'qq';
const PROVIDER_NAME = 'QQ音乐';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const MUSICU_URL = 'https://u.y.qq.com/cgi-bin/musicu.fcg';
const LYRIC_URL = 'https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg';
const QQ_REFERER = 'https://y.qq.com/';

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
  return Object.assign(
    {
      'User-Agent': ua,
      Referer: QQ_REFERER,
    },
    extra || {},
  );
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

function qqAlbumCoverUrl(albumMid, size) {
  const mid = String(albumMid || '').trim();
  if (!mid) return null;
  return `https://y.gtimg.cn/music/photo_new/T002R${size}x${size}M000${mid}.jpg`;
}

function extractQqDirectId(raw, isAlbum) {
  const trimmed = String(raw || '').trim();
  const markers = isAlbum
    ? ['albumDetail/', 'album/', 'albummid=']
    : ['songDetail/', 'songmid='];
  for (const marker of markers) {
    const idx = trimmed.indexOf(marker);
    if (idx >= 0) {
      const after = trimmed.slice(idx + marker.length);
      const m = /^[A-Za-z0-9]+/.exec(after);
      if (m && m[0].length >= 5) return m[0];
    }
  }
  if (trimmed.length === 14 && trimmed.startsWith('00') && /^[A-Za-z0-9]+$/.test(trimmed)) {
    return trimmed;
  }
  return null;
}

function collectQqSingers(singers) {
  if (!Array.isArray(singers)) return [];
  const out = [];
  for (const s of singers) {
    if (!s || typeof s !== 'object') continue;
    const raw = String(s.name || '').trim() ? s.name : (s.title || '');
    const cleaned = stripInlineHtml(unescapeMusicText(raw));
    if (cleaned && !out.includes(cleaned)) out.push(cleaned);
  }
  return out;
}

function firstInfoValue(field) {
  if (!field || !Array.isArray(field.content) || field.content.length === 0) return null;
  const v = String(field.content[0].value || '').trim();
  const cleaned = stripHtmlToText(v);
  return cleaned || null;
}

function mapQqSongDetail(ctx, data, externalId, target, lyricResp) {
  const ti = (data && data.track_info) || {};
  const info = (data && data.info) || {};
  const rawTitle = String(ti.name || '').trim() ? ti.name : (ti.title || '');
  const titleStr = stripInlineHtml(unescapeMusicText(rawTitle));
  const title = titleStr || null;

  const creators = collectQqSingers(ti.singer);
  const albumObj = ti.album || {};
  const albumRaw = String(albumObj.name || '').trim() ? albumObj.name : (albumObj.title || '');
  const albumStr = stripInlineHtml(unescapeMusicText(albumRaw));
  const seriesOrAlbum = albumStr || null;

  let dateSource = null;
  if (String(ti.time_public || '').trim()) {
    dateSource = ti.time_public;
  } else if (String(albumObj.time_public || '').trim()) {
    dateSource = albumObj.time_public;
  } else {
    dateSource = firstInfoValue(info.pub_time);
  }
  const [year, publishedDate] = dateSource ? parseYearAndDate(dateSource) : [null, null];

  const trackNo =
    typeof ti.index_album === 'number' && ti.index_album > 0 ? Math.trunc(ti.index_album) : null;
  const discNo =
    trackNo != null && typeof ti.index_cd === 'number' && ti.index_cd >= 0
      ? Math.trunc(ti.index_cd) + 1
      : null;

  const publisherOrStudio = firstInfoValue(info.company);
  const language = firstInfoValue(info.lan);
  const genre = firstInfoValue(info.genre);
  const genres = genre ? [genre] : [];
  const summary = firstInfoValue(info.intro);
  const coverUrl = qqAlbumCoverUrl(albumObj.mid, 800);

  let syncedLyrics = null;
  let plainLyrics = null;
  if (lyricResp && lyricResp.retcode === 0 && String(lyricResp.lyric || '').trim()) {
    const orig = decodeBase64Utf8(ctx, lyricResp.lyric);
    if (orig) {
      const trans = decodeBase64Utf8(ctx, lyricResp.trans);
      [syncedLyrics, plainLyrics] = normalizeLrcAndExtractPlain(orig, trans);
    }
  }

  const resolvedId = String(ti.mid || '').trim() || externalId;

  return {
    externalId: resolvedId,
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
    genres,
    coverUrl,
    syncedLyrics,
    plainLyrics,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function mapQqAlbumDetail(data, externalId) {
  const b = (data && data.basicInfo) || {};
  const company = (data && data.company) || {};
  const singer = (data && data.singer) || {};

  const titleStr = stripInlineHtml(unescapeMusicText(b.albumName || ''));
  const title = titleStr || null;
  const creators = collectQqSingers(singer.singerList);
  const [year, publishedDate] = parseYearAndDate(b.publishDate || '');
  const pubStr = stripInlineHtml(unescapeMusicText(company.name || ''));
  const publisherOrStudio = pubStr || null;
  const langStr = stripInlineHtml(b.language || '');
  const language = langStr || null;
  const genreStr = stripInlineHtml(b.genre || '');
  const genres = genreStr ? [genreStr] : [];
  const tags = Array.isArray(b.recLabels)
    ? b.recLabels.map((s) => stripInlineHtml(s)).filter(Boolean)
    : [];
  const descStr = stripHtmlToText(b.desc || '');
  const summary = descStr || null;
  const mid = String(b.albumMid || '').trim() || externalId;
  const coverUrl = qqAlbumCoverUrl(mid, 800);

  return {
    externalId: mid,
    target: 'music_album',
    title,
    seriesOrAlbum: title,
    creators,
    publisherOrStudio,
    year,
    publishedDate,
    language,
    summary,
    genres,
    tags,
    coverUrl,
    externalIds: { [PROVIDER_ID]: mid },
  };
}

function fetchDetailImpl(ctx, req) {
  const id = String(req.externalId || '').trim();
  if (!id) throw new Error('empty QQ音乐 external_id');
  const headers = resolveHeaders(ctx, req.creds);

  if (req.target === 'music_album') {
    const payload = {
      comm: { ct: 26, cv: 2010101, v: 2010101 },
      album: {
        module: 'music.musichallAlbum.AlbumInfoServer',
        method: 'GetAlbumDetail',
        param: { albumMid: id },
      },
    };
    let resp;
    try {
      resp = ctx.http.post(MUSICU_URL, { headers, json: payload });
    } catch (e) {
      throw new Error(`QQ音乐 album detail failed: ${e && e.message ? e.message : e}`);
    }
    if (!resp.ok) {
      throw new Error(`QQ音乐 album detail returned HTTP ${resp.status}`);
    }
    let env;
    try {
      env = parseJsonOrJsonp(resp.text);
    } catch (e) {
      throw new Error(`invalid QQ音乐 album JSON: ${e && e.message ? e.message : e}`);
    }
    if (!env || !env.album || env.album.code !== 0) {
      throw new Error(`QQ音乐 album '${id}' not found`);
    }
    return mapQqAlbumDetail(env.album.data, id);
  }

  const isNumericId = /^\d+$/.test(id);
  const songParam = isNumericId
    ? { song_type: 0, song_id: Number.parseInt(id, 10) || 0 }
    : { song_type: 0, song_mid: id };
  const detailPayload = {
    comm: { ct: 26, cv: 2010101, v: 2010101 },
    songinfo: {
      module: 'music.pf_song_detail_svr',
      method: 'get_song_detail_yqq',
      param: songParam,
    },
  };

  let detailResp;
  try {
    detailResp = ctx.http.post(MUSICU_URL, { headers, json: detailPayload });
  } catch (e) {
    throw new Error(`QQ音乐 song detail failed: ${e && e.message ? e.message : e}`);
  }
  if (!detailResp.ok) {
    throw new Error(`QQ音乐 song detail returned HTTP ${detailResp.status}`);
  }
  let detailEnv;
  try {
    detailEnv = parseJsonOrJsonp(detailResp.text);
  } catch (e) {
    throw new Error(`invalid QQ音乐 song detail JSON: ${e && e.message ? e.message : e}`);
  }
  if (!detailEnv || !detailEnv.songinfo || detailEnv.songinfo.code !== 0) {
    throw new Error(`QQ音乐 song '${id}' not found`);
  }

  const lyricKey = isNumericId ? 'musicid' : 'songmid';
  let lyricParsed = null;
  try {
    const lyricResp = ctx.http.get(LYRIC_URL, {
      headers,
      query: {
        [lyricKey]: id,
        format: 'json',
        nobase64: '0',
        g_tk: '5381',
      },
    });
    if (lyricResp.ok) {
      lyricParsed = parseJsonOrJsonp(lyricResp.text);
    }
  } catch (_e) {
    lyricParsed = null;
  }

  return mapQqSongDetail(ctx, detailEnv.songinfo.data, id, req.target, lyricParsed);
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '腾讯 QQ 音乐免登录公开曲库（提供华语/日韩流行单曲、专辑、800px 封面与双语 LRC 同步歌词）',
  website: 'https://y.qq.com',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';

    const directId = extractQqDirectId(query.keyword, isAlbum);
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
    const searchType = isAlbum ? 2 : 0;
    const payload = {
      comm: { ct: 26, cv: 2010101, v: 2010101 },
      req: {
        module: 'music.search.SearchCgiService',
        method: 'DoSearchForQQMusicDesktop',
        param: {
          num_per_page: 20,
          page_num: 1,
          query: searchKw,
          search_type: searchType,
        },
      },
    };

    let resp;
    try {
      resp = ctx.http.post(MUSICU_URL, { headers, json: payload });
    } catch (e) {
      throw new Error(`QQ音乐 search failed: ${e && e.message ? e.message : e}`);
    }
    if (!resp.ok) {
      throw new Error(`QQ音乐 search returned HTTP ${resp.status}`);
    }

    let env;
    try {
      env = parseJsonOrJsonp(resp.text);
    } catch (e) {
      throw new Error(`invalid QQ音乐 search JSON: ${e && e.message ? e.message : e}`);
    }
    if (!env || !env.req || env.req.code !== 0) {
      return [];
    }

    const body = (env.req.data && env.req.data.body) || {};

    if (isAlbum) {
      const list = (body.album && Array.isArray(body.album.list)) ? body.album.list : [];
      const drafts = list.map((item) => {
        const title = stripInlineHtml(unescapeMusicText(item.albumName || ''));
        let artists = collectQqSingers(item.singer_list);
        if (artists.length === 0 && String(item.singerName || '').trim()) {
          artists = splitMusicArtists(item.singerName);
        }
        const [year] = parseYearAndDate(item.publicTime || '');
        const songCount =
          typeof item.song_count === 'number' && item.song_count > 0
            ? Math.trunc(item.song_count)
            : null;
        return {
          externalId: String(item.albumMID || ''),
          title,
          artists,
          year,
          songCount,
          coverUrl: qqAlbumCoverUrl(item.albumMID, 500),
          popularityVotes: (songCount || 0) * 20,
        };
      });
      return rankMusicCandidates(target, query, drafts, 15);
    }

    const list = (body.song && Array.isArray(body.song.list)) ? body.song.list : [];
    const drafts = [];
    for (const item of list) {
      if (!item || typeof item !== 'object') continue;
      let extId = '';
      if (String(item.mid || '').trim()) {
        extId = String(item.mid);
      } else if (typeof item.id === 'number' && item.id > 0) {
        extId = String(item.id);
      } else {
        continue;
      }
      const rawT = String(item.name || '').trim() ? item.name : (item.title || '');
      const title = stripInlineHtml(unescapeMusicText(rawT));
      const artists = collectQqSingers(item.singer);
      const albObj = item.album || {};
      const albRaw = String(albObj.name || '').trim() ? albObj.name : (albObj.title || '');
      const albStr = stripInlineHtml(unescapeMusicText(albRaw));
      const [year] = parseYearAndDate(item.time_public || '');
      const durationSecs =
        typeof item.interval === 'number' && item.interval > 0 ? Math.trunc(item.interval) : null;
      drafts.push({
        externalId: extId,
        title,
        artists,
        album: albStr || null,
        year,
        durationSecs,
        coverUrl: qqAlbumCoverUrl(albObj.mid, 500),
      });
    }

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

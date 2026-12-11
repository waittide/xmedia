/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'qishui';
const PROVIDER_NAME = '汽水音乐';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const QS_SEO_TRACK_URL = 'https://beta-luna.douyin.com/luna/h5/seo_track';
const QS_SHARE_ALBUM_URL = 'https://music.douyin.com/qishui/share/album';
const QS_PC_SEARCH_TRACK_URL = 'https://api.qishui.com/luna/pc/search/track';
const QS_REFERER = 'https://music.douyin.com/';

const RE_QS_KRC_LINE = /^\[(\d+),(\d+)\](.*)$/;
const RE_QS_KRC_WORD_TAG = /<-?\d+,-?\d+(?:,-?\d+)?>/g;
const RE_QS_SHORT_URL = /https?:\/\/qishui\.douyin\.com\/s\/[A-Za-z0-9_-]+\/?/;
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
      Referer: QS_REFERER,
    },
    extra || {},
  );
}

function getExtraCred(ctx, creds, key) {
  const fromCreds = creds && creds.extra && creds.extra[key];
  if (typeof fromCreds === 'string' && fromCreds.trim()) return fromCreds.trim();
  const fromSettings = ctx.settings && ctx.settings.extra && ctx.settings.extra[key];
  if (typeof fromSettings === 'string' && fromSettings.trim()) return fromSettings.trim();
  return null;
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
      if (m && m[0].length >= 4) return m[0];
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
  if (!Number.isFinite(y) || y < 1900 || y > 2100) return [null, null];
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

function buildQishuiCoverUrl(cover, size) {
  if (!cover || typeof cover !== 'object') return null;
  const uri = String(cover.uri || '').trim();
  if (!uri) return null;
  let host = 'https://p3-luna.douyinpic.com/img/';
  if (Array.isArray(cover.urls) && cover.urls.length > 0) {
    const first = String(cover.urls[0] || '').trim();
    if (first) host = first;
  }
  const sep = host.endsWith('/') ? '' : '/';
  return normalizeCoverUrl(`${host}${sep}${uri}~c5_${size}x${size}.jpg`);
}

function parseQishuiLyrics(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return [null, null];

  const convertedLines = [];
  let sawKrc = false;

  for (const line of trimmed.split(/\r?\n/)) {
    const l = line.trim();
    const caps = RE_QS_KRC_LINE.exec(l);
    if (caps) {
      const ms = Number.parseInt(caps[1], 10);
      if (Number.isFinite(ms)) {
        sawKrc = true;
        const totalCs = Math.floor((ms + 5) / 10);
        const mins = Math.floor(totalCs / 6000);
        const rem = totalCs % 6000;
        const secs = Math.floor(rem / 100);
        const cs = rem % 100;
        const textBody = caps[3].replace(RE_QS_KRC_WORD_TAG, '').trim();
        convertedLines.push(
          `[${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}.${String(cs).padStart(2, '0')}]${textBody}`,
        );
        continue;
      }
    }
    if (
      !l.startsWith('[id:') &&
      !l.startsWith('[ar:') &&
      !l.startsWith('[ti:') &&
      !l.startsWith('[al:') &&
      !l.startsWith('[hash:') &&
      !l.startsWith('[total:') &&
      !l.startsWith('[offset:')
    ) {
      convertedLines.push(l.replace(RE_QS_KRC_WORD_TAG, ''));
    }
  }

  const candidate = sawKrc
    ? convertedLines.join('\n')
    : trimmed.replace(RE_QS_KRC_WORD_TAG, '');
  return normalizeLrcAndExtractPlain(candidate, null);
}

function extractBalancedJsonAfter(html, marker) {
  const idx = html.indexOf(marker);
  if (idx < 0) return null;
  const rest = html.slice(idx + marker.length);
  const start = rest.indexOf('{');
  if (start < 0) return null;

  let depth = 0;
  let inStr = false;
  let esc = false;

  for (let i = start; i < rest.length; i++) {
    const ch = rest[i];
    if (inStr) {
      if (esc) {
        esc = false;
      } else if (ch === '\\') {
        esc = true;
      } else if (ch === '"') {
        inStr = false;
      }
      continue;
    }
    if (ch === '"') {
      inStr = true;
    } else if (ch === '{') {
      depth += 1;
    } else if (ch === '}') {
      depth -= 1;
      if (depth === 0) {
        return rest.slice(start, i + 1);
      }
    }
  }
  return null;
}

function resolveQishuiDirectId(ctx, creds, raw, isAlbum) {
  const trimmed = String(raw || '').trim();
  const shortMatch = RE_QS_SHORT_URL.exec(trimmed);
  if (shortMatch) {
    try {
      const resp = ctx.http.get(shortMatch[0], {
        headers: resolveHeaders(ctx, creds),
      });
      const finalUrl = String((resp && resp.url) || '');
      const markers = isAlbum ? ['album_id=', 'album/'] : ['track_id=', 'song/'];
      const id = extractNumericIdFromQuery(finalUrl, markers);
      if (id) return id;
    } catch (_e) {
      // fall through
    }
  }

  const markers = isAlbum
    ? ['album_id=', 'qishui/album/', 'share/album/']
    : ['track_id=', 'qishui/song/', 'share/track/'];
  const id = extractNumericIdFromQuery(trimmed, markers);
  if (!id) return null;
  if (trimmed.includes('douyin.com') || trimmed.includes('qishui.com') || id.length >= 16) {
    return id;
  }
  return null;
}

function mapQishuiSeoTrack(env, externalId, target) {
  const wrap = env && env.seo_track;
  const tr = wrap && wrap.track;
  if (!tr || typeof tr !== 'object') return null;

  const title = stripInlineHtml(unescapeMusicText(tr.name || ''));
  if (!title) return null;

  const creators = Array.isArray(tr.artists)
    ? tr.artists
        .map((a) => stripInlineHtml(unescapeMusicText((a && a.name) || '')))
        .filter(Boolean)
    : [];

  const alb = tr.album || null;
  const seriesOrAlbum = alb
    ? (stripInlineHtml(unescapeMusicText(alb.name || '')) || null)
    : null;

  const [year, publishedDate] =
    alb && typeof alb.release_date === 'number' && alb.release_date > 0
      ? parseEpochMsYearAndDate(alb.release_date * 1000)
      : [null, null];

  const coverUrl = buildQishuiCoverUrl(alb && alb.url_cover, 1000);
  const resolvedId = String(tr.id || '').trim() || externalId;

  let trackNo = null;
  const albumTracks = Array.isArray(env.album_tracks) ? env.album_tracks : [];
  const idx = albumTracks.findIndex((at) => {
    if (!at || typeof at !== 'object') return false;
    return (
      String(at.id || '').trim() === resolvedId ||
      (at.track && String(at.track.id || '').trim() === resolvedId)
    );
  });
  if (idx >= 0) trackNo = idx + 1;

  const genreStr = stripInlineHtml(wrap.genre_tag || '');
  const genres = genreStr ? [genreStr] : [];
  const language =
    Array.isArray(tr.lang_codes) && tr.lang_codes.length > 0
      ? (stripInlineHtml(tr.lang_codes[0]) || null)
      : null;

  const [syncedLyrics, plainLyrics] =
    env.lyric && typeof env.lyric.content === 'string'
      ? parseQishuiLyrics(env.lyric.content)
      : [null, null];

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

function mapQishuiAlbumInfo(alb, externalId) {
  const titleStr = stripInlineHtml(unescapeMusicText(alb.name || ''));
  const title = titleStr || null;
  const creators = Array.isArray(alb.artists)
    ? alb.artists
        .map((a) => stripInlineHtml(unescapeMusicText((a && a.name) || '')))
        .filter(Boolean)
    : [];
  const pubStr = stripInlineHtml(unescapeMusicText(alb.company || ''));
  const publisherOrStudio = pubStr || null;
  const [year, publishedDate] =
    typeof alb.release_date === 'number' && alb.release_date > 0
      ? parseEpochMsYearAndDate(alb.release_date * 1000)
      : [null, null];
  const summary = stripHtmlToText(alb.intro || '') || null;
  const coverUrl = buildQishuiCoverUrl(alb.url_cover, 1000);
  const resolvedId = String(alb.id || '').trim() || externalId;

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

function fetchDetailImpl(ctx, req) {
  const id = String(req.externalId || '').trim();
  if (!id || !/^\d+$/.test(id)) {
    throw new Error(`invalid 汽水音乐 ID '${id}'`);
  }
  const headers = resolveHeaders(ctx, req.creds);

  if (req.target === 'music_album') {
    let resp;
    try {
      resp = ctx.http.get(QS_SHARE_ALBUM_URL, {
        headers,
        query: { album_id: id },
      });
    } catch (e) {
      throw new Error(`汽水音乐 album page failed: ${e && e.message ? e.message : e}`);
    }
    const html = String(resp.text || '');
    const jsonStr = extractBalancedJsonAfter(html, '_ROUTER_DATA');
    if (!jsonStr) {
      throw new Error(`汽水音乐 album '${id}' not found`);
    }
    let router;
    try {
      router = JSON.parse(jsonStr);
    } catch (e) {
      throw new Error(`invalid 汽水音乐 album SSR: ${e && e.message ? e.message : e}`);
    }
    const alb =
      router &&
      router.loaderData &&
      router.loaderData.album_page &&
      router.loaderData.album_page.albumInfo;
    if (!alb || !String(alb.name || '').trim()) {
      throw new Error(`汽水音乐 album '${id}' not found`);
    }
    return mapQishuiAlbumInfo(alb, id);
  }

  let resp;
  try {
    resp = ctx.http.get(QS_SEO_TRACK_URL, {
      headers,
      query: { track_id: id },
    });
  } catch (e) {
    throw new Error(`汽水音乐 seo_track failed: ${e && e.message ? e.message : e}`);
  }
  let env;
  try {
    env = resp.json();
  } catch (e) {
    throw new Error(`invalid 汽水音乐 seo_track JSON: ${e && e.message ? e.message : e}`);
  }
  const mapped = mapQishuiSeoTrack(env, id, req.target);
  if (!mapped) {
    throw new Error(`汽水音乐 track '${id}' not found`);
  }
  return mapped;
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '字节跳动/抖音汽水音乐公开曲库（支持抖音首发单曲/专辑 ID 与分享短链直解、1000px 封面及逐字转 LRC 歌词）',
  website: 'https://music.douyin.com',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';

    const directId = resolveQishuiDirectId(ctx, query.creds, query.keyword, isAlbum);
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

    if (isAlbum) return [];

    const searchKw = buildMusicSearchKeyword(query);
    if (!searchKw) return [];

    const extraHeaders = {};
    const cookie = getExtraCred(ctx, query.creds, 'qishui_cookie');
    if (cookie) extraHeaders.Cookie = cookie;

    let resp;
    try {
      resp = ctx.http.get(QS_PC_SEARCH_TRACK_URL, {
        headers: resolveHeaders(ctx, query.creds, extraHeaders),
        query: {
          q: searchKw,
          cursor: '0',
          search_method: 'input',
          aid: '386088',
          device_platform: 'web',
        },
      });
    } catch (e) {
      throw new Error(`汽水音乐 search failed: ${e && e.message ? e.message : e}`);
    }

    if (!resp.ok) {
      throw new Error(`汽水音乐 search returned HTTP ${resp.status}`);
    }

    const txt = String(resp.text || '').trim();
    if (!txt) {
      throw new Error('汽水音乐 search returned empty response');
    }

    let block;
    try {
      block = JSON.parse(txt);
    } catch (e) {
      throw new Error(`invalid 汽水音乐 search JSON: ${e && e.message ? e.message : e}`);
    }

    const tracks = Array.isArray(block && block.tracks) ? [...block.tracks] : [];
    const groups = Array.isArray(block && block.result_groups) ? block.result_groups : [];
    for (const g of groups) {
      const items = g && Array.isArray(g.data) ? g.data : [];
      for (const item of items) {
        if (item && item.entity && item.entity.track) {
          tracks.push(item.entity.track);
        }
      }
    }

    const drafts = tracks.map((tr) => {
      const title = stripInlineHtml(unescapeMusicText(tr.name || ''));
      const artists = Array.isArray(tr.artists)
        ? tr.artists
            .map((a) => stripInlineHtml(unescapeMusicText((a && a.name) || '')))
            .filter(Boolean)
        : [];
      const alb = tr.album || null;
      const albumStr = alb ? stripInlineHtml(unescapeMusicText(alb.name || '')) : '';
      const [year] =
        alb && typeof alb.release_date === 'number' && alb.release_date > 0
          ? parseEpochMsYearAndDate(alb.release_date * 1000)
          : [null, null];
      const durSecs =
        typeof tr.duration === 'number' && tr.duration >= 1000
          ? Math.floor(tr.duration / 1000)
          : null;
      return {
        externalId: String(tr.id || '').trim(),
        title,
        artists,
        album: albumStr || null,
        year,
        durationSecs: durSecs && durSecs > 0 ? durSecs : null,
        coverUrl: buildQishuiCoverUrl(alb && alb.url_cover, 500),
      };
    });

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const PROVIDER_ID = 'kuwo';
const PROVIDER_NAME = '酷我音乐';
const DESKTOP_BROWSER_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';

const KW_SEARCH_URL = 'https://search.kuwo.cn/r.s';
const KW_SONG_LRC_URL = 'https://m.kuwo.cn/newh5/singles/songinfoandlrc';
const KW_NEWLYRIC_URL = 'https://newlyric.kuwo.cn/newlyric.lrc';
const KW_PIC_WEB_URL = 'https://artistpicserver.kuwo.cn/pic.web';
const YEELION_KEY = [121, 101, 101, 108, 105, 111, 110]; // "yeelion"
const B64_CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

const RE_KW_WORD_TAG = /<-?\d+,-?\d+(?:,-?\d+)?>/g;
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
  return Object.assign({ 'User-Agent': ua }, extra || {});
}

function asciiToBytes(str) {
  const out = new Uint8Array(str.length);
  for (let i = 0; i < str.length; i++) {
    out[i] = str.charCodeAt(i) & 0xff;
  }
  return out;
}

function bytesToBase64(bytes) {
  let out = '';
  const len = bytes.length;
  for (let i = 0; i < len; i += 3) {
    const b0 = bytes[i];
    const has1 = i + 1 < len;
    const has2 = i + 2 < len;
    const b1 = has1 ? bytes[i + 1] : 0;
    const b2 = has2 ? bytes[i + 2] : 0;
    const triple = (b0 << 16) | (b1 << 8) | b2;
    out += B64_CHARS[(triple >> 18) & 0x3f];
    out += B64_CHARS[(triple >> 12) & 0x3f];
    out += has1 ? B64_CHARS[(triple >> 6) & 0x3f] : '=';
    out += has2 ? B64_CHARS[triple & 0x3f] : '=';
  }
  return out;
}

function base64ToBytes(b64) {
  const clean = String(b64 || '').replace(/[^A-Za-z0-9+/=]/g, '');
  if (!clean) return new Uint8Array(0);
  const pad = clean.endsWith('==') ? 2 : clean.endsWith('=') ? 1 : 0;
  const outLen = Math.max(0, Math.floor((clean.length * 3) / 4) - pad);
  const out = new Uint8Array(outLen);
  let p = 0;
  for (let i = 0; i < clean.length; i += 4) {
    const c0 = B64_CHARS.indexOf(clean[i]);
    const c1 = B64_CHARS.indexOf(clean[i + 1]);
    const c2 = clean[i + 2] === '=' || i + 2 >= clean.length ? 0 : B64_CHARS.indexOf(clean[i + 2]);
    const c3 = clean[i + 3] === '=' || i + 3 >= clean.length ? 0 : B64_CHARS.indexOf(clean[i + 3]);
    if (c0 < 0 || c1 < 0 || c2 < 0 || c3 < 0) return null;
    const triple = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
    if (p < outLen) out[p++] = (triple >> 16) & 0xff;
    if (p < outLen) out[p++] = (triple >> 8) & 0xff;
    if (p < outLen) out[p++] = triple & 0xff;
  }
  return out;
}

function xorYeelion(bytes) {
  const out = new Uint8Array(bytes.length);
  for (let i = 0; i < bytes.length; i++) {
    out[i] = bytes[i] ^ YEELION_KEY[i % YEELION_KEY.length];
  }
  return out;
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

function formatLrcTagCentis(ms) {
  const totalCs = Math.floor((ms + 5) / 10);
  const mins = Math.floor(totalCs / 6000);
  const rem = totalCs % 6000;
  const secs = Math.floor(rem / 100);
  const cs = rem % 100;
  return `[${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}.${String(cs).padStart(2, '0')}]`;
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

function formatKuwoLrclist(items) {
  if (!Array.isArray(items) || items.length === 0) return [null, null];
  const lrcBuf = [];
  for (const [secs, rawLine] of items) {
    if (!Number.isFinite(secs) || secs < 0) continue;
    const ms = Math.round(secs * 1000);
    const tag = formatLrcTagCentis(ms);
    const text = unescapeMusicText(rawLine || '').trim();
    lrcBuf.push(`${tag}${text}`);
  }
  return normalizeLrcAndExtractPlain(lrcBuf.join('\n'), null);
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

function parseKuwoExternalId(raw) {
  const rawTrim = String(raw || '').trim();
  const trimmed = rawTrim.startsWith('MUSIC_') ? rawTrim.slice(6) : rawTrim;
  const idx = trimmed.indexOf(':');
  if (idx >= 0) {
    const r = trimmed.slice(0, idx).trim();
    const a = trimmed.slice(idx + 1).trim();
    return [r, a && a !== '0' ? a : null];
  }
  return [trimmed, null];
}

function fetchKuwoNewlyricFallback(ctx, headers, rid) {
  try {
    const queryPlain = `user=12345,web,web,web&localhost&req=1&rid=MUSIC_${rid}&lrcx=0`;
    const param = bytesToBase64(xorYeelion(asciiToBytes(queryPlain)));
    const resp = ctx.http.get(`${KW_NEWLYRIC_URL}?${param}`, { headers });
    if (!resp || !resp.bodyBase64) return null;

    const raw = base64ToBytes(resp.bodyBase64);
    if (!raw || raw.length === 0 || raw.length > 2 * 1024 * 1024) return null;

    let sep = -1;
    for (let i = 0; i + 3 < raw.length; i++) {
      if (raw[i] === 13 && raw[i + 1] === 10 && raw[i + 2] === 13 && raw[i + 3] === 10) {
        sep = i;
        break;
      }
    }
    if (sep < 0) return null;

    const headerStr = ctx.encoding.decode(bytesToBase64(raw.subarray(0, sep)), 'utf-8');
    if (headerStr.includes('tp=none')) return null;

    const isLrcx = headerStr.includes('lrcx=1');
    const compressed = raw.subarray(sep + 4);
    if (compressed.length === 0) return null;

    const inflatedB64 = ctx.crypto.inflateZlib(bytesToBase64(compressed), 'base64', 'base64');
    if (!inflatedB64) return null;

    let finalB64 = inflatedB64;
    if (isLrcx) {
      const inflatedAscii = ctx.encoding.decode(inflatedB64, 'utf-8');
      const compact = inflatedAscii.replace(/\s+/g, '');
      const inner = base64ToBytes(compact);
      if (!inner) return null;
      finalB64 = bytesToBase64(xorYeelion(inner));
    }

    const decodedText = ctx.encoding.decode(finalB64, 'gb18030');
    const stripped = decodedText.replace(RE_KW_WORD_TAG, '');

    let ti = null;
    let ar = null;
    let al = null;
    for (const line of stripped.split(/\r?\n/)) {
      const l = line.trim();
      if (l.startsWith('[ti:') && l.endsWith(']')) {
        const t = stripInlineHtml(unescapeMusicText(l.slice(4, -1)));
        if (t) ti = t;
      } else if (l.startsWith('[ar:') && l.endsWith(']')) {
        const a = stripInlineHtml(unescapeMusicText(l.slice(4, -1)));
        if (a) ar = a;
      } else if (l.startsWith('[al:') && l.endsWith(']')) {
        const a = stripInlineHtml(unescapeMusicText(l.slice(4, -1)));
        if (a) al = a;
      }
    }

    const [syncedLyrics, plainLyrics] = normalizeLrcAndExtractPlain(stripped, null);
    return { ti, ar, al, syncedLyrics, plainLyrics };
  } catch (_e) {
    return null;
  }
}

function upgradeKuwoCover(raw, targetSize) {
  const trimmed = String(raw || '').trim();
  if (!trimmed || trimmed.includes('default')) return null;
  if (
    trimmed.startsWith('http://') ||
    trimmed.startsWith('https://') ||
    trimmed.startsWith('//')
  ) {
    const https = normalizeCoverUrl(trimmed);
    if (!https) return null;
    for (const sz of ['/120/', '/240/', '/300/', '/500/']) {
      if (https.includes(sz)) {
        return https.replace(sz, `/${targetSize}/`);
      }
    }
    return https;
  }
  let rel = trimmed;
  for (const prefix of ['120/', '240/', '300/']) {
    if (rel.startsWith(prefix)) {
      rel = rel.slice(prefix.length);
      break;
    }
  }
  return `https://img2.kuwo.cn/star/albumcover/${targetSize}/${rel}`;
}

function extractKuwoRid(raw) {
  const trimmed = String(raw || '').trim();
  if (trimmed.startsWith('MUSIC_')) {
    const stripped = trimmed.slice(6);
    if (stripped && /^\d+$/.test(stripped)) return stripped;
  }
  return extractNumericIdFromQuery(trimmed, ['play_detail/', 'yinyue/', 'musicId=']);
}

function mapKuwoAlbumDetail(alb, externalId) {
  const titleStr = stripInlineHtml(unescapeMusicText(alb.name || ''));
  const title = titleStr || null;
  const creators = splitMusicArtists(alb.artist || '');
  const [year, publishedDate] = parseYearAndDate(alb.pub || '');
  const pubStr = stripInlineHtml(unescapeMusicText(alb.company || ''));
  const publisherOrStudio = pubStr || null;
  const langStr = stripInlineHtml(alb.lang || '');
  const language = langStr || null;
  const summaryStr = stripHtmlToText(alb.info || '');
  const summary = summaryStr || null;
  const coverUrl =
    upgradeKuwoCover(alb.hts_img, 1000) || upgradeKuwoCover(alb.pic, 1000);
  const resolvedId = String(alb.albumid || '').trim() || externalId;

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

function mapKuwoSongDetail(rid, target, data, albumDetail, fallbackCover) {
  const info = (data && data.songinfo) || {};
  const musiclist = albumDetail && Array.isArray(albumDetail.musiclist) ? albumDetail.musiclist : [];
  const matchedTrack = musiclist.find((t) => t && String(t.id || '').trim() === rid) || null;

  let title = stripInlineHtml(unescapeMusicText(info.songName || '')) || null;
  if (!title && matchedTrack) {
    title = stripInlineHtml(unescapeMusicText(matchedTrack.name || '')) || null;
  }

  let creators = splitMusicArtists(info.artist || '');
  if (creators.length === 0 && matchedTrack) {
    creators = splitMusicArtists(matchedTrack.artist || '');
  }
  if (creators.length === 0 && albumDetail) {
    creators = splitMusicArtists(albumDetail.artist || '');
  }

  let seriesOrAlbum = stripInlineHtml(unescapeMusicText(info.album || '')) || null;
  if (!seriesOrAlbum && albumDetail) {
    seriesOrAlbum = stripInlineHtml(unescapeMusicText(albumDetail.name || '')) || null;
  }

  let [year, publishedDate] = albumDetail ? parseYearAndDate(albumDetail.pub || '') : [null, null];
  if (year == null) {
    [year, publishedDate] = parseYearAndDate(info.upTime || '');
  }

  const publisherOrStudio = albumDetail
    ? (stripInlineHtml(unescapeMusicText(albumDetail.company || '')) || null)
    : null;
  const language = albumDetail ? (stripInlineHtml(albumDetail.lang || '') || null) : null;

  let trackNumber = null;
  if (matchedTrack && matchedTrack.track != null) {
    const n = Number.parseInt(String(matchedTrack.track).trim(), 10);
    if (Number.isFinite(n) && n > 0) trackNumber = n;
  }

  const coverUrl =
    upgradeKuwoCover(info.pic, 1000) ||
    (albumDetail &&
      (upgradeKuwoCover(albumDetail.hts_img, 1000) || upgradeKuwoCover(albumDetail.pic, 1000))) ||
    fallbackCover ||
    null;

  const lrcPairs = [];
  if (data && Array.isArray(data.lrclist)) {
    for (const item of data.lrclist) {
      if (!item || typeof item !== 'object') continue;
      const secs = Number.parseFloat(String(item.time || '').trim());
      if (Number.isFinite(secs)) {
        lrcPairs.push([secs, String(item.lineLyric || '')]);
      }
    }
  }
  const [syncedLyrics, plainLyrics] = formatKuwoLrclist(lrcPairs);
  const resolvedId = String(info.id || '').trim() || rid;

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
    trackOrEpisodeNumber: trackNumber,
    coverUrl,
    syncedLyrics,
    plainLyrics,
    externalIds: { [PROVIDER_ID]: resolvedId },
  };
}

function fetchDetailImpl(ctx, req) {
  const headers = resolveHeaders(ctx, req.creds);

  if (req.target === 'music_album') {
    const id = String(req.externalId || '').trim();
    if (!id) throw new Error('empty 酷我音乐 album ID');
    let resp;
    try {
      resp = ctx.http.get(KW_SEARCH_URL, {
        headers,
        query: {
          stype: 'albuminfo',
          albumid: id,
          show_copyright_off: '1',
          alflac: '1',
          pcmp4: '1',
          encoding: 'utf8',
          plat: 'pc',
          vipver: 'NEW_8.7.6.0.BCS31',
          devid: '38668888',
          newver: '1',
          pcjson: '1',
        },
      });
    } catch (e) {
      throw new Error(`酷我音乐 album detail failed: ${e && e.message ? e.message : e}`);
    }
    let alb;
    try {
      alb = resp.json();
    } catch (e) {
      throw new Error(`invalid 酷我音乐 album JSON: ${e && e.message ? e.message : e}`);
    }
    if (!alb || !String(alb.name || '').trim()) {
      throw new Error(`酷我音乐 album '${id}' not found`);
    }
    return mapKuwoAlbumDetail(alb, id);
  }

  const [id, hintedAlbumId] = parseKuwoExternalId(req.externalId);
  if (!id) throw new Error('empty 酷我音乐 ID');

  const referer = `https://m.kuwo.cn/yinyue/${id}`;
  let h5Data = null;
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const resp = ctx.http.get(KW_SONG_LRC_URL, {
        headers: resolveHeaders(ctx, req.creds, { Referer: referer }),
        query: { musicId: id, httpsStatus: '1' },
      });
      const env = resp.json();
      if (env && env.data) {
        h5Data = env.data;
        break;
      }
    } catch (_e) {
      // retry once
    }
  }

  const songAlbumId =
    h5Data && h5Data.songinfo ? String(h5Data.songinfo.albumId || '').trim() : '';
  const albumId = songAlbumId && songAlbumId !== '0' ? songAlbumId : hintedAlbumId;
  const hasPic = Boolean(
    h5Data && h5Data.songinfo && String(h5Data.songinfo.pic || '').trim(),
  );

  let albumDetail = null;
  let fallbackCover = null;

  if (req.target !== 'lyrics') {
    if (albumId) {
      try {
        const r = ctx.http.get(KW_SEARCH_URL, {
          headers,
          query: {
            stype: 'albuminfo',
            albumid: albumId,
            show_copyright_off: '1',
            alflac: '1',
            pcmp4: '1',
            encoding: 'utf8',
            plat: 'pc',
            vipver: 'NEW_8.7.6.0.BCS31',
            devid: '38668888',
            newver: '1',
            pcjson: '1',
          },
        });
        const parsed = r.json();
        if (parsed && String(parsed.name || '').trim()) {
          albumDetail = parsed;
        }
      } catch (_e) {
        albumDetail = null;
      }
    }

    if (!hasPic && !albumDetail) {
      try {
        const r = ctx.http.get(KW_PIC_WEB_URL, {
          headers,
          query: {
            corp: 'kuwo',
            type: 'rid_pic',
            pictype: '500',
            size: '500',
            rid: id,
          },
        });
        if (r && r.text) {
          fallbackCover = upgradeKuwoCover(r.text.trim(), 1000);
        }
      } catch (_e) {
        fallbackCover = null;
      }
    }
  }

  const meta = mapKuwoSongDetail(id, req.target, h5Data || {}, albumDetail, fallbackCover);
  meta.externalId = String(req.externalId || '').trim();
  meta.externalIds = { [PROVIDER_ID]: meta.externalId };

  if (!meta.syncedLyrics || !meta.title) {
    const nl = fetchKuwoNewlyricFallback(ctx, headers, id);
    if (nl) {
      if (!meta.title && nl.ti) meta.title = nl.ti;
      if (meta.creators.length === 0 && nl.ar) meta.creators = splitMusicArtists(nl.ar);
      if (!meta.seriesOrAlbum && nl.al) meta.seriesOrAlbum = nl.al;
      if (!meta.syncedLyrics && nl.syncedLyrics) meta.syncedLyrics = nl.syncedLyrics;
      if (!meta.plainLyrics && nl.plainLyrics) meta.plainLyrics = nl.plainLyrics;
    }
  }

  if (!meta.title && !meta.syncedLyrics) {
    throw new Error(`酷我音乐 song '${id}' not found`);
  }

  return meta;
}

export default defineScraper({
  id: PROVIDER_ID,
  name: PROVIDER_NAME,
  description:
    '酷我音乐免登录公开曲库（提供华语经典/无损曲目元数据、1000px 封面与逐行时间轴 LRC 歌词）',
  website: 'https://www.kuwo.cn',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album', 'lyrics'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target || 'music_track';
    const isAlbum = target === 'music_album';
    const rawKw = String(query.keyword || '');

    let directId = null;
    if (isAlbum) {
      const numId = extractNumericIdFromQuery(rawKw, ['album_detail/']);
      if (numId && (rawKw.includes('kuwo.cn') || rawKw.trim().length >= 4)) {
        directId = numId;
      }
    } else {
      const rid = extractKuwoRid(rawKw);
      if (
        rid &&
        (rawKw.includes('kuwo.cn') ||
          rawKw.trim().startsWith('MUSIC_') ||
          rawKw.trim().length >= 5)
      ) {
        directId = rid;
      }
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
    const ft = isAlbum ? 'album' : 'music';

    let resp;
    try {
      resp = ctx.http.get(KW_SEARCH_URL, {
        headers,
        query: {
          all: searchKw,
          ft,
          itemset: 'web_2013',
          client: 'kt',
          pn: '0',
          rn: '20',
          rformat: 'json',
          encoding: 'utf8',
          show_copyright_off: '1',
          vipver: '1',
          pcjson: '1',
        },
      });
    } catch (e) {
      throw new Error(`酷我音乐 search failed: ${e && e.message ? e.message : e}`);
    }

    let env;
    try {
      env = resp.json();
    } catch (e) {
      throw new Error(`invalid 酷我音乐 search JSON: ${e && e.message ? e.message : e}`);
    }

    if (isAlbum) {
      const list = Array.isArray(env && env.albumlist) ? env.albumlist : [];
      const drafts = [];
      for (const alb of list) {
        if (!alb || typeof alb !== 'object') continue;
        const id = String(alb.albumid || '').trim();
        if (!id || id === '0') continue;
        const title = stripInlineHtml(unescapeMusicText(alb.name || ''));
        const artists = splitMusicArtists(alb.artist || '');
        const [year] = parseYearAndDate(alb.pub || '');
        drafts.push({
          externalId: id,
          title,
          artists,
          year,
          coverUrl: upgradeKuwoCover(alb.hts_img, 500) || upgradeKuwoCover(alb.pic, 500),
        });
      }
      return rankMusicCandidates(target, query, drafts, 15);
    }

    const list = Array.isArray(env && env.abslist) ? env.abslist : [];
    const drafts = [];
    for (const item of list) {
      if (!item || typeof item !== 'object') continue;
      let rid = String(item.DC_TARGETID || '').trim();
      if (!rid) {
        const mr = String(item.MUSICRID || '').trim();
        rid = mr.startsWith('MUSIC_') ? mr.slice(6) : '';
      }
      if (!rid || rid === '0') continue;
      const rawT = String(item.SONGNAME || '').trim() ? item.SONGNAME : (item.NAME || '');
      const title = stripInlineHtml(unescapeMusicText(rawT));
      const artists = splitMusicArtists(item.ARTIST || '');
      const albStr = stripInlineHtml(unescapeMusicText(item.ALBUM || ''));
      const albId = String(item.ALBUMID || '').trim();
      const extId = albId && albId !== '0' ? `${rid}:${albId}` : rid;
      const dur = Number.parseInt(String(item.DURATION || '').trim(), 10);
      const durationSecs = Number.isFinite(dur) && dur > 0 ? dur : null;
      const score100 = Number.parseInt(String(item.SCORE100 || '').trim(), 10);
      const popularityVotes = (Number.isFinite(score100) && score100 > 0 ? score100 : 0) * 25;
      drafts.push({
        externalId: extId,
        title,
        artists,
        album: albStr || null,
        durationSecs,
        coverUrl: upgradeKuwoCover(item.web_albumpic_short, 500),
        popularityVotes,
      });
    }

    return rankMusicCandidates(target, query, drafts, 15);
  },

  fetchDetail(ctx, req) {
    return fetchDetailImpl(ctx, req);
  },
});

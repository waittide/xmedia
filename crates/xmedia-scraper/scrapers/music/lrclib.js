/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DEFAULT_TOOL_UA = 'xmedia/0.1.0 (https://github.com/xmedia-org/xmedia)';

function resolveToolHeaders(ctx, creds) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DEFAULT_TOOL_UA;
  return { 'User-Agent': ua };
}

function nonEmptyString(val) {
  if (typeof val !== 'string') return null;
  const trimmed = val.trim();
  return trimmed ? trimmed : null;
}

function nonEmptyRawString(val) {
  if (typeof val !== 'string') return null;
  return val.trim() ? val : null;
}

function recordToCandidate(rec) {
  const title = nonEmptyString(rec.trackName) || nonEmptyString(rec.name) || 'Untitled';
  const artist = typeof rec.artistName === 'string' ? rec.artistName : '';
  const album = typeof rec.albumName === 'string' ? rec.albumName : '';
  let durBadge = '';
  if (typeof rec.duration === 'number' && Number.isFinite(rec.duration) && rec.duration >= 0) {
    const secs = Math.round(rec.duration);
    const mins = Math.floor(secs / 60);
    const rem = secs % 60;
    durBadge = `${mins}:${String(rem).padStart(2, '0')}`;
  }

  const parts = [];
  if (artist.trim()) parts.push(artist);
  if (album.trim()) parts.push(album);
  if (durBadge) parts.push(durBadge);

  const lyricsSource =
    typeof rec.syncedLyrics === 'string'
      ? rec.syncedLyrics
      : (typeof rec.plainLyrics === 'string' ? rec.plainLyrics : null);
  const preview = lyricsSource != null
    ? lyricsSource.split(/\r?\n/).slice(0, 4).join(' / ')
    : null;

  return {
    externalId: String(rec.id),
    target: 'lyrics',
    title,
    subtitle: parts.length > 0 ? parts.join(' · ') : null,
    year: null,
    summary: preview && preview.trim() ? preview : null,
    coverUrl: null,
    syncedLyrics: nonEmptyRawString(rec.syncedLyrics),
    plainLyrics: nonEmptyRawString(rec.plainLyrics),
  };
}

function recordToMetadata(rec, target) {
  const title = nonEmptyString(rec.trackName) || nonEmptyString(rec.name);
  const artist = nonEmptyString(rec.artistName);
  const creators = artist ? [artist] : [];
  const externalId = String(rec.id);

  return {
    externalId,
    target,
    title,
    seriesOrAlbum: nonEmptyString(rec.albumName),
    creators,
    syncedLyrics: nonEmptyRawString(rec.syncedLyrics),
    plainLyrics: nonEmptyRawString(rec.plainLyrics),
    externalIds: { lrclib: externalId },
  };
}

function scoreLrclibRecord(rec, kw, artist, durationSecs) {
  let score = 0;
  const recTitle = String(rec.trackName || rec.name || '').trim().toLowerCase();
  const kwLower = String(kw || '').trim().toLowerCase();

  if (kwLower && recTitle) {
    if (recTitle === kwLower) {
      score += 400;
    } else if (recTitle.startsWith(kwLower) || recTitle.includes(kwLower)) {
      score += 180;
    }
  }

  const wantArtist = artist ? artist.trim().toLowerCase() : '';
  if (wantArtist) {
    const gotArtist = String(rec.artistName || '').trim().toLowerCase();
    if (gotArtist) {
      if (
        gotArtist === wantArtist ||
        gotArtist.includes(wantArtist) ||
        wantArtist.includes(gotArtist)
      ) {
        score += 250;
      } else {
        score -= 120;
      }
    }
  }

  if (typeof rec.syncedLyrics === 'string' && rec.syncedLyrics.trim()) {
    score += 300;
  } else if (typeof rec.plainLyrics === 'string' && rec.plainLyrics.trim()) {
    score += 30;
  }

  if (
    typeof durationSecs === 'number' &&
    durationSecs > 0 &&
    typeof rec.duration === 'number' &&
    Number.isFinite(rec.duration)
  ) {
    const diff = Math.abs(rec.duration - durationSecs);
    if (diff <= 2.0) {
      score += 350;
    } else if (diff <= 5.0) {
      score += 180;
    } else if (diff > 15.0) {
      score -= 250;
    }
  }

  return score;
}

export default defineScraper({
  id: 'lrclib',
  name: 'LRCLIB',
  description: '开源免密钥双态歌词库（支持 LRC 时间轴逐行同步歌词与纯文本歌词）',
  website: 'https://lrclib.net',
  version: '1.0.0',
  supportedTargets: ['lyrics', 'music_track'],
  requiresApiKey: false,

  search(ctx, query) {
    const headers = resolveToolHeaders(ctx, query.creds);
    const kw = String(query.keyword || '').trim();
    const artist = nonEmptyString(query.artistOrAuthor);
    const album = nonEmptyString(query.albumOrSeries);

    let records = [];

    if (artist) {
      const params = {
        track_name: kw,
        artist_name: artist,
      };
      if (album) {
        params.album_name = album;
      }
      let resp;
      try {
        resp = ctx.http.get('https://lrclib.net/api/search', {
          headers,
          query: params,
        });
      } catch (e) {
        throw new Error(`LRCLIB request failed: ${e && e.message ? e.message : e}`);
      }
      if (resp.ok) {
        try {
          const parsed = resp.json();
          if (Array.isArray(parsed)) records = parsed;
        } catch (_e) {
          records = [];
        }
      }
    }

    if (records.length === 0) {
      const q = artist ? `${kw} ${artist}` : kw;
      let resp;
      try {
        resp = ctx.http.get('https://lrclib.net/api/search', {
          headers,
          query: { q },
        });
      } catch (e) {
        throw new Error(`LRCLIB search failed: ${e && e.message ? e.message : e}`);
      }
      if (resp.ok) {
        try {
          const parsed = resp.json();
          if (Array.isArray(parsed)) records = parsed;
        } catch (_e) {
          records = [];
        }
      }
    }

    const scored = records
      .filter((rec) => rec && rec.id != null)
      .map((rec, idx) => ({
        score: scoreLrclibRecord(rec, kw, artist, query.durationSecs),
        idx,
        rec,
      }));

    scored.sort((a, b) => (b.score - a.score) || (a.idx - b.idx));

    return scored.slice(0, 15).map((entry) => recordToCandidate(entry.rec));
  },

  fetchDetail(ctx, req) {
    const id = String(req.externalId || '').trim();
    if (!id || !/^\d+$/.test(id)) {
      throw new Error('invalid LRCLIB entry id');
    }
    const headers = resolveToolHeaders(ctx, req.creds);
    let resp;
    try {
      resp = ctx.http.get(`https://lrclib.net/api/get/${id}`, { headers });
    } catch (e) {
      throw new Error(`LRCLIB detail failed: ${e && e.message ? e.message : e}`);
    }
    if (!resp.ok) {
      throw new Error(`LRCLIB entry '${req.externalId}' not found (HTTP ${resp.status})`);
    }
    let rec;
    try {
      rec = resp.json();
    } catch (e) {
      throw new Error(`LRCLIB JSON parse error: ${e && e.message ? e.message : e}`);
    }
    if (!rec || typeof rec !== 'object') {
      throw new Error(`LRCLIB entry '${req.externalId}' not found`);
    }
    return recordToMetadata(rec, req.target);
  },
});

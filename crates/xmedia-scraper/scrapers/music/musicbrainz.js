/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DEFAULT_TOOL_UA = 'xmedia/0.1.0 (https://github.com/xmedia-org/xmedia)';
const RE_UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function resolveToolHeaders(ctx, creds) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DEFAULT_TOOL_UA;
  return {
    'User-Agent': ua,
    Accept: 'application/json',
  };
}

function nonEmptyString(val) {
  if (typeof val !== 'string') return null;
  const trimmed = val.trim();
  return trimmed ? trimmed : null;
}

function extractArtists(credits) {
  if (!Array.isArray(credits)) return [];
  const out = [];
  for (const c of credits) {
    if (!c || typeof c !== 'object') continue;
    const name = String(c.name || (c.artist && c.artist.name) || '').trim();
    if (name && !out.includes(name)) {
      out.push(name);
    }
  }
  return out;
}

function parseYearPrefix(dateOpt) {
  if (typeof dateOpt !== 'string') return null;
  const trimmed = dateOpt.trim();
  if (trimmed.length < 4) return null;
  const y = Number.parseInt(trimmed.slice(0, 4), 10);
  if (!Number.isFinite(y) || y <= 1000) return null;
  return y;
}

function bestCoverForRelease(rel) {
  const rg = rel && rel['release-group'];
  if (rg && typeof rg.id === 'string' && rg.id.trim()) {
    return `https://coverartarchive.org/release-group/${rg.id.trim()}/front-500`;
  }
  return `https://coverartarchive.org/release/${rel.id}/front-500`;
}

function compareReleaseKeys(a, b) {
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return a[i] - b[i];
  }
  return 0;
}

function selectBestRelease(releases, preferredAlbum) {
  if (!Array.isArray(releases) || releases.length === 0) return null;
  const prefTrimmed = nonEmptyString(preferredAlbum);
  const prefLower = prefTrimmed ? prefTrimmed.toLowerCase() : null;

  let best = null;
  let bestKey = null;

  for (const r of releases) {
    if (!r || typeof r !== 'object') continue;
    const rTitle = String(r.title || '').trim();
    const rLower = rTitle.toLowerCase();
    const exactAlbum = prefLower !== null && rLower === prefLower ? 1 : 0;
    const containsAlbum =
      prefLower !== null && (rLower.includes(prefLower) || prefLower.includes(rLower)) ? 1 : 0;
    const official = typeof r.status === 'string' && r.status.toLowerCase() === 'official' ? 1 : 0;
    const rg = r['release-group'];
    const isAlbum =
      rg && typeof rg['primary-type'] === 'string' && rg['primary-type'].toLowerCase() === 'album'
        ? 1
        : 0;
    const hasRg = rg ? 1 : 0;

    const key = [exactAlbum, containsAlbum, official, isAlbum, hasRg];
    if (bestKey === null || compareReleaseKeys(key, bestKey) >= 0) {
      bestKey = key;
      best = r;
    }
  }
  return best;
}

function mapRecordingToCandidate(rec, preferredAlbum) {
  const artists = extractArtists(rec['artist-credit']);
  const bestRelease = selectBestRelease(rec.releases, preferredAlbum);
  const albumTitle = bestRelease ? nonEmptyString(bestRelease.title) : null;
  const coverUrl = bestRelease ? bestCoverForRelease(bestRelease) : null;
  const year =
    parseYearPrefix(rec['first-release-date']) ??
    (bestRelease ? parseYearPrefix(bestRelease.date) : null);

  const sub = [];
  if (artists.length > 0) sub.push(artists.join(', '));
  if (albumTitle) sub.push(albumTitle);

  return {
    externalId: String(rec.id || ''),
    target: 'music_track',
    title: String(rec.title || ''),
    subtitle: sub.length > 0 ? sub.join(' · ') : null,
    year,
    summary: null,
    coverUrl,
    syncedLyrics: null,
    plainLyrics: null,
  };
}

function mapReleaseToCandidate(rel) {
  const artists = extractArtists(rel['artist-credit']);
  const year = parseYearPrefix(rel.date);
  const cover = bestCoverForRelease(rel);

  return {
    externalId: String(rel.id || ''),
    target: 'music_album',
    title: String(rel.title || ''),
    subtitle: artists.length > 0 ? artists.join(', ') : null,
    year,
    summary: null,
    coverUrl: cover,
    syncedLyrics: null,
    plainLyrics: null,
  };
}

function mapRecordingDetail(rec) {
  const creators = extractArtists(rec['artist-credit']);
  const rel = selectBestRelease(rec.releases, null);
  const albumTitle = rel ? nonEmptyString(rel.title) : null;
  const coverUrl = rel ? bestCoverForRelease(rel) : null;

  const firstMedia = rel && Array.isArray(rel.media) && rel.media.length > 0 ? rel.media[0] : null;
  const discNum =
    firstMedia && typeof firstMedia.position === 'number' && firstMedia.position > 0
      ? firstMedia.position
      : null;

  let trackNum = null;
  if (firstMedia && Array.isArray(firstMedia.track) && firstMedia.track.length > 0) {
    const t = firstMedia.track[0];
    if (t) {
      if (typeof t.position === 'number' && t.position > 0) {
        trackNum = t.position;
      } else if (typeof t.number === 'string') {
        const parsed = Number.parseInt(t.number.trim(), 10);
        if (Number.isFinite(parsed) && parsed > 0) trackNum = parsed;
      }
    }
  }

  const year =
    parseYearPrefix(rec['first-release-date']) ??
    (rel ? parseYearPrefix(rel.date) : null);

  const genres = Array.isArray(rec.genres)
    ? rec.genres.map((g) => (g && typeof g.name === 'string' ? g.name : '')).filter(Boolean)
    : [];
  const tags = Array.isArray(rec.tags)
    ? rec.tags
        .slice(0, 8)
        .map((t) => (t && typeof t.name === 'string' ? t.name : ''))
        .filter(Boolean)
    : [];

  const resolvedId = String(rec.id || '');
  return {
    externalId: resolvedId,
    target: 'music_track',
    title: nonEmptyString(rec.title),
    seriesOrAlbum: albumTitle,
    creators,
    year,
    publishedDate: nonEmptyString(rec['first-release-date']),
    trackOrEpisodeNumber: trackNum,
    discOrSeasonNumber: discNum,
    genres: genres.length > 0 ? genres : tags.slice(0, 2),
    tags,
    coverUrl,
    externalIds: resolvedId ? { musicbrainz: resolvedId } : {},
  };
}

function mapReleaseDetail(rel) {
  const creators = extractArtists(rel['artist-credit']);
  const year = parseYearPrefix(rel.date);
  const cover = bestCoverForRelease(rel);

  let label = null;
  if (Array.isArray(rel['label-info'])) {
    for (const li of rel['label-info']) {
      const name = li && li.label && nonEmptyString(li.label.name);
      if (name) {
        label = name;
        break;
      }
    }
  }

  const genres = Array.isArray(rel.genres)
    ? rel.genres.map((g) => (g && typeof g.name === 'string' ? g.name : '')).filter(Boolean)
    : [];
  const tags = Array.isArray(rel.tags)
    ? rel.tags
        .slice(0, 8)
        .map((t) => (t && typeof t.name === 'string' ? t.name : ''))
        .filter(Boolean)
    : [];

  const title = nonEmptyString(rel.title);
  const resolvedId = String(rel.id || '');

  return {
    externalId: resolvedId,
    target: 'music_album',
    title,
    seriesOrAlbum: title,
    creators,
    publisherOrStudio: label,
    year,
    publishedDate: nonEmptyString(rel.date),
    genres,
    tags,
    coverUrl: cover,
    externalIds: resolvedId ? { musicbrainz: resolvedId } : {},
  };
}

function escapeLucene(s) {
  return String(s).replaceAll('"', '\\"');
}

function verifyCoverArtExists(ctx, url, headers) {
  if (!url || !url.startsWith('https://coverartarchive.org/')) return true;
  try {
    const resp = ctx.http.request({
      url,
      method: 'HEAD',
      headers,
    });
    return Boolean(resp && resp.ok);
  } catch (_e) {
    return false;
  }
}

export default defineScraper({
  id: 'musicbrainz',
  name: 'MusicBrainz + Cover Art',
  description: '开放音乐百科与 Cover Art Archive 专辑封面源（免密钥即开即用）',
  website: 'https://musicbrainz.org',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album'],
  requiresApiKey: false,

  search(ctx, query) {
    const headers = resolveToolHeaders(ctx, query.creds);
    const kw = String(query.keyword || '').trim();
    const artist = nonEmptyString(query.artistOrAuthor);
    const album = nonEmptyString(query.albumOrSeries);

    if (query.target === 'music_album') {
      let q = `release:"${escapeLucene(kw)}"`;
      if (artist) {
        q += ` AND artist:"${escapeLucene(artist)}"`;
      }
      let resp;
      try {
        resp = ctx.http.get('https://musicbrainz.org/ws/2/release', {
          headers,
          query: { query: q, fmt: 'json', limit: '12' },
        });
      } catch (e) {
        throw new Error(`MusicBrainz release search failed: ${e && e.message ? e.message : e}`);
      }
      if (!resp.ok) {
        throw new Error(`MusicBrainz release search returned HTTP ${resp.status}`);
      }
      let body;
      try {
        body = resp.json();
      } catch (e) {
        throw new Error(`invalid MusicBrainz release JSON: ${e && e.message ? e.message : e}`);
      }
      const releases = Array.isArray(body && body.releases) ? body.releases : [];
      return releases.map(mapReleaseToCandidate);
    }

    let q = `recording:"${escapeLucene(kw)}"`;
    if (artist) {
      q += ` AND artist:"${escapeLucene(artist)}"`;
    }
    if (album) {
      q += ` AND release:"${escapeLucene(album)}"`;
    }

    let resp;
    try {
      resp = ctx.http.get('https://musicbrainz.org/ws/2/recording', {
        headers,
        query: { query: q, fmt: 'json', limit: '12' },
      });
    } catch (e) {
      throw new Error(`MusicBrainz recording search failed: ${e && e.message ? e.message : e}`);
    }
    if (!resp.ok) {
      throw new Error(`MusicBrainz recording search returned HTTP ${resp.status}`);
    }
    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`invalid MusicBrainz recording JSON: ${e && e.message ? e.message : e}`);
    }
    const recordings = Array.isArray(body && body.recordings) ? body.recordings : [];
    return recordings.map((rec) => mapRecordingToCandidate(rec, album));
  },

  fetchDetail(ctx, req) {
    const id = String(req.externalId || '').trim();
    if (!RE_UUID.test(id)) {
      throw new Error('invalid MusicBrainz MBID');
    }
    const headers = resolveToolHeaders(ctx, req.creds);

    if (req.target === 'music_album') {
      const url = `https://musicbrainz.org/ws/2/release/${id}?fmt=json&inc=artist-credits+labels+release-groups+genres+tags+media`;
      let resp;
      try {
        resp = ctx.http.get(url, { headers });
      } catch (e) {
        throw new Error(`MusicBrainz release detail failed: ${e && e.message ? e.message : e}`);
      }
      if (!resp.ok) {
        throw new Error(`MusicBrainz release '${id}' not found`);
      }
      let rel;
      try {
        rel = resp.json();
      } catch (e) {
        throw new Error(`MusicBrainz JSON error: ${e && e.message ? e.message : e}`);
      }
      const meta = mapReleaseDetail(rel);
      if (meta.coverUrl && !verifyCoverArtExists(ctx, meta.coverUrl, headers)) {
        meta.coverUrl = null;
      }
      return meta;
    }

    const url = `https://musicbrainz.org/ws/2/recording/${id}?fmt=json&inc=artist-credits+releases+release-groups+genres+tags+media`;
    let resp;
    try {
      resp = ctx.http.get(url, { headers });
    } catch (e) {
      throw new Error(`MusicBrainz recording detail failed: ${e && e.message ? e.message : e}`);
    }
    if (!resp.ok) {
      throw new Error(`MusicBrainz recording '${id}' not found`);
    }
    let rec;
    try {
      rec = resp.json();
    } catch (e) {
      throw new Error(`MusicBrainz JSON error: ${e && e.message ? e.message : e}`);
    }
    const meta = mapRecordingDetail(rec);
    if (meta.coverUrl && !verifyCoverArtExists(ctx, meta.coverUrl, headers)) {
      meta.coverUrl = null;
    }
    return meta;
  },
});

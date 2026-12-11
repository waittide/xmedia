/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DEFAULT_TOOL_UA = 'xmedia/0.1.0 (https://github.com/xmedia-org/xmedia)';

function resolveToolHeaders(ctx, creds) {
  const customUa = (creds && creds.userAgent) || (ctx.settings && ctx.settings.userAgent) || '';
  const ua = String(customUa).trim() || DEFAULT_TOOL_UA;
  return { 'User-Agent': ua };
}

function upgradeItunesArtwork(raw, size) {
  if (typeof raw !== 'string') return null;
  const url = raw.trim();
  if (!url) return null;
  return url.replaceAll('100x100bb', size).replaceAll('100x100', size);
}

function parseYear(dateOpt) {
  if (typeof dateOpt !== 'string') return null;
  const trimmed = dateOpt.trim();
  if (trimmed.length < 4) return null;
  const y = Number.parseInt(trimmed.slice(0, 4), 10);
  if (!Number.isFinite(y) || y <= 1850) return null;
  return y;
}

function hasCjk(text) {
  for (const ch of text) {
    const code = ch.codePointAt(0);
    if (
      (code >= 0x4e00 && code <= 0x9fff) ||
      (code >= 0x3040 && code <= 0x30ff) ||
      (code >= 0x3400 && code <= 0x4dbf) ||
      (code >= 0xac00 && code <= 0xd7af)
    ) {
      return true;
    }
  }
  return false;
}

function inferStorefront(text, locale) {
  for (const ch of text) {
    const code = ch.codePointAt(0);
    if (code >= 0x3040 && code <= 0x30ff) {
      return 'JP';
    }
  }
  if (hasCjk(text)) {
    return 'TW';
  }
  const loc = typeof locale === 'string' && locale ? locale : 'zh-CN';
  if (loc.startsWith('ja')) return 'JP';
  if (loc.startsWith('zh')) return 'TW';
  return 'US';
}

function nonEmptyString(val) {
  if (typeof val !== 'string') return null;
  const trimmed = val.trim();
  return trimmed ? trimmed : null;
}

function mapItunesToCandidate(item, target, storefront) {
  if (!item || typeof item !== 'object') return null;
  const isAlbum = target === 'music_album';
  const idNum = isAlbum
    ? (item.collectionId ?? item.trackId)
    : (item.trackId ?? item.collectionId);
  if (idNum == null) return null;

  const title = isAlbum
    ? (nonEmptyString(item.collectionName) || nonEmptyString(item.trackName))
    : (nonEmptyString(item.trackName) || nonEmptyString(item.collectionName));
  if (!title) return null;

  const sub = [];
  const artist = nonEmptyString(item.artistName);
  if (artist) sub.push(artist);
  if (!isAlbum) {
    const album = nonEmptyString(item.collectionName);
    if (album) sub.push(album);
  }

  return {
    externalId: `${storefront}:${idNum}`,
    target,
    title,
    subtitle: sub.length > 0 ? sub.join(' · ') : null,
    year: parseYear(item.releaseDate),
    summary: nonEmptyString(item.primaryGenreName),
    coverUrl: upgradeItunesArtwork(item.artworkUrl100, '600x600bb'),
    syncedLyrics: null,
    plainLyrics: null,
  };
}

function mapItunesDetail(item, externalId, target) {
  const isAlbum = target === 'music_album';
  const title = isAlbum
    ? (nonEmptyString(item.collectionName) || nonEmptyString(item.trackName))
    : (nonEmptyString(item.trackName) || nonEmptyString(item.collectionName));
  const artist = nonEmptyString(item.artistName);
  const creators = artist ? [artist] : [];
  const genre = nonEmptyString(item.primaryGenreName);
  const genres = genre ? [genre] : [];
  const year = parseYear(item.releaseDate);
  const seriesOrAlbum = nonEmptyString(item.collectionName);

  return {
    externalId,
    target,
    title,
    seriesOrAlbum,
    creators,
    year,
    publishedDate: nonEmptyString(item.releaseDate),
    trackOrEpisodeNumber: typeof item.trackNumber === 'number' && item.trackNumber > 0 ? item.trackNumber : null,
    discOrSeasonNumber: typeof item.discNumber === 'number' && item.discNumber > 0 ? item.discNumber : null,
    genres,
    coverUrl: upgradeItunesArtwork(item.artworkUrl100, '1000x1000bb'),
    externalIds: { itunes: externalId },
  };
}

export default defineScraper({
  id: 'itunes',
  name: 'Apple Music',
  description: 'Apple Music / iTunes 官方曲库与高清专辑封面源（免密钥即开即用）',
  website: 'https://music.apple.com',
  version: '1.0.0',
  supportedTargets: ['music_track', 'music_album'],
  requiresApiKey: false,

  search(ctx, query) {
    const target = query.target === 'music_album' ? 'music_album' : 'music_track';
    const entity = target === 'music_album' ? 'album' : 'song';

    let term = String(query.keyword || '').trim();
    const artist = nonEmptyString(query.artistOrAuthor);
    if (artist) {
      term = `${artist} ${term}`.trim();
    }
    if (!term) return [];

    const primaryStore = inferStorefront(term, query.locale);
    const storefronts = primaryStore === 'US' ? ['US', 'TW'] : [primaryStore, 'CN', 'US'];
    const headers = resolveToolHeaders(ctx, query.creds);

    let sawValidResponse = false;
    let lastErr = null;

    for (const sf of storefronts) {
      let resp;
      try {
        resp = ctx.http.get('https://itunes.apple.com/search', {
          headers,
          query: {
            term,
            media: 'music',
            entity,
            country: sf,
            limit: '12',
          },
        });
      } catch (e) {
        throw new Error(`iTunes search failed: ${e && e.message ? e.message : e}`);
      }

      if (!resp.ok) {
        lastErr = new Error(`iTunes search (${sf}) returned HTTP ${resp.status}`);
        continue;
      }

      let body;
      try {
        body = resp.json();
        sawValidResponse = true;
      } catch (e) {
        lastErr = new Error(`invalid iTunes search (${sf}) JSON: ${e && e.message ? e.message : e}`);
        continue;
      }

      const results = Array.isArray(body && body.results) ? body.results : [];
      const mapped = [];
      for (const it of results) {
        const cand = mapItunesToCandidate(it, target, sf);
        if (cand) mapped.push(cand);
      }
      if (mapped.length > 0) {
        return mapped;
      }
    }

    if (!sawValidResponse && lastErr) {
      throw lastErr;
    }

    return [];
  },

  fetchDetail(ctx, req) {
    const rawId = String(req.externalId || '').trim();
    const colonIdx = rawId.indexOf(':');
    let storefront;
    let idPart;
    if (colonIdx >= 0) {
      storefront = rawId.slice(0, colonIdx);
      idPart = rawId.slice(colonIdx + 1);
    } else {
      storefront = inferStorefront('', req.locale);
      idPart = rawId;
    }

    const headers = resolveToolHeaders(ctx, req.creds);
    let resp;
    try {
      resp = ctx.http.get('https://itunes.apple.com/lookup', {
        headers,
        query: {
          id: idPart,
          country: storefront,
        },
      });
    } catch (e) {
      throw new Error(`iTunes lookup failed: ${e && e.message ? e.message : e}`);
    }

    if (!resp.ok) {
      throw new Error(`iTunes item '${req.externalId}' not found`);
    }

    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`iTunes JSON error: ${e && e.message ? e.message : e}`);
    }

    const results = Array.isArray(body && body.results) ? body.results : [];
    const item = results.find((r) => r && (r.wrapperType === 'track' || r.wrapperType === 'collection'));
    if (!item) {
      throw new Error(`iTunes item '${req.externalId}' empty`);
    }

    return mapItunesDetail(item, req.externalId, req.target);
  },
});

/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DEFAULT_TOOL_UA = 'xmedia/1.0 (https://github.com/xmedia-org/xmedia)';

function buildTmdbRequestOptions(creds, rawKey, extraQuery) {
  const ua =
    creds && typeof creds.userAgent === 'string' && creds.userAgent.trim()
      ? creds.userAgent.trim()
      : DEFAULT_TOOL_UA;
  const headers = {
    'User-Agent': ua,
    Accept: 'application/json',
  };
  const query = Object.assign({}, extraQuery || {});
  const key = String(rawKey || '').trim();
  if (key.startsWith('eyJ') || key.includes('.')) {
    headers.Authorization = `Bearer ${key}`;
  } else {
    query.api_key = key;
  }
  return { headers, query };
}

function normalizeTitleForMatch(raw) {
  return String(raw || '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '');
}

function scoreCandidateRelevance(keyword, yearHint, primaryTitle, altTitle, candYear, popularityVotes) {
  const kwTrim = String(keyword || '').trim().toLowerCase();
  const kwNorm = normalizeTitleForMatch(keyword);
  if (!kwNorm) return 0;

  const priTrim = String(primaryTitle || '').trim().toLowerCase();
  const priNorm = normalizeTitleForMatch(primaryTitle);
  const altTrim = altTitle ? String(altTitle).trim().toLowerCase() : '';
  const altNorm = altTitle ? normalizeTitleForMatch(altTitle) : '';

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
    if (yearHint === candYear) {
      score += 280;
    } else if (Math.abs(yearHint - candYear) === 1) {
      score += 90;
    }
  }

  const votes = Math.min(Math.max(0, Number(popularityVotes) || 0), 15000);
  score += Math.trunc(votes / 50);
  return score;
}

function posterUrl(path) {
  if (!path) return null;
  const p = String(path).trim();
  return p ? `https://image.tmdb.org/t/p/w780${p}` : null;
}

function backdropUrl(path) {
  if (!path) return null;
  const p = String(path).trim();
  return p ? `https://image.tmdb.org/t/p/w1280${p}` : null;
}

function parseYear(dateOpt) {
  if (!dateOpt) return null;
  const trimmed = String(dateOpt).trim();
  if (trimmed.length < 4) return null;
  const head = trimmed.slice(0, 4);
  if (!/^\d{4}$/.test(head)) return null;
  const y = Number(head);
  return y > 1880 ? y : null;
}

function pad2(n) {
  return String(n).padStart(2, '0');
}

function nonEmptyStr(val) {
  if (typeof val !== 'string') return null;
  const trimmed = val.trim();
  return trimmed || null;
}

function parseTmdbNamespacedId(raw, defaultTarget) {
  const trimmed = String(raw || '').trim();
  let resolvedTarget = defaultTarget;
  let body = trimmed;
  if (trimmed.startsWith('tv:')) {
    resolvedTarget = 'tv_show';
    body = trimmed.slice(3).trim();
  } else if (trimmed.startsWith('movie:')) {
    resolvedTarget = 'movie';
    body = trimmed.slice(6).trim();
  }

  const sIdx = body.indexOf(':S');
  if (sIdx >= 0) {
    const base = body.slice(0, sIdx);
    const sePart = body.slice(sIdx + 2);
    const eIdx = sePart.indexOf('E');
    if (eIdx >= 0) {
      const sStr = sePart.slice(0, eIdx);
      const eStr = sePart.slice(eIdx + 1);
      if (/^\d+$/.test(sStr) && /^\d+$/.test(eStr)) {
        return ['tv_show', base, [Number(sStr), Number(eStr)]];
      }
    }
  }
  return [resolvedTarget, body, null];
}

function mapTmdbHitToCandidate(hit, target, seasonEp) {
  const title = hit.title || hit.name || `TMDB #${hit.id}`;
  const orig = hit.original_title || hit.original_name || null;
  const subtitleParts = [];
  if (orig && orig.trim() && orig.trim() !== title) {
    subtitleParts.push(orig);
  }
  if (seasonEp && target === 'tv_show') {
    subtitleParts.push(`S${pad2(seasonEp[0])}E${pad2(seasonEp[1])}`);
  }

  let externalId;
  if (target === 'tv_show' && seasonEp) {
    externalId = `tv:${hit.id}:S${seasonEp[0]}E${seasonEp[1]}`;
  } else if (target === 'tv_show') {
    externalId = `tv:${hit.id}`;
  } else {
    externalId = `movie:${hit.id}`;
  }

  const dateStr = hit.release_date || hit.first_air_date || null;
  const summary = nonEmptyStr(hit.overview);

  return {
    externalId,
    target,
    title,
    subtitle: subtitleParts.length > 0 ? subtitleParts.join(' · ') : null,
    year: parseYear(dateStr),
    summary,
    coverUrl: posterUrl(hit.poster_path),
  };
}

function mapTmdbDetail(detail, target, season, episode) {
  const showOrMovieTitle = detail.title || detail.name || null;
  const originalTitle = detail.original_title || detail.original_name || null;
  const dateRaw =
    detail.release_date ||
    detail.first_air_date ||
    (season && season.air_date ? season.air_date : null);
  const showOverview = nonEmptyStr(detail.overview);

  const directors = [];
  if (Array.isArray(detail.created_by)) {
    for (const c of detail.created_by) {
      if (c && typeof c.name === 'string' && c.name) {
        directors.push(c.name);
      }
    }
  }

  const cast = [];
  if (detail.credits && typeof detail.credits === 'object') {
    const crew = Array.isArray(detail.credits.crew) ? detail.credits.crew : [];
    for (const member of crew) {
      if (
        member &&
        typeof member.job === 'string' &&
        member.job.toLowerCase() === 'director' &&
        typeof member.name === 'string' &&
        member.name &&
        !directors.includes(member.name)
      ) {
        directors.push(member.name);
      }
    }
    const rawCast = Array.isArray(detail.credits.cast) ? detail.credits.cast : [];
    for (const actor of rawCast.slice(0, 12)) {
      if (actor && typeof actor.name === 'string' && actor.name && !cast.includes(actor.name)) {
        cast.push(actor.name);
      }
    }
  }

  const studioSources = [
    ...(Array.isArray(detail.networks) ? detail.networks : []),
    ...(Array.isArray(detail.production_companies) ? detail.production_companies : []),
  ];
  let studio = null;
  for (const c of studioSources) {
    if (c && typeof c.name === 'string' && c.name.trim()) {
      studio = c.name;
      break;
    }
  }

  const genres = (Array.isArray(detail.genres) ? detail.genres : [])
    .map((g) => (g && typeof g.name === 'string' ? g.name : ''))
    .filter((n) => n.trim().length > 0);

  const seasonTitle = season ? nonEmptyStr(season.name) : null;
  const seasonSummary = season ? nonEmptyStr(season.overview) : null;
  const seasonPosterUrl = season ? posterUrl(season.poster_path) : null;
  const seasonNumFromBody =
    season && typeof season.season_number === 'number' ? season.season_number : null;

  let finalTitle;
  let seriesTitle;
  let seasonNum;
  let epNum;
  let summary;
  let rating;
  let pubDate;
  let epStillUrl;

  if (episode) {
    epStillUrl = posterUrl(episode.still_path);
    finalTitle = nonEmptyStr(episode.name) || showOrMovieTitle;
    seriesTitle = showOrMovieTitle;
    seasonNum =
      typeof episode.season_number === 'number' ? episode.season_number : seasonNumFromBody;
    epNum = typeof episode.episode_number === 'number' ? episode.episode_number : null;
    summary = nonEmptyStr(episode.overview) || showOverview;
    const epVote =
      typeof episode.vote_average === 'number' && episode.vote_average > 0
        ? episode.vote_average
        : null;
    const detailVote = typeof detail.vote_average === 'number' ? detail.vote_average : null;
    rating = epVote !== null ? epVote : detailVote;
    pubDate = episode.air_date || dateRaw;
  } else {
    finalTitle = showOrMovieTitle;
    seriesTitle = target === 'tv_show' ? showOrMovieTitle : null;
    seasonNum = seasonNumFromBody;
    epNum = null;
    summary = showOverview;
    rating =
      typeof detail.vote_average === 'number' && detail.vote_average > 0
        ? detail.vote_average
        : null;
    pubDate = dateRaw;
    epStillUrl = null;
  }

  const year =
    target === 'tv_show' ? parseYear(dateRaw) ?? parseYear(pubDate) : parseYear(pubDate);

  const externalIds = {
    tmdb: String(detail.id),
    tmdb_media: target === 'tv_show' ? `tv:${detail.id}` : `movie:${detail.id}`,
  };

  return {
    externalId: String(detail.id),
    target,
    title: finalTitle,
    originalTitle,
    seriesOrAlbum: seriesTitle,
    illustratorsOrDirectors: directors,
    cast,
    publisherOrStudio: studio,
    year,
    publishedDate: pubDate,
    rating,
    trackOrEpisodeNumber: epNum,
    discOrSeasonNumber: seasonNum,
    summary,
    showSummary: target === 'tv_show' ? showOverview : null,
    seasonTitle,
    seasonSummary,
    seasonPosterUrl,
    episodeStillUrl: epStillUrl,
    genres,
    coverUrl: posterUrl(detail.poster_path),
    backdropUrl: backdropUrl(detail.backdrop_path),
    externalIds,
  };
}

export default defineScraper({
  id: 'tmdb',
  name: 'TMDB',
  description:
    '全球电影与剧集权威数据库（支持电影、剧集单集 SxxExx、演职员表、海报与背景图；需在设置中填写 API Key 或 Read Token）',
  website: 'https://www.themoviedb.org',
  version: '1.0.0',
  supportedTargets: ['movie', 'tv_show'],
  requiresApiKey: true,

  isConfigured(ctx, creds) {
    return Boolean(creds && creds.tmdbApiKey && String(creds.tmdbApiKey).trim());
  },

  search(ctx, query) {
    const apiKey =
      query.creds && typeof query.creds.tmdbApiKey === 'string'
        ? query.creds.tmdbApiKey.trim()
        : '';
    if (!apiKey) return [];

    let target;
    if (query.target === 'movie') target = 'movie';
    else if (query.target === 'tv_show') target = 'tv_show';
    else if (query.season != null || query.episode != null) target = 'tv_show';
    else target = 'movie';

    const endpoint =
      target === 'tv_show'
        ? 'https://api.themoviedb.org/3/search/tv'
        : 'https://api.themoviedb.org/3/search/movie';
    const lang = query.locale || 'zh-CN';

    const extraQuery = {
      query: String(query.keyword || '').trim(),
      language: lang,
    };
    if (typeof query.year === 'number') {
      const yearParam = target === 'tv_show' ? 'first_air_date_year' : 'year';
      extraQuery[yearParam] = String(query.year);
    }

    const resp = ctx.http.get(endpoint, buildTmdbRequestOptions(query.creds, apiKey, extraQuery));
    if (!resp.ok) {
      throw new Error(`TMDB search returned HTTP ${resp.status}`);
    }

    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`invalid TMDB search JSON: ${e}`);
    }

    let seasonEp = null;
    if (query.season != null && query.episode != null) {
      seasonEp = [query.season, query.episode];
    } else if (query.season == null && query.episode != null) {
      seasonEp = [1, query.episode];
    } else if (query.season != null && query.episode == null) {
      seasonEp = [query.season, 1];
    }

    const results = Array.isArray(body && body.results) ? body.results : [];
    const scored = results.slice(0, 15).map((h, idx) => {
      const votes = typeof h.vote_count === 'number' ? h.vote_count : 0;
      const rawOrig = nonEmptyStr(h.original_title || h.original_name);
      const cand = mapTmdbHitToCandidate(h, target, seasonEp);
      const rel = scoreCandidateRelevance(
        query.keyword,
        query.year,
        cand.title,
        rawOrig,
        cand.year,
        votes,
      );
      return { rel, idx, candidate: cand };
    });

    scored.sort((a, b) => b.rel - a.rel || a.idx - b.idx);
    return scored.map((x) => x.candidate);
  },

  fetchDetail(ctx, req) {
    const apiKey =
      req.creds && typeof req.creds.tmdbApiKey === 'string' ? req.creds.tmdbApiKey.trim() : '';
    if (!apiKey) {
      throw new Error('TMDB API Key is not configured');
    }

    const [effectiveTarget, baseId, seasonEp] = parseTmdbNamespacedId(req.externalId, req.target);
    if (!baseId || !/^\d+$/.test(baseId)) {
      throw new Error(`invalid TMDB item id '${baseId}'`);
    }

    const url =
      effectiveTarget === 'tv_show'
        ? `https://api.themoviedb.org/3/tv/${baseId}`
        : `https://api.themoviedb.org/3/movie/${baseId}`;
    const locale = req.locale || 'zh-CN';

    const resp = ctx.http.get(
      url,
      buildTmdbRequestOptions(req.creds, apiKey, {
        language: locale,
        append_to_response: 'credits',
      }),
    );
    if (!resp.ok) {
      throw new Error(`TMDB item '${baseId}' not found (HTTP ${resp.status})`);
    }

    let detail;
    try {
      detail = resp.json();
    } catch (e) {
      throw new Error(`TMDB detail JSON error: ${e}`);
    }

    let seasonBody = null;
    let epBody = null;

    if (effectiveTarget === 'tv_show') {
      const s = seasonEp ? seasonEp[0] : 1;
      const seasonUrl = `https://api.themoviedb.org/3/tv/${baseId}/season/${s}`;
      try {
        const sResp = ctx.http.get(
          seasonUrl,
          buildTmdbRequestOptions(req.creds, apiKey, { language: locale }),
        );
        if (sResp.ok) {
          seasonBody = sResp.json();
        }
      } catch (_e) {
        // ignore season fetch error
      }

      if (seasonEp) {
        const e = seasonEp[1];
        if (seasonBody && Array.isArray(seasonBody.episodes)) {
          epBody = seasonBody.episodes.find((ep) => ep && ep.episode_number === e) || null;
        }
        if (!epBody) {
          const epUrl = `https://api.themoviedb.org/3/tv/${baseId}/season/${s}/episode/${e}`;
          try {
            const epResp = ctx.http.get(
              epUrl,
              buildTmdbRequestOptions(req.creds, apiKey, { language: locale }),
            );
            if (epResp.ok) {
              epBody = epResp.json();
            }
          } catch (_e) {
            // ignore episode fetch error
          }
        }
      }
    }

    return mapTmdbDetail(detail, effectiveTarget, seasonBody, epBody);
  },

  fetchSeasonEpisodes(ctx, req) {
    const apiKey =
      req.creds && typeof req.creds.tmdbApiKey === 'string' ? req.creds.tmdbApiKey.trim() : '';
    if (!apiKey) {
      throw new Error('TMDB API Key is not configured');
    }

    const [, baseId] = parseTmdbNamespacedId(req.externalId, 'tv_show');
    if (!baseId || !/^\d+$/.test(baseId)) {
      throw new Error(`invalid TMDB TV id '${baseId}'`);
    }

    const season = req.season;
    const locale = req.locale || 'zh-CN';
    const seasonUrl = `https://api.themoviedb.org/3/tv/${baseId}/season/${season}`;

    const resp = ctx.http.get(
      seasonUrl,
      buildTmdbRequestOptions(req.creds, apiKey, { language: locale }),
    );
    if (!resp.ok) {
      throw new Error(`TMDB TV '${baseId}' season ${season} not found (HTTP ${resp.status})`);
    }

    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`TMDB season JSON error: ${e}`);
    }

    const rawEpisodes = Array.isArray(body && body.episodes) ? body.episodes : [];
    const episodes = [];
    for (const ep of rawEpisodes) {
      if (!ep || typeof ep.episode_number !== 'number') continue;
      const epNum = ep.episode_number;
      const stillPath = typeof ep.still_path === 'string' ? ep.still_path.trim() : '';
      const stillUrl = stillPath ? `https://image.tmdb.org/t/p/w500${stillPath}` : null;

      episodes.push({
        seasonNumber: typeof ep.season_number === 'number' ? ep.season_number : season,
        episodeNumber: epNum,
        title: nonEmptyStr(ep.name),
        summary: nonEmptyStr(ep.overview),
        airDate: nonEmptyStr(ep.air_date),
        rating:
          typeof ep.vote_average === 'number' && ep.vote_average > 0 ? ep.vote_average : null,
        stillUrl,
        externalId: `tv:${baseId}:s${season}:e${epNum}`,
      });
    }
    return episodes;
  },
});

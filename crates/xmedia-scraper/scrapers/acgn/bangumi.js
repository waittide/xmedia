/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DEFAULT_TOOL_UA = 'xmedia/1.0 (https://github.com/xmedia-org/xmedia)';

function buildBgmHeaders(creds) {
  const ua =
    creds && typeof creds.userAgent === 'string' && creds.userAgent.trim()
      ? creds.userAgent.trim()
      : DEFAULT_TOOL_UA;
  const headers = {
    'User-Agent': ua,
    Accept: 'application/json',
  };
  const tok =
    creds && typeof creds.bangumiAccessToken === 'string' ? creds.bangumiAccessToken.trim() : '';
  if (tok) {
    headers.Authorization = `Bearer ${tok}`;
  }
  return headers;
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

function parseBgmExternalId(raw) {
  const trimmed = String(raw || '').trim();
  const epIdx = trimmed.indexOf(':ep:');
  if (epIdx >= 0) {
    const base = trimmed.slice(0, epIdx);
    const epPart = trimmed.slice(epIdx + 4);
    if (/^\d+$/.test(epPart)) {
      return { baseId: base, seasonEp: null, musicEpId: Number(epPart) };
    }
  }
  const sIdx = trimmed.indexOf(':S');
  if (sIdx >= 0) {
    const base = trimmed.slice(0, sIdx);
    const sePart = trimmed.slice(sIdx + 2);
    const eIdx = sePart.indexOf('E');
    if (eIdx >= 0) {
      const sStr = sePart.slice(0, eIdx);
      const eStr = sePart.slice(eIdx + 1);
      if (/^\d+$/.test(sStr) && /^\d+$/.test(eStr)) {
        return { baseId: base, seasonEp: [Number(sStr), Number(eStr)], musicEpId: null };
      }
    }
  }
  return { baseId: trimmed, seasonEp: null, musicEpId: null };
}

function subjectTypesForTarget(target) {
  if (target === 'book' || target === 'comic') return [1];
  if (target === 'movie' || target === 'tv_show') return [2, 6];
  if (target === 'music_album' || target === 'music_track') return [3];
  return [1, 2, 3, 6];
}

function inferTarget(subjectType, requested) {
  if (requested) return requested;
  if (subjectType === 1) return 'comic';
  if (subjectType === 3) return 'music_album';
  return 'tv_show';
}

function parseYear(dateOpt) {
  if (!dateOpt) return null;
  const trimmed = String(dateOpt).trim();
  if (trimmed.length < 4) return null;
  const head = trimmed.slice(0, 4);
  if (!/^\d{4}$/.test(head)) return null;
  const y = Number(head);
  return y > 1800 ? y : null;
}

function pad2(n) {
  return String(n).padStart(2, '0');
}

function pickCoverUrl(images) {
  if (!images || typeof images !== 'object') return null;
  const raw = images.large || images.common || images.medium || '';
  const trimmed = String(raw).trim();
  return trimmed || null;
}

function infoboxValues(item) {
  if (!item) return [];
  if (typeof item.value === 'string') {
    return item.value
      .split(/[、/,，]/)
      .map((s) => s.trim())
      .filter(Boolean);
  }
  if (Array.isArray(item.value)) {
    return item.value
      .map((kv) => (kv && typeof kv.v === 'string' ? kv.v.trim() : ''))
      .filter(Boolean);
  }
  return [];
}

function infoboxFirstRaw(item) {
  if (!item) return null;
  if (typeof item.value === 'string') {
    const t = item.value.trim();
    return t || null;
  }
  if (Array.isArray(item.value)) {
    for (const kv of item.value) {
      if (kv && typeof kv.v === 'string' && kv.v.trim()) {
        return kv.v.trim();
      }
    }
  }
  return null;
}

function applyInfoboxItem(item, state) {
  if (!item || typeof item.key !== 'string') return;
  const key = item.key.trim();
  if (
    key === '作者' ||
    key === '原作' ||
    key === '艺术家' ||
    key === '作曲' ||
    key === '演唱' ||
    key === '脚本'
  ) {
    for (const v of infoboxValues(item)) {
      if (!state.creators.includes(v)) {
        state.creators.push(v);
      }
    }
  } else if (
    key === '作画' ||
    key === '插图' ||
    key === '人物原案' ||
    key === '导演' ||
    key === '监督' ||
    key === '总导演'
  ) {
    for (const v of infoboxValues(item)) {
      if (!state.illustratorsOrDirectors.includes(v)) {
        state.illustratorsOrDirectors.push(v);
      }
    }
  } else if (
    (key === '出版社' ||
      key === '连载杂志' ||
      key === '动画制作' ||
      key === '制作' ||
      key === '厂牌') &&
    state.publisherOrStudio === null
  ) {
    state.publisherOrStudio = infoboxFirstRaw(item);
  } else if ((key === 'ISBN' || key === 'isbn') && state.isbn === null) {
    state.isbn = infoboxFirstRaw(item);
  }
}

function mapBgmToCandidate(sub, requestedTarget, seasonEp) {
  const nameCn = String(sub.name_cn || '').trim();
  const name = String(sub.name || '').trim();
  const primaryTitle = nameCn || name;
  const target = inferTarget(sub.type, requestedTarget);

  const subtitleParts = [];
  if (name && name !== primaryTitle) {
    subtitleParts.push(name);
  }
  if (target === 'tv_show' && seasonEp) {
    subtitleParts.push(`S${pad2(seasonEp[0])}E${pad2(seasonEp[1])}`);
  }

  const externalId =
    target === 'tv_show' && seasonEp ? `${sub.id}:S${seasonEp[0]}E${seasonEp[1]}` : String(sub.id);
  const coverUrl = pickCoverUrl(sub.images);
  const year = parseYear(sub.date);
  const summary = String(sub.summary || '').trim() || null;

  return {
    externalId,
    target,
    title: primaryTitle,
    subtitle: subtitleParts.length > 0 ? subtitleParts.join(' · ') : null,
    year,
    summary,
    coverUrl,
  };
}

function mapBgmDetail(sub, target, seasonEp, episode) {
  const nameCn = String(sub.name_cn || '').trim();
  const name = String(sub.name || '').trim();
  const subjectTitle = nameCn || name || null;
  const originalTitle = name || null;
  const subjectSummary = String(sub.summary || '').trim() || null;

  const infoState = {
    creators: [],
    illustratorsOrDirectors: [],
    publisherOrStudio: null,
    isbn: null,
  };

  if (Array.isArray(sub.infobox)) {
    for (const item of sub.infobox) {
      applyInfoboxItem(item, infoState);
    }
  }

  const tags = (Array.isArray(sub.tags) ? sub.tags : [])
    .slice(0, 10)
    .map((t) => String((t && t.name) || ''))
    .filter((n) => n.trim().length > 0);
  const genres = tags.slice(0, 3);
  const coverUrl = pickCoverUrl(sub.images);
  const year = parseYear(sub.date);

  let musicTrackNo = null;
  let musicDiscNo = null;
  let externalIdOut = String(sub.id);

  let finalTitle;
  let finalSummary;
  let pubDate;

  if (target === 'tv_show' && episode) {
    const epCn = String(episode.name_cn || '').trim();
    const epName = String(episode.name || '').trim();
    finalTitle = epCn || epName || subjectTitle;
    const epDesc = String(episode.desc || '').trim();
    finalSummary = epDesc || subjectSummary;
    const epAir = episode.airdate ? String(episode.airdate).trim() : '';
    pubDate = epAir || sub.date || null;
  } else if (target === 'music_track' && episode) {
    if (episode.id > 0) {
      externalIdOut = `${sub.id}:ep:${episode.id}`;
    }
    const epName = String(episode.name || '').trim();
    const epCn = String(episode.name_cn || '').trim();
    finalTitle = epName || epCn || subjectTitle;
    if (infoState.creators.length === 0 && epCn && epCn !== finalTitle) {
      infoState.creators.push(epCn);
    }
    const epVal = typeof episode.ep === 'number' && episode.ep > 0 ? episode.ep : null;
    const sortVal = typeof episode.sort === 'number' ? episode.sort : 0;
    const rawOrd = epVal !== null ? epVal : sortVal;
    if (rawOrd > 0) {
      musicTrackNo = Math.round(rawOrd);
    }
    if (typeof episode.disc === 'number' && episode.disc > 0) {
      musicDiscNo = Math.trunc(episode.disc);
    }
    const epDesc = String(episode.desc || '').trim();
    finalSummary = epDesc || subjectSummary;
    pubDate = sub.date || null;
  } else {
    finalTitle = subjectTitle;
    finalSummary = subjectSummary;
    pubDate = sub.date || null;
  }

  const seasonNum = target === 'tv_show' ? (seasonEp ? seasonEp[0] : 1) : null;
  const epNum = target === 'tv_show' && seasonEp ? seasonEp[1] : null;

  const trackOrEpisodeNumber = target === 'music_track' ? musicTrackNo : epNum;
  const discOrSeasonNumber = target === 'music_track' ? musicDiscNo : seasonNum;

  const isSeriesTarget =
    target === 'comic' ||
    target === 'tv_show' ||
    target === 'music_album' ||
    target === 'music_track';

  const rating =
    sub.rating && typeof sub.rating.score === 'number' ? sub.rating.score : null;

  return {
    externalId: externalIdOut,
    target,
    title: finalTitle,
    originalTitle,
    seriesOrAlbum: isSeriesTarget ? subjectTitle : null,
    creators: infoState.creators,
    illustratorsOrDirectors: infoState.illustratorsOrDirectors,
    publisherOrStudio: infoState.publisherOrStudio,
    year,
    publishedDate: pubDate,
    language: 'zh',
    isbn: infoState.isbn,
    rating,
    trackOrEpisodeNumber,
    discOrSeasonNumber,
    summary: finalSummary,
    showSummary: target === 'tv_show' ? subjectSummary : null,
    seasonTitle:
      seasonNum !== null ? (seasonNum === 0 ? '特别篇' : `第 ${seasonNum} 季`) : null,
    seasonSummary: target === 'tv_show' ? subjectSummary : null,
    seasonPosterUrl: target === 'tv_show' ? coverUrl : null,
    genres,
    tags,
    coverUrl,
  };
}

export default defineScraper({
  id: 'bangumi',
  name: 'Bangumi 番组计划',
  description:
    '中文 ACGN 权威资料库（支持漫画、轻小说/图书、番剧动画及 OST/同人音乐单曲与专辑刮削；免密钥可用，可选配置 Access Token）',
  website: 'https://bgm.tv',
  version: '1.0.0',
  supportedTargets: ['comic', 'book', 'tv_show', 'movie', 'music_track', 'music_album'],
  requiresApiKey: false,

  search(ctx, query) {
    const headers = buildBgmHeaders(query.creds);
    const alb =
      typeof query.albumOrSeries === 'string' && query.albumOrSeries.trim()
        ? query.albumOrSeries.trim()
        : '';
    const searchKw =
      query.target === 'music_track' && alb ? alb : String(query.keyword || '').trim();

    const payload = {
      keyword: searchKw,
      filter: {
        type: subjectTypesForTarget(query.target),
      },
    };

    const resp = ctx.http.post('https://api.bgm.tv/v0/search/subjects?limit=12', {
      headers,
      json: payload,
    });
    if (!resp.ok) {
      throw new Error(`Bangumi search returned HTTP ${resp.status}`);
    }

    let body;
    try {
      body = resp.json();
    } catch (e) {
      throw new Error(`invalid Bangumi search JSON: ${e}`);
    }
    const items = Array.isArray(body && body.data) ? body.data : [];

    if (query.target === 'music_track') {
      const epScored = [];
      const fallbackSubs = [];

      const topSubs = items.slice(0, 4);
      for (let sIdx = 0; sIdx < topSubs.length; sIdx++) {
        const s = topSubs[sIdx];
        if (!s || !s.id) continue;
        const subId = s.id;
        const votes = s.rating && typeof s.rating.total === 'number' ? s.rating.total : 0;
        const subCand = mapBgmToCandidate(s, 'music_track', null);
        const albTitle = subCand.title;
        const cover = subCand.coverUrl;
        const yr = subCand.year;
        fallbackSubs.push(subCand);

        try {
          const epResp = ctx.http.get(
            `https://api.bgm.tv/v0/episodes?subject_id=${subId}&limit=100`,
            { headers },
          );
          if (epResp.ok) {
            const epList = epResp.json();
            const eps = Array.isArray(epList && epList.data) ? epList.data : [];
            for (let eIdx = 0; eIdx < eps.length; eIdx++) {
              const ep = eps[eIdx];
              if (!ep || !ep.id) continue;
              const trName = String(ep.name || '').trim();
              if (!trName) continue;
              const epCn = String(ep.name_cn || '').trim();
              const alt = epCn || null;
              const rel = scoreCandidateRelevance(
                query.keyword,
                query.year,
                trName,
                alt,
                yr,
                votes,
              );
              if (rel <= 0 && epScored.length > 0) continue;

              const epVal = typeof ep.ep === 'number' && ep.ep > 0 ? ep.ep : null;
              const sortVal = typeof ep.sort === 'number' ? ep.sort : 0;
              const ord = epVal !== null ? epVal : sortVal;
              const subParts = [albTitle];
              if (typeof ep.disc === 'number' && ep.disc > 0) {
                subParts.push(`Disc ${Math.trunc(ep.disc)}`);
              }
              if (ord > 0) {
                subParts.push(`#${pad2(Math.round(ord))}`);
              }

              epScored.push({
                rel,
                order: sIdx * 100 + eIdx,
                candidate: {
                  externalId: `${subId}:ep:${ep.id}`,
                  target: 'music_track',
                  title: trName,
                  subtitle: subParts.join(' · '),
                  year: yr,
                  summary: null,
                  coverUrl: cover,
                },
              });
            }
          }
        } catch (_e) {
          // ignore per-subject episode lookup failure
        }
      }

      if (epScored.length > 0) {
        epScored.sort((a, b) => b.rel - a.rel || a.order - b.order);
        return epScored.slice(0, 15).map((x) => x.candidate);
      }
      return fallbackSubs;
    }

    let seasonEp = null;
    if (query.season != null && query.episode != null) {
      seasonEp = [query.season, query.episode];
    } else if (query.season == null && query.episode != null) {
      seasonEp = [1, query.episode];
    } else if (query.season != null && query.episode == null) {
      seasonEp = [query.season, 1];
    }

    const scored = items.map((s, idx) => {
      const votes = s.rating && typeof s.rating.total === 'number' ? s.rating.total : 0;
      const rawOrig = String(s.name || '').trim() || null;
      const cand = mapBgmToCandidate(s, query.target, seasonEp);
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
    const headers = buildBgmHeaders(req.creds);
    const { baseId, seasonEp, musicEpId } = parseBgmExternalId(req.externalId);
    if (!baseId || !/^\d+$/.test(baseId)) {
      throw new Error(`invalid Bangumi subject id '${baseId}'`);
    }

    const resp = ctx.http.get(`https://api.bgm.tv/v0/subjects/${baseId}`, { headers });
    if (!resp.ok) {
      throw new Error(`Bangumi subject '${baseId}' not found (HTTP ${resp.status})`);
    }

    let sub;
    try {
      sub = resp.json();
    } catch (e) {
      throw new Error(`Bangumi JSON error: ${e}`);
    }

    let matchedEp = null;
    if (req.target === 'tv_show' && seasonEp) {
      const [seasonNum, epNum] = seasonEp;
      const epType = seasonNum === 0 ? 1 : 0;
      const offset = Math.floor(Math.max(0, epNum - 1) / 100) * 100;
      const epUrl = `https://api.bgm.tv/v0/episodes?subject_id=${baseId}&type=${epType}&limit=100&offset=${offset}`;
      try {
        const epResp = ctx.http.get(epUrl, { headers });
        if (epResp.ok) {
          const epList = epResp.json();
          const eps = Array.isArray(epList && epList.data) ? epList.data : [];
          matchedEp =
            eps.find(
              (item) =>
                (typeof item.ep === 'number' && Math.abs(item.ep - epNum) < 1e-9) ||
                (typeof item.sort === 'number' && Math.abs(item.sort - epNum) < 1e-9),
            ) || null;
        }
      } catch (_e) {
        // ignore episode lookup failure
      }
    } else if (req.target === 'music_track') {
      const epUrl = `https://api.bgm.tv/v0/episodes?subject_id=${baseId}&limit=100`;
      try {
        const epResp = ctx.http.get(epUrl, { headers });
        if (epResp.ok) {
          const epList = epResp.json();
          const eps = Array.isArray(epList && epList.data) ? epList.data : [];
          if (musicEpId !== null) {
            matchedEp = eps.find((item) => item && item.id === musicEpId) || null;
          } else {
            matchedEp = eps[0] || null;
          }
        }
      } catch (_e) {
        // ignore episode lookup failure
      }
    }

    return mapBgmDetail(sub, req.target, seasonEp, matchedEp);
  },
});

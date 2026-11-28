export function buildAppleCmsV2Plugin({
  id = 'mock.video.applecms',
  name = 'Mock AppleCMS',
  baseUrl,
  apiUrl,
  group = 'Mock-Video',
  enabled = true,
  weight = 100,
  mediaHeaders = {},
  preferredPlayFrom = ['ikm3u8', 'altm3u8'],
  playUrlFilterRegex = '\\.(m3u8|mp4|mkv|webm)(\\?|$)',
  settings = [{ key: 'custom_note', label: '备注', type: 'text', default: '' }],
}) {
  const effectiveApiUrl = apiUrl || `${baseUrl}/api.php/provide/vod/`;
  return `export default definePlugin({
  id: ${JSON.stringify(id)},
  name: ${JSON.stringify(name)},
  version: '1.0.0',
  domain: 'video',
  baseUrl: ${JSON.stringify(baseUrl)},
  group: ${JSON.stringify(group)},
  enabled: ${Boolean(enabled)},
  weight: ${Number(weight)},
  mediaHeaders: ${JSON.stringify(mediaHeaders)},
  settings: ${JSON.stringify(settings)},
  getCategories(ctx) {
    const res = ctx.http.get(${JSON.stringify(effectiveApiUrl)}, { query: { ac: 'list', pg: 1 } });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const data = res.json() || {};
    return (data.class || []).map((c) => ({
      id: String(c.type_id),
      name: String(c.type_name || ''),
    }));
  },
  search(ctx, { keyword, page }) {
    const res = ctx.http.get(${JSON.stringify(effectiveApiUrl)}, {
      query: { ac: 'detail', wd: keyword || '', pg: page || 1 },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const data = res.json() || {};
    return (data.list || []).map((v) => ({
      vodId: String(v.vod_id),
      title: String(v.vod_name || ''),
      coverUrl: v.vod_pic || undefined,
      remarks: v.vod_remarks || undefined,
      year: v.vod_year || undefined,
      area: v.vod_area || undefined,
      typeName: v.type_name || undefined,
    }));
  },
  browse(ctx, { categoryId, page }) {
    const query = { ac: 'detail', pg: page || 1 };
    if (categoryId) query.t = categoryId;
    const res = ctx.http.get(${JSON.stringify(effectiveApiUrl)}, { query });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const data = res.json() || {};
    const items = (data.list || []).map((v) => ({
      vodId: String(v.vod_id),
      title: String(v.vod_name || ''),
      coverUrl: v.vod_pic || undefined,
      remarks: v.vod_remarks || undefined,
      year: v.vod_year || undefined,
      area: v.vod_area || undefined,
      typeName: v.type_name || undefined,
    }));
    return {
      items,
      total: typeof data.total === 'number' ? data.total : items.length,
      pageCount: typeof data.pagecount === 'number' ? data.pagecount : 1,
    };
  },
  getDetail(ctx, { vodId }) {
    const res = ctx.http.get(${JSON.stringify(effectiveApiUrl)}, {
      query: { ac: 'detail', ids: vodId || '' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const data = res.json() || {};
    const v = (data.list || [])[0];
    if (!v) throw new Error('Video not found: ' + vodId);
    const cleanIntro = String(v.vod_content || '')
      .replace(/<[^>]+>/g, ' ')
      .replace(/\\s+/g, ' ')
      .trim();
    const fromArr = String(v.vod_play_from || '').split('$$$');
    const urlGroups = String(v.vod_play_url || '').split('$$$').filter((s) => s.trim().length > 0);
    const filterRe = ${playUrlFilterRegex ? `new RegExp(${JSON.stringify(playUrlFilterRegex.replace(/^\(\?i\)/, ''))}, 'i')` : 'null'};
    const preferred = ${JSON.stringify(preferredPlayFrom || [])};
    const groups = [];
    for (let i = 0; i < urlGroups.length; i++) {
      const groupName = (fromArr[i] && fromArr[i].trim()) || ('line' + (i + 1));
      const rawEps = urlGroups[i].split('#').map((s) => s.trim()).filter(Boolean);
      const episodes = [];
      for (let j = 0; j < rawEps.length; j++) {
        const entry = rawEps[j];
        const idx = entry.indexOf('$');
        const epName = idx >= 0 ? entry.slice(0, idx).trim() || ('第' + (j + 1) + '集') : ('第' + (j + 1) + '集');
        const playUrl = idx >= 0 ? entry.slice(idx + 1).trim() : entry.trim();
        if (!playUrl) continue;
        if (filterRe && !filterRe.test(playUrl)) continue;
        episodes.push({ name: epName, playUrl });
      }
      if (episodes.length > 0) {
        groups.push({ name: groupName, episodes, _idx: i });
      }
    }
    groups.sort((a, b) => {
      const pa = preferred.indexOf(a.name);
      const pb = preferred.indexOf(b.name);
      const ra = pa >= 0 ? pa : 9999;
      const rb = pb >= 0 ? pb : 9999;
      if (ra !== rb) return ra - rb;
      return a._idx - b._idx;
    });
    return {
      id: String(v.vod_id),
      title: String(v.vod_name || ''),
      coverUrl: v.vod_pic || undefined,
      intro: cleanIntro || undefined,
      year: v.vod_year || undefined,
      area: v.vod_area || undefined,
      actors: v.vod_actor || undefined,
      director: v.vod_director || undefined,
      remarks: v.vod_remarks || undefined,
      playGroups: groups.map(({ name: gName, episodes }) => ({ name: gName, episodes })),
    };
  },
  getPlayInfo(ctx, { playUrl }) {
    const lower = String(playUrl || '').toLowerCase();
    return {
      streamUrl: playUrl,
      streamType: lower.includes('.mp4') ? 'mp4' : 'hls',
    };
  },
});`;
}

export function buildMockComicSources(mockBaseUrl, { strictUa = false } = {}) {
  const uaSuffix = strictUa ? '&strict_ua=1' : '';

  const mangadex = `export default definePlugin({
  id: 'mock.comic.mangadex',
  name: 'Mock MangaDex',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/comic/mangadex`)},
  group: 'Mock-Comic',
  enabled: true,
  weight: 100,
  readingDirection: 'rtl',
  headers: { 'User-Agent': 'xmedia/0.1.0' },
  search(ctx, { keyword }) {
    const url = ${JSON.stringify(`${mockBaseUrl}/comic/mangadex/manga`)} + '?title=' + encodeURIComponent(keyword || '') + '&limit=10' + ${JSON.stringify(uaSuffix)};
    const res = ctx.http.get(url);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const data = (res.json() || {}).data || [];
    return data.map((d) => {
      const rels = d.relationships || [];
      const authorRel = rels.find((r) => r.type === 'author');
      const coverRel = rels.find((r) => r.type === 'cover_art');
      return {
        title: (d.attributes && (d.attributes.title.en || d.attributes.title.zh)) || '',
        author: authorRel && authorRel.attributes ? authorRel.attributes.name : undefined,
        comicUrl: ${JSON.stringify(`${mockBaseUrl}/comic/mangadex/manga/`)} + d.id,
        coverUrl: coverRel && coverRel.attributes && coverRel.attributes.fileName
          ? ${JSON.stringify(`${mockBaseUrl}/comic/mangadex/covers/`)} + coverRel.attributes.fileName
          : undefined,
        intro: d.attributes && d.attributes.description ? d.attributes.description.en : undefined,
        kind: d.attributes ? d.attributes.status : undefined,
      };
    });
  },
  getDetail(ctx, { comicUrl }) {
    const res = ctx.http.get(comicUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = (res.json() || {}).data || {};
    const rels = d.relationships || [];
    const authorRel = rels.find((r) => r.type === 'author');
    const coverRel = rels.find((r) => r.type === 'cover_art');
    return {
      title: (d.attributes && (d.attributes.title && (d.attributes.title.en || d.attributes.title.zh))) || 'Mock MangaDex',
      comicUrl,
      author: authorRel && authorRel.attributes ? authorRel.attributes.name : undefined,
      intro: d.attributes && d.attributes.description ? d.attributes.description.en : undefined,
      coverUrl: coverRel && coverRel.attributes && coverRel.attributes.fileName
        ? ${JSON.stringify(`${mockBaseUrl}/comic/mangadex/covers/`)} + coverRel.attributes.fileName
        : undefined,
      tocUrl: d.id ? (${JSON.stringify(`${mockBaseUrl}/comic/mangadex/manga/`)} + d.id + '/feed') : (comicUrl.endsWith('/feed') ? comicUrl : comicUrl + '/feed'),
      readingDirection: 'rtl',
    };
  },
  getChapters(ctx, { tocUrl }) {
    const res = ctx.http.get(tocUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const list = (res.json() || {}).data || [];
    return list.map((c) => ({
      title: 'Ch.' + ((c.attributes && c.attributes.chapter) || '') + ' ' + ((c.attributes && c.attributes.title) || ''),
      url: ${JSON.stringify(`${mockBaseUrl}/comic/mangadex/at-home/server/`)} + c.id,
    }));
  },
  getPages(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    const base = d.baseUrl || '';
    const ch = d.chapter || {};
    const h = ch.hash || '';
    const list = (ch.dataSaver && ch.dataSaver.length) ? ch.dataSaver : (ch.data || []);
    return list.map((f) => base + '/data-saver/' + h + '/' + f);
  },
});`;

  const webtoon = `export default definePlugin({
  id: 'mock.comic.webtoon',
  name: 'Mock WEBTOON',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/comic/webtoon`)},
  group: 'Mock-Comic',
  enabled: true,
  weight: 90,
  readingDirection: 'webtoon',
  mediaHeaders: { Referer: 'https://www.webtoons.com/' },
  search(ctx, { keyword }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/comic/webtoon/search`)}, {
      query: { keyword: keyword || '' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html.selectList(res.text, '.card_lst li').map((el) => ({
      title: ctx.html.selectText(el, '.subj@text'),
      author: ctx.html.selectText(el, '.author@text') || undefined,
      comicUrl: ctx.html.selectText(el, 'a@href', res.url),
      coverUrl: ctx.html.selectText(el, 'img@src', res.url) || undefined,
    })).filter((item) => item.title && item.comicUrl);
  },
  getDetail(ctx, { comicUrl }) {
    const res = ctx.http.get(comicUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return {
      title: ctx.html.selectText(res.text, 'h1.subj@text') || 'Webtoon',
      comicUrl,
      author: ctx.html.selectText(res.text, '.author@text') || undefined,
      intro: ctx.html.selectText(res.text, '.summary@text') || undefined,
      kind: ctx.html.selectText(res.text, '.genre@text') || undefined,
      coverUrl: ctx.html.selectText(res.text, 'img.detail_cover@src', res.url) || undefined,
      tocUrl: comicUrl,
      readingDirection: 'webtoon',
    };
  },
  getChapters(ctx, { tocUrl }) {
    const visited = new Set();
    const chapters = [];
    let nextUrl = tocUrl;
    for (let guard = 0; guard < 10 && nextUrl && !visited.has(nextUrl); guard++) {
      visited.add(nextUrl);
      const res = ctx.http.get(nextUrl);
      if (!res.ok) throw new Error('HTTP ' + res.status);
      const items = ctx.html.selectList(res.text, '#_listUl li');
      for (const el of items) {
        const title = ctx.html.selectText(el, '.subj@text');
        const url = ctx.html.selectText(el, 'a@href', res.url);
        if (title && url) chapters.push({ title, url });
      }
      nextUrl = ctx.html.selectText(res.text, '.paginate a.pg_next@href', res.url) || '';
    }
    return chapters;
  },
  getPages(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html
      .selectList(res.text, '#_imageList img')
      .map((el) => ctx.html.selectText(el, 'img@data-url', res.url))
      .filter(Boolean);
  },
});`;

  const xkcd = `export default definePlugin({
  id: 'mock.comic.xkcd',
  name: 'Mock XKCD',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd`)},
  group: 'Mock-Comic',
  enabled: true,
  weight: 80,
  readingDirection: 'ltr',
  exploreCategories: [{ id: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)}, title: 'Latest' }],
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{
      title: d.title,
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)},
      coverUrl: d.img,
      intro: d.alt,
    }];
  },
  explore(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{
      title: d.title,
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)},
      coverUrl: d.img,
      intro: d.alt,
    }];
  },
  getDetail(ctx, { comicUrl }) {
    const res = ctx.http.get(comicUrl || ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return {
      title: d.title,
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)},
      coverUrl: d.img,
      intro: d.alt,
      tocUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)},
      readingDirection: 'ltr',
    };
  },
  getChapters(ctx, { tocUrl }) {
    const res = ctx.http.get(tocUrl || ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{ title: d.title, url: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)} }];
  },
  getPages(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl || ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return d.img ? [d.img] : [];
  },
});`;

  return {
    mangadex,
    webtoon,
    xkcd,
    all: [mangadex, webtoon, xkcd],
  };
}

export function buildMockMusicSources(mockBaseUrl) {
  const gdstudio = `export default definePlugin({
  id: 'mock.music.gdstudio',
  name: 'Mock GDStudio',
  version: '1.0.0',
  domain: 'music',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/music/gdstudio`)},
  group: 'Mock-Music',
  enabled: true,
  weight: 100,
  qualities: ['128', '320', 'flac'],
  search(ctx, { keyword, page, limit }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/music/gdstudio/api.php`)}, {
      query: { types: 'search', source: 'netease', name: keyword || '', count: limit || 20, pages: page || 1 },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const arr = res.json() || [];
    return arr.map((t) => ({
      id: String(t.id),
      title: String(t.name || ''),
      artists: Array.isArray(t.artist) ? t.artist : [String(t.artist || '')],
      album: t.album || null,
      coverId: t.pic_id ? String(t.pic_id) : null,
      urlId: t.url_id ? String(t.url_id) : String(t.id),
      lyricId: t.lyric_id ? String(t.lyric_id) : String(t.id),
    }));
  },
  getStream(ctx, { id, urlId, quality }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/music/gdstudio/api.php`)}, {
      query: { types: 'url', source: 'netease', id: urlId || id, br: quality || '320' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    if (!d.url) return null;
    return { url: d.url, bitrate: Number(d.br) || 320, format: 'mp3' };
  },
  getCover(ctx, { id, coverId }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/music/gdstudio/api.php`)}, {
      query: { types: 'pic', source: 'netease', id: coverId || id, size: 300 },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return d.url || null;
  },
  getLyrics(ctx, { id, lyricId }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/music/gdstudio/api.php`)}, {
      query: { types: 'lyric', source: 'netease', id: lyricId || id },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return { lyric: d.lyric || '', translatedLyric: d.tlyric || null };
  },
});`;

  const audius = `export default definePlugin({
  id: 'mock.music.audius',
  name: 'Mock Audius',
  version: '1.0.0',
  domain: 'music',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/music/audius`)},
  group: 'Mock-Music',
  enabled: true,
  weight: 90,
  qualities: ['320'],
  exploreCategories: [{ id: ${JSON.stringify(`${mockBaseUrl}/music/audius/v1/tracks/trending`)}, title: 'Trending' }],
  search(ctx, { keyword }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/music/audius/v1/tracks/search`)}, {
      query: { query: keyword || '' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const list = (res.json() || {}).data || [];
    return list.map((t) => ({
      id: String(t.id),
      title: String(t.title || ''),
      artist: (t.user && t.user.name) || '',
      durationSecs: typeof t.duration === 'number' ? t.duration : undefined,
      coverUrl: (t.artwork && t.artwork['150x150']) || null,
      playUrl: ${JSON.stringify(`${mockBaseUrl}/music/audius/v1/tracks/`)} + t.id + '/stream',
      format: 'mp3',
    }));
  },
  explore(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/music/audius/v1/tracks/trending`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const list = (res.json() || {}).data || [];
    return list.map((t) => ({
      id: String(t.id),
      title: String(t.title || ''),
      artist: (t.user && t.user.name) || '',
      durationSecs: typeof t.duration === 'number' ? t.duration : undefined,
      coverUrl: (t.artwork && t.artwork['150x150']) || null,
      playUrl: ${JSON.stringify(`${mockBaseUrl}/music/audius/v1/tracks/`)} + t.id + '/stream',
      format: 'mp3',
    }));
  },
  getStream(ctx, { id, playUrl }) {
    return {
      url: playUrl || (${JSON.stringify(`${mockBaseUrl}/music/audius/v1/tracks/`)} + id + '/stream'),
      format: 'mp3',
    };
  },
});`;

  return {
    gdstudio,
    audius,
    all: [gdstudio, audius],
  };
}

export function buildMockVideoSources(mockBaseUrl) {
  const applecms = buildAppleCmsV2Plugin({
    id: 'mock.video.applecms',
    name: 'Mock AppleCMS',
    baseUrl: `${mockBaseUrl}/video/applecms`,
    apiUrl: `${mockBaseUrl}/video/applecms/api.php/provide/vod/`,
    group: 'Mock-Video',
    enabled: true,
    weight: 100,
  });

  const applecmsToken = buildAppleCmsV2Plugin({
    id: 'mock.video.applecms.token',
    name: 'Mock AppleCMS Token',
    baseUrl: `${mockBaseUrl}/video/applecms-token`,
    apiUrl: `${mockBaseUrl}/video/applecms/api.php/provide/vod/`,
    group: 'Mock-Video',
    enabled: true,
    weight: 85,
    mediaHeaders: { 'X-Video-Token': 'secret123' },
  });

  const peertube = `export default definePlugin({
  id: 'mock.video.peertube',
  name: 'Mock PeerTube',
  version: '1.0.0',
  domain: 'video',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/video/peertube`)},
  group: 'Mock-Video',
  enabled: true,
  weight: 90,
  search(ctx, { keyword }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/video/peertube/api/v1/search/videos`)}, {
      query: { search: keyword || '' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const list = (res.json() || {}).data || [];
    return list.map((v) => ({
      vodId: String(v.uuid),
      title: String(v.name || ''),
      coverUrl: v.thumbnailPath ? (${JSON.stringify(mockBaseUrl)} + v.thumbnailPath) : undefined,
      detailUrl: ${JSON.stringify(`${mockBaseUrl}/video/peertube/api/v1/videos/`)} + v.uuid,
    }));
  },
  getDetail(ctx, { vodId, detailUrl }) {
    const target = detailUrl || (${JSON.stringify(`${mockBaseUrl}/video/peertube/api/v1/videos/`)} + (vodId || 'pt-vid-1'));
    const res = ctx.http.get(target);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    const episodes = (d.files || []).map((f) => ({
      name: ((f.resolution && f.resolution.id) ? f.resolution.id : 360) + 'p',
      playUrl: f.fileUrl,
    })).filter((e) => e.playUrl);
    return {
      id: String(d.uuid || vodId || 'pt-vid-1'),
      title: String(d.name || ''),
      intro: d.description || undefined,
      playGroups: episodes.length > 0 ? [{ name: 'PeerTube', episodes }] : [],
    };
  },
  getPlayInfo(ctx, { playUrl }) {
    return { streamUrl: playUrl, streamType: 'mp4' };
  },
});`;

  return {
    applecms,
    applecmsToken,
    peertube,
    all: [applecms, peertube],
  };
}

export function buildMockBookSources(mockBaseUrl) {
  const basicBook = `export default definePlugin({
  id: 'mock.book.basic',
  name: 'Mock Legado Book',
  version: '1.0.0',
  domain: 'book',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/book`)},
  group: 'Mock-Book',
  enabled: true,
  weight: 100,
  search(ctx, { keyword }) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/comic/webtoon/search`)}, {
      query: { keyword: keyword || '' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html.selectList(res.text, '.card_lst li').map((el) => ({
      name: ctx.html.selectText(el, '.subj@text'),
      author: ctx.html.selectText(el, '.author@text') || undefined,
      bookUrl: ctx.html.selectText(el, 'a@href', res.url),
      coverUrl: ctx.html.selectText(el, 'img@src', res.url) || undefined,
    })).filter((b) => b.name && b.bookUrl);
  },
  getBookInfo(ctx, { bookUrl }) {
    const res = ctx.http.get(bookUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return {
      name: ctx.html.selectText(res.text, 'h1.subj@text') || 'Mock Book',
      bookUrl,
      author: ctx.html.selectText(res.text, '.author@text') || undefined,
      intro: ctx.html.selectText(res.text, '.summary@text') || undefined,
      tocUrl: bookUrl,
    };
  },
  getToc(ctx, { tocUrl }) {
    const res = ctx.http.get(tocUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html.selectList(res.text, '#_listUl li').map((el) => ({
      title: ctx.html.selectText(el, '.subj@text'),
      url: ctx.html.selectText(el, 'a@href', res.url),
    })).filter((c) => c.title && c.url);
  },
  getChapterContent(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html.selectText(res.text, 'body@text') || 'Mock chapter body';
  },
});`;
  return { basicBook, all: [basicBook] };
}

export function buildEdgeMockSources(mockBaseUrl) {
  return {
    error502: `export default definePlugin({
  id: 'edge.comic.502',
  name: 'Edge 502 Source',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/error-502`)},
  group: 'Edge',
  enabled: true,
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/edge/error-502`)});
    if (!res.ok) throw new Error('Upstream HTTP ' + res.status);
    return (res.json().items || []).map((i) => ({ title: i.title, comicUrl: i.url }));
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    delayTimeout: `export default definePlugin({
  id: 'edge.comic.delay',
  name: 'Edge Slow Timeout Source',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/delay`)},
  group: 'Edge',
  enabled: true,
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/edge/delay?ms=25000`)});
    if (!res.ok) throw new Error('Upstream HTTP ' + res.status);
    return [];
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    malformedJson: `export default definePlugin({
  id: 'edge.comic.malformed.json',
  name: 'Edge Malformed JSON',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/malformed-json`)},
  group: 'Edge',
  enabled: true,
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/edge/malformed-json`)});
    const d = res.json();
    return (d.items || []).map((i) => ({ title: i.title, comicUrl: i.url }));
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    malformedHtml: `export default definePlugin({
  id: 'edge.comic.malformed.html',
  name: 'Edge Malformed HTML',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/malformed-html`)},
  group: 'Edge',
  enabled: true,
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/edge/malformed-html`)});
    return ctx.html.selectList(res.text, '.item').map((el) => ({
      title: ctx.html.selectText(el, '@text'),
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)},
    })).filter((i) => i.title);
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    gbkHtml: `export default definePlugin({
  id: 'edge.comic.gbk',
  name: 'Edge GBK HTML',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/gbk-html`)},
  group: 'Edge',
  enabled: true,
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/edge/gbk-html`)});
    return ctx.html.selectList(res.text, 'h1.title').map((el) => ({
      title: ctx.html.selectText(el, '@text'),
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)},
    })).filter((i) => i.title);
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    postEcho: `export default definePlugin({
  id: 'edge.comic.post.echo',
  name: 'Edge POST Echo',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/post-echo`)},
  group: 'Edge',
  enabled: true,
  search(ctx, { keyword }) {
    const res = ctx.http.request({
      url: ${JSON.stringify(`${mockBaseUrl}/edge/post-echo`)},
      method: 'POST',
      headers: { 'X-Custom': 'abc', 'Content-Type': 'application/x-www-form-urlencoded' },
      body: 'q=' + (keyword || ''),
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return (res.json().items || []).map((i) => ({
      title: i.title,
      author: i.author,
      comicUrl: i.url,
    }));
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    cookieGated: `export default definePlugin({
  id: 'edge.comic.cookie.gated',
  name: 'Edge Cookie Gated Comic',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/gated`)},
  group: 'Edge',
  enabled: true,
  auth: {
    password: {
      login(ctx, { username, password }) {
        const res = ctx.http.post(${JSON.stringify(`${mockBaseUrl}/edge/auth/login`)}, {
          json: { username: username || '', password: password || '' },
        });
        if (!res.ok) {
          return { ok: false, message: 'Invalid credentials (' + res.status + ')' };
        }
        return {
          ok: true,
          message: 'Logged in',
          profile: { loggedIn: true, nickname: username },
        };
      },
    },
    logout(ctx) {
      ctx.cookies.clear();
      return { ok: true };
    },
  },
  search(ctx) {
    const res = ctx.http.get(${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{
      title: d.title || 'Gated Comic',
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/edge/gated/comic-pages`)},
    }];
  },
  getDetail() {
    return {
      title: 'Gated Comic',
      comicUrl: ${JSON.stringify(`${mockBaseUrl}/edge/gated/comic-pages`)},
      tocUrl: ${JSON.stringify(`${mockBaseUrl}/edge/gated/comic-pages`)},
    };
  },
  getChapters() {
    return [{
      title: 'Gated Chapter 1',
      url: ${JSON.stringify(`${mockBaseUrl}/edge/gated/comic-pages`)},
    }];
  },
  getPages(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl || ${JSON.stringify(`${mockBaseUrl}/edge/gated/comic-pages`)});
    if (!res.ok) throw new Error('Auth required: HTTP ' + res.status);
    const d = res.json() || {};
    return Array.isArray(d.pages) ? d.pages : [];
  },
});`,

    quickJsInfiniteLoop: `export default definePlugin({
  id: 'edge.comic.qjs.loop',
  name: 'Edge QuickJS Infinite Loop',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/qjs-loop`)},
  group: 'Edge',
  enabled: true,
  search() {
    while (true) {}
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    quickJsMemoryHog: `export default definePlugin({
  id: 'edge.comic.qjs.oom',
  name: 'Edge QuickJS Memory Hog',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/qjs-oom`)},
  group: 'Edge',
  enabled: true,
  search() {
    const arr = new Array(100000000).fill(1);
    return [{ title: String(arr.length), comicUrl: 'https://example.com' }];
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,

    quickJsHttpFlood: `export default definePlugin({
  id: 'edge.comic.qjs.http',
  name: 'Edge QuickJS HTTP Flood',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: ${JSON.stringify(`${mockBaseUrl}/edge/qjs-http`)},
  group: 'Edge',
  enabled: true,
  search(ctx) {
    for (let i = 0; i < 40; i++) {
      ctx.http.get(${JSON.stringify(`${mockBaseUrl}/comic/xkcd/info.0.json`)});
    }
    return [];
  },
  getChapters() { return []; },
  getPages() { return []; },
});`,
  };
}

export function buildLiveV2SourcePacks() {
  const comic = [
    `export default definePlugin({
  id: 'live.comic.mangadex',
  name: 'MangaDex Public',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: 'https://api.mangadex.org',
  group: 'Public-Comic',
  enabled: true,
  weight: 100,
  readingDirection: 'rtl',
  headers: { 'User-Agent': 'xmedia/0.1.0' },
  search(ctx, { keyword }) {
    const res = ctx.http.get('https://api.mangadex.org/manga', {
      query: { title: keyword || 'Yotsuba', limit: 10, 'includes[]': 'cover_art' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ((res.json() || {}).data || []).map((d) => {
      const cover = (d.relationships || []).find((r) => r.type === 'cover_art');
      const titleObj = (d.attributes && d.attributes.title) || {};
      const firstTitle = titleObj.en || titleObj.ja || Object.values(titleObj)[0] || d.id;
      return {
        title: firstTitle,
        comicUrl: 'https://api.mangadex.org/manga/' + d.id,
        coverUrl: cover && cover.attributes && cover.attributes.fileName
          ? 'https://uploads.mangadex.org/covers/' + d.id + '/' + cover.attributes.fileName + '.256.jpg'
          : undefined,
      };
    });
  },
  getDetail(ctx, { comicUrl }) {
    const res = ctx.http.get(comicUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = (res.json() || {}).data || {};
    const titleObj = (d.attributes && d.attributes.title) || {};
    return {
      title: titleObj.en || Object.values(titleObj)[0] || 'MangaDex',
      comicUrl,
      tocUrl: 'https://api.mangadex.org/manga/' + d.id + '/feed?translatedLanguage[]=en&limit=20&order[chapter]=asc',
      readingDirection: 'rtl',
    };
  },
  getChapters(ctx, { tocUrl }) {
    const res = ctx.http.get(tocUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ((res.json() || {}).data || [])
      .filter((c) => !c.attributes || !c.attributes.externalUrl)
      .map((c) => ({
        title: 'Ch.' + ((c.attributes && c.attributes.chapter) || '1') + ' ' + ((c.attributes && c.attributes.title) || ''),
        url: 'https://api.mangadex.org/at-home/server/' + c.id,
      }));
  },
  getPages(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    const ch = d.chapter || {};
    const files = (ch.dataSaver && ch.dataSaver.length) ? ch.dataSaver : (ch.data || []);
    const mode = (ch.dataSaver && ch.dataSaver.length) ? 'data-saver' : 'data';
    return files.map((f) => d.baseUrl + '/' + mode + '/' + ch.hash + '/' + f);
  },
});`,
    `export default definePlugin({
  id: 'live.comic.xkcd',
  name: 'XKCD Public',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: 'https://xkcd.com',
  group: 'Public-Comic',
  enabled: true,
  weight: 90,
  exploreCategories: [{ id: 'https://xkcd.com/info.0.json', title: 'Latest' }],
  search(ctx) {
    const res = ctx.http.get('https://xkcd.com/info.0.json');
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{ title: d.title, comicUrl: 'https://xkcd.com/info.0.json', coverUrl: d.img, intro: d.alt }];
  },
  explore(ctx) {
    const res = ctx.http.get('https://xkcd.com/info.0.json');
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{ title: d.title, comicUrl: 'https://xkcd.com/info.0.json', coverUrl: d.img, intro: d.alt }];
  },
  getDetail(ctx) {
    const res = ctx.http.get('https://xkcd.com/info.0.json');
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return { title: d.title, comicUrl: 'https://xkcd.com/info.0.json', coverUrl: d.img, intro: d.alt, tocUrl: 'https://xkcd.com/info.0.json' };
  },
  getChapters(ctx) {
    const res = ctx.http.get('https://xkcd.com/info.0.json');
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return [{ title: d.title || 'Latest', url: 'https://xkcd.com/info.0.json' }];
  },
  getPages(ctx) {
    const res = ctx.http.get('https://xkcd.com/info.0.json');
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return d.img ? [d.img] : [];
  },
});`,
    `export default definePlugin({
  id: 'live.comic.webtoon',
  name: 'WEBTOON Public',
  version: '1.0.0',
  domain: 'comic',
  baseUrl: 'https://www.webtoons.com',
  group: 'Public-Comic',
  enabled: true,
  weight: 80,
  readingDirection: 'webtoon',
  mediaHeaders: { Referer: 'https://www.webtoons.com/' },
  search(ctx, { keyword }) {
    const res = ctx.http.get('https://www.webtoons.com/en/search', { query: { keyword: keyword || 'Tower' } });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html.selectList(res.text, '.card_lst li').map((el) => ({
      title: ctx.html.selectText(el, '.subj@text'),
      author: ctx.html.selectText(el, '.author@text') || undefined,
      comicUrl: ctx.html.selectText(el, 'a@href', res.url),
      coverUrl: ctx.html.selectText(el, 'img@src', res.url) || undefined,
    })).filter((i) => i.title && i.comicUrl);
  },
  getDetail(ctx, { comicUrl }) {
    return { title: 'WEBTOON', comicUrl, tocUrl: comicUrl, readingDirection: 'webtoon' };
  },
  getChapters(ctx, { tocUrl }) {
    const res = ctx.http.get(tocUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html.selectList(res.text, '#_listUl li').map((el) => ({
      title: ctx.html.selectText(el, '.subj@text') || 'Episode',
      url: ctx.html.selectText(el, 'a@href', res.url),
    })).filter((c) => c.url);
  },
  getPages(ctx, { chapterUrl }) {
    const res = ctx.http.get(chapterUrl);
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ctx.html
      .selectList(res.text, '#_imageList img')
      .map((el) => ctx.html.selectText(el, 'img@data-url', res.url))
      .filter(Boolean);
  },
});`,
  ];

  const music = [
    `export default definePlugin({
  id: 'live.music.gdstudio',
  name: 'GDStudio Music',
  version: '1.0.0',
  domain: 'music',
  baseUrl: 'https://music-api.gdstudio.xyz',
  group: 'Public-Music',
  enabled: true,
  weight: 100,
  qualities: ['128', '320'],
  search(ctx, { keyword, page, limit }) {
    const res = ctx.http.get('https://music-api.gdstudio.xyz/api.php', {
      query: { types: 'search', source: 'netease', name: keyword || 'Jay', count: limit || 20, pages: page || 1 },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return (res.json() || []).map((t) => ({
      id: String(t.id),
      title: String(t.name || ''),
      artists: Array.isArray(t.artist) ? t.artist : [String(t.artist || '')],
      album: t.album || null,
      coverId: t.pic_id ? String(t.pic_id) : null,
      urlId: t.url_id ? String(t.url_id) : String(t.id),
      lyricId: t.lyric_id ? String(t.lyric_id) : String(t.id),
    }));
  },
  getStream(ctx, { id, urlId, quality }) {
    const res = ctx.http.get('https://music-api.gdstudio.xyz/api.php', {
      query: { types: 'url', source: 'netease', id: urlId || id, br: quality || '320' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    return d.url ? { url: d.url, bitrate: Number(d.br) || 320 } : null;
  },
  getCover(ctx, { id, coverId }) {
    const res = ctx.http.get('https://music-api.gdstudio.xyz/api.php', {
      query: { types: 'pic', source: 'netease', id: coverId || id, size: 300 },
    });
    if (!res.ok) return null;
    return (res.json() || {}).url || null;
  },
  getLyrics(ctx, { id, lyricId }) {
    const res = ctx.http.get('https://music-api.gdstudio.xyz/api.php', {
      query: { types: 'lyric', source: 'netease', id: lyricId || id },
    });
    if (!res.ok) return null;
    const d = res.json() || {};
    return { lyric: d.lyric || '', translatedLyric: d.tlyric || null };
  },
});`,
    `export default definePlugin({
  id: 'live.music.audius',
  name: 'Audius Public',
  version: '1.0.0',
  domain: 'music',
  baseUrl: 'https://discoveryprovider.audius.co',
  group: 'Public-Music',
  enabled: true,
  weight: 90,
  exploreCategories: [{ id: 'https://discoveryprovider.audius.co/v1/tracks/trending', title: 'Trending' }],
  search(ctx, { keyword }) {
    const res = ctx.http.get('https://discoveryprovider.audius.co/v1/tracks/search', {
      query: { query: keyword || 'lofi', app_name: 'xmedia' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ((res.json() || {}).data || []).map((t) => ({
      id: String(t.id),
      title: String(t.title || ''),
      artist: (t.user && t.user.name) || '',
      durationSecs: typeof t.duration === 'number' ? t.duration : undefined,
      coverUrl: (t.artwork && t.artwork['150x150']) || null,
      playUrl: 'https://discoveryprovider.audius.co/v1/tracks/' + t.id + '/stream?app_name=xmedia',
    }));
  },
  explore(ctx) {
    const res = ctx.http.get('https://discoveryprovider.audius.co/v1/tracks/trending', {
      query: { app_name: 'xmedia' },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ((res.json() || {}).data || []).map((t) => ({
      id: String(t.id),
      title: String(t.title || ''),
      artist: (t.user && t.user.name) || '',
      durationSecs: typeof t.duration === 'number' ? t.duration : undefined,
      coverUrl: (t.artwork && t.artwork['150x150']) || null,
      playUrl: 'https://discoveryprovider.audius.co/v1/tracks/' + t.id + '/stream?app_name=xmedia',
    }));
  },
  getStream(ctx, { id, playUrl }) {
    return { url: playUrl || ('https://discoveryprovider.audius.co/v1/tracks/' + id + '/stream?app_name=xmedia') };
  },
});`,
    `export default definePlugin({
  id: 'live.music.itunes',
  name: 'iTunes LRCLIB Preview',
  version: '1.0.0',
  domain: 'music',
  baseUrl: 'https://itunes.apple.com',
  group: 'Public-Music',
  enabled: true,
  weight: 80,
  search(ctx, { keyword, limit }) {
    const res = ctx.http.get('https://itunes.apple.com/search', {
      query: { term: keyword || 'Coldplay', media: 'music', entity: 'song', limit: limit || 10 },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ((res.json() || {}).results || []).filter((r) => r.previewUrl).map((r) => ({
      id: String(r.trackId),
      title: String(r.trackName || ''),
      artist: String(r.artistName || ''),
      album: r.collectionName || null,
      durationMs: r.trackTimeMillis,
      coverUrl: r.artworkUrl100 || null,
      playUrl: r.previewUrl,
      format: 'm4a',
    }));
  },
  getStream(ctx, { playUrl }) {
    return playUrl ? { url: playUrl, format: 'm4a' } : null;
  },
});`,
  ];

  const video = [
    `export default definePlugin({
  id: 'live.video.framatube',
  name: 'PeerTube Framatube',
  version: '1.0.0',
  domain: 'video',
  baseUrl: 'https://framatube.org',
  group: 'Public-Video',
  enabled: true,
  weight: 100,
  search(ctx, { keyword }) {
    const res = ctx.http.get('https://framatube.org/api/v1/search/videos', {
      query: { search: keyword || 'Blender', count: 10 },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    return ((res.json() || {}).data || []).map((v) => ({
      vodId: String(v.uuid),
      title: String(v.name || ''),
      coverUrl: v.thumbnailPath ? ('https://framatube.org' + v.thumbnailPath) : undefined,
      detailUrl: 'https://framatube.org/api/v1/videos/' + v.uuid,
    }));
  },
  getDetail(ctx, { vodId, detailUrl }) {
    const res = ctx.http.get(detailUrl || ('https://framatube.org/api/v1/videos/' + vodId));
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    const files = (d.files && d.files.length)
      ? d.files
      : ((d.streamingPlaylists && d.streamingPlaylists[0] && d.streamingPlaylists[0].files) || []);
    const episodes = files.map((f, i) => ({
      name: ((f.resolution && (f.resolution.label || (f.resolution.id + 'p'))) || ('Ep' + (i + 1))),
      playUrl: f.fileUrl,
    })).filter((e) => e.playUrl);
    if (episodes.length === 0 && d.streamingPlaylists && d.streamingPlaylists[0] && d.streamingPlaylists[0].playlistUrl) {
      episodes.push({ name: 'HLS', playUrl: d.streamingPlaylists[0].playlistUrl });
    }
    return {
      id: String(d.uuid || vodId),
      title: String(d.name || ''),
      intro: d.description || undefined,
      playGroups: episodes.length > 0 ? [{ name: 'PeerTube', episodes }] : [],
    };
  },
  getPlayInfo(ctx, { playUrl }) {
    return {
      streamUrl: playUrl,
      streamType: String(playUrl || '').includes('.m3u8') ? 'hls' : 'mp4',
    };
  },
});`,
    `export default definePlugin({
  id: 'live.video.archive',
  name: 'Internet Archive Video',
  version: '1.0.0',
  domain: 'video',
  baseUrl: 'https://archive.org',
  group: 'Public-Video',
  enabled: true,
  weight: 90,
  search(ctx, { keyword }) {
    const res = ctx.http.get('https://archive.org/advancedsearch.php', {
      query: {
        q: (keyword || 'Big Buck Bunny') + ' AND mediatype:movies',
        'fl[]': 'identifier,title',
        rows: 10,
        output: 'json',
      },
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const docs = (((res.json() || {}).response || {}).docs) || [];
    return docs.map((d) => ({
      vodId: String(d.identifier),
      title: String(d.title || d.identifier),
      coverUrl: 'https://archive.org/services/img/' + d.identifier,
      detailUrl: 'https://archive.org/metadata/' + d.identifier,
    }));
  },
  getDetail(ctx, { vodId, detailUrl }) {
    const res = ctx.http.get(detailUrl || ('https://archive.org/metadata/' + vodId));
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const d = res.json() || {};
    const id = (d.metadata && d.metadata.identifier) || vodId;
    const mp4s = (d.files || []).filter((f) => f && f.name && String(f.name).toLowerCase().endsWith('.mp4'));
    const episodes = mp4s.slice(0, 5).map((f) => ({
      name: String(f.name),
      playUrl: 'https://archive.org/download/' + id + '/' + encodeURIComponent(f.name),
    }));
    return {
      id: String(id),
      title: String((d.metadata && d.metadata.title) || id),
      playGroups: episodes.length > 0 ? [{ name: 'MP4', episodes }] : [],
    };
  },
  getPlayInfo(ctx, { playUrl }) {
    return { streamUrl: playUrl, streamType: 'mp4' };
  },
});`,
  ];

  return { comic, music, video };
}

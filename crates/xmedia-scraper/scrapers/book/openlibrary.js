/// <reference path="../../../../docs/scraper-sdk.d.ts" />

const DEFAULT_TOOL_UA = 'xmedia/0.1.0 (https://github.com/xmedia-org/xmedia)';
const OL_SEARCH_URL = 'https://openlibrary.org/search.json';
const OL_FIELDS =
  'key,title,author_name,first_publish_year,publisher,isbn,language,subject,cover_i';

function buildHeaders(creds) {
  const customUa =
    creds && typeof creds.userAgent === 'string' ? creds.userAgent.trim() : '';
  return {
    'User-Agent': customUa || DEFAULT_TOOL_UA,
  };
}

function stripWorksPrefix(raw) {
  return String(raw ?? '')
    .trim()
    .replace(/^(\/works\/)+/, '');
}

function extractDescriptionText(desc) {
  if (typeof desc === 'string') {
    const t = desc.trim();
    return t || null;
  }
  if (desc && typeof desc === 'object' && typeof desc.value === 'string') {
    const t = desc.value.trim();
    return t || null;
  }
  return null;
}

function mapOlDocToCandidate(doc) {
  const workId = stripWorksPrefix(doc?.key ?? '');
  const coverId =
    typeof doc?.cover_i === 'number' && Number.isFinite(doc.cover_i) && doc.cover_i > 0
      ? Math.trunc(doc.cover_i)
      : null;
  const coverUrl =
    coverId != null ? `https://covers.openlibrary.org/b/id/${coverId}-L.jpg` : null;

  const authorNames = Array.isArray(doc?.author_name)
    ? doc.author_name.filter((s) => typeof s === 'string')
    : [];
  const publishers = Array.isArray(doc?.publisher)
    ? doc.publisher.filter((s) => typeof s === 'string')
    : [];

  const sub = [];
  if (authorNames.length > 0) {
    sub.push(authorNames.join(', '));
  }
  if (publishers.length > 0) {
    sub.push(publishers[0]);
  }

  return {
    externalId: workId,
    target: 'book',
    title: String(doc?.title ?? ''),
    subtitle: sub.length > 0 ? sub.join(' · ') : null,
    year:
      typeof doc?.first_publish_year === 'number' &&
      Number.isFinite(doc.first_publish_year)
        ? Math.trunc(doc.first_publish_year)
        : null,
    summary: null,
    coverUrl,
  };
}

export default defineScraper({
  id: 'openlibrary',
  name: 'OpenLibrary',
  description: '互联网档案馆开放图书目录（支持书名、作者、ISBN 与高清封面检索，免密钥）',
  website: 'https://openlibrary.org',
  version: '1.0.0',
  supportedTargets: ['book'],
  requiresApiKey: false,

  search(ctx, query) {
    const creds = query.creds || ctx.settings || {};
    const headers = buildHeaders(creds);
    const isbn = query.isbn ? String(query.isbn).trim() : '';

    let params;
    if (isbn) {
      params = {
        isbn,
        fields: OL_FIELDS,
        limit: '12',
      };
    } else {
      let q = String(query.keyword ?? '').trim();
      const author = query.artistOrAuthor ? String(query.artistOrAuthor).trim() : '';
      if (author) {
        q = `${q} ${author}`;
      }
      params = {
        q,
        fields: OL_FIELDS,
        limit: '12',
      };
    }

    const resp = ctx.http.get(OL_SEARCH_URL, { headers, query: params });
    if (!resp.ok) {
      throw new Error(`OpenLibrary search returned HTTP ${resp.status}`);
    }
    const parsed = resp.json();
    const docs = parsed && Array.isArray(parsed.docs) ? parsed.docs : [];
    return docs.map(mapOlDocToCandidate);
  },

  fetchDetail(ctx, req) {
    const creds = req.creds || ctx.settings || {};
    const headers = buildHeaders(creds);
    const workId = stripWorksPrefix(req.externalId);
    if (!workId || workId.length > 32 || !/^[A-Za-z0-9]+$/.test(workId)) {
      throw new Error(`invalid OpenLibrary work id '${workId}'`);
    }

    const workKey = `/works/${workId}`;
    const workUrl = `https://openlibrary.org/works/${workId}.json`;

    let workDetail = null;
    try {
      const workResp = ctx.http.get(workUrl, { headers });
      if (workResp.ok) {
        const parsed = workResp.json();
        if (parsed && typeof parsed === 'object') {
          workDetail = parsed;
        }
      }
    } catch {
      workDetail = null;
    }

    let docOpt = null;
    try {
      const searchResp = ctx.http.get(OL_SEARCH_URL, {
        headers,
        query: {
          q: `key:${workKey}`,
          fields: OL_FIELDS,
          limit: '1',
        },
      });
      if (searchResp.ok) {
        const parsed = searchResp.json();
        if (parsed && Array.isArray(parsed.docs) && parsed.docs.length > 0) {
          docOpt = parsed.docs[0];
        }
      }
    } catch {
      docOpt = null;
    }

    const workTitle =
      workDetail && typeof workDetail.title === 'string' ? workDetail.title : null;
    if (workTitle == null && docOpt == null) {
      throw new Error(`OpenLibrary work '${workId}' not found`);
    }

    const summary = workDetail ? extractDescriptionText(workDetail.description) : null;

    let coverId = null;
    if (workDetail && Array.isArray(workDetail.covers)) {
      const found = workDetail.covers.find(
        (c) => typeof c === 'number' && Number.isFinite(c) && c > 0,
      );
      if (found != null) coverId = Math.trunc(found);
    }
    if (
      coverId == null &&
      docOpt &&
      typeof docOpt.cover_i === 'number' &&
      Number.isFinite(docOpt.cover_i) &&
      docOpt.cover_i > 0
    ) {
      coverId = Math.trunc(docOpt.cover_i);
    }
    const coverUrl =
      coverId != null ? `https://covers.openlibrary.org/b/id/${coverId}-L.jpg` : null;

    let tags =
      workDetail && Array.isArray(workDetail.subjects)
        ? workDetail.subjects.filter((s) => typeof s === 'string').slice(0, 10)
        : [];

    let title = workTitle;
    let creators = [];
    let year = null;
    let publisher = null;
    let isbn = null;
    let language = null;

    if (docOpt) {
      if (tags.length === 0 && Array.isArray(docOpt.subject)) {
        tags = docOpt.subject.filter((s) => typeof s === 'string').slice(0, 10);
      }
      const isbns = Array.isArray(docOpt.isbn)
        ? docOpt.isbn.filter((s) => typeof s === 'string')
        : [];
      isbn = isbns.find((s) => s.length === 13) ?? isbns[0] ?? null;
      if (title == null && typeof docOpt.title === 'string') {
        title = docOpt.title;
      }
      creators = Array.isArray(docOpt.author_name)
        ? docOpt.author_name.filter((s) => typeof s === 'string')
        : [];
      year =
        typeof docOpt.first_publish_year === 'number' &&
        Number.isFinite(docOpt.first_publish_year)
          ? Math.trunc(docOpt.first_publish_year)
          : null;
      publisher =
        Array.isArray(docOpt.publisher) && typeof docOpt.publisher[0] === 'string'
          ? docOpt.publisher[0]
          : null;
      language =
        Array.isArray(docOpt.language) && typeof docOpt.language[0] === 'string'
          ? docOpt.language[0]
          : null;
    }

    return {
      externalId: workId,
      target: 'book',
      title,
      creators,
      publisherOrStudio: publisher,
      year,
      publishedDate: year != null ? String(year) : null,
      language,
      isbn,
      summary,
      tags,
      coverUrl,
    };
  },
});

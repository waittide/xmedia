/// <reference path="./plugin-sdk.d.ts" />
/**
 * XMedia QuickJS Scraper Plugin SDK Type Definitions
 *
 * Scraper plugins are standalone ES2023 modules evaluated in XMedia's QuickJS sandbox:
 *
 * ```js
 * /// <reference path="../docs/scraper-sdk.d.ts" />
 * export default defineScraper({
 *   id: 'my-scraper',
 *   name: 'My Scraper',
 *   description: 'Custom metadata scraper',
 *   website: 'https://example.com',
 *   version: '1.0.0',
 *   supportedTargets: ['book', 'movie'],
 *   requiresApiKey: false,
 *   search(ctx, query) { return []; },
 *   fetchDetail(ctx, req) { return { title: '' }; },
 * });
 * ```
 */

declare type ScrapeTargetKind =
  | 'book'
  | 'comic'
  | 'music_track'
  | 'music_album'
  | 'lyrics'
  | 'movie'
  | 'tv_show';

declare interface ScraperCredentials {
  tmdbApiKey?: string;
  bangumiAccessToken?: string;
  httpProxy?: string;
  userAgent?: string;
  timeoutSecs?: number;
  enableAdultScrapers: boolean;
  extra: Record<string, string>;
}

declare interface ScraperHttpRequestOptions {
  url: string;
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD';
  query?: Record<string, string | number | boolean | null | undefined>;
  headers?: Record<string, string>;
  form?: Record<string, string | number | boolean | null | undefined>;
  json?: unknown;
  body?: string;
  /** Optional response charset override (e.g. 'gb18030', 'gbk', 'utf-8'). */
  charset?: string;
}

declare interface ScraperHttpResponse {
  status: number;
  ok: boolean;
  url: string;
  headers: Record<string, string>;
  setCookies: string[];
  text: string;
  bodyBase64: string;
  dataUrl: string;
  json<T = any>(): T;
}

declare interface ScraperContext {
  readonly http: {
    request(opts: string | ScraperHttpRequestOptions): ScraperHttpResponse;
    get(url: string, opts?: Omit<ScraperHttpRequestOptions, 'url' | 'method'>): ScraperHttpResponse;
    post(
      url: string,
      bodyOrOpts?: unknown,
      opts?: Omit<ScraperHttpRequestOptions, 'url' | 'method'>,
    ): ScraperHttpResponse;
  };
  readonly crypto: {
    md5(data: string, inEnc?: string, outEnc?: string): string;
    sha1(data: string, inEnc?: string, outEnc?: string): string;
    sha256(data: string, inEnc?: string, outEnc?: string): string;
    hmacSha1(key: string, data: string, opts?: string | Record<string, unknown>): string;
    hmacSha256(key: string, data: string, opts?: string | Record<string, unknown>): string;
    aesEncrypt(opts: Record<string, unknown>): string;
    aesDecrypt(opts: Record<string, unknown>): string;
    rsaEncrypt(opts: Record<string, unknown>): string;
    randomBytes(len?: number, outEnc?: string): string;
    base64Encode(s: string): string;
    base64Decode(s: string): string;
    hexEncode(s: string): string;
    hexDecode(s: string): string;
    inflateRaw(data: string, inEnc?: string, outEnc?: string): string;
    inflateZlib(data: string, inEnc?: string, outEnc?: string): string;
    inflate(data: string, inEnc?: string, outEnc?: string): string;
    gunzip(data: string, inEnc?: string, outEnc?: string): string;
  };
  readonly encoding: {
    /** Decode base64 bytes using any encoding_rs label (e.g. 'gb18030', 'gbk', 'utf-8'). */
    decode(base64Data: string, charset?: string): string;
    /** Encode text using charset and percent-encode non-unreserved bytes as %XX. */
    percentEncode(text: string, charset?: string): string;
  };
  readonly html: {
    selectText(content: string, rule: string, baseUrl?: string): string;
    selectList(content: string, rule: string): string[];
  };
  readonly cookies: {
    get(url?: string, name?: string): string;
    getAll(url?: string): Record<string, string>;
    set(url: string, val: string): void;
    remove(url: string): void;
    clear(): void;
  };
  readonly storage: {
    get(key: string): string;
    set(key: string, value: string): void;
    remove(key: string): void;
    getJson<T = any>(key: string): T | null;
    setJson(key: string, value: unknown): void;
    clear(): void;
  };
  readonly settings: Readonly<ScraperCredentials>;
  log(...args: unknown[]): void;
}

declare interface ScraperSearchQuery {
  target?: ScrapeTargetKind | null;
  keyword: string;
  artistOrAuthor?: string | null;
  albumOrSeries?: string | null;
  year?: number | null;
  season?: number | null;
  episode?: number | null;
  durationSecs?: number | null;
  isbn?: string | null;
  locale?: string | null;
  creds: ScraperCredentials;
}

declare interface ScraperCandidateResult {
  externalId: string;
  target: ScrapeTargetKind;
  title: string;
  subtitle?: string | null;
  year?: number | null;
  summary?: string | null;
  coverUrl?: string | null;
  syncedLyrics?: string | null;
  plainLyrics?: string | null;
}

declare interface ScraperDetailRequest {
  externalId: string;
  target: ScrapeTargetKind;
  locale: string;
  creds: ScraperCredentials;
}

declare interface ScraperMetadataResult {
  externalId?: string;
  target?: ScrapeTargetKind | null;
  title?: string | null;
  originalTitle?: string | null;
  seriesOrAlbum?: string | null;
  creators?: string[];
  illustratorsOrDirectors?: string[];
  cast?: string[];
  publisherOrStudio?: string | null;
  year?: number | null;
  publishedDate?: string | null;
  language?: string | null;
  isbn?: string | null;
  rating?: number | null;
  trackOrEpisodeNumber?: number | null;
  discOrSeasonNumber?: number | null;
  summary?: string | null;
  showSummary?: string | null;
  seasonTitle?: string | null;
  seasonSummary?: string | null;
  seasonPosterUrl?: string | null;
  episodeStillUrl?: string | null;
  genres?: string[];
  tags?: string[];
  coverUrl?: string | null;
  backdropUrl?: string | null;
  syncedLyrics?: string | null;
  plainLyrics?: string | null;
  externalIds?: Record<string, string>;
}

declare interface ScraperSeasonEpisodesRequest {
  externalId: string;
  season: number;
  locale: string;
  creds: ScraperCredentials;
}

declare interface ScraperSeasonEpisodeResult {
  seasonNumber: number;
  episodeNumber: number;
  title?: string | null;
  summary?: string | null;
  airDate?: string | null;
  stillUrl?: string | null;
  rating?: number | null;
  externalId?: string | null;
}

declare interface ScraperPluginDefinition {
  id: string;
  name: string;
  description?: string;
  website?: string;
  version?: string;
  supportedTargets: ScrapeTargetKind[];
  requiresApiKey?: boolean;
  /** Marks this scraper as adult / R18 (disabled by default until opted-in). */
  adult?: boolean;
  /** Marks this scraper as a Chinese webnovel serial-only source (skipped when ISBN is present). */
  webnovelSerialOnly?: boolean;
  isConfigured?(ctx: ScraperContext, creds: ScraperCredentials): boolean;
  search(
    ctx: ScraperContext,
    query: ScraperSearchQuery,
  ): ScraperCandidateResult[] | Promise<ScraperCandidateResult[]>;
  fetchDetail(
    ctx: ScraperContext,
    req: ScraperDetailRequest,
  ): ScraperMetadataResult | Promise<ScraperMetadataResult>;
  fetchSeasonEpisodes?(
    ctx: ScraperContext,
    req: ScraperSeasonEpisodesRequest,
  ): ScraperSeasonEpisodeResult[] | Promise<ScraperSeasonEpisodeResult[]>;
}

declare function defineScraper(def: ScraperPluginDefinition): ScraperPluginDefinition;

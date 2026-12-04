// XMedia Plugin v2 TypeScript SDK Ambient Declarations
// Compatible with ES2023 modules evaluated in XMedia's QuickJS runtime.

export type PluginDomain = "book" | "comic" | "music" | "video";

/**
 * Preferred cover aspect ratio declared by a plugin, home section, or item.
 * Accepts common presets (`"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`, `"2:3"`, `"3:2"`, `"1:1"`)
 * or any `"W:H"` ratio within `[0.4, 2.5]`.
 */
export type PluginCoverAspect =
  | "16:9"
  | "9:16"
  | "4:3"
  | "3:4"
  | "2:3"
  | "3:2"
  | "1:1"
  | (string & {});

export type ByteEncoding = "utf8" | "hex" | "base64";

export interface PluginHttpRequestOptions {
  url: string;
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD";
  query?: Record<string, string | number | boolean | null | undefined>;
  headers?: Record<string, string>;
  form?: Record<string, string | number | boolean | null | undefined>;
  json?: unknown;
  body?: string;
}

export interface PluginHttpResponse {
  readonly status: number;
  readonly ok: boolean;
  readonly url: string;
  readonly headers: Record<string, string>;
  readonly text: string;
  readonly bodyBase64: string;
  readonly dataUrl: string;
  json<T = any>(): T;
}

export interface PluginHttpClient {
  request(options: PluginHttpRequestOptions): PluginHttpResponse;
  get(
    url: string,
    options?: Omit<PluginHttpRequestOptions, "url" | "method">
  ): PluginHttpResponse;
  post(
    url: string,
    bodyOrOptions?: unknown,
    options?: Omit<PluginHttpRequestOptions, "url" | "method">
  ): PluginHttpResponse;
}

export interface HmacOptions {
  keyEncoding?: ByteEncoding;
  inputEncoding?: ByteEncoding;
  outputEncoding?: ByteEncoding;
}

export interface AesCipherOptions {
  mode?: "cbc" | "ecb" | "gcm";
  padding?: "pkcs7" | "zero" | "none";
  key: string;
  keyEncoding?: ByteEncoding;
  iv?: string;
  ivEncoding?: ByteEncoding;
  aad?: string;
  aadEncoding?: ByteEncoding;
  data: string;
  inputEncoding?: ByteEncoding;
  outputEncoding?: ByteEncoding;
}

export interface RsaEncryptOptions {
  padding?: "pkcs1v15" | "oaep-sha256" | "none";
  publicKeyPem?: string;
  modulusHex?: string;
  exponentHex?: string;
  data: string;
  inputEncoding?: ByteEncoding;
  outputEncoding?: ByteEncoding;
}

export interface PluginCrypto {
  md5(data: string, inputEncoding?: ByteEncoding, outputEncoding?: ByteEncoding): string;
  sha1(data: string, inputEncoding?: ByteEncoding, outputEncoding?: ByteEncoding): string;
  sha256(data: string, inputEncoding?: ByteEncoding, outputEncoding?: ByteEncoding): string;
  hmacSha1(key: string, data: string, options?: HmacOptions | ByteEncoding): string;
  hmacSha256(key: string, data: string, options?: HmacOptions | ByteEncoding): string;
  aesEncrypt(options: AesCipherOptions): string;
  aesDecrypt(options: AesCipherOptions): string;
  rsaEncrypt(options: RsaEncryptOptions): string;
  randomBytes(byteLength?: number, outputEncoding?: ByteEncoding): string;
  base64Encode(text: string): string;
  base64Decode(base64: string): string;
  hexEncode(text: string): string;
  hexDecode(hex: string): string;
  /** Inflates a raw RFC 1951 deflate payload (e.g. Bilibili XML danmaku). */
  inflateRaw(data: string, inputEncoding?: ByteEncoding, outputEncoding?: ByteEncoding): string;
  /** Decompresses a gzip payload. */
  gunzip(data: string, inputEncoding?: ByteEncoding, outputEncoding?: ByteEncoding): string;
}

export interface PluginCookies {
  get(url?: string, name?: string): string;
  getAll(url?: string): Record<string, string>;
  set(url: string, cookieHeaderValue: string): void;
  remove(url?: string): void;
  clear(): void;
}

export interface PluginStorage {
  get(key: string): string;
  set(key: string, value: string): void;
  remove(key: string): void;
  getJson<T = any>(key: string): T | null;
  setJson(key: string, value: unknown): void;
  clear(): void;
}

export interface PluginHtml {
  selectText(html: string, rule: string, baseUrl?: string): string;
  selectList(html: string, rule: string): string[];
}

export interface PluginContext<S extends Record<string, any> = Record<string, any>> {
  readonly http: PluginHttpClient;
  readonly crypto: PluginCrypto;
  readonly cookies: PluginCookies;
  readonly storage: PluginStorage;
  readonly settings: Readonly<S>;
  readonly html: PluginHtml;
  log(...args: unknown[]): void;
  toast(message: string): void;
}

export interface PluginSettingOption {
  label: string;
  value: string;
}

export interface PluginLeafSettingField {
  key: string;
  label: string;
  type: "select" | "switch" | "text" | "password";
  default?: string | boolean | number | null;
  options?: PluginSettingOption[];
  description?: string;
  placeholder?: string;
  hideWhenLoggedIn?: boolean;
}

export interface PluginGroupSettingField {
  key?: string;
  label: string;
  type: "group";
  description?: string;
  footer?: string;
  hideWhenLoggedIn?: boolean;
  items: PluginLeafSettingField[];
}

export type PluginSettingField = PluginLeafSettingField | PluginGroupSettingField;

export interface PluginFilterField {
  key: string;
  label: string;
  type: "select" | "sort" | "check";
  options?: PluginSettingOption[];
  canAscend?: boolean;
  canExclude?: boolean;
  default?: string | boolean | null;
}

export interface PluginExploreCategory {
  title: string;
  id: string;
}

export interface PluginHomeSection<T> {
  id?: string;
  title: string;
  subtitle?: string;
  style?: "banner" | "scroller" | "list" | "grid";
  /** Optional cover aspect ratio override for this home section (e.g. `"16:9"`, `"3:4"`, `"1:1"`). */
  coverAspect?: PluginCoverAspect;
  moreCategoryId?: string;
  items: T[];
}

export interface PluginResolvedUrl {
  kind: "item" | "chapter" | "track" | "episode";
  itemUrl?: string;
  bookUrl?: string;
  comicUrl?: string;
  detailUrl?: string;
  itemId?: string;
  trackId?: string;
  vodId?: string;
  tocUrl?: string;
  chapterUrl?: string;
  playUrl?: string;
  title?: string;
  subtitle?: string;
  author?: string;
  artist?: string;
  coverUrl?: string;
}

export interface PluginMediaRequestModification {
  url?: string;
  headers?: Record<string, string>;
}

export interface PluginProfile {
  loggedIn: boolean;
  userId?: string;
  nickname?: string;
  avatarUrl?: string;
  vipLabel?: string;
  message?: string;
}

export interface PluginQrCreateResult {
  key: string;
  qrUrl?: string;
  qrImage?: string;
  message?: string;
}

export interface PluginQrPollResult {
  status: "waiting" | "scanned" | "confirmed" | "expired" | "failed";
  message?: string;
  profile?: PluginProfile;
}

export interface PluginOtpSendResult {
  ok?: boolean;
  cooldownSecs?: number;
  message?: string;
}

export interface PluginPasswordCaptchaResult {
  captchaId: string;
  captchaImage: string;
  message?: string;
}

export interface PluginLoginVerifyResult {
  ok?: boolean;
  message?: string;
  profile?: PluginProfile;
}

export interface PluginOAuthSpec<S extends Record<string, any> = Record<string, any>> {
  authUrl: string;
  tokenUrl?: string;
  clientId: string;
  clientSecret?: string;
  scope?: string;
  pkce?: boolean;
  extraParams?: Record<string, string>;
  buildAuthUrl?(
    ctx: PluginContext<S>,
    params: {
      state: string;
      redirectUri: string;
      codeChallenge?: string;
      codeChallengeMethod?: string;
    }
  ): string | { url: string; state?: string } | Promise<string | { url: string; state?: string }>;
  exchange(
    ctx: PluginContext<S>,
    params: {
      code: string;
      state: string;
      redirectUri: string;
      codeVerifier?: string;
      tokenUrl?: string;
      clientId: string;
      clientSecret?: string;
    }
  ): PluginLoginVerifyResult | Promise<PluginLoginVerifyResult>;
}

export type PluginAuthRefreshScope =
  | "all"
  | "home"
  | "explore"
  | "search"
  | "detail"
  | "toc"
  | "content"
  | "stream";

export interface PluginAuthSpec<S extends Record<string, any> = Record<string, any>> {
  description?: string;
  cookieHint?: string;
  refreshes?: Array<PluginAuthRefreshScope | string>;
  qrCode?: {
    create(ctx: PluginContext<S>): PluginQrCreateResult | Promise<PluginQrCreateResult>;
    poll(
      ctx: PluginContext<S>,
      params: { key: string }
    ): PluginQrPollResult | Promise<PluginQrPollResult>;
  };
  otp?: {
    send(
      ctx: PluginContext<S>,
      params: { countryCode: string; phone: string }
    ): PluginOtpSendResult | Promise<PluginOtpSendResult>;
    verify(
      ctx: PluginContext<S>,
      params: { countryCode: string; phone: string; code: string }
    ): PluginLoginVerifyResult | Promise<PluginLoginVerifyResult>;
  };
  password?:
    | ((
        ctx: PluginContext<S>,
        params: {
          username: string;
          password: string;
          captchaId?: string;
          captchaCode?: string;
        }
      ) => PluginLoginVerifyResult | Promise<PluginLoginVerifyResult>)
    | {
        getCaptcha?(
          ctx: PluginContext<S>
        ): PluginPasswordCaptchaResult | Promise<PluginPasswordCaptchaResult>;
        login(
          ctx: PluginContext<S>,
          params: {
            username: string;
            password: string;
            captchaId?: string;
            captchaCode?: string;
          }
        ): PluginLoginVerifyResult | Promise<PluginLoginVerifyResult>;
      };
  oauth?: PluginOAuthSpec<S>;
  cookie?:
    | boolean
    | {
        hint?: string;
        login?(
          ctx: PluginContext<S>,
          params: { cookie: string }
        ): PluginLoginVerifyResult | Promise<PluginLoginVerifyResult>;
      };
  getProfile?(ctx: PluginContext<S>): PluginProfile | Promise<PluginProfile>;
  logout?(ctx: PluginContext<S>): { ok?: boolean } | void | Promise<{ ok?: boolean } | void>;
}

export interface PluginCommentItem {
  id?: string;
  author: string;
  avatarUrl?: string | null;
  content: string;
  createdAt?: string | number | null;
  likes?: number;
  replyCount?: number;
  location?: string | null;
  replyTo?: string | null;
  replies?: PluginCommentItem[];
}

export interface PluginCommentsResult {
  items: PluginCommentItem[];
  total?: number;
  hasMore?: boolean;
}

export interface PluginCommentsParams {
  targetId?: string | null;
  detailUrl?: string | null;
  playUrl?: string | null;
  chapterUrl?: string | null;
  trackId?: string | null;
  page: number;
  sort?: "hot" | "latest";
}

export interface PluginDanmakuItem {
  id?: string;
  /** Position along the media timeline in milliseconds. */
  timeMs?: number;
  /** Alternative position in seconds (converted to timeMs). */
  time?: number;
  mode?: "scroll" | "top" | "bottom" | 1 | 2 | 3 | 4 | 5;
  /** Hex color ("#FFFFFF") or Bilibili decimal RGB integer (16777215). */
  color?: string | number;
  text: string;
  author?: string | null;
}

export interface PluginDanmakuResult {
  items?: PluginDanmakuItem[];
  /** Optional raw Bilibili-format XML string parsed natively. */
  xml?: string;
  sourceLabel?: string;
}

export interface PluginDanmakuParams {
  danmakuId?: string | null;
  playUrl?: string | null;
  detailUrl?: string | null;
  targetId?: string | null;
  groupName?: string | null;
  chapterUrl?: string | null;
  pageIndex?: number | null;
}

export interface PluginDanmakuSearchParams {
  keyword?: string | null;
  title: string;
  episode?: string | null;
  episodeNumber?: number | null;
  fileName?: string | null;
  durationSecs?: number | null;
}

export interface PluginDanmakuCandidate {
  danmakuId: string;
  title: string;
  episodeTitle?: string | null;
  episodeNumber?: number | null;
  sourceName?: string | null;
  danmakuCount?: number | null;
}

export interface BasePluginManifest<S extends Record<string, any> = Record<string, any>> {
  id?: string;
  name: string;
  version?: string;
  domain: PluginDomain;
  baseUrl: string;
  group?: string;
  description?: string;
  checkKeyword?: string;
  rateLimit?: string;
  /** Default cover aspect ratio for cards & detail covers produced by this plugin (e.g. `"16:9"`, `"3:4"`, `"1:1"`). */
  coverAspect?: PluginCoverAspect;
  headers?: Record<string, string>;
  mediaHeaders?: Record<string, string>;
  exploreCategories?: PluginExploreCategory[];
  filters?: PluginFilterField[];
  settings?: PluginSettingField[];
  auth?: PluginAuthSpec<S>;
  enabled?: boolean;
  weight?: number;
  resolveUrl?(
    ctx: PluginContext<S>,
    params: { url: string }
  ): PluginResolvedUrl | null | Promise<PluginResolvedUrl | null>;
  modifyMediaRequest?(
    ctx: PluginContext<S>,
    params: {
      url: string;
      kind: "image" | "cover" | "audio" | "video" | "subtitle" | string;
    }
  ):
    | PluginMediaRequestModification
    | null
    | void
    | Promise<PluginMediaRequestModification | null | void>;
  /** Optional read-only comments loader shared across all 4 domains. */
  getComments?(
    ctx: PluginContext<S>,
    params: PluginCommentsParams
  ): PluginCommentsResult | PluginCommentItem[] | Promise<PluginCommentsResult | PluginCommentItem[]>;
  /** Optional danmaku loader for native sources or matched third-party danmaku candidates. */
  getDanmaku?(
    ctx: PluginContext<S>,
    params: PluginDanmakuParams
  ): PluginDanmakuResult | PluginDanmakuItem[] | string | Promise<PluginDanmakuResult | PluginDanmakuItem[] | string>;
  /** Optional third-party danmaku matcher (supports standalone danmaku-only video plugins). */
  searchDanmaku?(
    ctx: PluginContext<S>,
    params: PluginDanmakuSearchParams
  ): PluginDanmakuCandidate[] | { items: PluginDanmakuCandidate[] } | Promise<PluginDanmakuCandidate[] | { items: PluginDanmakuCandidate[] }>;
}

// Music Domain Contracts

export interface MusicTrackInput {
  id: string;
  trackId: string;
  title?: string;
  artist?: string;
  album?: string | null;
  durationSecs?: number | null;
  coverUrl?: string | null;
  coverId?: string | null;
  urlId?: string | null;
  lyricId?: string | null;
  playUrl?: string | null;
  detailUrl?: string | null;
  quality?: string | null;
}

export interface MusicTrackResult {
  id: string;
  title: string;
  artist?: string;
  artists?: Array<string | { name: string }>;
  album?: string | { name: string } | null;
  durationSecs?: number;
  durationMs?: number;
  duration?: string;
  coverUrl?: string | null;
  coverId?: string | null;
  coverAspect?: PluginCoverAspect;
  urlId?: string | null;
  lyricId?: string | null;
  playUrl?: string | null;
  detailUrl?: string | null;
  format?: string | null;
}

export interface MusicStreamResult {
  url: string;
  format?: string;
  bitrate?: number;
  headers?: Record<string, string>;
  expiresInSecs?: number;
}

export interface MusicLyricsResult {
  lyric: string;
  translatedLyric?: string | null;
}

export interface MusicLyricsSearchParams {
  title: string;
  artist?: string;
  album?: string | null;
  durationSecs?: number | null;
  durationSec?: number | null;
  keyword?: string;
}

export interface MusicLyricsCandidate {
  id?: string;
  lyricId?: string;
  title: string;
  artist?: string;
  album?: string | null;
  durationSecs?: number;
  lyric?: string;
  translatedLyric?: string | null;
}

export interface MusicPluginDefinition<S extends Record<string, any> = Record<string, any>>
  extends BasePluginManifest<S> {
  domain: "music";
  qualities?: string[];
  search?(
    ctx: PluginContext<S>,
    params: { keyword: string; page: number; limit: number; filters?: Record<string, any> }
  ):
    | MusicTrackResult[]
    | { tracks: MusicTrackResult[] }
    | Promise<MusicTrackResult[] | { tracks: MusicTrackResult[] }>;
  searchLyrics?(
    ctx: PluginContext<S>,
    params: MusicLyricsSearchParams
  ):
    | MusicLyricsCandidate[]
    | { results: MusicLyricsCandidate[] }
    | MusicLyricsResult
    | string
    | null
    | Promise<
        MusicLyricsCandidate[] | { results: MusicLyricsCandidate[] } | MusicLyricsResult | string | null
      >;
  explore?(
    ctx: PluginContext<S>,
    params: { categoryId: string; page: number; limit: number }
  ):
    | MusicTrackResult[]
    | { tracks: MusicTrackResult[]; categories?: PluginExploreCategory[] }
    | Promise<
        MusicTrackResult[] | { tracks: MusicTrackResult[]; categories?: PluginExploreCategory[] }
      >;
  getHome?(
    ctx: PluginContext<S>
  ):
    | PluginHomeSection<MusicTrackResult>[]
    | { sections: PluginHomeSection<MusicTrackResult>[] }
    | Promise<
        PluginHomeSection<MusicTrackResult>[] | { sections: PluginHomeSection<MusicTrackResult>[] }
      >;
  getTrackInfo?(
    ctx: PluginContext<S>,
    params: { id: string; trackId: string; detailUrl?: string | null; track: MusicTrackInput }
  ): MusicTrackResult | Promise<MusicTrackResult>;
  getStream?(
    ctx: PluginContext<S>,
    params: {
      id: string;
      trackId: string;
      urlId?: string | null;
      playUrl?: string | null;
      quality: string;
      track: MusicTrackInput;
    }
  ): MusicStreamResult | string | null | Promise<MusicStreamResult | string | null>;
  getCover?(
    ctx: PluginContext<S>,
    params: { id: string; trackId: string; coverId?: string | null; track: MusicTrackInput }
  ): string | { coverUrl: string } | null | Promise<string | { coverUrl: string } | null>;
  getLyrics?(
    ctx: PluginContext<S>,
    params: { id: string; trackId: string; lyricId?: string | null; track: MusicTrackInput }
  ): MusicLyricsResult | string | null | Promise<MusicLyricsResult | string | null>;
}

// Book Domain Contracts

export interface BookSearchItem {
  name: string;
  bookUrl: string;
  author?: string;
  coverUrl?: string;
  coverAspect?: PluginCoverAspect;
  intro?: string;
  kind?: string;
  lastChapter?: string;
  wordCount?: string;
}

export interface BookDetailResult extends BookSearchItem {
  tocUrl?: string;
}

export interface BookChapterItem {
  title: string;
  url: string;
  updateTime?: string;
  isVolume?: boolean;
}

export interface BookPluginDefinition<S extends Record<string, any> = Record<string, any>>
  extends BasePluginManifest<S> {
  domain: "book";
  search(
    ctx: PluginContext<S>,
    params: { keyword: string; page: number; filters?: Record<string, any> }
  ): BookSearchItem[] | Promise<BookSearchItem[]>;
  explore?(
    ctx: PluginContext<S>,
    params: { categoryId: string; page: number }
  ):
    | BookSearchItem[]
    | { books: BookSearchItem[]; categories?: PluginExploreCategory[] }
    | Promise<BookSearchItem[] | { books: BookSearchItem[]; categories?: PluginExploreCategory[] }>;
  getHome?(
    ctx: PluginContext<S>
  ):
    | PluginHomeSection<BookSearchItem>[]
    | { sections: PluginHomeSection<BookSearchItem>[] }
    | Promise<
        PluginHomeSection<BookSearchItem>[] | { sections: PluginHomeSection<BookSearchItem>[] }
      >;
  getBookInfo?(
    ctx: PluginContext<S>,
    params: { bookUrl: string; book: Record<string, any> }
  ): BookDetailResult | Promise<BookDetailResult>;
  getToc(
    ctx: PluginContext<S>,
    params: { tocUrl: string; book: Record<string, any> }
  ): BookChapterItem[] | Promise<BookChapterItem[]>;
  getChapterContent(
    ctx: PluginContext<S>,
    params: {
      chapterUrl: string;
      book: Record<string, any>;
      chapter: { index: number; title: string; url: string };
    }
  ):
    | string
    | { title?: string; content: string; rawHtml?: string }
    | Promise<string | { title?: string; content: string; rawHtml?: string }>;
}

// Comic Domain Contracts

export interface ComicSearchItem {
  title: string;
  comicUrl: string;
  author?: string;
  coverUrl?: string;
  coverAspect?: PluginCoverAspect;
  intro?: string;
  kind?: string;
  lastChapter?: string;
  wordCount?: string;
}

export interface ComicDetailResult extends ComicSearchItem {
  tocUrl?: string;
  status?: string;
  readingDirection?: "ltr" | "rtl" | "vertical" | "webtoon";
}

export interface ComicChapterItem {
  title: string;
  url: string;
  updateTime?: string;
  isVolume?: boolean;
}

export interface ComicPluginDefinition<S extends Record<string, any> = Record<string, any>>
  extends BasePluginManifest<S> {
  domain: "comic";
  readingDirection?: "ltr" | "rtl" | "vertical" | "webtoon";
  search(
    ctx: PluginContext<S>,
    params: { keyword: string; page: number; filters?: Record<string, any> }
  ): ComicSearchItem[] | Promise<ComicSearchItem[]>;
  explore?(
    ctx: PluginContext<S>,
    params: { categoryId: string; page: number }
  ): ComicSearchItem[] | Promise<ComicSearchItem[]>;
  getHome?(
    ctx: PluginContext<S>
  ):
    | PluginHomeSection<ComicSearchItem>[]
    | { sections: PluginHomeSection<ComicSearchItem>[] }
    | Promise<
        PluginHomeSection<ComicSearchItem>[] | { sections: PluginHomeSection<ComicSearchItem>[] }
      >;
  getDetail?(
    ctx: PluginContext<S>,
    params: { comicUrl: string; comic: Record<string, any> }
  ): ComicDetailResult | Promise<ComicDetailResult>;
  getChapters(
    ctx: PluginContext<S>,
    params: { tocUrl: string; comic: Record<string, any> }
  ): ComicChapterItem[] | Promise<ComicChapterItem[]>;
  getPages(
    ctx: PluginContext<S>,
    params: {
      chapterUrl: string;
      comic: Record<string, any>;
      chapter: { index: number; title: string; url: string };
    }
  ): Array<string | { url: string }> | Promise<Array<string | { url: string }>>;
}

// Video Domain Contracts

export interface VideoCategoryItem {
  id: string;
  name: string;
  parentId?: string;
}

export interface VideoSearchItem {
  vodId: string;
  title: string;
  detailUrl?: string;
  coverUrl?: string;
  coverAspect?: PluginCoverAspect;
  remarks?: string;
  year?: string;
  area?: string;
  typeName?: string;
}

export interface VideoDetailResult {
  id: string;
  title: string;
  coverUrl?: string;
  coverAspect?: PluginCoverAspect;
  intro?: string;
  year?: string;
  area?: string;
  actors?: string;
  director?: string;
  remarks?: string;
  playGroups: Array<{
    name: string;
    episodes: Array<{ name: string; playUrl: string }>;
  }>;
}

export interface VideoQualityOption {
  id: string;
  label: string;
}

export interface VideoPlayResult {
  streamUrl: string;
  streamType?: "hls" | "mp4" | "mkv" | "webm";
  /** Active resolved quality id (matches one of `qualities[].id`, e.g. `"80"` or `"1080p"`). */
  quality?: string;
  /** Optional list of selectable resolutions/qualities supported by this video stream. */
  qualities?: VideoQualityOption[];
  subtitles?: Array<{ label: string; lang?: string; url: string }>;
}

export interface VideoPluginDefinition<S extends Record<string, any> = Record<string, any>>
  extends BasePluginManifest<S> {
  domain: "video";
  getCategories?(ctx: PluginContext<S>): VideoCategoryItem[] | Promise<VideoCategoryItem[]>;
  search?(
    ctx: PluginContext<S>,
    params: { keyword: string; page: number; filters?: Record<string, any> }
  ): VideoSearchItem[] | Promise<VideoSearchItem[]>;
  browse?(
    ctx: PluginContext<S>,
    params: { categoryId?: string | null; page: number }
  ):
    | VideoSearchItem[]
    | { items: VideoSearchItem[]; total?: number; pageCount?: number }
    | Promise<VideoSearchItem[] | { items: VideoSearchItem[]; total?: number; pageCount?: number }>;
  getHome?(
    ctx: PluginContext<S>
  ):
    | PluginHomeSection<VideoSearchItem>[]
    | { sections: PluginHomeSection<VideoSearchItem>[] }
    | Promise<
        PluginHomeSection<VideoSearchItem>[] | { sections: PluginHomeSection<VideoSearchItem>[] }
      >;
  getDetail?(
    ctx: PluginContext<S>,
    params: { vodId?: string | null; detailUrl?: string | null }
  ): VideoDetailResult | Promise<VideoDetailResult>;
  getPlayInfo?(
    ctx: PluginContext<S>,
    params: { playUrl: string; groupName?: string | null; quality?: string | null }
  ): VideoPlayResult | string | Promise<VideoPlayResult | string>;
}

export type AnyPluginDefinition<S extends Record<string, any> = Record<string, any>> =
  | MusicPluginDefinition<S>
  | BookPluginDefinition<S>
  | ComicPluginDefinition<S>
  | VideoPluginDefinition<S>;

declare global {
  function definePlugin<S extends Record<string, any> = Record<string, any>>(
    definition: AnyPluginDefinition<S>
  ): AnyPluginDefinition<S>;
}

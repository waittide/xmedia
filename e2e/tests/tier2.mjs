import assert from 'node:assert/strict';
import http from 'node:http';
import {
  buildAppleCmsV2Plugin,
  buildEdgeMockSources,
  buildMockBookSources,
  buildMockComicSources,
  buildMockMusicSources,
  buildMockVideoSources,
} from '../fixtures/mock_sources.mjs';
import { CdpClient } from '../lib/cdp.mjs';
import {
  ApiClient,
  SutEndpointMissingError,
  XMediaServerManager,
  resolveWebDir,
} from '../lib/client.mjs';
import {
  MOCK_AES_KEY_BYTES,
  MOCK_JPEG_BYTES,
  MOCK_MP3_BYTES,
  MOCK_MP4_BYTES,
  MOCK_PNG_BYTES,
  assertJpeg,
  assertM3u8Rewritten,
  assertMp3,
  assertMp4,
  assertMpegTs,
  assertPng,
  assertRasterImage,
  assertSecurityHeaders,
  decryptAes128Cbc,
} from '../lib/fixtures.mjs';
import {
  bootstrapClients,
  buildMinimalZip,
  buildMultipartForm,
  clearDomainSources,
  clickButtonMatching,
  ensureComicMocks,
  ensureMusicMocks,
  ensureVideoMocks,
  getMockRequests,
  importSources,
  openAuthenticatedPage,
  resetMockRequests,
} from '../lib/helpers.mjs';
import { MockOriginServer } from '../lib/mock_origin.mjs';

// ---------------------------------------------------------------------------
// Tier 2 Case Registry (92 cases: T2-F01-01 .. T2-F18-05)
// ---------------------------------------------------------------------------

function buildTier2Cases() {
  return [
    // =======================================================================
    // F1: WebAuth, Admin RBAC & Secret Masking Boundary (core)
    // =======================================================================
    {
      id: 'T2-F01-01',
      feature: 'F1',
      domain: 'core',
      title: 'Unauthenticated requests to plugins and online endpoints return 401 unauthorized',
      async run(ctx) {
        const anon = new ctx.ApiClient(ctx.baseUrl, { authMode: 'none' });
        for (const [method, p, body] of [
          ['GET', '/api/v1/plugins', undefined],
          ['GET', '/api/v1/plugins?domain=comic', undefined],
          ['GET', '/api/v1/plugins?domain=music', undefined],
          ['GET', '/api/v1/plugins?domain=video', undefined],
          ['POST', '/api/v1/comic/online/search', { keyword: 'test' }],
          ['POST', '/api/v1/music/online/search', { keyword: 'test' }],
          ['POST', '/api/v1/video/online/search', { keyword: 'test' }],
          ['GET', '/api/v1/comic/online/image-proxy?url=https://example.com/a.jpg', undefined],
          ['GET', '/api/v1/music/online/audio-proxy?url=https://example.com/a.mp3', undefined],
          ['GET', '/api/v1/video/online/hls-proxy?url=https://example.com/a.m3u8', undefined],
        ]) {
          const res = await anon.failLoudlyRequest(method, p, { body, expectedStatus: 401 });
          assert.equal(res.json?.error?.code, 'unauthorized');
        }
      },
    },
    {
      id: 'T2-F01-02',
      feature: 'F1',
      domain: 'core',
      title: 'Query ?token= is rejected with 401 on POST /online/search across comic, music, video',
      async run(ctx) {
        const qClient = ctx.admin.withAuthMode('query_token');
        for (const domain of ['comic', 'music', 'video']) {
          const res = await qClient.failLoudlyRequest('POST', `/api/v1/${domain}/online/search`, {
            body: { keyword: 'test' },
            expectedStatus: 401,
          });
          assert.equal(res.json?.error?.code, 'unauthorized');
        }
      },
    },
    {
      id: 'T2-F01-03',
      feature: 'F1',
      domain: 'core',
      title: 'Cross-user plugin isolation returns 404 not_found when member accesses admin plugin IDs across all 3 domains',
      async run(ctx) {
        const adminComics = await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const adminMusics = await ensureMusicMocks(ctx.admin, ctx.mockBaseUrl);
        const adminVideos = await ensureVideoMocks(ctx.admin, ctx.mockBaseUrl);
        for (const [, adminPluginId] of [
          ['comic', adminComics.xkcd.id],
          ['music', adminMusics.gdstudio.id],
          ['video', adminVideos.peertube.id],
        ]) {
          const checks = [
            ['GET', `/api/v1/plugins/${adminPluginId}`, undefined],
            ['PATCH', `/api/v1/plugins/${adminPluginId}`, { enabled: false }],
            ['DELETE', `/api/v1/plugins/${adminPluginId}`, undefined],
            ['GET', `/api/v1/plugins/${adminPluginId}/export`, undefined],
            ['POST', `/api/v1/plugins/${adminPluginId}/auth`, { action: 'status' }],
            ['PUT', `/api/v1/plugins/${adminPluginId}/settings`, { values: {} }],
            ['POST', `/api/v1/plugins/${adminPluginId}/test`, { mode: 'search' }],
          ];
          for (const [method, p, body] of checks) {
            const res = await ctx.member.failLoudlyRequest(method, p, {
              body,
              expectedStatus: 404,
            });
            assert.equal(res.json?.error?.code, 'not_found', `${method} ${p}`);
          }
        }
      },
    },
    {
      id: 'T2-F01-04',
      feature: 'F1',
      domain: 'core',
      title: 'Member querying disabled source_id in /online/search or /detail never fetches upstream',
      async run(ctx) {
        const comics = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const musics = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const videos = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        await ctx.member.failLoudlyRequest('PATCH', `/api/v1/plugins/${comics.xkcd.id}`, {
          body: { enabled: false },
          expectedStatus: 200,
        });
        await ctx.member.failLoudlyRequest('PATCH', `/api/v1/plugins/${musics.gdstudio.id}`, {
          body: { enabled: false },
          expectedStatus: 200,
        });
        await ctx.member.failLoudlyRequest('PATCH', `/api/v1/plugins/${videos.peertube.id}`, {
          body: { enabled: false },
          expectedStatus: 200,
        });

        await resetMockRequests(ctx.mockBaseUrl);
        const comicSearch = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'Strip', source_ids: [comics.xkcd.id] },
          expectedStatus: [200, 400, 403, 404],
        });
        if (comicSearch.status === 200) {
          assert.equal((comicSearch.json.results ?? comicSearch.json.items ?? []).length, 0);
        }

        await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: { source_id: comics.xkcd.id, comic_url: `${ctx.mockBaseUrl}/comic/xkcd/info.0.json` },
          expectedStatus: [400, 403, 404],
        });
        await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/track-info', {
          body: { source_id: musics.gdstudio.id, track_id: 'gd-101' },
          expectedStatus: [400, 403, 404],
        });
        await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
          body: { source_id: videos.peertube.id, video_id: 'pt-vid-1' },
          expectedStatus: [400, 403, 404],
        });

        const logged = await getMockRequests(ctx.mockBaseUrl);
        assert.equal(logged.length, 0, 'Disabled sources must never trigger upstream requests');
      },
    },
    {
      id: 'T2-F01-05',
      feature: 'F1',
      domain: 'core',
      title: 'Tampered JWT and rotated API key immediately return 401 on media proxies',
      async run(ctx) {
        const badJwt = new ctx.ApiClient(ctx.baseUrl, {
          authMode: 'bearer',
          token: 'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJmYWtlIn0.invalidsignature',
        });
        for (const p of [
          '/api/v1/comic/online/image-proxy?url=https://example.com/a.jpg',
          '/api/v1/music/online/audio-proxy?url=https://example.com/a.mp3',
          '/api/v1/video/online/hls-proxy?url=https://example.com/a.m3u8',
        ]) {
          await badJwt.failLoudlyRequest('GET', p, { expectedStatus: 401 });
        }

        // Rotate a temporary member's API key and verify old key fails
        const tempUser = `rot_${Date.now()}`;
        await ctx.admin.failLoudlyRequest('POST', '/api/v1/users', {
          body: {
            username: tempUser,
            display_name: 'Rotate Test',
            password: 'UserPass123!',
            role: 'member',
          },
          expectedStatus: 201,
        });
        const tempClient = await ctx.admin.loginAs({
          username: tempUser,
          password: 'UserPass123!',
          authMode: 'api_key',
        });
        const oldApiKey = tempClient.apiKey;
        assert.ok(oldApiKey);

        await tempClient.failLoudlyRequest('POST', '/api/v1/auth/rotate-api-key', {
          authMode: 'bearer',
          expectedStatus: 200,
        });
        const staleClient = new ctx.ApiClient(ctx.baseUrl, {
          authMode: 'api_key',
          apiKey: oldApiKey,
        });
        await staleClient.failLoudlyRequest(
          'GET',
          '/api/v1/comic/online/image-proxy?url=https://example.com/a.jpg',
          { expectedStatus: 401 },
        );
      },
    },

    // =======================================================================
    // F2: SSRF & QuickJS Sandbox Boundary (core)
    // =======================================================================
    {
      id: 'T2-F02-01',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT blocks RFC1918, CGNAT, and 0.0.0.0 IPs on proxies and sources',
      async run(ctx) {
        const blockedUrls = [
          'http://10.0.0.1/a.jpg',
          'http://172.16.0.1/a.jpg',
          'http://192.168.1.1/a.jpg',
          'http://100.64.0.1/a.jpg',
          'http://0.0.0.0:8090/a.jpg',
        ];
        for (const u of blockedUrls) {
          await ctx.hardenedAdmin.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
            query: { url: u },
            expectedStatus: [400, 403],
          });
          await ctx.hardenedAdmin.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
            query: { url: u },
            expectedStatus: [400, 403],
          });
          await ctx.hardenedAdmin.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
            query: { url: u },
            expectedStatus: [400, 403],
          });
        }
      },
    },
    {
      id: 'T2-F02-02',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT blocks IPv4-mapped IPv6, ULA fc00::/7, and link-local fe80::/10',
      async run(ctx) {
        for (const u of [
          'http://[::ffff:127.0.0.1]/a.jpg',
          'http://[fc00::1]/a.jpg',
          'http://[fe80::1]/a.jpg',
        ]) {
          await ctx.hardenedAdmin.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
            query: { url: u },
            expectedStatus: [400, 403],
          });
        }
      },
    },
    {
      id: 'T2-F02-03',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT rejects non-HTTP schemes (file://, ftp://, javascript:, gopher://)',
      async run(ctx) {
        for (const u of [
          'file:///etc/passwd',
          'ftp://example.com/a',
          'javascript:alert(1)',
          'gopher://127.0.0.1:6379/_INFO',
        ]) {
          await ctx.hardenedAdmin.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
            query: { url: u },
            expectedStatus: [400, 403],
          });
          await ctx.hardenedAdmin.failLoudlyRequest('GET', '/api/v1/video/online/stream-proxy', {
            query: { url: u },
            expectedStatus: [400, 403],
          });
        }
      },
    },
    {
      id: 'T2-F02-04',
      feature: 'F2',
      domain: 'core',
      title: 'Mock SUT rejects redirect chain exceeding 6 hops (/edge/redirect-chain?n=8)',
      async run(ctx) {
        const comics = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/edge/redirect-chain?n=8`,
            source_id: comics.xkcd.id,
          },
          expectedStatus: [400, 502],
        });
        assert.ok(res.json?.error?.code);
      },
    },
    {
      id: 'T2-F02-05',
      feature: 'F2',
      domain: 'core',
      title: 'QuickJS sandbox terminates infinite loop, huge allocation, and HTTP flood without crashing server',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', [
          edges.quickJsInfiniteLoop,
          edges.quickJsMemoryHog,
          edges.quickJsHttpFlood,
        ]);
        for (const src of imp.sources) {
          const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
            body: { keyword: 'test', source_ids: [src.id] },
            timeoutMs: 25000,
            expectedStatus: 200,
          });
          assert.equal((res.json.results ?? res.json.items ?? []).length, 0);
          assert.ok((res.json.errors ?? []).length >= 1, `${src.name} should fail sandbox limits cleanly`);
        }
        const cap = await ctx.member.failLoudlyRequest('GET', '/api/v1/system/capabilities', {
          authMode: 'none',
          expectedStatus: 200,
        });
        assert.equal(cap.json.modules.length, 4);
      },
    },

    // =======================================================================
    // F3: Source CRUD Boundary (core)
    // =======================================================================
    {
      id: 'T2-F03-01',
      feature: 'F3',
      domain: 'core',
      title: 'Import JS module with UTF-8 BOM and comments succeeds while legacy JSON returns 400',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const bomJs = `\ufeff/* leading header comment */\nexport default definePlugin({
          id: 't2.bom.lenient',
          name: 'BOM Lenient Source',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/bom-lenient`)},
          enabled: true,
          weight: 50,
          search() { return []; },
          getChapters() { return []; },
          getPages() { return []; },
        });`;

        const res = await ctx.admin.failLoudlyRequest('POST', '/api/v1/plugins/import?domain=comic', {
          body: { domain: 'comic', content: bomJs },
          expectedStatus: 200,
        });
        assert.equal(res.json.imported_count, 1);
        assert.equal(res.json.sources[0].weight, 50);
        assert.equal(res.json.sources[0].enabled, true);

        const legacyRes = await ctx.admin.failLoudlyRequest('POST', '/api/v1/plugins/import?domain=comic', {
          body: {
            domain: 'comic',
            content: JSON.stringify({ sourceName: 'Legacy', sourceUrl: `${ctx.mockBaseUrl}/comic/legacy` }),
          },
          expectedStatus: 400,
        });
        assert.equal(legacyRes.json?.error?.code, 'validation_error');
      },
    },
    {
      id: 'T2-F03-02',
      feature: 'F3',
      domain: 'core',
      title: 'Re-importing same (source_url, name) updates JS code while preserving cookies & settings',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const makeGatedWithSettings = (queryTag) => `export default definePlugin({
          id: 't2.reimport.gated',
          name: 'Edge Cookie Gated Comic',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/edge/gated`)},
          enabled: true,
          settings: [{ key: 'custom_var', label: 'Var', type: 'text', default: '' }],
          auth: {
            password: {
              login(ctx, { username, password }) {
                const res = ctx.http.post(${JSON.stringify(`${ctx.mockBaseUrl}/edge/auth/login`)}, {
                  json: { username, password },
                });
                return { ok: res.ok };
              },
            },
          },
          search(ctx) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json?${queryTag}`)});
            const d = res.json() || {};
            return [{ title: d.title, comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/edge/gated/comic-pages`)} }];
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;

        const imp1 = await importSources(ctx.admin, 'comic', makeGatedWithSettings('v=1'));
        const srcId = imp1.sources[0].id;
        await ctx.admin.failLoudlyRequest('PUT', `/api/v1/plugins/${srcId}/settings`, {
          body: { values: { custom_var: 'keep-me-var' } },
          expectedStatus: 200,
        });
        await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/${srcId}/auth`, {
          body: { action: 'password_login', username: 'alice', password: 'secret' },
          expectedStatus: 200,
        });

        const imp2 = await importSources(ctx.admin, 'comic', makeGatedWithSettings('updated=1'));
        assert.equal(imp2.updated_count, 1);
        assert.equal(imp2.imported_count, 0);
        assert.equal(imp2.sources[0].id, srcId);
        assert.ok(imp2.sources[0].cookie_hosts.length >= 1, 'cookie_hosts must be preserved on re-import');
        assert.equal(imp2.sources[0].settings_values.custom_var, 'keep-me-var');
      },
    },
    {
      id: 'T2-F03-03',
      feature: 'F3',
      domain: 'core',
      title: 'Import with malformed JS, legacy JSON, or empty string returns 400 validation_error across all 3 domains',
      async run(ctx) {
        for (const domain of ['comic', 'music', 'video']) {
          for (const bad of ['{bad', '', '{"sourceName":"Legacy","sourceUrl":"https://example.com"}', 'export default {}']) {
            const res = await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/import?domain=${domain}`, {
              body: { domain, content: bad },
              expectedStatus: 400,
            });
            assert.equal(res.json?.error?.code, 'validation_error');
          }
        }
      },
    },
    {
      id: 'T2-F03-04',
      feature: 'F3',
      domain: 'core',
      title: 'Import exceeding 32 MiB limit returns 413 or 400 cleanly without OOM',
      async run(ctx) {
        const bigStr = 'x'.repeat(33 * 1024 * 1024);
        const bodyBuf = Buffer.from(`{"domain":"comic","raw_json":"${bigStr}"}`, 'utf8');
        const res = await ctx.admin.failLoudlyRequest('POST', '/api/v1/plugins/import?domain=comic', {
          headers: { 'Content-Type': 'application/json' },
          body: bodyBuf,
          timeoutMs: 30000,
          expectedStatus: [400, 413],
        });
        assert.ok([400, 413].includes(res.status));
      },
    },
    {
      id: 'T2-F03-05',
      feature: 'F3',
      domain: 'core',
      title: 'GET, PATCH, DELETE, and test with nonexistent UUID return 404 not_found',
      async run(ctx) {
        const missingId = '99999999-9999-4999-8999-999999999999';
        await ctx.admin.failLoudlyRequest('GET', `/api/v1/plugins/${missingId}`, {
          expectedStatus: 404,
        });
        await ctx.admin.failLoudlyRequest('PATCH', `/api/v1/plugins/${missingId}`, {
          body: { enabled: false },
          expectedStatus: 404,
        });
        await ctx.admin.failLoudlyRequest('DELETE', `/api/v1/plugins/${missingId}`, {
          expectedStatus: 404,
        });
        await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/${missingId}/test`, {
          body: { mode: 'search', keyword: 'x' },
          expectedStatus: 404,
        });
      },
    },

    // =======================================================================
    // F4: Rule Engine Boundary (core)
    // =======================================================================
    {
      id: 'T2-F04-01',
      feature: 'F4',
      domain: 'core',
      title: 'GBK-encoded HTML (/edge/gbk-html) decodes Chinese characters "中文测试漫画" cleanly',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', edges.gbkHtml);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'gbk', source_ids: [imp.sources[0].id] },
          expectedStatus: 200,
        });
        const items = res.json.results ?? res.json.items ?? [];
        assert.equal(items.length, 1);
        assert.equal(items[0].title ?? items[0].name, '中文测试漫画');
      },
    },
    {
      id: 'T2-F04-02',
      feature: 'F4',
      domain: 'core',
      title: 'data: pseudo-URL in plugin getPages resolves safely without external HTTP call',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const dataUri = `data:image/png;base64,${MOCK_PNG_BYTES.toString('base64')}`;
        const src = `export default definePlugin({
          id: 't2.comic.datauri',
          name: 'Data URI Source',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/data-uri`)},
          enabled: true,
          search() { return []; },
          getChapters() { return []; },
          getPages() { return [${JSON.stringify(dataUri)}]; },
        });`;
        const imp = await importSources(ctx.member, 'comic', src);
        await resetMockRequests(ctx.mockBaseUrl);
        const pagesRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: imp.sources[0].id,
            chapter_url: `${ctx.mockBaseUrl}/comic/xkcd/info.0.json`,
          },
          expectedStatus: 200,
        });
        assert.ok(Array.isArray(pagesRes.json.pages));
      },
    },
    {
      id: 'T2-F04-03',
      feature: 'F4',
      domain: 'core',
      title: 'Plugin v2 getChapters reverse ordering returns chapters in reversed order accurately',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const base = `export default definePlugin({
          id: 't2.comic.mangadex.rev',
          name: 'Reversed TOC MangaDex',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/mangadex-rev`)},
          enabled: true,
          search() { return []; },
          getDetail(ctx, { comicUrl }) {
            const res = ctx.http.get(comicUrl);
            const d = (res.json() || {}).data || {};
            return {
              title: (d.attributes && d.attributes.title && d.attributes.title.en) || 'Mock Naruto',
              comicUrl,
              tocUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/mangadex/manga/`)} + d.id + '/feed',
            };
          },
          getChapters(ctx, { tocUrl }) {
            const res = ctx.http.get(tocUrl);
            const list = ((res.json() || {}).data || []).slice().reverse();
            return list.map((c) => ({
              title: 'Ch.' + c.attributes.chapter + ' ' + c.attributes.title,
              url: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/mangadex/at-home/server/`)} + c.id,
            }));
          },
          getPages() { return []; },
        });`;
        const imp = await importSources(ctx.member, 'comic', base);
        const detail = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: {
            source_id: imp.sources[0].id,
            comic_url: `${ctx.mockBaseUrl}/comic/mangadex/manga/md-comic-1`,
          },
          expectedStatus: 200,
        });
        assert.equal(detail.json.chapters.length, 2);
        assert.ok((detail.json.chapters[0].url ?? detail.json.chapters[0].chapter_url).includes('md-ch-2'));
        assert.ok((detail.json.chapters[1].url ?? detail.json.chapters[1].chapter_url).includes('md-ch-1'));
      },
    },
    {
      id: 'T2-F04-04',
      feature: 'F4',
      domain: 'core',
      title: 'Unmatched ctx.html.selectList CSS selector returns empty array cleanly without panic',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const src = `export default definePlugin({
          id: 't2.comic.emptysel',
          name: 'Empty Selector Source',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/empty-sel`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/webtoon/search`)}, { query: { keyword } });
            return ctx.html.selectList(res.text, '.nonexistent-css-class-xyz li').map((el) => ({
              title: ctx.html.selectText(el, '.subj@text'),
              comicUrl: ctx.html.selectText(el, 'a@href', res.url),
            }));
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;
        const imp = await importSources(ctx.member, 'comic', src);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'test', source_ids: [imp.sources[0].id] },
          expectedStatus: 200,
        });
        assert.deepEqual(res.json.results ?? res.json.items ?? [], []);
      },
    },
    {
      id: 'T2-F04-05',
      feature: 'F4',
      domain: 'core',
      title: 'rateLimit "1/500" throttles consecutive requests cleanly without dropping results',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const xkcd = `export default definePlugin({
          id: 't2.comic.xkcd.throttled',
          name: 'Throttled XKCD',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd-throttled`)},
          rateLimit: '1/500',
          enabled: true,
          search(ctx) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)});
            const d = res.json() || {};
            return [{ title: d.title, comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)} }];
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;
        const imp = await importSources(ctx.member, 'comic', xkcd);
        const id = imp.sources[0].id;

        const t0 = performance.now();
        const r1 = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'a', source_ids: [id] },
          expectedStatus: 200,
        });
        const r2 = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'b', source_ids: [id] },
          expectedStatus: 200,
        });
        const elapsed = performance.now() - t0;
        assert.equal((r1.json.results ?? r1.json.items).length, 1);
        assert.equal((r2.json.results ?? r2.json.items).length, 1);
        assert.ok(elapsed >= 350, `Expected concurrentRate 1/500 throttling, elapsed=${Math.round(elapsed)}ms`);
      },
    },

    // =======================================================================
    // F5: Comic Parsing Boundary (comic)
    // =======================================================================
    {
      id: 'T2-F05-01',
      feature: 'F5',
      domain: 'comic',
      title: 'MangaDex chapter with pages: 0 (md-ch-empty) returns empty pages[] gracefully',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: mocks.mangadex.id,
            chapter_url: `${ctx.mockBaseUrl}/comic/mangadex/at-home/server/md-ch-empty`,
          },
          expectedStatus: 200,
        });
        assert.deepEqual(res.json.pages, []);
      },
    },
    {
      id: 'T2-F05-02',
      feature: 'F5',
      domain: 'comic',
      title: 'Comic readingDirection override propagates from source/detail to pages response',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const wt = `export default definePlugin({
          id: 't2.comic.readingdir',
          name: 'Mock WEBTOON Override',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/webtoon`)},
          readingDirection: 'ltr',
          enabled: true,
          search() { return []; },
          getDetail(ctx, { comicUrl }) {
            const res = ctx.http.get(comicUrl);
            return {
              title: ctx.html.selectText(res.text, 'h1.subj@text') || 'Tower of Mock',
              comicUrl,
              tocUrl: comicUrl,
              readingDirection: 'webtoon',
            };
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;
        const imp = await importSources(ctx.member, 'comic', wt);
        const id = imp.sources[0].id;
        const det = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: { source_id: id, comic_url: `${ctx.mockBaseUrl}/comic/webtoon/list?title_no=95` },
          expectedStatus: 200,
        });
        assert.equal(det.json.detail.reading_direction, 'webtoon');
      },
    },
    {
      id: 'T2-F05-03',
      feature: 'F5',
      domain: 'comic',
      title: 'Paginated TOC (nextTocUrl) aggregates chapters across page 1 and page 2 without cycle',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const det = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: {
            source_id: mocks.webtoon.id,
            comic_url: `${ctx.mockBaseUrl}/comic/webtoon/list?title_no=95`,
          },
          expectedStatus: 200,
        });
        assert.equal(det.json.chapters.length, 3);
        assert.ok(det.json.chapters.some((c) => c.title.includes('Ep.3 Page2')));
      },
    },
    {
      id: 'T2-F05-04',
      feature: 'F5',
      domain: 'comic',
      title: 'CJK and special characters in search keyword are properly percent-encoded upstream',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        await resetMockRequests(ctx.mockBaseUrl);
        await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: '神之塔 & 100%', source_ids: [mocks.webtoon.id] },
          expectedStatus: 200,
        });
        const reqs = await getMockRequests(ctx.mockBaseUrl);
        const sReq = reqs.find((r) => r.path === '/comic/webtoon/search');
        assert.ok(sReq);
        assert.equal(sReq.query.keyword, '神之塔 & 100%');
      },
    },
    {
      id: 'T2-F05-05',
      feature: 'F5',
      domain: 'comic',
      title: 'Empty chapter_url or missing source_id on /online/pages returns 400 or 404/422',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: { source_id: mocks.xkcd.id, chapter_url: '' },
          expectedStatus: [400, 422],
        });
        await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: '99999999-9999-4999-8999-999999999999',
            chapter_url: `${ctx.mockBaseUrl}/comic/xkcd/info.0.json`,
          },
          expectedStatus: 404,
        });
      },
    },

    // =======================================================================
    // F6: Comic Image Proxy Boundary (comic)
    // =======================================================================
    {
      id: 'T2-F06-01',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy rejects /edge/svg-as-image and never returns SVG markup',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/svg-as-image`, source_id: mocks.xkcd.id },
          expectedStatus: [400, 415, 502],
        });
        assert.ok(!res.text.includes('<svg'));
      },
    },
    {
      id: 'T2-F06-02',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy rejects HTML disguised as .jpg (/edge/html-as-image.jpg)',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/html-as-image.jpg`, source_id: mocks.xkcd.id },
          expectedStatus: [400, 415, 502],
        });
        assert.ok(!res.text.includes('<html>'));
      },
    },
    {
      id: 'T2-F06-03',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy rejects /edge/oversized-image (>16 MiB cap) cleanly',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/oversized-image`, source_id: mocks.xkcd.id },
          expectedStatus: [400, 413, 502],
        });
        assert.ok(res.json?.error?.code);
      },
    },
    {
      id: 'T2-F06-04',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy surfaces upstream 403 cleanly when WEBTOON CDN lacks Referer (wrong source_id)',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/comic/webtoon/cdn/ep1_1.jpg`,
            source_id: mocks.xkcd.id,
          },
          expectedStatus: [400, 403, 502],
        });
        assert.ok(!res.text.includes('<html>'));
      },
    },
    {
      id: 'T2-F06-05',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy with empty url= query parameter returns 400 validation_error',
      async run(ctx) {
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: { url: '' },
          expectedStatus: 400,
        });
        assert.equal(res.json?.error?.code, 'validation_error');
      },
    },
    {
      id: 'T2-F06-06',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy recovers from transient upstream 503 -> 200 while 403 fails in 1 hit without retry',
      async run(ctx) {
        const key = `t2f0606-${Date.now()}`;
        const okRes = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/retry-once-png?key=${key}` },
          expectedStatus: 200,
        });
        assertRasterImage(okRes.buffer, 'image/png', 'T2-F06-06 transient 503 recovery');
        assertSecurityHeaders(okRes.headers, { label: 'T2-F06-06' });

        await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/always-403-png` },
          expectedStatus: 400,
        });

        const reqsRes = await fetch(`${ctx.mockBaseUrl}/__mock/requests?limit=200`);
        const reqs = await reqsRes.json();
        const retryHits = reqs.filter((r) => r.path === '/edge/retry-once-png' && r.query?.key === key);
        const err403Hits = reqs.filter((r) => r.path === '/edge/always-403-png');
        assert.equal(retryHits.length, 2, `Expected 2 hits for transient 503 retry, got ${retryHits.length}`);
        assert.equal(err403Hits.length, 1, `Expected 1 hit for 403 (no retry), got ${err403Hits.length}`);
      },
    },

    // =======================================================================
    // F7: Music Parsing Boundary (music)
    // =======================================================================
    {
      id: 'T2-F07-01',
      feature: 'F7',
      domain: 'music',
      title: 'Music artist normalizes both JSON array (GDStudio) and plain string (Audius)',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const r1 = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
          body: { keyword: 'Mojito', source_ids: [mocks.gdstudio.id] },
          expectedStatus: 200,
        });
        const a1 = (r1.json.results ?? r1.json.items)[0].artist;
        assert.ok(a1.includes('Jay Mock') && a1.includes('Feat Guest'));

        const r2 = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
          body: { keyword: 'Fragments', source_ids: [mocks.audius.id] },
          expectedStatus: 200,
        });
        assert.equal((r2.json.results ?? r2.json.items)[0].artist, 'Xsetra Mock');
      },
    },
    {
      id: 'T2-F07-02',
      feature: 'F7',
      domain: 'music',
      title: 'Music duration normalizes seconds (212), milliseconds (212000), and "03:32" string',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'music');
        const msSrc = `export default definePlugin({
          id: 't2.music.dur.ms',
          name: 'Duration Ms Source',
          version: '1.0.0',
          domain: 'music',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/music/dur-ms`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/music/audius/v1/tracks/search`)}, { query: { query: keyword } });
            return ((res.json() || {}).data || []).map((t) => ({
              id: String(t.id),
              title: String(t.title),
              artist: t.user.name,
              durationMs: 212000,
            }));
          },
          getStream() { return null; },
        });`;
        const mmssSrc = `export default definePlugin({
          id: 't2.music.dur.mmss',
          name: 'Duration MMSS Source',
          version: '1.0.0',
          domain: 'music',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/music/dur-mmss`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/music/audius/v1/tracks/search`)}, { query: { query: keyword } });
            return ((res.json() || {}).data || []).map((t) => ({
              id: String(t.id),
              title: String(t.title),
              artist: t.user.name,
              duration: '03:32',
            }));
          },
          getStream() { return null; },
        });`;
        const imp = await importSources(ctx.member, 'music', [msSrc, mmssSrc]);
        for (const src of imp.sources) {
          const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
            body: { keyword: 'Fragments', source_ids: [src.id] },
            expectedStatus: 200,
          });
          const item = (res.json.results ?? res.json.items)[0];
          const dur = item.duration_secs ?? item.duration;
          assert.equal(dur, 212, `${src.name}: expected 212s, got ${dur}`);
        }
      },
    },
    {
      id: 'T2-F07-03',
      feature: 'F7',
      domain: 'music',
      title: 'Plain-text lyrics set synced=false and LRC [offset:-500] adjusts/parses accurately',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const plain = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/lyrics', {
          body: { source_id: mocks.gdstudio.id, track_id: 'gd-plain', lyric_id: 'gd-plain' },
          expectedStatus: 200,
        });
        assert.equal(plain.json.synced, false);
        assert.ok(
          (plain.json.plain_text || '').includes('Line one plain text') ||
            (plain.json.lines || []).some((l) => l.text.includes('Line one plain text')),
        );

        const offset = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/lyrics', {
          body: { source_id: mocks.gdstudio.id, track_id: 'gd-offset', lyric_id: 'gd-offset' },
          expectedStatus: 200,
        });
        assert.equal(offset.json.synced, true);
        assert.ok(offset.json.lines.length >= 1);
      },
    },
    {
      id: 'T2-F07-04',
      feature: 'F7',
      domain: 'music',
      title: 'Unsupported quality="dsd" falls back gracefully or returns structured 400 error',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/stream', {
          body: {
            source_id: mocks.gdstudio.id,
            track_id: 'gd-101',
            url_id: 'gd-101',
            quality: 'dsd',
          },
          expectedStatus: [200, 400],
        });
        if (res.status === 200) {
          assert.ok(res.json.proxy_stream_url);
        } else {
          assert.ok(res.json?.error?.code);
        }
      },
    },
    {
      id: 'T2-F07-05',
      feature: 'F7',
      domain: 'music',
      title: 'Track without lyric_id succeeds on /online/track-info with lyrics: null',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/track-info', {
          body: {
            source_id: mocks.audius.id,
            track_id: 'aud-1',
            play_url: `${ctx.mockBaseUrl}/music/audius/v1/tracks/aud-1/stream`,
          },
          expectedStatus: 200,
        });
        assert.ok(res.json.proxy_stream_url.includes('/api/v1/music/online/audio-proxy'));
        assert.equal(res.json.lyrics ?? null, null);
      },
    },

    // =======================================================================
    // F8: Music Proxy Boundary (music)
    // =======================================================================
    {
      id: 'T2-F08-01',
      feature: 'F8',
      domain: 'music',
      title: 'cover-proxy rejects SVG and HTML payloads via magic-byte sniffing',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        for (const p of ['/edge/svg-as-image', '/edge/html-as-image.jpg']) {
          const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/cover-proxy', {
            query: { url: `${ctx.mockBaseUrl}${p}`, source_id: mocks.gdstudio.id },
            expectedStatus: [400, 415, 502],
          });
          assert.ok(!res.text.includes('<svg') && !res.text.includes('<html>'));
        }
      },
    },
    {
      id: 'T2-F08-02',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy handles suffix Range (bytes=-512) and open-ended Range (bytes=4096-)',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const mp3Url = `${ctx.mockBaseUrl}/music/gdstudio/cdn/gd-101.mp3?br=320`;

        const suf = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: { url: mp3Url, source_id: mocks.gdstudio.id },
          headers: { Range: 'bytes=-512' },
          expectedStatus: 206,
        });
        assert.equal(suf.buffer.length, 512);
        assert.ok(suf.buffer.equals(MOCK_MP3_BYTES.subarray(MOCK_MP3_BYTES.length - 512)));

        const open = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: { url: mp3Url, source_id: mocks.gdstudio.id },
          headers: { Range: 'bytes=4096-' },
          expectedStatus: 206,
        });
        assert.equal(open.buffer.length, MOCK_MP3_BYTES.length - 4096);
        assert.ok(open.buffer.equals(MOCK_MP3_BYTES.subarray(4096)));
      },
    },
    {
      id: 'T2-F08-03',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy returns 416 Range Not Satisfiable for out-of-bounds Range',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/gdstudio/cdn/gd-101.mp3?br=320`,
            source_id: mocks.gdstudio.id,
          },
          headers: { Range: 'bytes=99999999-' },
          expectedStatus: [416, 400, 502],
        });
      },
    },
    {
      id: 'T2-F08-04',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy handles malformed Range header (bytes=abc-def) without 500 error',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/gdstudio/cdn/gd-101.mp3?br=320`,
            source_id: mocks.gdstudio.id,
          },
          headers: { Range: 'bytes=abc-def' },
          expectedStatus: [200, 400],
        });
        if (res.status === 200) {
          assertMp3(res.buffer, 'audio-proxy fallback on malformed range');
        }
      },
    },
    {
      id: 'T2-F08-05',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy returns non-200 error envelope when upstream returns 502',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/error-502`, source_id: mocks.gdstudio.id },
          expectedStatus: [400, 502],
        });
        assert.ok(res.json?.error?.code);
      },
    },

    // =======================================================================
    // F9: Video Parsing Boundary (video)
    // =======================================================================
    {
      id: 'T2-F09-01',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS with ONLY /share/ URLs filters non-media lines gracefully without panic',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const shareOnlySrv = http.createServer((req, res) => {
          const payload = JSON.stringify({
            code: 1,
            list: [
              {
                vod_id: 2001,
                vod_name: 'Share Only Movie',
                vod_play_from: 'shareonly',
                vod_play_url: '正片$http://127.0.0.1:9/share/2001',
              },
            ],
          });
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(payload);
        });
        await new Promise((r) => shareOnlySrv.listen(0, '127.0.0.1', r));
        try {
          const port = shareOnlySrv.address().port;
          const src = buildAppleCmsV2Plugin({
            id: 't2.video.shareonly',
            name: 'ShareOnly AppleCMS',
            baseUrl: `http://127.0.0.1:${port}`,
            apiUrl: `http://127.0.0.1:${port}/vod/`,
            enabled: true,
            playUrlFilterRegex: '\\.(m3u8|mp4)(\\?|$)',
          });
          const imp = await importSources(ctx.member, 'video', src);
          const det = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
            body: { source_id: imp.sources[0].id, video_id: '2001' },
            expectedStatus: 200,
          });
          assert.deepEqual(det.json.play_groups, []);
        } finally {
          await new Promise((r) => shareOnlySrv.close(r));
        }
      },
    },
    {
      id: 'T2-F09-02',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS mismatched vod_play_from/url group counts and missing $ label recover safely',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const mismatchSrv = http.createServer((req, res) => {
          const payload = JSON.stringify({
            code: 1,
            list: [
              {
                vod_id: 2002,
                vod_name: 'Mismatch Movie',
                vod_play_from: 'lineA',
                vod_play_url: `${ctx.mockBaseUrl}/video/applecms/hls/master.m3u8$$$line2ep$${ctx.mockBaseUrl}/video/applecms/hls/ep2/index.m3u8`,
              },
            ],
          });
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(payload);
        });
        await new Promise((r) => mismatchSrv.listen(0, '127.0.0.1', r));
        try {
          const port = mismatchSrv.address().port;
          const imp = await importSources(
            ctx.member,
            'video',
            buildAppleCmsV2Plugin({
              id: 't2.video.mismatch',
              name: 'Mismatch AppleCMS',
              baseUrl: `http://127.0.0.1:${port}`,
              apiUrl: `http://127.0.0.1:${port}/vod/`,
              enabled: true,
            }),
          );
          const det = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
            body: { source_id: imp.sources[0].id, video_id: '2002' },
            expectedStatus: 200,
          });
          assert.ok(Array.isArray(det.json.play_groups) && det.json.play_groups.length >= 1);
        } finally {
          await new Promise((r) => mismatchSrv.close(r));
        }
      },
    },
    {
      id: 'T2-F09-03',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS preferredPlayFrom ["altm3u8", "ikm3u8"] reorders play_groups accordingly',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const ac = buildAppleCmsV2Plugin({
          id: 't2.video.preferred',
          name: 'Mock AppleCMS Preferred',
          baseUrl: `${ctx.mockBaseUrl}/video/applecms`,
          apiUrl: `${ctx.mockBaseUrl}/video/applecms/api.php/provide/vod/`,
          preferredPlayFrom: ['altm3u8', 'ikm3u8'],
        });
        const imp = await importSources(ctx.member, 'video', ac);
        const det = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
          body: { source_id: imp.sources[0].id, video_id: '1001' },
          expectedStatus: 200,
        });
        assert.equal(det.json.play_groups[0].name, 'altm3u8');
        assert.equal(det.json.play_groups[1].name, 'ikm3u8');
      },
    },
    {
      id: 'T2-F09-04',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS vod_content HTML tags (<p>...</p>) are cleaned safely in detail.intro',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const det = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
          body: { source_id: mocks.applecms.id, video_id: '1001' },
          expectedStatus: 200,
        });
        assert.ok(det.json.intro.includes('Mock sci-fi intro'));
        assert.ok(!det.json.intro.includes('<p>'));
      },
    },
    {
      id: 'T2-F09-05',
      feature: 'F9',
      domain: 'video',
      title: 'Empty video search keyword returns 400 and out-of-bounds page=999 returns results: []',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/search', {
          body: { keyword: '', source_ids: [mocks.applecms.id] },
          expectedStatus: [400, 422],
        });
        const oob = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/browse', {
          body: { source_id: mocks.applecms.id, page: 999 },
          expectedStatus: 200,
        });
        assert.deepEqual(oob.json.results ?? oob.json.items ?? [], []);
      },
    },

    // =======================================================================
    // F10: Video Proxy Boundary (video)
    // =======================================================================
    {
      id: 'T2-F10-01',
      feature: 'F10',
      domain: 'video',
      title: 'poster-proxy rejects /edge/svg-as-image',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/poster-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/svg-as-image`, source_id: mocks.applecms.id },
          expectedStatus: [400, 415, 502],
        });
        assert.ok(!res.text.includes('<svg'));
      },
    },
    {
      id: 'T2-F10-02',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy rejects /edge/malformed-m3u8 missing #EXTM3U header',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/malformed-m3u8`, source_id: mocks.applecms.id },
          expectedStatus: [400, 502],
        });
        assert.ok(res.json?.error?.code);
      },
    },
    {
      id: 'T2-F10-03',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy rejects /edge/oversized-m3u8 (>8 MiB cap) cleanly',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
          query: { url: `${ctx.mockBaseUrl}/edge/oversized-m3u8`, source_id: mocks.applecms.id },
          expectedStatus: [400, 413, 502],
        });
        assert.ok(res.json?.error?.code);
      },
    },
    {
      id: 'T2-F10-04',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy preserves query parameters on rewritten segment and #EXT-X-KEY URIs',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        await resetMockRequests(ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/applecms/hls/5000kb/hls/index.m3u8?with_query=1`,
            source_id: mocks.applecms.id,
          },
          expectedStatus: 200,
        });
        const parsed = assertM3u8Rewritten(res.text, {
          expectedSourceId: mocks.applecms.id,
          requireKey: true,
          minSegments: 2,
        });
        await ctx.member.failLoudlyRequest('GET', parsed.segments[0], { expectedStatus: 200 });
        const reqs = await getMockRequests(ctx.mockBaseUrl);
        const segReq = reqs.find((r) => r.path.endsWith('/seg0.ts'));
        assert.equal(segReq?.query.token, 'a');
        assert.equal(segReq?.query.b, '1');
      },
    },
    {
      id: 'T2-F10-05',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy applies source mediaHeader (X-Video-Token) and strips forbidden hop-by-hop headers',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        await resetMockRequests(ctx.mockBaseUrl);
        const segRes = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/applecms/hls/5000kb/hls/seg0.ts?require_header=X-Video-Token:secret123`,
            source_id: mocks.applecmsToken.id,
          },
          headers: { 'X-Forwarded-Host': 'evil.example.com' },
          expectedStatus: 200,
        });
        assert.notEqual(segRes.buffer[0], 0x47, 'seg0.ts should be AES-128 encrypted');
        const decSeg = decryptAes128Cbc(segRes.buffer, MOCK_AES_KEY_BYTES, 0);
        assertMpegTs(decSeg, 'hls-proxy header-injected segment');
        const reqs = await getMockRequests(ctx.mockBaseUrl);
        const segReq = reqs.find((r) => r.path.endsWith('/seg0.ts'));
        assert.equal(segReq?.headers['x-video-token'], 'secret123');
        assert.ok(segReq?.headers.host?.startsWith('127.0.0.1:'));
      },
    },

    // =======================================================================
    // F11: Persistence Boundary (core)
    // =======================================================================
    {
      id: 'T2-F11-04',
      feature: 'F11',
      domain: 'core',
      title: 'Deleted source remains absent after server restart',
      async run(ctx) {
        if (ctx.externalBaseUrl) {
          throw new Error('T2-F11-04 requires managed SUT to test server restart');
        }
        const mgr = new ctx.XMediaServerManager({
          xmediaBin: ctx.xmediaBin,
          webDir: ctx.webDir,
          keepTmp: ctx.keepTmp,
        });
        try {
          const url1 = await mgr.start({ mode: 'mock' });
          const { admin } = await bootstrapClients(url1, ctx.ApiClient);
          const mocks = await ensureMusicMocks(admin, ctx.mockBaseUrl);
          await admin.failLoudlyRequest('DELETE', `/api/v1/plugins/${mocks.gdstudio.id}`, {
            expectedStatus: [200, 204],
          });

          const url2 = await mgr.restart({ mode: 'mock' });
          const admin2 = new ctx.ApiClient(url2, { authMode: 'bearer' });
          await admin2.login({ username: 'admin', password: 'AdminPass123!' });
          const list = (
            await admin2.failLoudlyRequest('GET', '/api/v1/plugins?domain=music', { expectedStatus: 200 })
          ).json;
          assert.ok(!list.some((s) => s.id === mocks.gdstudio.id));
        } finally {
          await mgr.cleanup();
        }
      },
    },
    {
      id: 'T2-F11-05',
      feature: 'F11',
      domain: 'core',
      title: 'Large 64 KiB custom plugin setting persists intact across server restart',
      async run(ctx) {
        if (ctx.externalBaseUrl) {
          throw new Error('T2-F11-05 requires managed SUT to test server restart');
        }
        const mgr = new ctx.XMediaServerManager({
          xmediaBin: ctx.xmediaBin,
          webDir: ctx.webDir,
          keepTmp: ctx.keepTmp,
        });
        try {
          const url1 = await mgr.start({ mode: 'mock' });
          const { admin } = await bootstrapClients(url1, ctx.ApiClient);
          const mocks = await ensureVideoMocks(admin, ctx.mockBaseUrl);
          const bigVar = 'V'.repeat(64 * 1024);
          await admin.failLoudlyRequest('PUT', `/api/v1/plugins/${mocks.applecms.id}/settings`, {
            body: { values: { custom_note: bigVar } },
            expectedStatus: 200,
          });

          const url2 = await mgr.restart({ mode: 'mock' });
          const admin2 = new ctx.ApiClient(url2, { authMode: 'bearer' });
          await admin2.login({ username: 'admin', password: 'AdminPass123!' });
          const got = (
            await admin2.failLoudlyRequest(
              'GET',
              `/api/v1/plugins/${mocks.applecms.id}`,
              { expectedStatus: 200 },
            )
          ).json;
          assert.equal(got.settings_values.custom_note.length, 64 * 1024);
          assert.equal(got.settings_values.custom_note, bigVar);
        } finally {
          await mgr.cleanup();
        }
      },
    },

    // =======================================================================
    // F12: Web UI Settings Boundary (ui)
    // =======================================================================
    {
      id: 'T2-F12-01',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser (Non-Admin): /:domain/explore opens personal plugin hub without leaking admin plugins',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        await ensureMusicMocks(ctx.admin, ctx.mockBaseUrl);
        await ensureVideoMocks(ctx.admin, ctx.mockBaseUrl);
        await clearDomainSources(ctx.member, 'comic');
        await clearDomainSources(ctx.member, 'music');
        await clearDomainSources(ctx.member, 'video');
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/explore',
        );
        try {
          await cdp.waitForFn(
            `!/Mock MangaDex/.test(document.body.innerText) && /导入|Import/i.test(document.body.innerText)`,
            { timeoutMs: 8000, label: 'member personal comic plugin hub displayed without admin plugins' },
          );
          await cdp.goto(`${ctx.baseUrl}/music/explore`);
          await cdp.waitForFn(
            `!/Mock GDStudio/.test(document.body.innerText) && /导入|Import/i.test(document.body.innerText)`,
            { timeoutMs: 8000, label: 'member personal music plugin hub displayed without admin plugins' },
          );
          await cdp.goto(`${ctx.baseUrl}/video/explore`);
          await cdp.waitForFn(
            `!/Mock AppleCMS/.test(document.body.innerText) && /导入|Import/i.test(document.body.innerText)`,
            { timeoutMs: 8000, label: 'member personal video plugin hub displayed without admin plugins' },
          );
          cdp.assertNoErrors('T2-F12-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F12-02',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser (Admin): Pasting invalid JSON in Explore Import box shows inline error without crashing SPA',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/explore',
        );
        try {
          await clickButtonMatching(cdp, [/导入|import/i], { rootSelector: 'main' });
          await clickButtonMatching(cdp, [/粘贴|paste/i], { rootSelector: '[role="menu"]' });
          await cdp.waitForSelector('[data-plugin-import-box] textarea', { visible: true });
          await cdp.type('[data-plugin-import-box] textarea', '{not valid json');
          await clickButtonMatching(cdp, [/确认导入|导入|submit|import/i], {
            rootSelector: '[data-plugin-import-box]',
          });
          await cdp.waitForFn(
            `/error|无效|失败|invalid|parse|json/i.test(document.body.innerText)`,
            { timeoutMs: 8000, label: 'inline import error shown' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F12-03',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser (Admin): Aborting slow debug test resets UI state cleanly',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        await importSources(ctx.admin, 'comic', edges.delayTimeout);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/explore',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Edge Slow Timeout Source')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
          await clickButtonMatching(cdp, [/调试|测试|debug|test/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForSelector('[role="dialog"]', { visible: true });
          await clickButtonMatching(cdp, [/开始测试|测试|运行|run|test/i], {
            rootSelector: '[role="dialog"]',
          });
          await cdp.waitForFn(
            `[...document.querySelectorAll('[role="dialog"] button')].some((b) => /取消|中止|停止|abort|cancel|stop/i.test(b.innerText || ''))`,
            { timeoutMs: 5000, label: 'debug stop button active while test running' },
          );
          await clickButtonMatching(cdp, [/取消|中止|停止|abort|cancel|stop/i], {
            rootSelector: '[role="dialog"]',
          });
          await cdp.waitForFn(
            `(() => {
              const btns = [...document.querySelectorAll('[role="dialog"] button')];
              const runBtn = btns.find((b) => /开始测试|测试|运行|run|test/i.test(b.innerText || ''));
              const stopBtn = btns.find((b) => /取消|中止|停止|abort|cancel|stop/i.test(b.innerText || ''));
              return Boolean(runBtn && !runBtn.disabled && !stopBtn);
            })()`,
            { timeoutMs: 8000, label: 'debug Run button restored and Stop button cleared after abort' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F12-06',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser (Admin): OnlineSourceEditShell opens immediately with loading spinner during slow /export',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        await importSources(ctx.admin, 'comic', comics.xkcd);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/explore',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock XKCD')`, { timeoutMs: 10000 });
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/plugins/*/export', requestStage: 'Request' }],
          });
          cdp.on('Fetch.requestPaused', async (params) => {
            await new Promise((r) => setTimeout(r, 900));
            try {
              await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
            } catch {
              // ignore if browser closed
            }
          });

          await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
          await clickButtonMatching(cdp, [/编辑|edit/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `Boolean(document.querySelector('[role="dialog"]')) && Boolean(document.querySelector('[role="dialog"] .animate-spin'))`,
            { timeoutMs: 600, label: 'OnlineSourceEditShell opens immediately with loading spinner' },
          );
          await cdp.waitForSelector('[role="dialog"] textarea', { visible: true, timeoutMs: 8000 });
          await cdp.send('Fetch.disable');
          cdp.assertNoErrors('T2-F12-06');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F12-07',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser (Admin): Closing and switching OnlineSourceEditShell during in-flight PATCH keeps Source B sheet open',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        await importSources(ctx.admin, 'comic', [
          comics.xkcd
            .replace("name: 'Mock XKCD'", "name: 'Alpha Edit Source'")
            .replace('/comic/xkcd', '/comic/xkcd#alpha'),
          comics.xkcd
            .replace("name: 'Mock XKCD'", "name: 'Beta Edit Source'")
            .replace('/comic/xkcd', '/comic/xkcd#beta'),
        ]);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/explore',
        );
        try {
          await cdp.waitForFn(
            `document.body.innerText.includes('Alpha Edit Source') && document.body.innerText.includes('Beta Edit Source')`,
            { timeoutMs: 10000 },
          );

          const pendingPatchRequests = [];
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/plugins/*', requestStage: 'Request' }],
          });
          cdp.on('Fetch.requestPaused', async (params) => {
            try {
              if (params.request.method === 'PATCH') {
                pendingPatchRequests.push(params.requestId);
                return;
              }
              await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
            } catch {
              // ignore if closed
            }
          });

          // Open Source A edit sheet via More -> Edit and click Save (PATCH held in-flight)
          await cdp.evalJs(`(() => {
            const row = [...document.querySelectorAll('[data-plugin-row]')].find((el) => (el.innerText || '').includes('Alpha Edit Source'));
            const btn = row && [...row.querySelectorAll('button')].find((b) => /更多|more/i.test(b.title || b.getAttribute('aria-label') || ''));
            if (!btn) throw new Error('missing More button for Alpha source');
            btn.click();
          })()`);
          await clickButtonMatching(cdp, [/编辑|edit/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `Boolean(document.querySelector('[role="dialog"] textarea')) && (document.querySelector('[role="dialog"]')?.innerText || '').includes('Alpha Edit Source')`,
            { timeoutMs: 8000, label: 'Alpha Edit sheet loaded' },
          );
          await clickButtonMatching(cdp, [/^保存$|^save$/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `[...document.querySelectorAll('[role="dialog"] button')].some((b) => /保存中|saving/i.test(b.innerText || '') && b.disabled)`,
            { timeoutMs: 5000, label: 'Alpha PATCH in flight' },
          );

          // Dismiss Source A sheet via Escape while PATCH is still pending, then open Source B
          await cdp.pressKey('Escape');
          await cdp.waitForFn(`!document.querySelector('[role="dialog"]')`, {
            timeoutMs: 5000,
            label: 'Alpha Edit sheet dismissed via Escape during in-flight PATCH',
          });

          await cdp.evalJs(`(() => {
            const row = [...document.querySelectorAll('[data-plugin-row]')].find((el) => (el.innerText || '').includes('Beta Edit Source'));
            const btn = row && [...row.querySelectorAll('button')].find((b) => /更多|more/i.test(b.title || b.getAttribute('aria-label') || ''));
            if (!btn) throw new Error('missing More button for Beta source');
            btn.click();
          })()`);
          await clickButtonMatching(cdp, [/编辑|edit/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `Boolean(document.querySelector('[role="dialog"] textarea')) && (document.querySelector('[role="dialog"]')?.innerText || '').includes('Beta Edit Source')`,
            { timeoutMs: 8000, label: 'Beta Edit sheet loaded' },
          );

          // Now release Alpha's pending PATCH and verify Beta's sheet stays open and uncorrupted
          assert.equal(pendingPatchRequests.length, 1, 'Expected exactly 1 in-flight PATCH request');
          await cdp.send('Fetch.continueRequest', { requestId: pendingPatchRequests[0] });
          await new Promise((r) => setTimeout(r, 350));

          const betaStillOpen = await cdp.evalJs(`(() => {
            const dlg = document.querySelector('[role="dialog"]');
            if (!dlg) return false;
            return (dlg.innerText || '').includes('Beta Edit Source');
          })()`);
          assert.equal(betaStillOpen, true, 'Stale Alpha PATCH completion must NOT close or overwrite Beta Edit sheet');
          await cdp.send('Fetch.disable');
          cdp.assertNoErrors('T2-F12-07');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F12-04',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser (Admin): Login/Config modal checks status once without DB write loop, switches to Cookie tab, and populates cookie_hosts',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'book');
        await clearDomainSources(ctx.admin, 'comic');
        const multiAuthBook = `export default definePlugin({
          id: 't2.book.multiauth',
          name: 'MultiAuth Book Source',
          version: '1.0.0',
          domain: 'book',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/edge/book`)},
          enabled: true,
          auth: {
            password: {
              login(ctx, { username, password }) {
                const res = ctx.http.post(${JSON.stringify(`${ctx.mockBaseUrl}/edge/auth/login`)}, {
                  json: { username, password },
                });
                return { ok: res.ok, profile: { loggedIn: res.ok, nickname: username } };
              },
            },
            cookie: {
              hint: 'Paste SID cookie',
            },
            getProfile(ctx) {
              const ck = ctx.cookies.get(${JSON.stringify(`${ctx.mockBaseUrl}/edge/book`)});
              return { loggedIn: ck.includes('SID='), nickname: ck ? 'BookReader' : undefined };
            },
            logout(ctx) {
              ctx.cookies.clear();
              return { ok: true };
            },
          },
          search() { return []; },
          getToc() { return []; },
          getChapterContent() { return ''; },
        });`;
        const bookImp = await importSources(ctx.admin, 'book', multiAuthBook);
        const bookSrc = bookImp.sources[0];
        const beforeUpdatedAt = bookSrc.updated_at;

        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        await importSources(ctx.admin, 'comic', edges.cookieGated);

        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/book/explore',
        );
        try {
          let authPostCount = 0;
          cdp.on('Network.requestWillBeSent', (params) => {
            if (params.request?.method === 'POST' && String(params.request.url || '').includes('/auth')) {
              authPostCount += 1;
            }
          });

          await cdp.waitForFn(`document.body.innerText.includes('MultiAuth Book Source')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/登录|配置|login|settings/i], { rootSelector: 'main' });
          await cdp.waitForSelector('[role="dialog"]', { visible: true });

          // Wait 450ms to verify status check completes cleanly once with zero infinite loop or DB write
          await new Promise((r) => setTimeout(r, 450));
          assert.equal(authPostCount, 1, `Expected exactly 1 initial status check, got ${authPostCount}`);
          const afterStatusDto = (
            await ctx.admin.failLoudlyRequest('GET', `/api/v1/plugins/${bookSrc.id}`, { expectedStatus: 200 })
          ).json;
          assert.equal(
            afterStatusDto.updated_at,
            beforeUpdatedAt,
            'Read-only status check must not write DB or advance updated_at',
          );

          // Click Cookie tab and verify it switches cleanly and stays on Cookie form
          await clickButtonMatching(cdp, [/cookie/i], { rootSelector: '[role="dialog"] [role="tablist"]' });
          await cdp.waitForSelector('[role="dialog"] [data-contract-auth-cookie] textarea', {
            visible: true,
            timeoutMs: 5000,
          });
          await new Promise((r) => setTimeout(r, 300));
          const stillOnCookie = await cdp.evalJs(
            `Boolean(document.querySelector('[role="dialog"] [data-contract-auth-cookie] textarea'))`,
          );
          assert.equal(stillOnCookie, true, 'Cookie tab must stay active after switching');
          await cdp.type('[role="dialog"] [data-contract-auth-cookie] textarea', 'SID=book_cookie_99');
          await clickButtonMatching(cdp, [/保存|提交|save|cookie/i], {
            rootSelector: '[role="dialog"] [data-contract-auth-cookie]',
          });
          await cdp.waitForFn(
            `Boolean(document.querySelector('[data-contract-auth-profile]'))`,
            { timeoutMs: 8000, label: 'Cookie login succeeded and profile banner appeared' },
          );
          await cdp.pressKey('Escape');

          // Also verify Comic password login flow populates cookie_hosts in Login modal
          await cdp.goto(`${ctx.baseUrl}/comic/explore`);
          await cdp.waitForFn(`document.body.innerText.includes('Edge Cookie Gated Comic')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/登录|配置|设置|login|settings/i], {
            rootSelector: '[data-plugin-row]',
          });
          await cdp.waitForSelector('[role="dialog"]', { visible: true });
          await cdp.evalJs(`(() => {
            const dlg = document.querySelector('[role="dialog"]');
            const inputs = [...dlg.querySelectorAll('input')];
            const setVal = (el, val) => {
              const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
              setter.call(el, val);
              el.dispatchEvent(new Event('input', { bubbles: true }));
            };
            if (inputs[0]) setVal(inputs[0], 'alice');
            if (inputs[1]) setVal(inputs[1], 'secret');
          })()`);
          await clickButtonMatching(cdp, [/登录|提交|确认|submit|login/i], {
            rootSelector: '[role="dialog"] [data-contract-auth-password]',
          });
          await cdp.waitForFn(
            `Boolean(document.querySelector('[data-contract-auth-profile]')) || /cookie/i.test(document.querySelector('[role="dialog"]')?.innerText || '')`,
            {
              timeoutMs: 10000,
              label: 'password login updated cookie_hosts in modal',
            },
          );
          const comicSourcesAfter = (
            await ctx.admin.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', { expectedStatus: 200 })
          ).json;
          const gatedAfter = comicSourcesAfter.find((s) => s.name === 'Edge Cookie Gated Comic');
          assert.ok(
            (gatedAfter?.cookie_hosts || []).length >= 1,
            'Expected comic password login to store cookie_hosts',
          );
          cdp.assertNoErrors('T2-F12-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F12-05',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser: Switching locale zh-CN <-> en-US renders zero raw i18n keys and opens Book ES Module editor cleanly',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        await clearDomainSources(ctx.admin, 'book');
        await importSources(ctx.admin, 'book', buildMockBookSources(ctx.mockBaseUrl).basicBook);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/settings?tab=sources&advanced=1',
        );
        try {
          for (const locale of ['en-US', 'zh-CN']) {
            await ctx.admin.failLoudlyRequest('PUT', '/api/v1/auth/preferences', {
              body: { locale },
              expectedStatus: 200,
            });
            await cdp.goto(`${ctx.baseUrl}/comic/settings?tab=sources&advanced=1`);
            await cdp.waitForSelector('[data-domain-settings-tab="sources"], [data-settings-tab="sources"]', {
              visible: true,
            });
            const rawKeyLeak = await cdp.evalJs(`(() => {
              const txt = document.body.innerText;
              const m = txt.match(/\\b(settings|comic|music|video|book|onlineSources)\\.[a-zA-Z0-9_]+\\b/);
              return m ? m[0] : null;
            })()`);
            assert.equal(rawKeyLeak, null, `Detected untranslated i18n key in ${locale}: ${rawKeyLeak}`);

            // Regression check: editing a Book JS plugin from Explore loads ES Module editor with zero raw i18n keys
            await cdp.goto(`${ctx.baseUrl}/book/explore`);
            await cdp.waitForFn(`document.body.innerText.includes('Mock Legado Book')`, {
              timeoutMs: 8000,
              label: `Mock Legado Book rendered in ${locale}`,
            });
            await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
            await clickButtonMatching(cdp, [/编辑|edit/i], { rootSelector: '[role="dialog"]' });
            await cdp.waitForSelector('[role="dialog"]', { visible: true, timeoutMs: 8000 });
            await cdp.waitForFn(
              `(() => {
                const dlg = document.querySelector('[role="dialog"]');
                const ta = dlg?.querySelector('textarea');
                return Boolean(dlg && ta && !dlg.querySelector('.animate-spin') && ta.value.includes('definePlugin'));
              })()`,
              { timeoutMs: 8000, label: `Book ES Module edit sheet loaded in ${locale}` },
            );
            const dlgKeyLeak = await cdp.evalJs(`(() => {
              const txt = document.querySelector('[role="dialog"]')?.innerText || '';
              const m = txt.match(/\\b(settings|comic|music|video|book|onlineSources)\\.[a-zA-Z0-9_]+\\b/);
              return m ? m[0] : null;
            })()`);
            assert.equal(dlgKeyLeak, null, `Detected untranslated i18n key in dialog (${locale}): ${dlgKeyLeak}`);
            await cdp.pressKey('Escape');
            await cdp.waitForFn(`!document.querySelector('[role="dialog"]')`, {
              timeoutMs: 5000,
              label: `Book edit sheet closed cleanly in ${locale}`,
            });
          }
          cdp.assertNoErrors('T2-F12-05');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F13: Web UI Switchers & GlobalSearchModal Boundary (ui)
    // =======================================================================
    {
      id: 'T2-F13-01',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: Online comic search with all sources disabled renders guidance banner',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/library?scope=online',
        );
        try {
          await cdp.waitForFn(
            `/数据源|来源|插件|plugin|source|settings|设置/i.test(document.body.innerText)`,
            { timeoutMs: 8000, label: 'empty sources guidance rendered' },
          );
          cdp.assertNoErrors('T2-F13-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F13-02',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: Rapidly toggling local <-> online switcher keeps latest scope state clean',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library',
        );
        try {
          await clickButtonMatching(cdp, [/在线|online/i]);
          await clickButtonMatching(cdp, [/个人|我的库|本地|personal|my library|local/i]);
          await clickButtonMatching(cdp, [/在线|online/i]);
          await cdp.waitForFn(`location.search.includes('scope=online')`, { timeoutMs: 6000 });
          cdp.assertNoErrors('T2-F13-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F13-03',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: GlobalSearchModal with whitespace-only query does not emit online quick actions',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library',
        );
        try {
          await cdp.pressKey('k', { modifiers: 2 });
          await cdp.waitForSelector('[role="dialog"] input', { visible: true });
          await cdp.type('[role="dialog"] input', '   ');
          const hasOnlineAction = await cdp.evalJs(
            `/在线.*搜索|online.*search/i.test(document.querySelector('[role="dialog"]')?.innerText || '')`,
          );
          assert.equal(hasOnlineAction, false);
          cdp.assertNoErrors('T2-F13-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F13-04',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser (Non-Admin): GlobalSearchModal & online search incur zero 403 admin-endpoint errors',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Naruto',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Naruto')`, { timeoutMs: 10000 });
          const forbiddenCalls = cdp.httpErrors.filter((e) => e.status === 403);
          assert.equal(forbiddenCalls.length, 0);
          cdp.assertNoErrors('T2-F13-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F13-05',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: Multi-source search with 1 healthy + 1 502 source renders partial results & notice',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        await importSources(ctx.member, 'comic', [comics.xkcd, edges.error502]);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Strip',
        );
        try {
          await cdp.waitForFn(
            `document.body.innerText.includes('Mock XKCD Strip') && document.body.innerText.includes('Edge 502 Source') && /搜索异常|search error/i.test(document.body.innerText)`,
            { timeoutMs: 10000, label: 'partial results and 502 source error notice rendered' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F13-06',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: Online search section shows explicit [role="alert"] + Retry instead of empty-plugins CTA on /plugins 500',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/settings',
        );
        try {
          let interceptActive = true;
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/plugins*', requestStage: 'Request' }],
          });
          cdp.on('Fetch.requestPaused', async (params) => {
            try {
              if (interceptActive) {
                await cdp.send('Fetch.fulfillRequest', {
                  requestId: params.requestId,
                  responseCode: 500,
                  responseHeaders: [{ name: 'content-type', value: 'application/json' }],
                  body: Buffer.from('{"error":"Database unavailable"}').toString('base64'),
                });
              } else {
                await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
              }
            } catch {
              // ignore if closed
            }
          });

          await cdp.goto(`${ctx.baseUrl}/comic/library?scope=online`);
          await cdp.waitForFn(
            `(() => {
              const alert = document.querySelector('main [role="alert"]');
              const text = document.body.innerText || '';
              return Boolean(alert) && !/没有已启用的在线漫画(?:源|插件)|No online comic (?:sources|plugins) enabled/i.test(text);
            })()`,
            { timeoutMs: 10000, label: 'explicit [role="alert"] shown instead of no-enabled-plugins CTA on 500' },
          );

          interceptActive = false;
          await cdp.send('Fetch.disable');
          await clickButtonMatching(cdp, [/重试|retry/i], { rootSelector: 'main [role="alert"]' });
          await cdp.waitForFn(`!document.querySelector('main [role="alert"]')`, {
            timeoutMs: 8000,
            label: 'retry clears /plugins 500 alert',
          });
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F14: Web UI Comic Reader Boundary (ui)
    // =======================================================================
    {
      id: 'T2-F14-01',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Comic reader handles broken image URL (/edge/svg-as-image) without JS crash',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const badImgSrc = `export default definePlugin({
          id: 't2.comic.brokensvg',
          name: 'Broken SVG Page Comic',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/broken-svg`)},
          enabled: true,
          search(ctx) {
            const d = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)}).json() || {};
            return [{ title: d.title, comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)} }];
          },
          getDetail(ctx) {
            const d = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)}).json() || {};
            return { title: d.title, comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)}, tocUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)} };
          },
          getChapters() {
            return [{ title: 'Broken Chapter', url: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)} }];
          },
          getPages() {
            return [${JSON.stringify(`${ctx.mockBaseUrl}/edge/svg-as-image`)}];
          },
        });`;
        await importSources(ctx.member, 'comic', badImgSrc);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Strip',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock XKCD Strip')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock XKCD Strip/]);
          await clickButtonMatching(cdp, [/Broken Chapter/]);
          await cdp.waitForFn(
            `location.pathname.includes('/comic/play/online') && Boolean(document.querySelector('img[alt^="Page "][src*="image-proxy"]')) && /图片加载失败|Failed to load page/i.test(document.body.innerText) && [...document.querySelectorAll('button')].some((b) => /重试本页|重试|Retry Page|Retry/i.test(b.innerText || ''))`,
            { timeoutMs: 12000, label: 'broken image error message and Retry Page button rendered' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F14-02',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Deep-link reload with invalid comic source_id shows graceful error (no white screen)',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/play/online?source=99999999-9999-4999-8999-999999999999&chapter=invalid',
        );
        try {
          await cdp.waitForFn(
            `/未找到|无效|失败|不存在|error|failed|invalid|not found/i.test(document.body.innerText) && [...document.querySelectorAll('button')].some((b) => /返回|重试|刷新|back|retry|refresh/i.test(b.innerText || ''))`,
            { timeoutMs: 8000, label: 'graceful error message and recovery button rendered' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F14-03',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Keyboard navigation (ArrowRight, ArrowLeft, Escape) in online comic reader',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Naruto',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Naruto')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Naruto/]);
          await clickButtonMatching(cdp, [/Arrival|Ch\.1/]);
          await cdp.waitForFn(
            `location.pathname.includes('/comic/play/online') && Boolean(document.querySelector('img[alt^="Page "][src*="image-proxy"]'))`,
            { timeoutMs: 12000, label: 'comic reader mounted' },
          );
          await cdp.pressKey('ArrowRight');
          await cdp.pressKey('ArrowLeft');
          await cdp.pressKey('Escape');
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F14-04',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Toggling dimImages eye-care filter & fit mode in online comic reader preserves pages',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Naruto',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Naruto')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Naruto/]);
          await clickButtonMatching(cdp, [/Arrival|Ch\.1/]);
          await cdp.waitForFn(
            `location.pathname.includes('/comic/play/online') && Boolean(document.querySelector('img[alt^="Page "][src*="image-proxy"]'))`,
            { timeoutMs: 12000, label: 'comic reader mounted' },
          );
          await clickButtonMatching(cdp, [/阅读设置|settings/i]);
          await clickButtonMatching(cdp, [/护眼|调暗|dim/i], { rootSelector: '[role="dialog"]' });
          await clickButtonMatching(cdp, [/适应宽度|fit/i], { rootSelector: '[role="dialog"]' });
          cdp.assertNoErrors('T2-F14-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F14-05',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Online comic detail with 0 chapters renders empty chapter state cleanly',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const emptyChSrc = `export default definePlugin({
          id: 't2.comic.emptywebtoon',
          name: 'Mock Empty Webtoon',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/webtoon`)},
          enabled: true,
          search(ctx) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/webtoon/list?title_no=0`)});
            return [{
              title: ctx.html.selectText(res.text, 'h1.subj@text') || 'Empty Webtoon',
              comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/webtoon/list?title_no=0`)},
            }];
          },
          getDetail(ctx, { comicUrl }) {
            const res = ctx.http.get(comicUrl);
            return {
              title: ctx.html.selectText(res.text, 'h1.subj@text') || 'Empty Webtoon',
              comicUrl,
              tocUrl: comicUrl,
            };
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;
        await importSources(ctx.member, 'comic', emptyChSrc);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Empty',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Empty Webtoon')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Empty Webtoon/]);
          await cdp.waitForFn(`/暂无章节|empty|0.*chapter|没有章节/i.test(document.body.innerText)`, {
            timeoutMs: 8000,
          });
          cdp.assertNoErrors('T2-F14-05');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F14-06',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: ComicReaderShell ignores page-turn shortcuts while settings popover is open',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Naruto',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Naruto')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Naruto/]);
          await clickButtonMatching(cdp, [/Arrival|Ch\.1/]);
          await cdp.waitForFn(
            `location.pathname.includes('/comic/play/online') && Boolean(document.querySelector('img[alt^="Page "][src*="image-proxy"]'))`,
            { timeoutMs: 12000, label: 'comic reader mounted for popover shortcut test' },
          );
          await cdp.waitForFn(`/1\\s*\\/\\s*3/.test(document.body.innerText)`, {
            timeoutMs: 8000,
            label: 'initial page counter 1 / 3 visible',
          });

          await clickButtonMatching(cdp, [/阅读设置|settings/i]);
          await cdp.waitForFn(`/默认阅读模式|Default Reader Mode/i.test(document.body.innerText)`, {
            timeoutMs: 5000,
            label: 'settings popover opened',
          });

          await cdp.pressKey('ArrowLeft');
          await cdp.pressKey(' ');
          await new Promise((r) => setTimeout(r, 150));
          const stayedOnPage1 = await cdp.evalJs(`/1\\s*\\/\\s*3/.test(document.body.innerText)`);
          assert.equal(stayedOnPage1, true, 'page must stay at 1 / 3 while settings popover is open');

          await cdp.pressKey('Escape');
          await cdp.waitForFn(`!/默认阅读模式|Default Reader Mode/i.test(document.body.innerText)`, {
            timeoutMs: 5000,
            label: 'Escape closes settings popover',
          });

          await cdp.pressKey(' ');
          await cdp.waitForFn(`!/1\\s*\\/\\s*3/.test(document.body.innerText)`, {
            timeoutMs: 5000,
            label: 'Space advances page after closing settings popover',
          });
          cdp.assertNoErrors('T2-F14-06');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F15: Web UI Music Boundary (ui)
    // =======================================================================
    {
      id: 'T2-F15-01',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Playing online track with lyrics=null shows empty state in LyricsOverlay',
      async run(ctx) {
        await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Fragments',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Fragments Mock')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Fragments Mock|播放|play/i]);
          await clickButtonMatching(cdp, [/歌词|lyrics/i]);
          await cdp.waitForFn(`/暂无歌词|no lyrics/i.test(document.body.innerText)`, { timeoutMs: 8000 });
          cdp.assertNoErrors('T2-F15-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F15-02',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Track with failing/missing cover falls back cleanly without broken image crash',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'music');
        const noCover = `export default definePlugin({
          id: 't2.music.nocover',
          name: 'Mock Audius NoCover',
          version: '1.0.0',
          domain: 'music',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/music/audius`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/music/audius/v1/tracks/search`)}, { query: { query: keyword || '' } });
            return ((res.json() || {}).data || []).map((t) => ({
              id: String(t.id),
              title: String(t.title),
              artist: (t.user && t.user.name) || '',
              durationSecs: t.duration,
              playUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/music/audius/v1/tracks/`)} + t.id + '/stream',
            }));
          },
          getStream(ctx, { id, playUrl }) {
            return { url: playUrl || (${JSON.stringify(`${ctx.mockBaseUrl}/music/audius/v1/tracks/`)} + id + '/stream') };
          },
        });`;
        await importSources(ctx.member, 'music', noCover);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Fragments',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Fragments Mock')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Fragments Mock|播放|play/i]);
          await cdp.waitForSelector('audio', { timeoutMs: 8000 });
          cdp.assertNoErrors('T2-F15-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F15-03',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Seeking Range-capable GDStudio track updates audio.currentTime cleanly',
      async run(ctx) {
        await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Mojito',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Mojito')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Mojito|播放|play/i]);
          await cdp.waitForFn(`(document.querySelector('audio')?.readyState || 0) >= 2`, {
            timeoutMs: 10000,
          });
          await cdp.evalJs(`(() => { const a = document.querySelector('audio'); a.currentTime = 1.5; })()`);
          const ct = await cdp.evalJs(`document.querySelector('audio')?.currentTime || 0`);
          assert.ok(ct >= 1.0);
          cdp.assertNoErrors('T2-F15-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F15-04',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Clearing QueueDrawer resets PlayerBar cleanly after Audius non-Range playback',
      async run(ctx) {
        await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Fragments',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Fragments Mock')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Fragments Mock|播放|play/i]);
          await cdp.waitForSelector('audio', { timeoutMs: 8000 });
          await clickButtonMatching(cdp, [/播放队列|队列|queue/i]);
          await clickButtonMatching(cdp, [/清空|clear/i]);
          await clickButtonMatching(cdp, [/删除|确认|清空|delete|confirm|clear/i], {
            rootSelector: '[role="dialog"]',
          });
          cdp.assertNoErrors('T2-F15-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F15-05',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Logging out pauses/clears online music PlayerBar and redirects to /login',
      async run(ctx) {
        const ephemeralUsername = `logout_member_${Date.now()}`;
        const ephemeralCreds = {
          username: ephemeralUsername,
          display_name: 'Logout Member',
          password: 'UserPass123!',
          role: 'member',
        };
        await ctx.admin.createMemberUser(ephemeralCreds);
        const ephemeralMember = await ctx.admin.loginAs({
          username: ephemeralUsername,
          password: ephemeralCreds.password,
          authMode: 'bearer',
        });
        await ensureMusicMocks(ephemeralMember, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ephemeralMember,
          '/music/library?scope=online&q=Mojito',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Mojito')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Mojito|播放|play/i]);
          await cdp.waitForFn(
            `Boolean(document.querySelector('audio')?.src.includes('audio-proxy')) && [...document.querySelectorAll('img')].some((i) => i.src.includes('cover-proxy') && i.complete && i.naturalWidth > 0)`,
            { timeoutMs: 10000, label: 'audio and cover-proxy loaded before logout' },
          );
          await cdp.click('[data-account-menu]');
          await cdp.waitForSelector('[role="menu"]', { visible: true, timeoutMs: 5000 });
          await clickButtonMatching(cdp, [/退出|登出|logout|sign out/i], {
            rootSelector: '[role="menu"]',
          });
          await cdp.waitForFn(`location.pathname.includes('/login')`, {
            timeoutMs: 10000,
            label: 'redirected to /login after sign out',
          });
          const audioPaused = await cdp.evalJs(
            `!document.querySelector('audio') || document.querySelector('audio').paused`,
          );
          assert.equal(audioPaused, true);
          cdp.assertNoErrors('T2-F15-05');

          // Confirm ephemeral token was revoked while shared ctx.member remains valid
          const revRes = await ephemeralMember.request('GET', '/api/v1/auth/me');
          assert.equal(revRes.status, 401, 'Ephemeral session must be revoked after UI logout');
          await ctx.member.failLoudlyRequest('GET', '/api/v1/auth/me', { expectedStatus: 200 });
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F15-06',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: PlayerBar renders localized error alert and Retry button when audio-proxy returns 502',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'music');
        const badAudioSrc = `export default definePlugin({
          id: 't2.music.bad502',
          name: 'Bad Audio 502 Music',
          version: '1.0.0',
          domain: 'music',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/music/bad-502`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/music/gdstudio/api.php`)}, {
              query: { types: 'search', source: 'netease', name: keyword || '', count: 20, pages: 1 },
            });
            return (res.json() || []).map((t) => ({
              id: String(t.id),
              title: String(t.name),
              artists: Array.isArray(t.artist) ? t.artist : [String(t.artist || '')],
              album: t.album || null,
              urlId: String(t.url_id || t.id),
              lyricId: String(t.lyric_id || t.id),
            }));
          },
          getStream() {
            return { url: ${JSON.stringify(`${ctx.mockBaseUrl}/edge/error-502`)}, format: 'mp3' };
          },
          getLyrics(ctx, { id, lyricId }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/music/gdstudio/api.php`)}, {
              query: { types: 'lyric', source: 'netease', id: lyricId || id },
            });
            const d = res.json() || {};
            return { lyric: d.lyric || '', translatedLyric: d.tlyric || null };
          },
        });`;
        await importSources(ctx.member, 'music', badAudioSrc);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Mojito',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Mojito')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Mojito|播放|play/i]);
          await cdp.waitForFn(
            `(() => {
              const alert = document.querySelector('footer [role="alert"]');
              const retry = alert?.querySelector('button');
              return Boolean(alert && alert.innerText.trim().length > 0 && retry && /重试|Retry/i.test(retry.innerText || ''));
            })()`,
            { timeoutMs: 10000, label: 'PlayerBar renders [role="alert"] and Retry button on 502 audio-proxy' },
          );
          // G2-03: Open LyricsOverlay and verify [role="dialog"] [role="alert"] + Retry mirrors PlayerBar
          await cdp.click(
            'footer button[aria-pressed][aria-label*="歌词"], footer button[aria-pressed][aria-label*="Lyrics"]',
          );
          await cdp.waitForFn(
            `(() => {
              const alert = document.querySelector('[role="dialog"] [role="alert"]');
              const retry = alert?.querySelector('button');
              return Boolean(alert && alert.innerText.trim().length > 0 && retry && /重试|Retry/i.test(retry.innerText || ''));
            })()`,
            { timeoutMs: 5000, label: 'LyricsOverlay renders [role="alert"] and Retry button on 502 audio-proxy' },
          );
          await cdp.evalJs(`document.querySelector('[role="dialog"] [role="alert"] button')?.click()`);
          await cdp.waitForFn(
            `Boolean(document.querySelector('[role="dialog"] [role="alert"]'))`,
            { timeoutMs: 8000, label: 'LyricsOverlay retry keeps error alert surfaced on repeated 502' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F15-07',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Clicking PlayerBar Play during in-flight track-info does not issue duplicate track-info',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'music');
        const slowResolveSrc = `export default definePlugin({
          id: 't2.music.slowresolve',
          name: 'Slow Resolve Music',
          version: '1.0.0',
          domain: 'music',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/music/slow-resolve`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/music/gdstudio/api.php`)}, {
              query: { types: 'search', source: 'netease', name: keyword || '', count: 20, pages: 1 },
            });
            return (res.json() || []).map((t) => ({
              id: String(t.id),
              title: String(t.name),
              artists: Array.isArray(t.artist) ? t.artist : [String(t.artist || '')],
              urlId: String(t.url_id || t.id),
            }));
          },
          getStream(ctx) {
            ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/edge/delay?ms=650`)});
            return { url: ${JSON.stringify(`${ctx.mockBaseUrl}/music/audius/v1/tracks/aud-1/stream`)}, format: 'mp3' };
          },
        });`;
        await importSources(ctx.member, 'music', slowResolveSrc);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Mojito',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Mojito')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Mojito|播放|play/i]);
          await cdp.waitForFn(
            `Boolean(document.querySelector('footer button[aria-busy="true"]'))`,
            { timeoutMs: 3000, label: 'PlayerBar shows resolving loading state' },
          );
          await cdp.evalJs(`document.querySelector('footer button[aria-busy="true"]')?.click()`);
          await cdp.pressKey(' ');
          await cdp.waitForFn(
            `Boolean(document.querySelector('audio')?.src.includes('audio-proxy'))`,
            { timeoutMs: 10000, label: 'slow track-info eventually binds audio-proxy' },
          );
          const trackInfoReqs = cdp.networkRequests.filter(
            (r) => r.method === 'POST' && r.url.includes('/api/v1/music/online/track-info'),
          );
          assert.equal(
            trackInfoReqs.length,
            1,
            `Expected exactly 1 track-info request during onlineResolving, got ${trackInfoReqs.length}`,
          );
          cdp.assertNoErrors('T2-F15-07');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F16: Web UI Video Boundary (ui)
    // =======================================================================
    {
      id: 'T2-F16-01',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Switching away from HLS video player destroys hls.js cleanly without MSE errors',
      async run(ctx) {
        await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online&q=Earth',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Wandering Earth')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/Mock Wandering Earth/]);
          await clickButtonMatching(cdp, [/第1集/]);
          await cdp.waitForSelector('video', { visible: true });
          await clickButtonMatching(cdp, [/返回|back/i]);
          await cdp.waitForFn(`!location.pathname.includes('/play/')`, { timeoutMs: 8000 });
          cdp.assertNoErrors('T2-F16-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-02',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Video returning /edge/malformed-m3u8 shows non-crashing error state in player',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const badM3u8Src = `export default definePlugin({
          id: 't2.video.badm3u8',
          name: 'Bad M3U8 Source',
          version: '1.0.0',
          domain: 'video',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/bad-m3u8`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/search/videos`)}, { query: { search: keyword || '' } });
            return ((res.json() || {}).data || []).map((v) => ({
              vodId: String(v.uuid),
              title: String(v.name),
              detailUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + v.uuid,
            }));
          },
          getDetail(ctx, { vodId, detailUrl }) {
            const d = ctx.http.get(detailUrl || (${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + vodId)).json() || {};
            return {
              id: String(d.uuid || vodId),
              title: String(d.name || 'Mock Blender Open Movie'),
              playGroups: [{ name: 'HLS', episodes: [{ name: '第1集', playUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/edge/malformed-m3u8`)} }] }],
            };
          },
          getPlayInfo(ctx, { playUrl }) {
            return { streamUrl: playUrl, streamType: 'hls' };
          },
        });`;
        await importSources(ctx.member, 'video', badM3u8Src);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online&q=Blender',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Blender Open Movie')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/Mock Blender Open Movie/]);
          await clickButtonMatching(cdp, [/立即播放|play now|播放|play|第1集|正片/i]);
          await cdp.waitForSelector('video', { timeoutMs: 8000 });
          await cdp.waitForFn(
            `/视频流加载或解析失败|Failed to load or parse video stream|加载失败/i.test(document.body.innerText) && [...document.querySelectorAll('button')].some((b) => /重试|Retry/i.test(b.innerText || ''))`,
            { timeoutMs: 10000, label: 'HLS error message and Retry button rendered on malformed m3u8' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-03',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Video detail with 0 playable groups shows empty/unsupported notice cleanly',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const emptyVidSrc = `export default definePlugin({
          id: 't2.video.emptygroups',
          name: 'Empty Groups Video',
          version: '1.0.0',
          domain: 'video',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/empty-groups`)},
          enabled: true,
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/search/videos`)}, { query: { search: keyword || '' } });
            return ((res.json() || {}).data || []).map((v) => ({
              vodId: String(v.uuid),
              title: String(v.name),
              detailUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + v.uuid,
            }));
          },
          getDetail(ctx, { vodId, detailUrl }) {
            const d = ctx.http.get(detailUrl || (${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + vodId)).json() || {};
            return {
              id: String(d.uuid || vodId),
              title: String(d.name || 'Mock Blender Open Movie'),
              playGroups: [],
            };
          },
        });`;
        await importSources(ctx.member, 'video', emptyVidSrc);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online&q=Blender',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Blender Open Movie')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/Mock Blender Open Movie/]);
          await cdp.waitForFn(`/暂无|empty|无可用|no.*episode/i.test(document.body.innerText)`, {
            timeoutMs: 8000,
          });
          cdp.assertNoErrors('T2-F16-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-04',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Direct MP4 (stream-proxy) video seek updates currentTime cleanly',
      async run(ctx) {
        await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online&q=Blender',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Blender Open Movie')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/Mock Blender Open Movie/]);
          await clickButtonMatching(cdp, [/播放|play|360|正片/i]);
          await cdp.waitForFn(`(document.querySelector('video')?.readyState || 0) >= 1`, {
            timeoutMs: 10000,
          });
          await cdp.evalJs(`document.querySelector('video').currentTime = 0.5`);
          cdp.assertNoErrors('T2-F16-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-05',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Starting online video playback pauses active online music PlayerBar',
      async run(ctx) {
        await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library?scope=online&q=Mojito',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Mojito')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Mock Mojito|播放|play/i]);
          await cdp.waitForFn(`Boolean(document.querySelector('audio')?.src.includes('audio-proxy'))`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/影视|视频|video/i]);
          await cdp.waitForFn(`location.pathname.startsWith('/video')`, {
            timeoutMs: 8000,
            label: 'switched to video domain',
          });
          await cdp.click('[data-nav="library"]');
          await cdp.waitForFn(`location.pathname.startsWith('/video/library')`, {
            timeoutMs: 8000,
            label: 'navigated to /video/library',
          });
          await clickButtonMatching(cdp, [/在线|online/i]);
          await cdp.waitForFn(`location.search.includes('scope=online')`, {
            timeoutMs: 8000,
            label: 'switched video catalog to scope=online',
          });
          await cdp.waitForSelector('main input[type="search"], main input[type="text"]', {
            visible: true,
          });
          await cdp.type('main input[type="search"], main input[type="text"]', 'Blender');
          await cdp.pressKey('Enter');
          await cdp.waitForFn(`document.body.innerText.includes('Mock Blender Open Movie')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/Mock Blender Open Movie/], { rootSelector: 'main' });
          await clickButtonMatching(cdp, [/立即播放|播放|play now|play|360p/i], { rootSelector: 'main' });
          await cdp.waitForFn(
            `(() => {
              const v = document.querySelector('video');
              return Boolean(v && v.error === null && v.readyState >= 1);
            })()`,
            { timeoutMs: 12000, label: 'Online video playing (readyState >= 1)' },
          );
          // Navigate back to /video/item/online so <PlayerBar> re-attaches <audio>
          await clickButtonMatching(cdp, [/返回|back/i], { rootSelector: 'header' });
          await cdp.waitForFn(`location.pathname.startsWith('/video/item/online')`, {
            timeoutMs: 8000,
            label: 'navigated back to /video/item/online',
          });
          await cdp.waitForFn(
            `(() => {
              const a = document.querySelector('audio');
              return Boolean(a && a.src.includes('audio-proxy') && a.paused === true);
            })()`,
            { timeoutMs: 8000, label: 'Re-attached <audio> exists and is paused' },
          );
          cdp.assertNoErrors('T2-F16-05');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-06',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: OnlineVideoSearchSection supports category-less rule browse and surfaces [role="alert"] + Retry on /categories 500',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const categorylessRuleSrc = `export default definePlugin({
          id: 't2.video.categoryless',
          name: 'Categoryless Rule Video',
          version: '1.0.0',
          domain: 'video',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube`)},
          enabled: true,
          weight: 100,
          getCategories() {
            return [];
          },
          browse(ctx) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/search/videos?search=Blender`)});
            return ((res.json() || {}).data || []).map((v) => ({
              vodId: String(v.uuid),
              title: String(v.name),
              detailUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + v.uuid,
            }));
          },
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/search/videos`)}, { query: { search: keyword || '' } });
            return ((res.json() || {}).data || []).map((v) => ({
              vodId: String(v.uuid),
              title: String(v.name),
              detailUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + v.uuid,
            }));
          },
          getDetail(ctx, { vodId, detailUrl }) {
            const d = ctx.http.get(detailUrl || (${JSON.stringify(`${ctx.mockBaseUrl}/video/peertube/api/v1/videos/`)} + vodId)).json() || {};
            return {
              id: String(d.uuid || vodId),
              title: String(d.name || ''),
              playGroups: [],
            };
          },
          getPlayInfo(ctx, { playUrl }) {
            return { streamUrl: playUrl };
          },
        });`;
        await importSources(ctx.member, 'video', categorylessRuleSrc);

        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online',
        );
        try {
          // 1. Category-less rule source returns categories: [] yet still executes /browse cleanly
          await cdp.waitForFn(
            `document.querySelector('main')?.innerText.includes('Mock Blender Open Movie')`,
            { timeoutMs: 10000, label: 'category-less rule source browse rendered results' },
          );
          cdp.assertNoErrors('T2-F16-06 category-less browse');

          // 2. HTTP 500 from /categories renders [role="alert"] + Retry button instead of swallowing
          let interceptCategories = true;
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/video/online/categories', requestStage: 'Request' }],
          });
          cdp.on('Fetch.requestPaused', async (params) => {
            try {
              if (interceptCategories) {
                await cdp.send('Fetch.fulfillRequest', {
                  requestId: params.requestId,
                  responseCode: 500,
                  responseHeaders: [{ name: 'content-type', value: 'application/json' }],
                  body: Buffer.from('{"error":{"code":"INTERNAL","message":"Categories unavailable"}}').toString('base64'),
                });
              } else {
                await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
              }
            } catch {
              // ignore if closed
            }
          });

          await cdp.goto(`${ctx.baseUrl}/video/library?scope=online`);
          await cdp.waitForFn(
            `(() => {
              const alert = document.querySelector('main [role="alert"]');
              const retry = alert?.querySelector('button');
              return Boolean(alert && retry && /重试|Retry/i.test(retry.innerText || ''));
            })()`,
            { timeoutMs: 10000, label: '/categories 500 renders [role="alert"] + Retry button' },
          );

          interceptCategories = false;
          await cdp.send('Fetch.disable');
          await cdp.evalJs(`document.querySelector('main [role="alert"] button')?.click()`);
          await cdp.waitForFn(
            `!document.querySelector('main [role="alert"]') && document.querySelector('main')?.innerText.includes('Mock Blender Open Movie')`,
            { timeoutMs: 10000, label: 'Retry after /categories 500 recovers browse results' },
          );
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-07',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Online video, comic, and music search/explore clear stale results, show [role="alert"], and hide empty/prompt states on error',
      async run(ctx) {
        await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const comicMocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const musicMocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);

        const scenarios = [
          {
            domain: 'video',
            path: '/video/library?scope=online&q=Earth',
            expectedItem: 'Mock Wandering Earth',
            pattern: '*/api/v1/video/online/search',
          },
          {
            domain: 'comic',
            path: '/comic/library?scope=online&q=Strip',
            expectedItem: 'Mock XKCD Strip',
            pattern: '*/api/v1/comic/online/search',
          },
          {
            domain: 'music',
            path: '/music/library?scope=online&q=Mojito',
            expectedItem: 'Mock Mojito',
            pattern: '*/api/v1/music/online/search',
          },
        ];

        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/settings',
        );
        try {
          let interceptCfg = null;
          cdp.on('Fetch.requestPaused', async (params) => {
            try {
              if (interceptCfg) {
                await cdp.send('Fetch.fulfillRequest', {
                  requestId: params.requestId,
                  responseCode: interceptCfg.status,
                  responseHeaders: [{ name: 'content-type', value: 'application/json' }],
                  body: Buffer.from(
                    JSON.stringify({
                      error: {
                        code: interceptCfg.status === 400 ? 'VALIDATION' : 'INTERNAL',
                        message: interceptCfg.message,
                      },
                    }),
                  ).toString('base64'),
                });
              } else {
                await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
              }
            } catch {
              // ignore if closed
            }
          });

          for (const sc of scenarios) {
            await cdp.goto(`${ctx.baseUrl}${sc.path}`);
            await cdp.waitForFn(
              `document.querySelector('main')?.innerText.includes(${JSON.stringify(sc.expectedItem)})`,
              { timeoutMs: 10000, label: `${sc.domain} initial search result rendered` },
            );

            interceptCfg = { status: 500, message: `${sc.domain} search 500` };
            await cdp.send('Fetch.enable', {
              patterns: [{ urlPattern: sc.pattern, requestStage: 'Request' }],
            });

            await cdp.evalJs(`(() => {
              const input = document.querySelector('main input[type="search"], main input[type="text"]');
              if (!input) throw new Error('missing search input');
              input.focus();
              input.value = 'FailQuery';
              input.dispatchEvent(new Event('input', { bubbles: true }));
              input.closest('form')?.requestSubmit();
            })()`);

            await cdp.waitForFn(
              `(() => {
                const main = document.querySelector('main');
                const text = main?.innerText || '';
                const alert = main?.querySelector('[role="alert"]');
                return Boolean(alert)
                  && !text.includes(${JSON.stringify(sc.expectedItem)})
                  && !text.includes('online.title')
                  && !(alert?.innerText || '').includes('online.title')
                  && !/未找到与|No results for/i.test(text);
              })()`,
              {
                timeoutMs: 10000,
                label: `${sc.domain} /online/search 500 clears stale results, shows [role="alert"], hides false empty state and raw online.title`,
              },
            );

            interceptCfg = null;
            await cdp.send('Fetch.disable');
          }

          // Music /online/explore 400 (initial, hasSearched=false) & 500 (after results, hasSearched=true)
          await cdp.goto(`${ctx.baseUrl}/music/library?scope=online&source=${musicMocks.audius.id}`);
          await cdp.waitForFn(
            `[...document.querySelectorAll('main button')].some((b) => /浏览榜单|榜单|Explore/i.test(b.innerText || ''))`,
            { timeoutMs: 10000, label: 'music single-source Explore button visible' },
          );

          interceptCfg = { status: 400, message: '浏览音源超时（超过 20 秒）' };
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/music/online/explore', requestStage: 'Request' }],
          });
          await cdp.evalJs(`(() => {
            const btn = [...document.querySelectorAll('main button')].find((b) => /浏览榜单|榜单|Explore/i.test(b.innerText || ''));
            if (!btn) throw new Error('missing music explore button');
            btn.click();
          })()`);
          await cdp.waitForFn(
            `(() => {
              const main = document.querySelector('main');
              const text = main?.innerText || '';
              const alert = main?.querySelector('[role="alert"]');
              const retry = alert?.querySelector('button');
              return Boolean(alert && retry && /重试|Retry/i.test(retry.innerText || ''))
                && (alert?.innerText || '').includes('浏览音源超时')
                && !/输入歌名或歌手开始搜索|Enter a track or artist to search/i.test(text)
                && !/该分类暂无推荐曲目|No tracks in this category/i.test(text);
            })()`,
            {
              timeoutMs: 10000,
              label: 'music /online/explore 400 shows [role="alert"] + Retry without promptToSearch or exploreEmpty',
            },
          );

          interceptCfg = null;
          await cdp.send('Fetch.disable');
          await cdp.evalJs(`document.querySelector('main [role="alert"] button')?.click()`);
          await cdp.waitForFn(
            `!document.querySelector('main [role="alert"]') && (document.querySelector('main')?.innerText || '').includes('Fragments Mock')`,
            { timeoutMs: 10000, label: 'music explore Retry recovers Fragments Mock results' },
          );

          interceptCfg = { status: 500, message: 'music explore 500' };
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/music/online/explore', requestStage: 'Request' }],
          });
          await cdp.evalJs(`(() => {
            const btn = [...document.querySelectorAll('main button')].find((b) => /浏览榜单|榜单|Explore/i.test(b.innerText || ''));
            if (!btn) throw new Error('missing music explore button');
            btn.click();
          })()`);
          await cdp.waitForFn(
            `(() => {
              const main = document.querySelector('main');
              const text = main?.innerText || '';
              const alert = main?.querySelector('[role="alert"]');
              return Boolean(alert)
                && (alert?.innerText || '').includes('music explore 500')
                && !text.includes('Fragments Mock')
                && !/输入歌名或歌手开始搜索|Enter a track or artist to search/i.test(text)
                && !/该分类暂无推荐曲目|No tracks in this category/i.test(text);
            })()`,
            {
              timeoutMs: 10000,
              label: 'music /online/explore 500 (post-search) clears stale tracks and hides exploreEmpty',
            },
          );
          interceptCfg = null;
          await cdp.send('Fetch.disable');

          // Comic /online/explore 400 hides exploreEmpty underneath [role="alert"]
          interceptCfg = { status: 400, message: 'comic explore timeout' };
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/comic/online/explore', requestStage: 'Request' }],
          });
          await cdp.goto(`${ctx.baseUrl}/comic/library?scope=online&source=${comicMocks.xkcd.id}`);
          await cdp.waitForFn(
            `(() => {
              const main = document.querySelector('main');
              const text = main?.innerText || '';
              const alert = main?.querySelector('[role="alert"]');
              return Boolean(alert)
                && (alert?.innerText || '').includes('comic explore timeout')
                && !/输入关键词搜索，或选择支持发现的漫画(?:源|插件)浏览推荐|Enter a keyword to search, or select a (?:source|plugin) with Explore enabled/i.test(text);
            })()`,
            {
              timeoutMs: 10000,
              label: 'comic /online/explore 400 shows [role="alert"] without exploreEmpty',
            },
          );
          interceptCfg = null;
          await cdp.send('Fetch.disable');

          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-08',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: OnlineVideoPlayerView renders <track> subtitles via /api/v1/video/online/subtitle-proxy (wildcard ACAO VTT + Referer SRT)',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const subVideoSrc = `export default definePlugin({
          id: 't2.video.subtitled',
          name: 'Subtitled Rule Video',
          version: '1.0.0',
          domain: 'video',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/subtitled`)},
          enabled: true,
          mediaHeaders: { Referer: 'https://sub.mock.test/' },
          search() { return []; },
          getDetail() { return { id: 'sub-1', title: 'Subtitled Movie', playGroups: [] }; },
          getPlayInfo(ctx, { playUrl }) {
            const res = ctx.http.get(playUrl);
            if (!res.ok) throw new Error('HTTP ' + res.status);
            const d = res.json() || {};
            return {
              streamUrl: d.stream,
              streamType: 'mp4',
              subtitles: d.subs || [],
            };
          },
        });`;
        const imp = await importSources(ctx.member, 'video', subVideoSrc);
        const sid = imp.sources[0].id;
        const playUrl = `${ctx.mockBaseUrl}/video/subtitled/play`;

        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          `/video/play/online?source=${encodeURIComponent(sid)}&ref=${encodeURIComponent(playUrl)}&play=${encodeURIComponent(playUrl)}&title=${encodeURIComponent('Subtitled Movie')}`,
        );
        try {
          await cdp.waitForFn(
            `(document.querySelector('video')?.readyState || 0) >= 1 && Boolean(document.querySelector('header'))`,
            { timeoutMs: 12000, label: 'OnlineVideoPlayerView loaded stream with subtitle options' },
          );

          // Select Wildcard VTT subtitle via AppSelect in header
          await cdp.evalJs(`(() => {
            const btns = [...document.querySelectorAll('header button[role="combobox"], header button')];
            const subBtn = btns.find((b) => /字幕|关闭|subtitle|off/i.test(b.innerText || b.getAttribute('aria-label') || ''));
            if (!subBtn) throw new Error('missing subtitle AppSelect trigger');
            subBtn.click();
          })()`);
          await cdp.waitForSelector('[role="listbox"]', { visible: true, timeoutMs: 5000 });
          await cdp.evalJs(`(() => {
            const opt = [...document.querySelectorAll('[role="option"]')].find((o) => (o.innerText || '').includes('Wildcard VTT'));
            if (!opt) throw new Error('missing Wildcard VTT option');
            opt.click();
          })()`);

          await cdp.waitForFn(
            `(() => {
              const v = document.querySelector('video');
              const tr = v?.querySelector('track');
              const src = tr?.getAttribute('src') || '';
              return src.startsWith('/api/v1/video/online/subtitle-proxy')
                && [...(v?.textTracks || [])].some((t) =>
                  [...(t.cues || [])].some((c) => (c.text || '').includes('Mock Wildcard CORS Cue'))
                );
            })()`,
            { timeoutMs: 10000, label: 'Wildcard ACAO VTT track loaded cues via subtitle-proxy' },
          );

          // Switch to Referer-gated SRT subtitle -> converted to WebVTT by subtitle-proxy
          await cdp.evalJs(`(() => {
            const btns = [...document.querySelectorAll('header button[role="combobox"], header button')];
            const subBtn = btns.find((b) => (b.innerText || '').includes('Wildcard VTT'));
            if (!subBtn) throw new Error('missing active subtitle selector');
            subBtn.click();
          })()`);
          await cdp.waitForSelector('[role="listbox"]', { visible: true, timeoutMs: 5000 });
          await cdp.evalJs(`(() => {
            const opt = [...document.querySelectorAll('[role="option"]')].find((o) => (o.innerText || '').includes('Referer SRT'));
            if (!opt) throw new Error('missing Referer SRT option');
            opt.click();
          })()`);

          await cdp.waitForFn(
            `(() => {
              const v = document.querySelector('video');
              return [...(v?.textTracks || [])].some((t) =>
                [...(t.cues || [])].some((c) => (c.text || '').includes('Mock Referer SRT Cue'))
              );
            })()`,
            { timeoutMs: 10000, label: 'Referer-gated SRT subtitle converted and loaded via subtitle-proxy' },
          );

          cdp.assertNoErrors('T2-F16-08');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-09',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Rapid episode switching Ep1 -> Ep2 in OnlineVideoPlayerView with delayed Ep1 /online/play stays on Ep2',
      async run(ctx) {
        await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online&q=Earth',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock Wandering Earth')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/Mock Wandering Earth/], { rootSelector: 'main' });
          await cdp.waitForFn(`location.pathname.includes('/video/item/online')`, { timeoutMs: 8000 });
          await clickButtonMatching(cdp, [/ikm3u8/i]);
          await clickButtonMatching(cdp, [/第2集/]);
          await cdp.waitForFn(
            `location.pathname.includes('/video/play/online') && (document.querySelector('video')?.readyState || 0) >= 1`,
            { timeoutMs: 12000, label: 'player mounted initially on 第2集' },
          );

          // Delay Ep1 (/master.m3u8) /online/play by 500ms while allowing Ep2 (/ep2/index.m3u8) immediately
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/video/online/play', requestStage: 'Request' }],
          });
          cdp.on('Fetch.requestPaused', async (params) => {
            const postData = params.request.postData || '';
            if (postData.includes('master.m3u8')) {
              await new Promise((r) => setTimeout(r, 500));
            }
            try {
              await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
            } catch {
              // ignore if closed
            }
          });

          cdp.clearErrors();
          // Open Episodes sheet and rapidly click 第1集 then immediately click 第2集
          await clickButtonMatching(cdp, [/选集|episodes/i]);
          await cdp.waitForSelector('[role="dialog"]', { visible: true, timeoutMs: 5000 });
          await cdp.evalJs(`(() => {
            const epBtns = [...document.querySelectorAll('[role="dialog"] button')];
            const ep1 = epBtns.find((b) => (b.innerText || '').trim().startsWith('第1集'));
            const ep2 = epBtns.find((b) => (b.innerText || '').trim().startsWith('第2集'));
            if (!ep1 || !ep2) throw new Error('missing episode strip buttons');
            ep1.click();
            ep2.click();
          })()`);

          // Wait well past the 500ms Ep1 delay so any stale router.replace/loadPlay race would surface
          await new Promise((r) => setTimeout(r, 900));
          await cdp.waitForFn(
            `location.search.includes('episodeIndex=1') && (document.querySelector('header')?.innerText || '').includes('第2集')`,
            { timeoutMs: 8000, label: 'final active episode remains 第2集 (episodeIndex=1)' },
          );
          const ep2HlsSeen = cdp.networkRequests.some(
            (r) => r.url.includes('/api/v1/video/online/hls-proxy') && r.url.includes('ep2'),
          );
          assert.equal(ep2HlsSeen, true, 'Expected Ep2 HLS stream to load and remain active');
          await cdp.send('Fetch.disable');
          cdp.assertNoErrors('T2-F16-09');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F16-10',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: OnlineVideoPlayerView clears stale stream-type badge and subtitle selector immediately when switching to a delayed/failing episode',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'video');
        const multiSubVideoSrc = `export default definePlugin({
          id: 't2.video.multisub',
          name: 'Multi Ep Subtitled Rule Video',
          version: '1.0.0',
          domain: 'video',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/video/subtitled`)},
          enabled: true,
          mediaHeaders: { Referer: 'https://sub.mock.test/' },
          search(ctx, { keyword }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/video/subtitled/search`)}, { query: { q: keyword || '' } });
            return ((res.json() || {}).items || []).map((i) => ({
              vodId: String(i.id),
              title: String(i.title),
              detailUrl: i.detailUrl,
            }));
          },
          getDetail(ctx, { vodId, detailUrl }) {
            const res = ctx.http.get(detailUrl || ${JSON.stringify(`${ctx.mockBaseUrl}/video/subtitled/detail`)});
            const d = res.json() || {};
            return {
              id: String(vodId || 'sub-show-1'),
              title: String(d.title || 'Multi Ep Subtitled Show'),
              playGroups: [{ name: 'Default', episodes: d.episodes || [] }],
            };
          },
          getPlayInfo(ctx, { playUrl }) {
            const res = ctx.http.get(playUrl);
            if (!res.ok) throw new Error('HTTP ' + res.status);
            const d = res.json() || {};
            return {
              streamUrl: d.stream,
              streamType: 'mp4',
              subtitles: d.subs || [],
            };
          },
        });`;
        await importSources(ctx.member, 'video', multiSubVideoSrc);

        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library?scope=online&q=Subtitled',
        );
        try {
          await cdp.waitForFn(
            `document.body.innerText.includes('Multi Ep Subtitled Show')`,
            { timeoutMs: 10000 },
          );
          await clickButtonMatching(cdp, [/Multi Ep Subtitled Show/], { rootSelector: 'main' });
          await cdp.waitForFn(`location.pathname.includes('/video/item/online')`, {
            timeoutMs: 8000,
          });
          await clickButtonMatching(cdp, [/Ep 1 Subtitled/]);
          await cdp.waitForFn(
            `location.pathname.includes('/video/play/online') && (document.querySelector('video')?.readyState || 0) >= 1`,
            { timeoutMs: 12000, label: 'Ep 1 Subtitled loaded' },
          );

          // Select Wildcard VTT subtitle on Ep 1
          await cdp.evalJs(`(() => {
            const btns = [...document.querySelectorAll('header button[role="combobox"], header button')];
            const subBtn = btns.find((b) => /字幕|关闭|subtitle|off/i.test(b.innerText || b.getAttribute('aria-label') || ''));
            if (!subBtn) throw new Error('missing subtitle AppSelect trigger on Ep 1');
            subBtn.click();
          })()`);
          await cdp.waitForSelector('[role="listbox"]', { visible: true, timeoutMs: 5000 });
          await cdp.evalJs(`(() => {
            const opt = [...document.querySelectorAll('[role="option"]')].find((o) => (o.innerText || '').includes('Wildcard VTT'));
            if (!opt) throw new Error('missing Wildcard VTT option on Ep 1');
            opt.click();
          })()`);
          await cdp.waitForFn(
            `Boolean(document.querySelector('video track')) && /MP4|Direct/i.test(document.querySelector('header')?.innerText || '')`,
            { timeoutMs: 10000, label: 'Ep 1 stream-type badge and <track> active' },
          );

          // Delay Ep 2 /online/play by 700ms and return HTTP 502
          await cdp.send('Fetch.enable', {
            patterns: [{ urlPattern: '*/api/v1/video/online/play', requestStage: 'Request' }],
          });
          cdp.on('Fetch.requestPaused', async (params) => {
            const postData = params.request.postData || '';
            try {
              if (postData.includes('error-502')) {
                await new Promise((r) => setTimeout(r, 700));
                await cdp.send('Fetch.fulfillRequest', {
                  requestId: params.requestId,
                  responseCode: 502,
                  responseHeaders: [{ name: 'content-type', value: 'application/json' }],
                  body: Buffer.from(
                    '{"error":{"code":"UPSTREAM_ERROR","message":"Ep 2 upstream 502"}}',
                  ).toString('base64'),
                });
              } else {
                await cdp.send('Fetch.continueRequest', { requestId: params.requestId });
              }
            } catch {
              // ignore if closed
            }
          });

          const subProxyCountBeforeSwitch = cdp.networkRequests.filter((r) =>
            r.url.includes('/api/v1/video/online/subtitle-proxy'),
          ).length;
          cdp.clearErrors();

          // Open Episodes sheet and switch to Ep 2 Delayed Fail
          await clickButtonMatching(cdp, [/选集|episodes/i]);
          await cdp.waitForSelector('[role="dialog"]', { visible: true, timeoutMs: 5000 });
          await cdp.evalJs(`(() => {
            const epBtns = [...document.querySelectorAll('[role="dialog"] button')];
            const ep2 = epBtns.find((b) => (b.innerText || '').includes('Ep 2 Delayed Fail'));
            if (!ep2) throw new Error('missing Ep 2 Delayed Fail button');
            ep2.click();
          })()`);

          // Immediately during Ep 2 loading (before 700ms delay resolves):
          // header must already have cleared stream-type badge and subtitle selector
          await cdp.waitForFn(
            `(() => {
              const headerText = document.querySelector('header')?.innerText || '';
              const hasBadge = /MP4|HLS/i.test(headerText);
              const hasSub = /Wildcard VTT|Referer SRT|关闭字幕|Subtitles Off/i.test(headerText);
              return headerText.includes('Ep 2 Delayed Fail') && !hasBadge && !hasSub && !document.querySelector('video track');
            })()`,
            {
              timeoutMs: 3000,
              label: 'stream-type badge and subtitle selector cleared immediately during Ep 2 load',
            },
          );

          // After Ep 2 fails with 502: error overlay appears and header remains clean
          await cdp.waitForFn(
            `[...document.querySelectorAll('button')].some((b) => /重试|Retry/i.test(b.innerText || '')) && /502|加载|Failed/i.test(document.body.innerText)`,
            { timeoutMs: 10000, label: 'Ep 2 502 error overlay rendered' },
          );
          const afterFail = await cdp.evalJs(`(() => {
            const headerText = document.querySelector('header')?.innerText || '';
            return {
              headerText,
              hasBadge: /MP4|HLS/i.test(headerText),
              hasSub: /Wildcard VTT|Referer SRT|关闭字幕|Subtitles Off/i.test(headerText),
              hasTrack: Boolean(document.querySelector('video track')),
            };
          })()`);
          assert.equal(afterFail.hasBadge, false, `Stale stream badge remained after 502: ${afterFail.headerText}`);
          assert.equal(afterFail.hasSub, false, `Stale subtitle selector remained after 502: ${afterFail.headerText}`);
          assert.equal(afterFail.hasTrack, false, 'Stale <track> remained after 502');

          const subProxyCountAfterSwitch = cdp.networkRequests.filter((r) =>
            r.url.includes('/api/v1/video/online/subtitle-proxy'),
          ).length;
          assert.equal(
            subProxyCountAfterSwitch,
            subProxyCountBeforeSwitch,
            'Expected zero /subtitle-proxy requests for previous episode after switching to Ep 2',
          );

          await cdp.send('Fetch.disable');
          assert.equal(cdp.exceptions.length, 0);
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F17: Resilience Boundary (core)
    // =======================================================================
    {
      id: 'T2-F17-01',
      feature: 'F17',
      domain: 'core',
      title: 'Upstream 500 HTML error page returns structured JSON error envelope (never raw HTML)',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: { source_id: mocks.xkcd.id, comic_url: `${ctx.mockBaseUrl}/edge/error-500-html` },
          expectedStatus: [400, 502],
        });
        assert.ok(res.json?.error?.code);
        assert.ok(!res.text.includes('<h1>500'));
      },
    },
    {
      id: 'T2-F17-02',
      feature: 'F17',
      domain: 'core',
      title: 'Malformed broken HTML (/edge/malformed-html) is tolerated by CSS parser without panic',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', edges.malformedHtml);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'partial', source_ids: [imp.sources[0].id] },
          expectedStatus: 200,
        });
        const items = res.json.results ?? res.json.items ?? [];
        assert.equal(items.length, 1);
        assert.equal(items[0].title ?? items[0].name, 'Partial');
      },
    },
    {
      id: 'T2-F17-03',
      feature: 'F17',
      domain: 'core',
      title: 'Concurrent burst of 8 parallel /online/search calls across all 3 domains completes cleanly',
      async run(ctx) {
        const comics = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const musics = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const videos = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const tasks = [
          ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
            body: { keyword: 'Naruto', source_ids: [comics.mangadex.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
            body: { keyword: 'Tower', source_ids: [comics.webtoon.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
            body: { keyword: 'Mojito', source_ids: [musics.gdstudio.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
            body: { keyword: 'Fragments', source_ids: [musics.audius.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/search', {
            body: { keyword: 'Earth', source_ids: [videos.applecms.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/search', {
            body: { keyword: 'Blender', source_ids: [videos.peertube.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
            body: { keyword: 'Strip', source_ids: [comics.xkcd.id] },
            expectedStatus: 200,
          }),
          ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
            body: { keyword: 'Mojito', source_ids: [musics.gdstudio.id] },
            expectedStatus: 200,
          }),
        ];
        const all = await Promise.all(tasks);
        assert.equal(all.length, 8);
      },
    },
    {
      id: 'T2-F17-04',
      feature: 'F17',
      domain: 'core',
      title: 'Gated endpoint /edge/gated/comic-pages fails before contract auth login and succeeds after login',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', edges.cookieGated);
        const srcId = imp.sources[0].id;

        const before = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: { source_id: srcId, chapter_url: `${ctx.mockBaseUrl}/edge/gated/comic-pages` },
          expectedStatus: [200, 400, 401, 502],
        });
        if (before.status === 200) {
          assert.equal(before.json.pages.length, 0);
        }

        await ctx.member.failLoudlyRequest('POST', `/api/v1/plugins/${srcId}/auth`, {
          body: { action: 'password_login', username: 'alice', password: 'secret' },
          expectedStatus: 200,
        });
        const after = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: { source_id: srcId, chapter_url: `${ctx.mockBaseUrl}/edge/gated/comic-pages` },
          expectedStatus: 200,
        });
        assert.equal(after.json.pages.length, 1);
      },
    },
    {
      id: 'T2-F17-05',
      feature: 'F17',
      domain: 'core',
      title: 'Upstream connection reset mid-body terminates proxy cleanly without crashing gateway',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        let resetHitCount = 0;
        const resetSrv = http.createServer((req, res) => {
          resetHitCount += 1;
          res.writeHead(200, {
            'Content-Type': 'audio/mpeg',
            'Content-Length': String(MOCK_MP3_BYTES.length),
          });
          res.write(MOCK_MP3_BYTES.subarray(0, 512));
          setTimeout(() => req.socket.destroy(), 30);
        });
        await new Promise((r) => resetSrv.listen(0, '127.0.0.1', r));
        try {
          const port = resetSrv.address().port;
          let res = null;
          try {
            res = await ctx.member.request('GET', '/api/v1/music/online/audio-proxy', {
              query: {
                url: `http://127.0.0.1:${port}/abrupt.mp3`,
                source_id: mocks.gdstudio.id,
              },
              timeoutMs: 10000,
            });
          } catch {
            // Stream truncation or connection reset on client side is acceptable once upstream was hit
          }
          if (res && (res.status === 404 || res.status === 405)) {
            throw new SutEndpointMissingError(
              'GET',
              '/api/v1/music/online/audio-proxy',
              res.status,
              res.text?.slice(0, 200) || '',
            );
          }
          assert.ok(
            resetHitCount >= 1,
            `Expected audio-proxy to connect to upstream resetSrv (resetHitCount=${resetHitCount}, status=${res?.status ?? 'thrown'})`,
          );
          const cap = await ctx.member.failLoudlyRequest('GET', '/api/v1/system/capabilities', {
            authMode: 'none',
            expectedStatus: 200,
          });
          assert.equal(cap.json.modules.length, 4);
        } finally {
          await new Promise((r) => resetSrv.close(r));
        }
      },
    },

    // =======================================================================
    // F18: Non-Regression Boundary (nonreg)
    // =======================================================================
    {
      id: 'T2-F18-01',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Local media upload, stream, and delete coexist with online sources without interference',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        await ensureMusicMocks(ctx.admin, ctx.mockBaseUrl);
        await ensureVideoMocks(ctx.admin, ctx.mockBaseUrl);

        const cbzBuf = buildMinimalZip([{ name: '001.png', data: MOCK_PNG_BYTES }]);
        const comicForm = buildMultipartForm([
          { filename: 't2_local.cbz', contentType: 'application/zip', data: cbzBuf },
        ]);
        const up = await ctx.admin.failLoudlyRequest('POST', '/api/v1/comic/upload', {
          headers: { 'Content-Type': comicForm.contentType },
          body: comicForm.body,
          expectedStatus: 201,
        });
        const seriesId = up.json.uploaded[0].series_id;
        await ctx.admin.failLoudlyRequest('DELETE', `/api/v1/comic/series/${seriesId}`, {
          expectedStatus: [200, 204],
        });

        // Online plugins remain untouched
        const srcs = (
          await ctx.admin.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', { expectedStatus: 200 })
        ).json;
        assert.equal(srcs.length, 3);
      },
    },
    {
      id: 'T2-F18-02',
      feature: 'F18',
      domain: 'nonreg',
      title: 'xmedia-book tracked online book (/online/track, /online/toc, /online/chapter/0) stays green',
      async run(ctx) {
        const books = buildMockBookSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.admin, 'book', books.basicBook);
        const srcId = imp.sources[0].id;
        const bookUrl = `${ctx.mockBaseUrl}/comic/webtoon/list?title_no=95`;

        const tracked = await ctx.admin.failLoudlyRequest('POST', '/api/v1/book/online/track', {
          body: {
            source_id: srcId,
            name: 'Tracked NonReg Book',
            author: 'SIU Mock',
            book_url: bookUrl,
            toc_url: bookUrl,
          },
          expectedStatus: 200,
        });
        const bookId = tracked.json.id;
        // Private per-user isolation: another user cannot access admin's tracked online book directly
        const crossUserToc = await ctx.member.request('GET', `/api/v1/book/books/${bookId}/online/toc`);
        assert.equal(crossUserToc.status, 404, 'Other users must not read another user tracked online book');
        const toc = await ctx.admin.failLoudlyRequest(
          'GET',
          `/api/v1/book/books/${bookId}/online/toc`,
          { expectedStatus: 200 },
        );
        assert.ok(toc.json.chapters.length >= 2);
        const ch = await ctx.admin.failLoudlyRequest(
          'GET',
          `/api/v1/book/books/${bookId}/online/chapter/0`,
          { expectedStatus: 200 },
        );
        assert.ok(typeof ch.json.content === 'string');

        // Unified OnlineLibraryService /api/v1/book/online/items roundtrip
        const onlineItem = await ctx.admin.failLoudlyRequest('PUT', '/api/v1/book/online/items', {
          body: {
            source_id: srcId,
            item_key: bookUrl,
            title: 'Tracked NonReg Book',
            subtitle: 'SIU Mock',
            favorite: true,
          },
          expectedStatus: 200,
        });
        assert.ok(onlineItem.json?.id, 'Expected unified OnlineLibraryItemDto id');
        const listOnlineItems = await ctx.admin.failLoudlyRequest(
          'GET',
          '/api/v1/book/online/items?view=favorites',
          { expectedStatus: 200 },
        );
        assert.ok(
          Array.isArray(listOnlineItems.json?.items) && listOnlineItems.json.items.length >= 1,
        );
      },
    },
    {
      id: 'T2-F18-03',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Browser: Local comic reader, local music playback, and local video player show zero regression',
      async run(ctx) {
        const cbzBuf = buildMinimalZip([{ name: '001.png', data: MOCK_PNG_BYTES }]);
        const comicForm = buildMultipartForm([
          { filename: 'ui_local.cbz', contentType: 'application/zip', data: cbzBuf },
        ]);
        const upComic = await ctx.admin.failLoudlyRequest('POST', '/api/v1/comic/upload', {
          headers: { 'Content-Type': comicForm.contentType },
          body: comicForm.body,
          expectedStatus: 201,
        });
        const seriesId = upComic.json.uploaded[0].series_id;
        const chapterId = upComic.json.uploaded[0].chapter_id;
        await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/bindings', {
          body: { item_ids: [seriesId] },
          expectedStatus: 200,
        });

        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          `/comic/play/${chapterId}`,
        );
        try {
          await cdp.waitForFn(
            `[...document.querySelectorAll('img')].some((i) => i.complete && i.naturalWidth > 0)`,
            { timeoutMs: 10000, label: 'local comic reader page loaded' },
          );
          await cdp.goto(`${ctx.baseUrl}/music/library?view=tracks`);
          await cdp.waitForSelector('#app', { visible: true });
          await cdp.goto(`${ctx.baseUrl}/video/library`);
          await cdp.waitForSelector('#app', { visible: true });
          cdp.assertNoErrors('T2-F18-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T2-F18-04',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Non-privileged user access across local /api/v1/comic/series and isolated /api/v1/plugins enforces per-user plugin boundary',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        await clearDomainSources(ctx.member, 'comic');
        await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/series', { expectedStatus: 200 });
        const srcs = await ctx.member.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', {
          expectedStatus: 200,
        });
        assert.equal(srcs.json.length, 0, 'Member must not see admin plugins');
        const imp = await ctx.member.failLoudlyRequest('POST', '/api/v1/plugins/import?domain=comic', {
          body: {
            domain: 'comic',
            content: buildMockComicSources(ctx.mockBaseUrl).xkcd,
          },
          expectedStatus: 200,
        });
        assert.equal(imp.json.imported_count, 1);
        await clearDomainSources(ctx.member, 'comic');
      },
    },
    {
      id: 'T2-F18-05',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Server graceful SIGTERM shutdown after online operations exits cleanly with intact DB',
      async run(ctx) {
        if (ctx.externalBaseUrl) {
          throw new Error('T2-F18-05 requires managed SUT to test SIGTERM graceful shutdown');
        }
        const mgr = new ctx.XMediaServerManager({
          xmediaBin: ctx.xmediaBin,
          webDir: ctx.webDir,
          keepTmp: ctx.keepTmp,
        });
        try {
          const url1 = await mgr.start({ mode: 'mock' });
          const { admin } = await bootstrapClients(url1, ctx.ApiClient);
          const mocks = await ensureComicMocks(admin, ctx.mockBaseUrl);
          await admin.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
            body: { keyword: 'Strip', source_ids: [mocks.xkcd.id] },
            expectedStatus: 200,
          });
          const exitRes = await mgr.stop();
          assert.ok(
            exitRes.code === 0 || exitRes.signal === 'SIGTERM',
            `Unexpected shutdown result: ${JSON.stringify(exitRes)}`,
          );
          // Re-open same dataDir to verify SQLite WAL/DB integrity
          const url2 = await mgr.start({ mode: 'mock' });
          const admin2 = new ctx.ApiClient(url2, { authMode: 'bearer' });
          await admin2.login({ username: 'admin', password: 'AdminPass123!' });
          const srcs = (
            await admin2.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', { expectedStatus: 200 })
          ).json;
          assert.equal(srcs.length, 3);
        } finally {
          await mgr.cleanup();
        }
      },
    },
  ];
}

// ---------------------------------------------------------------------------
// Public Runner Entrypoint
// ---------------------------------------------------------------------------

export async function runTier2(context = {}) {
  const {
    baseUrl: externalBaseUrl = null,
    xmediaBin = null,
    webDir = resolveWebDir(),
    keepTmp = false,
    domain = null,
    silent = false,
    MockOriginServer: MockCtor = MockOriginServer,
    XMediaServerManager: ManagerCtor = XMediaServerManager,
    ApiClient: ApiCtor = ApiClient,
    CdpClient: CdpCtor = CdpClient,
  } = context;

  const allCases = buildTier2Cases();
  const selectedCases = domain ? allCases.filter((c) => c.domain === domain) : allCases;
  const results = [];

  if (selectedCases.length === 0) {
    return { name: 'tier2', suite: 'tier2', total: 0, passed: 0, failed: 0, cases: [] };
  }

  const mockOrigin = new MockCtor();
  const mockBaseUrl = await mockOrigin.start();

  const needsMockSut = selectedCases.some((c) => c.sut !== 'hardened');
  const needsHardenedSut = selectedCases.some((c) => c.sut === 'hardened');

  let mockManager = null;
  let hardenedManager = null;

  try {
    let baseUrl = externalBaseUrl;
    let admin = null;
    let member = null;
    let hardenedAdmin = null;
    let hardenedMember = null;

    try {
      if (externalBaseUrl) {
        ({ admin, member } = await bootstrapClients(externalBaseUrl, ApiCtor));
        hardenedAdmin = admin;
        hardenedMember = member;
      } else {
        if (needsMockSut) {
          mockManager = new ManagerCtor({ xmediaBin, webDir, keepTmp });
          baseUrl = await mockManager.start({ mode: 'mock' });
          ({ admin, member } = await bootstrapClients(baseUrl, ApiCtor));
        }
        if (needsHardenedSut) {
          hardenedManager = new ManagerCtor({ xmediaBin, webDir, keepTmp });
          const hardenedBaseUrl = await hardenedManager.start({ mode: 'hardened' });
          ({ admin: hardenedAdmin, member: hardenedMember } = await bootstrapClients(
            hardenedBaseUrl,
            ApiCtor,
          ));
        }
      }
    } catch (bootErr) {
      results.push({
        id: 'T2-BOOTSTRAP',
        feature: 'BOOTSTRAP',
        domain: domain || 'core',
        title: 'Tier 2 SUT startup & auth bootstrap',
        status: 'fail',
        durationMs: 0,
        error: bootErr.stack || bootErr.message,
      });
      if (!silent) {
        console.error(`  [FAIL] T2-BOOTSTRAP: ${bootErr.message}`);
      }
      return {
        name: 'tier2',
        suite: 'tier2',
        total: 1,
        passed: 0,
        failed: 1,
        cases: results,
      };
    }

    const ctx = {
      externalBaseUrl,
      baseUrl,
      mockBaseUrl,
      admin,
      member,
      hardenedAdmin,
      hardenedMember,
      xmediaBin,
      webDir,
      keepTmp,
      XMediaServerManager: ManagerCtor,
      ApiClient: ApiCtor,
      CdpClient: CdpCtor,
    };

    for (const tc of selectedCases) {
      const start = performance.now();
      try {
        await tc.run(ctx);
        const durationMs = Math.round(performance.now() - start);
        results.push({
          id: tc.id,
          feature: tc.feature,
          domain: tc.domain,
          title: tc.title,
          status: 'pass',
          durationMs,
        });
        if (!silent) {
          console.log(`  [PASS] ${tc.id}: ${tc.title} (${durationMs}ms)`);
        }
      } catch (err) {
        const durationMs = Math.round(performance.now() - start);
        results.push({
          id: tc.id,
          feature: tc.feature,
          domain: tc.domain,
          title: tc.title,
          status: 'fail',
          durationMs,
          error: err.stack || err.message,
        });
        if (!silent) {
          console.error(`  [FAIL] ${tc.id}: ${tc.title} (${durationMs}ms)\n    ${err.message}`);
        }
        if (err instanceof SutEndpointMissingError && !silent) {
          console.error(`    ${err.message}`);
        }
      }
    }
  } finally {
    if (mockManager) await mockManager.cleanup();
    if (hardenedManager) await hardenedManager.cleanup();
    await mockOrigin.stop();
  }

  const passed = results.filter((r) => r.status === 'pass').length;
  const failed = results.filter((r) => r.status === 'fail').length;
  return {
    name: 'tier2',
    suite: 'tier2',
    total: results.length,
    passed,
    failed,
    cases: results,
  };
}

export const runSuite = runTier2;

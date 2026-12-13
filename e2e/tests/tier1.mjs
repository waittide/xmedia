import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { promisify } from 'node:util';
import {
  buildEdgeMockSources,
  buildMockBookSources,
  buildMockComicSources,
  buildMockMusicSources,
  buildMockVideoSources,
} from '../fixtures/mock_sources.mjs';
import { CdpClient, DEFAULT_ALLOWED_ERROR_PATTERNS } from '../lib/cdp.mjs';
import {
  ApiClient,
  REPO_ROOT,
  SutEndpointMissingError,
  XMediaServerManager,
  allocateFreePort,
  resolveWebDir,
} from '../lib/client.mjs';
import {
  StandaloneGatewayManager,
  extractSetCookiePair,
  rawHttpRequest,
} from '../lib/desktop_tool_managers.mjs';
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

const execFileAsync = promisify(execFile);

function encodeUtf16Be(str) {
  const buf = Buffer.alloc(str.length * 2);
  for (let i = 0; i < str.length; i += 1) {
    buf.writeUInt16BE(str.charCodeAt(i), i * 2);
  }
  return buf;
}

function calcSfntChecksum(buf) {
  const padded =
    buf.length % 4 === 0 ? buf : Buffer.concat([buf, Buffer.alloc(4 - (buf.length % 4), 0)]);
  let sum = 0;
  for (let i = 0; i < padded.length; i += 4) {
    sum = (sum + padded.readUInt32BE(i)) >>> 0;
  }
  return sum;
}

function buildMinimalE2eTtf(family = 'XMedia Custom Sans') {
  const head = Buffer.alloc(54, 0);
  head.writeUInt32BE(0x00010000, 0);
  head.writeUInt32BE(0x00010000, 4);
  head.writeUInt32BE(0x5f0f3cf5, 12);
  head.writeUInt16BE(0x000b, 16);
  head.writeUInt16BE(1000, 18);
  head.writeInt16BE(500, 40);
  head.writeInt16BE(700, 42);
  head.writeUInt16BE(8, 46);
  head.writeInt16BE(2, 48);

  const hhea = Buffer.alloc(36, 0);
  hhea.writeUInt32BE(0x00010000, 0);
  hhea.writeInt16BE(800, 4);
  hhea.writeInt16BE(-200, 6);
  hhea.writeUInt16BE(500, 10);
  hhea.writeInt16BE(500, 16);
  hhea.writeInt16BE(1, 18);
  hhea.writeUInt16BE(2, 34);

  const maxp = Buffer.alloc(32, 0);
  maxp.writeUInt32BE(0x00010000, 0);
  maxp.writeUInt16BE(2, 4);
  maxp.writeUInt16BE(4, 6);
  maxp.writeUInt16BE(1, 8);
  maxp.writeUInt16BE(2, 14);

  const os2 = Buffer.alloc(86, 0);
  os2.writeUInt16BE(1, 0);
  os2.writeInt16BE(500, 2);
  os2.writeUInt16BE(400, 4);
  os2.writeUInt16BE(5, 6);
  os2.writeInt16BE(650, 10);
  os2.writeInt16BE(600, 12);
  os2.writeInt16BE(75, 16);
  os2.writeInt16BE(650, 18);
  os2.writeInt16BE(600, 20);
  os2.writeInt16BE(350, 24);
  os2.writeInt16BE(50, 26);
  os2.writeInt16BE(300, 28);
  os2.writeUInt32BE(1, 42);
  os2.write('XMED', 58, 4, 'ascii');
  os2.writeUInt16BE(0x0040, 62);
  os2.writeUInt16BE(0x0041, 64);
  os2.writeUInt16BE(0x0041, 66);
  os2.writeInt16BE(800, 68);
  os2.writeInt16BE(-200, 70);
  os2.writeUInt16BE(800, 74);
  os2.writeUInt16BE(200, 76);
  os2.writeUInt32BE(1, 78);

  const hmtx = Buffer.alloc(8, 0);
  hmtx.writeUInt16BE(500, 0);
  hmtx.writeInt16BE(50, 2);
  hmtx.writeUInt16BE(500, 4);
  hmtx.writeInt16BE(50, 6);

  const singleGlyph = Buffer.alloc(34, 0);
  singleGlyph.writeInt16BE(1, 0);
  singleGlyph.writeInt16BE(50, 2);
  singleGlyph.writeInt16BE(0, 4);
  singleGlyph.writeInt16BE(450, 6);
  singleGlyph.writeInt16BE(700, 8);
  singleGlyph.writeUInt16BE(3, 10);
  singleGlyph.writeUInt16BE(0, 12);
  singleGlyph[14] = 0x01;
  singleGlyph[15] = 0x01;
  singleGlyph[16] = 0x01;
  singleGlyph[17] = 0x01;
  singleGlyph.writeInt16BE(50, 18);
  singleGlyph.writeInt16BE(0, 20);
  singleGlyph.writeInt16BE(400, 22);
  singleGlyph.writeInt16BE(0, 24);
  singleGlyph.writeInt16BE(0, 26);
  singleGlyph.writeInt16BE(700, 28);
  singleGlyph.writeInt16BE(0, 30);
  singleGlyph.writeInt16BE(-700, 32);
  const glyf = Buffer.concat([singleGlyph, singleGlyph]);

  const loca = Buffer.alloc(6, 0);
  loca.writeUInt16BE(0, 0);
  loca.writeUInt16BE(17, 2);
  loca.writeUInt16BE(34, 4);

  const cmap = Buffer.alloc(44, 0);
  cmap.writeUInt16BE(0, 0);
  cmap.writeUInt16BE(1, 2);
  cmap.writeUInt16BE(3, 4);
  cmap.writeUInt16BE(1, 6);
  cmap.writeUInt32BE(12, 8);
  cmap.writeUInt16BE(4, 12);
  cmap.writeUInt16BE(32, 14);
  cmap.writeUInt16BE(0, 16);
  cmap.writeUInt16BE(4, 18);
  cmap.writeUInt16BE(4, 20);
  cmap.writeUInt16BE(1, 22);
  cmap.writeUInt16BE(0, 24);
  cmap.writeUInt16BE(0x0041, 26);
  cmap.writeUInt16BE(0xffff, 28);
  cmap.writeUInt16BE(0, 30);
  cmap.writeUInt16BE(0x0041, 32);
  cmap.writeUInt16BE(0xffff, 34);
  cmap.writeInt16BE(-64, 36);
  cmap.writeInt16BE(1, 38);
  cmap.writeUInt16BE(0, 40);
  cmap.writeUInt16BE(0, 42);

  const psName = `${family.replace(/[^A-Za-z0-9]/g, '')}-Regular`;
  const nameEntries = [
    [1, encodeUtf16Be(family)],
    [2, encodeUtf16Be('Regular')],
    [4, encodeUtf16Be(`${family} Regular`)],
    [6, encodeUtf16Be(psName)],
  ];
  const nameHdr = Buffer.alloc(6 + nameEntries.length * 12, 0);
  nameHdr.writeUInt16BE(0, 0);
  nameHdr.writeUInt16BE(nameEntries.length, 2);
  nameHdr.writeUInt16BE(nameHdr.length, 4);
  let strOff = 0;
  const strChunks = [];
  nameEntries.forEach(([nameId, strBuf], idx) => {
    const recOff = 6 + idx * 12;
    nameHdr.writeUInt16BE(3, recOff);
    nameHdr.writeUInt16BE(1, recOff + 2);
    nameHdr.writeUInt16BE(0x0409, recOff + 4);
    nameHdr.writeUInt16BE(nameId, recOff + 6);
    nameHdr.writeUInt16BE(strBuf.length, recOff + 8);
    nameHdr.writeUInt16BE(strOff, recOff + 10);
    strChunks.push(strBuf);
    strOff += strBuf.length;
  });
  const name = Buffer.concat([nameHdr, ...strChunks]);

  const post = Buffer.alloc(32, 0);
  post.writeUInt32BE(0x00030000, 0);
  post.writeInt16BE(-100, 8);
  post.writeInt16BE(50, 10);

  const tables = [
    ['OS/2', os2],
    ['cmap', cmap],
    ['glyf', glyf],
    ['head', head],
    ['hhea', hhea],
    ['hmtx', hmtx],
    ['loca', loca],
    ['maxp', maxp],
    ['name', name],
    ['post', post],
  ];

  const numTables = tables.length;
  const sfntHdr = Buffer.alloc(12 + numTables * 16, 0);
  sfntHdr.writeUInt32BE(0x00010000, 0);
  sfntHdr.writeUInt16BE(numTables, 4);
  sfntHdr.writeUInt16BE(128, 6);
  sfntHdr.writeUInt16BE(3, 8);
  sfntHdr.writeUInt16BE(numTables * 16 - 128, 10);

  let dataOffset = sfntHdr.length;
  const bodyChunks = [];
  let headGlobalOffset = 0;
  tables.forEach(([tag, data], idx) => {
    const dirOff = 12 + idx * 16;
    sfntHdr.write(tag, dirOff, 4, 'ascii');
    sfntHdr.writeUInt32BE(calcSfntChecksum(data), dirOff + 4);
    sfntHdr.writeUInt32BE(dataOffset, dirOff + 8);
    sfntHdr.writeUInt32BE(data.length, dirOff + 12);
    if (tag === 'head') headGlobalOffset = dataOffset;
    const padLen = (4 - (data.length % 4)) % 4;
    bodyChunks.push(data);
    if (padLen > 0) bodyChunks.push(Buffer.alloc(padLen, 0));
    dataOffset += data.length + padLen;
  });

  const full = Buffer.concat([sfntHdr, ...bodyChunks]);
  const adj = (0xb1b0afba - calcSfntChecksum(full)) >>> 0;
  full.writeUInt32BE(adj, headGlobalOffset + 8);
  return full;
}

// ---------------------------------------------------------------------------
// Tier 1 Case Registry (90 cases: T1-F01-01 .. T1-F18-05)
// ---------------------------------------------------------------------------

function buildTier1Cases() {
  return [
    // =======================================================================
    // F1: WebAuth, Admin RBAC & Secret Masking (core)
    // =======================================================================
    {
      id: 'T1-F01-01',
      feature: 'F1',
      domain: 'core',
      title: 'Admin GET /api/v1/plugins?domain=comic via Cookie auth returns full metadata',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const cookieClient = ctx.admin.withAuthMode('cookie');
        const res = await cookieClient.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', {
          expectedStatus: 200,
        });
        assert.ok(Array.isArray(res.json) && res.json.length >= 1, 'Expected non-empty comic plugins array');
        const first = res.json[0];
        assert.ok(first.id && first.name && first.source_url, 'Plugin summary missing id/name/source_url');
        assert.equal(first.domain, 'comic');
        assert.equal(typeof first.enabled, 'boolean');
        assert.equal(typeof first.weight, 'number');
        assert.ok('settings_schema' in first && 'settings_values' in first && 'cookie_hosts' in first);
      },
    },
    {
      id: 'T1-F01-02',
      feature: 'F1',
      domain: 'core',
      title: 'Admin GET /api/v1/plugins?domain=music via Authorization Bearer JWT returns plugins',
      async run(ctx) {
        await ensureMusicMocks(ctx.admin, ctx.mockBaseUrl);
        const bearerClient = ctx.admin.withAuthMode('bearer');
        const res = await bearerClient.failLoudlyRequest('GET', '/api/v1/plugins?domain=music', {
          expectedStatus: 200,
        });
        assert.ok(Array.isArray(res.json) && res.json.length >= 1);
        assert.ok(res.json.some((s) => s.name === 'Mock GDStudio'));
      },
    },
    {
      id: 'T1-F01-03',
      feature: 'F1',
      domain: 'core',
      title: 'Admin GET /api/v1/plugins?domain=video via x-api-key returns plugins',
      async run(ctx) {
        await ensureVideoMocks(ctx.admin, ctx.mockBaseUrl);
        const keyClient = ctx.admin.withAuthMode('api_key');
        const res = await keyClient.failLoudlyRequest('GET', '/api/v1/plugins?domain=video', {
          expectedStatus: 200,
        });
        assert.ok(Array.isArray(res.json) && res.json.length >= 1);
        assert.ok(res.json.some((s) => s.name === 'Mock AppleCMS'));
      },
    },
    {
      id: 'T1-F01-04',
      feature: 'F1',
      domain: 'core',
      title: 'GET /api/v1/comic/online/image-proxy accepts ?token=<jwt> on GET',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const queryClient = ctx.member.withAuthMode('query_token');
        const res = await queryClient.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/comic/xkcd/strip.png`,
            source_id: mocks.xkcd.id,
          },
          expectedStatus: 200,
        });
        assertPng(res.buffer, 'image-proxy via ?token=');
      },
    },
    {
      id: 'T1-F01-05',
      feature: 'F1',
      domain: 'core',
      title: 'Per-user GET /api/v1/plugins strictly isolates plugins and secrets across users in all 3 domains',
      async run(ctx) {
        for (const domain of ['comic', 'music', 'video']) {
          await clearDomainSources(ctx.admin, domain);
          await clearDomainSources(ctx.member, domain);
          const secretSrc = `export default definePlugin({
            id: 'secret.${domain}.enabled',
            name: 'Secret ${domain} Enabled',
            version: '1.0.0',
            domain: '${domain}',
            baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/${domain}/secret-enabled`)},
            enabled: true,
            settings: [{ key: 'secret_api_key', label: 'API Key', type: 'password', default: '' }],
            search() { return []; },
          });`;
          const disabledSrc = `export default definePlugin({
            id: 'disabled.${domain}.hidden',
            name: 'Disabled ${domain}',
            version: '1.0.0',
            domain: '${domain}',
            baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/${domain}/disabled-hidden`)},
            enabled: false,
            search() { return []; },
          });`;
          const imp = await importSources(ctx.admin, domain, [secretSrc, disabledSrc]);
          const enabledId = imp.sources.find((s) => s.name.includes('Enabled')).id;
          await ctx.admin.failLoudlyRequest('PUT', `/api/v1/plugins/${enabledId}/settings`, {
            body: { values: { secret_api_key: 'top_secret_val' } },
            expectedStatus: 200,
          });

          const memberRes = await ctx.member.failLoudlyRequest('GET', `/api/v1/plugins?domain=${domain}`, {
            expectedStatus: 200,
          });
          assert.equal(memberRes.json.length, 0, `${domain}: member must not see admin plugins`);
          await ctx.member.failLoudlyRequest('GET', `/api/v1/plugins/${enabledId}`, {
            expectedStatus: 404,
          });
        }
      },
    },

    // =======================================================================
    // F2: SSRF Guard, Redirect Policy & Sandbox Limits (core)
    // =======================================================================
    {
      id: 'T1-F02-01',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT blocks 127.0.0.1 upstream in comic online search without contacting mock',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.hardenedAdmin, ctx.mockBaseUrl);
        await resetMockRequests(ctx.mockBaseUrl);
        const searchRes = await ctx.hardenedAdmin.failLoudlyRequest(
          'POST',
          '/api/v1/comic/online/search',
          {
            body: { keyword: 'Naruto', source_ids: [mocks.xkcd.id] },
            expectedStatus: 200,
          },
        );
        const items = searchRes.json.results ?? searchRes.json.items ?? [];
        const errors = searchRes.json.errors ?? [];
        assert.equal(items.length, 0, 'Hardened SUT must not return results from 127.0.0.1');
        assert.ok(errors.length >= 1, 'Hardened SUT must report SSRF error for 127.0.0.1');
        const logged = await getMockRequests(ctx.mockBaseUrl);
        assert.equal(logged.length, 0, 'Hardened SUT must never open TCP connection to 127.0.0.1');
      },
    },
    {
      id: 'T1-F02-02',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT blocks cloud metadata IP 169.254.169.254 in image-proxy',
      async run(ctx) {
        const res = await ctx.hardenedAdmin.failLoudlyRequest(
          'GET',
          '/api/v1/comic/online/image-proxy',
          {
            query: { url: 'http://169.254.169.254/latest/meta-data/' },
            expectedStatus: [400, 403],
          },
        );
        assert.ok(res.json?.error?.code, 'Expected structured JSON error envelope');
      },
    },
    {
      id: 'T1-F02-03',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT blocks localhost hostname in audio-proxy',
      async run(ctx) {
        const res = await ctx.hardenedAdmin.failLoudlyRequest(
          'GET',
          '/api/v1/music/online/audio-proxy',
          {
            query: { url: 'http://localhost:8090/api/v1/auth/me' },
            expectedStatus: [400, 403],
          },
        );
        assert.ok(res.json?.error?.code);
      },
    },
    {
      id: 'T1-F02-04',
      feature: 'F2',
      domain: 'core',
      sut: 'hardened',
      title: 'Hardened SUT blocks IPv6 loopback [::1] in hls-proxy',
      async run(ctx) {
        const res = await ctx.hardenedAdmin.failLoudlyRequest(
          'GET',
          '/api/v1/video/online/hls-proxy',
          {
            query: { url: 'http://[::1]:8090/test.m3u8' },
            expectedStatus: [400, 403],
          },
        );
        assert.ok(res.json?.error?.code);
      },
    },
    {
      id: 'T1-F02-05',
      feature: 'F2',
      domain: 'core',
      title: 'Mock SUT allows valid same-origin 302 redirect on image-proxy',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/edge/redirect-valid?to=/comic/xkcd/strip.png`,
            source_id: mocks.xkcd.id,
          },
          expectedStatus: 200,
        });
        assertPng(res.buffer, 'redirect-valid image-proxy');
      },
    },

    // =======================================================================
    // F3: Source Lifecycle CRUD (core)
    // =======================================================================
    {
      id: 'T1-F03-01',
      feature: 'F3',
      domain: 'core',
      title: 'Admin imports single JSON source object across comic, music, video',
      async run(ctx) {
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const musics = buildMockMusicSources(ctx.mockBaseUrl);
        const videos = buildMockVideoSources(ctx.mockBaseUrl);
        for (const [domain, src] of [
          ['comic', comics.xkcd],
          ['music', musics.gdstudio],
          ['video', videos.applecms],
        ]) {
          await clearDomainSources(ctx.admin, domain);
          const rep = await importSources(ctx.admin, domain, src);
          assert.equal(rep.imported_count, 1, `${domain}: imported_count`);
          assert.equal(rep.updated_count, 0, `${domain}: updated_count`);
          assert.equal(rep.sources.length, 1);
        }
      },
    },
    {
      id: 'T1-F03-02',
      feature: 'F3',
      domain: 'core',
      title: 'Admin imports JSON array of sources across comic, music, video',
      async run(ctx) {
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const musics = buildMockMusicSources(ctx.mockBaseUrl);
        const videos = buildMockVideoSources(ctx.mockBaseUrl);
        for (const [domain, arr] of [
          ['comic', [comics.mangadex, comics.webtoon]],
          ['music', [musics.gdstudio, musics.audius]],
          ['video', [videos.applecms, videos.peertube]],
        ]) {
          await clearDomainSources(ctx.admin, domain);
          const rep = await importSources(ctx.admin, domain, arr);
          assert.equal(rep.imported_count, 2, `${domain}: imported_count`);
          const listRes = await ctx.admin.failLoudlyRequest('GET', `/api/v1/plugins?domain=${domain}`, {
            expectedStatus: 200,
          });
          assert.equal(listRes.json.length, 2);
        }
      },
    },
    {
      id: 'T1-F03-03',
      feature: 'F3',
      domain: 'core',
      title: 'Admin PATCH updates enabled/weight/group_name and export returns JS module',
      async run(ctx) {
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const musics = buildMockMusicSources(ctx.mockBaseUrl);
        const videos = buildMockVideoSources(ctx.mockBaseUrl);
        for (const [domain, src] of [
          ['comic', comics.xkcd],
          ['music', musics.gdstudio],
          ['video', videos.applecms],
        ]) {
          await clearDomainSources(ctx.admin, domain);
          const imp = await importSources(ctx.admin, domain, src);
          const id = imp.sources[0].id;
          const patched = await ctx.admin.failLoudlyRequest(
            'PATCH',
            `/api/v1/plugins/${id}`,
            {
              body: { enabled: false, weight: 77, group_name: 'PatchedGroup' },
              expectedStatus: 200,
            },
          );
          assert.equal(patched.json.enabled, false);
          assert.equal(patched.json.weight, 77);
          assert.equal(patched.json.group_name, 'PatchedGroup');

          const exp = await ctx.admin.failLoudlyRequest(
            'GET',
            `/api/v1/plugins/${id}/export`,
            { expectedStatus: 200 },
          );
          assert.ok((exp.headers.get('content-type') || '').includes('javascript'));
          assert.ok(exp.text.includes('definePlugin'));
        }
      },
    },
    {
      id: 'T1-F03-04',
      feature: 'F3',
      domain: 'core',
      title: 'Admin reorder and batch enable/disable/set_group/delete across all 3 domains',
      async run(ctx) {
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const musics = buildMockMusicSources(ctx.mockBaseUrl);
        const videos = buildMockVideoSources(ctx.mockBaseUrl);
        for (const [domain, arr] of [
          ['comic', [comics.mangadex, comics.webtoon]],
          ['music', [musics.gdstudio, musics.audius]],
          ['video', [videos.applecms, videos.peertube]],
        ]) {
          await clearDomainSources(ctx.admin, domain);
          const imp = await importSources(ctx.admin, domain, arr);
          const ids = imp.sources.map((s) => s.id);
          const reversed = [...ids].reverse();
          const reord = await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/reorder?domain=${domain}`, {
            body: { domain, ordered_ids: reversed },
            expectedStatus: 200,
          });
          assert.deepEqual(
            reord.json.map((s) => s.id),
            reversed,
          );

          await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/batch?domain=${domain}`, {
            body: { domain, ids: [ids[0]], action: 'disable' },
            expectedStatus: 200,
          });
          await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/batch?domain=${domain}`, {
            body: { domain, ids: [ids[0]], action: 'enable' },
            expectedStatus: 200,
          });
          await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/batch?domain=${domain}`, {
            body: { domain, ids, action: 'set_group', group_name: 'BatchGrp' },
            expectedStatus: 200,
          });
          const afterSet = await ctx.admin.failLoudlyRequest('GET', `/api/v1/plugins?domain=${domain}`, {
            expectedStatus: 200,
          });
          assert.ok(afterSet.json.every((s) => s.group_name === 'BatchGrp' && s.enabled === true));

          await ctx.admin.failLoudlyRequest('POST', `/api/v1/plugins/batch?domain=${domain}`, {
            body: { domain, ids: [ids[1]], action: 'delete' },
            expectedStatus: 200,
          });
          const afterDel = await ctx.admin.failLoudlyRequest('GET', `/api/v1/plugins?domain=${domain}`, {
            expectedStatus: 200,
          });
          assert.equal(afterDel.json.length, 1);
        }
      },
    },
    {
      id: 'T1-F03-05',
      feature: 'F3',
      domain: 'core',
      title: 'Import rejects legacy JSON rules with 400 and DELETE /plugins/{id} removes plugin',
      async run(ctx) {
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        await clearDomainSources(ctx.admin, 'comic');

        const legacyRej = await ctx.admin.failLoudlyRequest('POST', '/api/v1/plugins/import?domain=comic', {
          body: {
            domain: 'comic',
            content: JSON.stringify({
              sourceName: 'Legacy JSON Rule',
              sourceUrl: `${ctx.mockBaseUrl}/comic/legacy`,
            }),
          },
          expectedStatus: 400,
        });
        assert.equal(legacyRej.json?.error?.code, 'validation_error');

        const imp = await importSources(ctx.admin, 'comic', [comics.xkcd, comics.mangadex]);
        const ids = imp.sources.map((s) => s.id);

        const exp = await ctx.admin.failLoudlyRequest('GET', `/api/v1/plugins/${ids[0]}/export`, {
          expectedStatus: 200,
        });
        assert.ok(exp.text.includes('definePlugin'));

        const delRes = await ctx.admin.failLoudlyRequest(
          'DELETE',
          `/api/v1/plugins/${ids[0]}`,
          { expectedStatus: [200, 204] },
        );
        assert.ok([200, 204].includes(delRes.status));
        const remaining = await ctx.admin.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', {
          expectedStatus: 200,
        });
        assert.equal(remaining.json.length, 1);
        assert.equal(remaining.json[0].id, ids[1]);
      },
    },

    // =======================================================================
    // F4: Rule Engine, URL Options, Charset & QuickJS (core)
    // =======================================================================
    {
      id: 'T1-F04-01',
      feature: 'F4',
      domain: 'core',
      title: 'JSONPath rules and POST /plugins/{id}/test mode=search return ok and extracted items',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const res = await ctx.admin.failLoudlyRequest(
          'POST',
          `/api/v1/plugins/${mocks.mangadex.id}/test`,
          {
            body: { mode: 'search', keyword: 'Naruto' },
            expectedStatus: 200,
          },
        );
        assert.equal(res.json.ok, true);
        assert.ok(Array.isArray(res.json.steps) && res.json.steps.length >= 1);
        assert.ok(res.json.steps[0].ok === true);
        const items = res.json.search_items || res.json.items || [];
        assert.ok(items.length >= 1);
        assert.equal(items[0].name || items[0].title, 'Mock Naruto');
      },
    },
    {
      id: 'T1-F04-02',
      feature: 'F4',
      domain: 'core',
      title: 'CSS/Legado HTML shorthand resolves relative img@data-url to absolute http:// URLs',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const pagesRes = await ctx.admin.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: mocks.webtoon.id,
            chapter_url: `${ctx.mockBaseUrl}/comic/webtoon/viewer?title_no=95&episode_no=1`,
          },
          expectedStatus: 200,
        });
        assert.equal(pagesRes.json.pages.length, 2);
        assert.equal(
          pagesRes.json.pages[0].image_url,
          `${ctx.mockBaseUrl}/comic/webtoon/cdn/ep1_1.jpg`,
        );
        assert.equal(
          pagesRes.json.pages[1].image_url,
          `${ctx.mockBaseUrl}/comic/webtoon/cdn/ep1_2.png`,
        );
      },
    },
    {
      id: 'T1-F04-03',
      feature: 'F4',
      domain: 'core',
      title: 'Plugin v2 query params, regex transform, and fallback logic work accurately',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const ruleSrc = `export default definePlugin({
          id: 't1.comic.combo',
          name: 'Rule Combo Source',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/rule-combo`)},
          enabled: true,
          search(ctx, { keyword, page }) {
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/mangadex/manga`)}, {
              query: { title: keyword, limit: page },
            });
            const data = (res.json() || {}).data || [];
            return data.map((d) => {
              const rawTitle = d.attributes.title.missing || d.attributes.title.en || '';
              const authorRel = (d.relationships || []).find((r) => r.type === 'author');
              return {
                title: rawTitle.replace(/^Mock\\s+/, 'Live-'),
                author: authorRel && authorRel.attributes ? authorRel.attributes.name : undefined,
                comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/mangadex/manga/`)} + d.id,
              };
            });
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;
        const imp = await importSources(ctx.admin, 'comic', ruleSrc);
        const res = await ctx.admin.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'Naruto', source_ids: [imp.sources[0].id], page: 3 },
          expectedStatus: 200,
        });
        const items = res.json.results ?? res.json.items ?? [];
        assert.equal(items.length, 1);
        assert.equal(items[0].title ?? items[0].name, 'Live-Naruto');
      },
    },
    {
      id: 'T1-F04-04',
      feature: 'F4',
      domain: 'core',
      title: 'url,{method:"POST",headers,body} sends POST request with custom headers and Mustache body',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.admin, 'comic', edges.postEcho);
        await resetMockRequests(ctx.mockBaseUrl);

        const res = await ctx.admin.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'hello-post', source_ids: [imp.sources[0].id] },
          expectedStatus: 200,
        });
        const items = res.json.results ?? res.json.items ?? [];
        assert.equal(items.length, 1);
        assert.equal(items[0].title ?? items[0].name, 'Echo Result');
        assert.equal(items[0].author, 'abc');

        const logged = await getMockRequests(ctx.mockBaseUrl);
        const postReq = logged.find((r) => r.path === '/edge/post-echo');
        assert.ok(postReq, 'Expected /edge/post-echo request in mock log');
        assert.equal(postReq.method, 'POST');
        assert.equal(postReq.headers['x-custom'], 'abc');
        assert.equal(postReq.body, 'q=hello-post');
      },
    },
    {
      id: 'T1-F04-05',
      feature: 'F4',
      domain: 'core',
      title: 'Plugin v2 QuickJS transforms results, reads ctx.settings, and captures diagnostics.logs',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const jsSource = `function tagPrefix(v, s) { return '[' + (v || 'none') + '] ' + s; }
        export default definePlugin({
          id: 't1.comic.qjs.transform',
          name: 'QuickJS Transform Source',
          version: '1.0.0',
          domain: 'comic',
          baseUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/qjs-lib`)},
          enabled: true,
          settings: [{ key: 'tag', label: 'Tag Prefix', type: 'text', default: 'none' }],
          search(ctx) {
            ctx.log('transforming xkcd search');
            const res = ctx.http.get(${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)});
            const d = res.json() || {};
            return [{
              title: tagPrefix(ctx.settings.tag, d.title),
              comicUrl: ${JSON.stringify(`${ctx.mockBaseUrl}/comic/xkcd/info.0.json`)},
            }];
          },
          getChapters() { return []; },
          getPages() { return []; },
        });`;
        const imp = await importSources(ctx.admin, 'comic', jsSource);
        const srcId = imp.sources[0].id;
        await ctx.admin.failLoudlyRequest('PUT', `/api/v1/plugins/${srcId}/settings`, {
          body: { values: { tag: 'QJS-VAR' } },
          expectedStatus: 200,
        });
        const testRes = await ctx.admin.failLoudlyRequest(
          'POST',
          `/api/v1/plugins/${srcId}/test`,
          { body: { mode: 'search', keyword: 'xkcd' }, expectedStatus: 200 },
        );
        assert.equal(testRes.json.ok, true);
        const items = testRes.json.search_items || testRes.json.items || [];
        assert.equal(items[0].name || items[0].title, '[QJS-VAR] Mock XKCD Strip');
        assert.ok(testRes.json.diagnostics && Array.isArray(testRes.json.diagnostics.logs));
      },
    },

    // =======================================================================
    // F5: Comic Source Parsing & Browsing (comic)
    // =======================================================================
    {
      id: 'T1-F05-01',
      feature: 'F5',
      domain: 'comic',
      title: 'MangaDex mock search returns Mock Naruto with cover_url and author',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'Naruto', source_ids: [mocks.mangadex.id] },
          expectedStatus: 200,
        });
        const results = res.json.results ?? res.json.items;
        assert.ok(Array.isArray(results) && results.length === 1);
        assert.equal(results[0].title ?? results[0].name, 'Mock Naruto');
        assert.equal(results[0].author, 'Kishimoto Mock');
        assert.ok(results[0].cover_url?.includes('cover1.jpg'));
      },
    },
    {
      id: 'T1-F05-02',
      feature: 'F5',
      domain: 'comic',
      title: 'MangaDex mock detail returns title, intro, and chapters md-ch-1 & md-ch-2',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: {
            source_id: mocks.mangadex.id,
            comic_url: `${ctx.mockBaseUrl}/comic/mangadex/manga/md-comic-1`,
          },
          expectedStatus: 200,
        });
        assert.equal(res.json.detail.title ?? res.json.detail.name, 'Mock Naruto');
        assert.ok((res.json.detail.intro || '').includes('Mock MangaDex synopsis'));
        assert.ok(Array.isArray(res.json.chapters) && res.json.chapters.length === 2);
        assert.ok((res.json.chapters[0].url ?? res.json.chapters[0].chapter_url).includes('md-ch-1'));
        assert.ok((res.json.chapters[1].url ?? res.json.chapters[1].chapter_url).includes('md-ch-2'));
      },
    },
    {
      id: 'T1-F05-03',
      feature: 'F5',
      domain: 'comic',
      title: 'MangaDex mock pages returns 3 pages with image_url and image-proxy proxy_url',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: mocks.mangadex.id,
            chapter_url: `${ctx.mockBaseUrl}/comic/mangadex/at-home/server/md-ch-1`,
          },
          expectedStatus: 200,
        });
        assert.equal(res.json.pages.length, 3);
        for (let i = 0; i < 3; i += 1) {
          const p = res.json.pages[i];
          assert.equal(p.index, i);
          assert.ok(p.image_url.startsWith(`${ctx.mockBaseUrl}/comic/mangadex/cdn/`));
          assert.ok(p.proxy_url.includes('/api/v1/comic/online/image-proxy'));
        }
      },
    },
    {
      id: 'T1-F05-04',
      feature: 'F5',
      domain: 'comic',
      title: 'WEBTOON mock search -> detail -> pages extracts #_imageList data-url and reading_direction=webtoon',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const searchRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'Tower', source_ids: [mocks.webtoon.id] },
          expectedStatus: 200,
        });
        const items = searchRes.json.results ?? searchRes.json.items;
        assert.equal(items[0].title ?? items[0].name, 'Tower of Mock');

        const detailRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/detail', {
          body: {
            source_id: mocks.webtoon.id,
            comic_url: items[0].comic_url ?? items[0].url,
          },
          expectedStatus: 200,
        });
        assert.ok(detailRes.json.chapters.length >= 2);
        const ep1Url = detailRes.json.chapters[0].url ?? detailRes.json.chapters[0].chapter_url;

        const pagesRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: { source_id: mocks.webtoon.id, chapter_url: ep1Url },
          expectedStatus: 200,
        });
        assert.equal(pagesRes.json.pages.length, 2);
        assert.equal(pagesRes.json.reading_direction, 'webtoon');
        assert.ok(pagesRes.json.pages[0].image_url.includes('/comic/webtoon/cdn/ep1_1.jpg'));
      },
    },
    {
      id: 'T1-F05-05',
      feature: 'F5',
      domain: 'comic',
      title: 'XKCD mock explore + pages returns Mock XKCD Strip and PNG proxy_url',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const expRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/explore', {
          body: {
            source_id: mocks.xkcd.id,
            explore_url: `${ctx.mockBaseUrl}/comic/xkcd/info.0.json`,
          },
          expectedStatus: 200,
        });
        const items = expRes.json.items ?? expRes.json.results;
        assert.ok(items.length >= 1);
        assert.equal(items[0].title ?? items[0].name, 'Mock XKCD Strip');

        const pagesRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: mocks.xkcd.id,
            chapter_url: `${ctx.mockBaseUrl}/comic/xkcd/info.0.json`,
          },
          expectedStatus: 200,
        });
        assert.equal(pagesRes.json.pages.length, 1);
        assert.ok(pagesRes.json.pages[0].proxy_url.includes('/api/v1/comic/online/image-proxy'));
      },
    },

    // =======================================================================
    // F6: Comic Image Proxy (comic)
    // =======================================================================
    {
      id: 'T1-F06-01',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy serves MangaDex JPEG with valid magic bytes and image/jpeg Content-Type',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/comic/mangadex/cdn/data-saver/hash123/s1.jpg`,
            source_id: mocks.mangadex.id,
          },
          expectedStatus: 200,
        });
        assert.equal(res.headers.get('content-type'), 'image/jpeg');
        assertJpeg(res.buffer, 'MangaDex image-proxy JPEG');
      },
    },
    {
      id: 'T1-F06-02',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy injects WEBTOON imageHeader Referer: https://www.webtoons.com/',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        await resetMockRequests(ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/comic/webtoon/cdn/ep1_1.jpg`,
            source_id: mocks.webtoon.id,
          },
          expectedStatus: 200,
        });
        assertJpeg(res.buffer, 'WEBTOON image-proxy JPEG');
        const reqs = await getMockRequests(ctx.mockBaseUrl);
        const cdnReq = reqs.find((r) => r.path === '/comic/webtoon/cdn/ep1_1.jpg');
        assert.ok(cdnReq, 'Expected upstream CDN request in mock log');
        assert.equal(cdnReq.headers.referer, 'https://www.webtoons.com/');
      },
    },
    {
      id: 'T1-F06-03',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy serves XKCD PNG with image/png Content-Type and PNG magic bytes',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/comic/xkcd/strip.png`,
            source_id: mocks.xkcd.id,
          },
          expectedStatus: 200,
        });
        assert.equal(res.headers.get('content-type'), 'image/png');
        assertPng(res.buffer, 'XKCD image-proxy PNG');
      },
    },
    {
      id: 'T1-F06-04',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy sets X-Content-Type-Options: nosniff and restrictive CSP',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/comic/xkcd/strip.png`,
            source_id: mocks.xkcd.id,
          },
          expectedStatus: 200,
        });
        assertSecurityHeaders(res.headers, { requireCsp: true, label: 'comic image-proxy' });
      },
    },
    {
      id: 'T1-F06-05',
      feature: 'F6',
      domain: 'comic',
      title: 'image-proxy sniffs magic bytes to serve image/jpeg when upstream sends application/octet-stream',
      async run(ctx) {
        const mocks = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/online/image-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/edge/jpeg-wrong-ct`,
            source_id: mocks.xkcd.id,
          },
          expectedStatus: 200,
        });
        assert.equal(res.headers.get('content-type'), 'image/jpeg');
        assertJpeg(res.buffer, 'magic-sniffed jpeg-wrong-ct');
      },
    },

    // =======================================================================
    // F7: Music Source Parsing, Stream & Lyrics (music)
    // =======================================================================
    {
      id: 'T1-F07-01',
      feature: 'F7',
      domain: 'music',
      title: 'GDStudio mock search returns Mock Mojito with normalized artist and album',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
          body: { keyword: 'Mojito', source_ids: [mocks.gdstudio.id] },
          expectedStatus: 200,
        });
        const results = res.json.results ?? res.json.items;
        assert.equal(results.length, 1);
        assert.equal(results[0].title, 'Mock Mojito');
        assert.ok(results[0].artist.includes('Jay Mock'));
        assert.equal(results[0].album, 'Mock Album');
      },
    },
    {
      id: 'T1-F07-02',
      feature: 'F7',
      domain: 'music',
      title: 'GDStudio mock track-info resolves stream, cover proxy URLs and synced LRC lyrics',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/track-info', {
          body: {
            source_id: mocks.gdstudio.id,
            track_id: 'gd-101',
            url_id: 'gd-101',
            cover_id: 'pic-101',
            lyric_id: 'gd-101',
            quality: '320',
          },
          expectedStatus: 200,
        });
        assert.ok(res.json.stream_url.includes('gd-101.mp3'));
        assert.ok(res.json.proxy_stream_url.includes('/api/v1/music/online/audio-proxy'));
        assert.ok(res.json.proxy_cover_url.includes('/api/v1/music/online/cover-proxy'));
        assert.equal(res.json.lyrics?.synced, true);
      },
    },
    {
      id: 'T1-F07-03',
      feature: 'F7',
      domain: 'music',
      title: 'GDStudio mock /online/stream returns stream_url and audio-proxy URL',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/stream', {
          body: {
            source_id: mocks.gdstudio.id,
            track_id: 'gd-101',
            url_id: 'gd-101',
            quality: '320',
          },
          expectedStatus: 200,
        });
        assert.ok(res.json.stream_url.includes('gd-101.mp3'));
        assert.ok(res.json.proxy_stream_url.includes('/api/v1/music/online/audio-proxy'));
      },
    },
    {
      id: 'T1-F07-04',
      feature: 'F7',
      domain: 'music',
      title: 'GDStudio mock /online/lyrics parses LRC timestamps into StructuredLyricsDto',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/lyrics', {
          body: { source_id: mocks.gdstudio.id, track_id: 'gd-101', lyric_id: 'gd-101' },
          expectedStatus: 200,
        });
        assert.equal(res.json.synced, true);
        assert.ok(Array.isArray(res.json.lines) && res.json.lines.length >= 2);
        assert.equal(res.json.lines[0].start_ms, 500);
        assert.equal(res.json.lines[0].text, 'First synced line');
      },
    },
    {
      id: 'T1-F07-05',
      feature: 'F7',
      domain: 'music',
      title: 'Audius mock explore + search + stream returns Fragments Mock and audio-proxy URL',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const exp = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/explore', {
          body: {
            source_id: mocks.audius.id,
            explore_url: `${ctx.mockBaseUrl}/music/audius/v1/tracks/trending`,
          },
          expectedStatus: 200,
        });
        const expItems = exp.json.results ?? exp.json.items;
        assert.equal(expItems[0].title, 'Fragments Mock');
        assert.equal(expItems[0].duration_secs ?? expItems[0].duration, 212);

        const search = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/search', {
          body: { keyword: 'Fragments', source_ids: [mocks.audius.id] },
          expectedStatus: 200,
        });
        const track = (search.json.results ?? search.json.items)[0];
        const stream = await ctx.member.failLoudlyRequest('POST', '/api/v1/music/online/stream', {
          body: {
            source_id: mocks.audius.id,
            track_id: track.track_id ?? track.id,
            play_url: track.play_url,
          },
          expectedStatus: 200,
        });
        assert.ok(stream.json.proxy_stream_url.includes('/api/v1/music/online/audio-proxy'));
      },
    },

    // =======================================================================
    // F8: Music Cover & Streaming Audio Proxy (music)
    // =======================================================================
    {
      id: 'T1-F08-01',
      feature: 'F8',
      domain: 'music',
      title: 'cover-proxy serves GDStudio JPEG cover with nosniff and CSP headers',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/cover-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/gdstudio/cdn/cover-101.jpg`,
            source_id: mocks.gdstudio.id,
          },
          expectedStatus: 200,
        });
        assertJpeg(res.buffer, 'music cover-proxy JPEG');
        assertSecurityHeaders(res.headers, { requireCsp: true, label: 'music cover-proxy' });
      },
    },
    {
      id: 'T1-F08-02',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy serves full MP3 on non-Range GET with audio/mpeg and ID3 magic',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/gdstudio/cdn/gd-101.mp3?br=320`,
            source_id: mocks.gdstudio.id,
          },
          expectedStatus: 200,
        });
        assert.ok((res.headers.get('content-type') || '').includes('audio/mpeg'));
        assertMp3(res.buffer, 'audio-proxy full MP3');
        assert.ok(res.buffer.equals(MOCK_MP3_BYTES));
      },
    },
    {
      id: 'T1-F08-03',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy forwards Range: bytes=0-4095 and returns 206 Partial Content',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/gdstudio/cdn/gd-101.mp3?br=320`,
            source_id: mocks.gdstudio.id,
          },
          headers: { Range: 'bytes=0-4095' },
          expectedStatus: 206,
        });
        assert.equal(
          res.headers.get('content-range'),
          `bytes 0-4095/${MOCK_MP3_BYTES.length}`,
        );
        assert.equal(res.buffer.length, 4096);
        assert.ok(res.buffer.equals(MOCK_MP3_BYTES.subarray(0, 4096)));
      },
    },
    {
      id: 'T1-F08-04',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy forwards mid-stream Range: bytes=4096-8191 accurately',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/gdstudio/cdn/gd-101.mp3?br=320`,
            source_id: mocks.gdstudio.id,
          },
          headers: { Range: 'bytes=4096-8191' },
          expectedStatus: 206,
        });
        assert.equal(
          res.headers.get('content-range'),
          `bytes 4096-8191/${MOCK_MP3_BYTES.length}`,
        );
        assert.equal(res.buffer.length, 4096);
        assert.ok(res.buffer.equals(MOCK_MP3_BYTES.subarray(4096, 8192)));
      },
    },
    {
      id: 'T1-F08-05',
      feature: 'F8',
      domain: 'music',
      title: 'audio-proxy handles non-Range upstream (Audius 200 OK) when client sends Range',
      async run(ctx) {
        const mocks = await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/music/online/audio-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/music/audius/v1/tracks/aud-1/stream`,
            source_id: mocks.audius.id,
          },
          headers: { Range: 'bytes=0-4095' },
          expectedStatus: 200,
        });
        assertMp3(res.buffer, 'Audius 200 fallback MP3');
        assert.ok(res.buffer.equals(MOCK_MP3_BYTES));
      },
    },

    // =======================================================================
    // F9: Video Source Parsing (video)
    // =======================================================================
    {
      id: 'T1-F09-01',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS v10 /online/categories returns 电影 (1) and 动漫 (2)',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/categories', {
          body: { source_id: mocks.applecms.id },
          expectedStatus: 200,
        });
        const cats = res.json.categories;
        assert.ok(Array.isArray(cats) && cats.length >= 2);
        const names = cats.map((c) => c.name ?? c.type_name);
        assert.ok(names.includes('电影') && names.includes('动漫'));
      },
    },
    {
      id: 'T1-F09-02',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS v10 /online/search and /online/browse return Mock Wandering Earth',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const searchRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/search', {
          body: { keyword: 'Earth', source_ids: [mocks.applecms.id] },
          expectedStatus: 200,
        });
        const sList = searchRes.json.results ?? searchRes.json.items;
        assert.equal(sList.length, 1);
        assert.equal(sList[0].title ?? sList[0].name, 'Mock Wandering Earth');
        assert.equal(sList[0].remarks, 'HD');

        const browseRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/browse', {
          body: { source_id: mocks.applecms.id, category_id: '1', page: 1 },
          expectedStatus: 200,
        });
        const bList = browseRes.json.results ?? browseRes.json.items;
        assert.ok(bList.length >= 1);
        assert.equal(bList[0].title ?? bList[0].name, 'Mock Wandering Earth');
      },
    },
    {
      id: 'T1-F09-03',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS v10 /online/detail parses $$$/#/$ groups, filters /share/, orders ikm3u8 first',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
          body: { source_id: mocks.applecms.id, video_id: '1001' },
          expectedStatus: 200,
        });
        const groups = res.json.play_groups;
        assert.ok(Array.isArray(groups) && groups.length >= 2);
        assert.ok(!groups.some((g) => g.name === 'sharehtml'), 'sharehtml non-media group should be filtered');
        assert.equal(groups[0].name, 'ikm3u8');
        assert.equal(groups[0].episodes.length, 2);
        assert.equal(groups[0].episodes[0].name, '第1集');
        assert.equal(groups[0].episodes[1].name, '第2集');
      },
    },
    {
      id: 'T1-F09-04',
      feature: 'F9',
      domain: 'video',
      title: 'AppleCMS v10 /online/play returns stream_type=hls and hls-proxy URL',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/play', {
          body: {
            source_id: mocks.applecms.id,
            play_url: `${ctx.mockBaseUrl}/video/applecms/hls/master.m3u8`,
            group_name: 'ikm3u8',
          },
          expectedStatus: 200,
        });
        assert.equal(res.json.stream_type, 'hls');
        assert.ok(res.json.proxy_stream_url.includes('/api/v1/video/online/hls-proxy'));
      },
    },
    {
      id: 'T1-F09-05',
      feature: 'F9',
      domain: 'video',
      title: 'PeerTube rule mode search -> detail -> play returns stream_type=mp4 and stream-proxy URL',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const searchRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/search', {
          body: { keyword: 'Blender', source_ids: [mocks.peertube.id] },
          expectedStatus: 200,
        });
        const item = (searchRes.json.results ?? searchRes.json.items)[0];
        assert.equal(item.title ?? item.name, 'Mock Blender Open Movie');

        const detailRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/detail', {
          body: {
            source_id: mocks.peertube.id,
            video_id: item.video_id ?? item.id,
            detail_url: item.detail_url,
          },
          expectedStatus: 200,
        });
        const ep = detailRes.json.play_groups[0].episodes[0];

        const playRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/video/online/play', {
          body: { source_id: mocks.peertube.id, play_url: ep.play_url },
          expectedStatus: 200,
        });
        assert.equal(playRes.json.stream_type, 'mp4');
        assert.ok(playRes.json.proxy_stream_url.includes('/api/v1/video/online/stream-proxy'));
      },
    },

    // =======================================================================
    // F10: Video Poster, Stream & HLS Rewriting Proxies (video)
    // =======================================================================
    {
      id: 'T1-F10-01',
      feature: 'F10',
      domain: 'video',
      title: 'poster-proxy serves AppleCMS JPEG poster with nosniff and CSP headers',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/poster-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/applecms/poster/1001.jpg`,
            source_id: mocks.applecms.id,
          },
          expectedStatus: 200,
        });
        assertJpeg(res.buffer, 'video poster-proxy JPEG');
        assertSecurityHeaders(res.headers, { requireCsp: true, label: 'video poster-proxy' });
      },
    },
    {
      id: 'T1-F10-02',
      feature: 'F10',
      domain: 'video',
      title: 'stream-proxy serves PeerTube MP4 full (200) and Range bytes=0-1023 (206)',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const fullRes = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/stream-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/peertube/media/pt-vid-1.mp4`,
            source_id: mocks.peertube.id,
          },
          expectedStatus: 200,
        });
        assertMp4(fullRes.buffer, 'stream-proxy full MP4');
        assert.ok(fullRes.buffer.equals(MOCK_MP4_BYTES));

        const rangeRes = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/stream-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/peertube/media/pt-vid-1.mp4`,
            source_id: mocks.peertube.id,
          },
          headers: { Range: 'bytes=0-1023' },
          expectedStatus: 206,
        });
        assert.equal(rangeRes.headers.get('content-range'), `bytes 0-1023/${MOCK_MP4_BYTES.length}`);
        assert.equal(rangeRes.buffer.length, 1024);
        assertMp4(rangeRes.buffer, 'stream-proxy partial MP4');
      },
    },
    {
      id: 'T1-F10-03',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy rewrites master.m3u8 sub-playlist URI to /api/v1/video/online/hls-proxy',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/applecms/hls/master.m3u8`,
            source_id: mocks.applecms.id,
          },
          expectedStatus: 200,
        });
        const parsed = assertM3u8Rewritten(res.text, {
          expectedSourceId: mocks.applecms.id,
          minSegments: 1,
          label: 'master.m3u8',
        });
        const decodedTarget = new URL(parsed.segments[0], ctx.baseUrl).searchParams.get('url');
        assert.ok(decodedTarget.endsWith('/video/applecms/hls/5000kb/hls/index.m3u8'));
      },
    },
    {
      id: 'T1-F10-04',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy rewrites #EXT-X-KEY, #EXT-X-MAP, relative and absolute .ts segments',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('GET', '/api/v1/video/online/hls-proxy', {
          query: {
            url: `${ctx.mockBaseUrl}/video/applecms/hls/5000kb/hls/index.m3u8`,
            source_id: mocks.applecms.id,
          },
          expectedStatus: 200,
        });
        const parsed = assertM3u8Rewritten(res.text, {
          expectedSourceId: mocks.applecms.id,
          requireKey: true,
          requireMap: true,
          minSegments: 2,
          label: 'media index.m3u8',
        });
        assert.ok(parsed.keys[0].includes('enc.key'));
        assert.ok(parsed.maps[0].includes('init.mp4'));
        assert.ok(parsed.segments[0].includes('seg0.ts'));
        assert.ok(parsed.segments[1].includes('seg1.ts'));
      },
    },
    {
      id: 'T1-F10-05',
      feature: 'F10',
      domain: 'video',
      title: 'hls-proxy fetches Range TS segment & AES key while injecting source mediaHeader',
      async run(ctx) {
        const mocks = await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        await resetMockRequests(ctx.mockBaseUrl);
        const playlistRes = await ctx.member.failLoudlyRequest(
          'GET',
          '/api/v1/video/online/hls-proxy',
          {
            query: {
              url: `${ctx.mockBaseUrl}/video/applecms/hls/5000kb/hls/index.m3u8?require_header=X-Video-Token:secret123`,
              source_id: mocks.applecmsToken.id,
            },
            expectedStatus: 200,
          },
        );
        const parsed = assertM3u8Rewritten(playlistRes.text, {
          expectedSourceId: mocks.applecmsToken.id,
          requireKey: true,
          minSegments: 2,
        });

        const keyRes = await ctx.member.failLoudlyRequest('GET', parsed.keys[0], {
          expectedStatus: 200,
        });
        assert.ok(keyRes.buffer.equals(MOCK_AES_KEY_BYTES));

        const segRes = await ctx.member.failLoudlyRequest('GET', parsed.segments[0], {
          headers: { Range: 'bytes=0-383' },
          expectedStatus: 206,
        });
        assert.equal(segRes.buffer.length, 384);
        assert.notEqual(segRes.buffer[0], 0x47, 'seg0.ts should be AES-128 encrypted');
        const decSeg = decryptAes128Cbc(segRes.buffer, keyRes.buffer, 0, { partialPrefixBytes: 376 });
        assertMpegTs(decSeg, 'rewritten TS segment');

        const reqs = await getMockRequests(ctx.mockBaseUrl);
        const segReq = reqs.find((r) => r.path.endsWith('/seg0.ts'));
        assert.ok(segReq, 'Expected seg0.ts request in mock log');
        assert.equal(segReq.headers['x-video-token'], 'secret123');
      },
    },

    // =======================================================================
    // F11: Restart Persistence (core)
    // =======================================================================
    {
      id: 'T1-F11-04',
      feature: 'F11',
      domain: 'core',
      title: 'Source enabled/weight/group_name mutations persist across xmedia server restart on SQLite',
      async run(ctx) {
        if (ctx.externalBaseUrl) {
          throw new Error('T1-F11-04 requires managed SUT to test server restart');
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
          const targetId = mocks.xkcd.id;
          await admin.failLoudlyRequest('PATCH', `/api/v1/plugins/${targetId}`, {
            body: { enabled: false, weight: 99, group_name: 'CustomPersist' },
            expectedStatus: 200,
          });

          const url2 = await mgr.restart({ mode: 'mock' });
          const admin2 = new ctx.ApiClient(url2, { authMode: 'bearer' });
          await admin2.login({ username: 'admin', password: 'AdminPass123!' });
          const list = (
            await admin2.failLoudlyRequest('GET', '/api/v1/plugins?domain=comic', { expectedStatus: 200 })
          ).json;
          const found = list.find((s) => s.id === targetId);
          assert.ok(found, 'Source missing after restart');
          assert.equal(found.enabled, false);
          assert.equal(found.weight, 99);
          assert.equal(found.group_name, 'CustomPersist');
        } finally {
          await mgr.cleanup();
        }
      },
    },
    {
      id: 'T1-F11-05',
      feature: 'F11',
      domain: 'core',
      title: 'Local library data and online source tables coexist cleanly across DB restart',
      async run(ctx) {
        if (ctx.externalBaseUrl) {
          throw new Error('T1-F11-05 requires managed SUT to test DB coexistence across restart');
        }
        const mgr = new ctx.XMediaServerManager({
          xmediaBin: ctx.xmediaBin,
          webDir: ctx.webDir,
          keepTmp: ctx.keepTmp,
        });
        try {
          const url1 = await mgr.start({ mode: 'mock' });
          const { admin } = await bootstrapClients(url1, ctx.ApiClient);
          const beforeLibs = (
            await admin.failLoudlyRequest('GET', '/api/v1/libraries', { expectedStatus: 200 })
          ).json;
          assert.ok(beforeLibs.length >= 4);
          await ensureComicMocks(admin, ctx.mockBaseUrl);
          await ensureMusicMocks(admin, ctx.mockBaseUrl);
          await ensureVideoMocks(admin, ctx.mockBaseUrl);

          const url2 = await mgr.restart({ mode: 'mock' });
          const admin2 = new ctx.ApiClient(url2, { authMode: 'bearer' });
          await admin2.login({ username: 'admin', password: 'AdminPass123!' });
          const afterLibs = (
            await admin2.failLoudlyRequest('GET', '/api/v1/libraries', { expectedStatus: 200 })
          ).json;
          assert.equal(afterLibs.length, beforeLibs.length);
          for (const domain of ['comic', 'music', 'video']) {
            const srcs = (
              await admin2.failLoudlyRequest('GET', `/api/v1/plugins?domain=${domain}`, {
                expectedStatus: 200,
              })
            ).json;
            assert.ok(srcs.length >= 2);
          }
        } finally {
          await mgr.cleanup();
        }
      },
    },

    // =======================================================================
    // F12: Web UI Settings Source Management (ui)
    // =======================================================================
    {
      id: 'T1-F12-01',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser: Admin opens Comic plugin settings & imports JS plugin source',
      async run(ctx) {
        await clearDomainSources(ctx.admin, 'comic');
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/settings/sources',
        );
        try {
          await clickButtonMatching(cdp, [/导入|import/i], { rootSelector: 'main' });
          await clickButtonMatching(cdp, [/粘贴|paste/i], { rootSelector: '[role="menu"]' });
          await cdp.waitForSelector('[data-plugin-import-box] textarea', { visible: true });
          await cdp.type('[data-plugin-import-box] textarea', comics.xkcd);
          await clickButtonMatching(cdp, [/确认导入|导入|submit|import/i], {
            rootSelector: '[data-plugin-import-box]',
          });
          await cdp.waitForFn(
            `document.body.innerText.includes('Mock XKCD')`,
            { timeoutMs: 10000, label: 'Mock XKCD source row rendered in settings' },
          );
          cdp.assertNoErrors('T1-F12-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F12-02',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser: Admin opens music & video Explore plugin hubs and drills into aggregate search',
      async run(ctx) {
        await ensureMusicMocks(ctx.admin, ctx.mockBaseUrl);
        await ensureVideoMocks(ctx.admin, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/music/explore',
        );
        try {
          await cdp.waitForFn(
            `document.body.innerText.includes('Mock GDStudio')`,
            { timeoutMs: 10000, label: 'music plugin row rendered in Explore' },
          );
          await cdp.goto(`${ctx.baseUrl}/music/explore?scope=online&all=1`);
          await cdp.waitForSelector('main input[type="text"], main input[type="search"]', { visible: true });
          await cdp.goto(`${ctx.baseUrl}/video/explore`);
          await cdp.waitForFn(
            `document.body.innerText.includes('Mock AppleCMS')`,
            { timeoutMs: 10000, label: 'video plugin row rendered in Explore' },
          );
          cdp.assertNoErrors('T1-F12-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F12-03',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser: Admin edits source group_name in Edit Sheet from plugin settings and saves',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/settings/sources',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock MangaDex')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
          await clickButtonMatching(cdp, [/编辑|edit/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForSelector('[role="dialog"] input[name="group_name"]', {
            visible: true,
            timeoutMs: 8000,
          });
          await cdp.evalJs(`(() => {
            const dlg = document.querySelector('[role="dialog"]');
            const inputs = [...dlg.querySelectorAll('input')];
            const grpInput = inputs.find((i) => /group|分组/i.test(i.placeholder || i.name || i.getAttribute('aria-label') || '') || i.value === 'Mock-Comic');
            if (!grpInput) throw new Error('Group input not found in Edit Sheet');
            const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
            setter.call(grpInput, 'EditedUiGroup');
            grpInput.dispatchEvent(new Event('input', { bubbles: true }));
            grpInput.dispatchEvent(new Event('change', { bubbles: true }));
          })()`);
          await clickButtonMatching(cdp, [/保存|save/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(`document.body.innerText.includes('EditedUiGroup')`, {
            timeoutMs: 10000,
            label: 'EditedUiGroup chip rendered',
          });
          cdp.assertNoErrors('T1-F12-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F12-04',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser: Admin opens Debug Sheet from plugin settings and runs full test on mock comic source',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/settings/sources',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock MangaDex')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
          await clickButtonMatching(cdp, [/调试|测试|debug|test/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForSelector('[role="dialog"]', { visible: true });
          await clickButtonMatching(cdp, [/开始测试|测试|运行|run|test/i], {
            rootSelector: '[role="dialog"]',
          });
          await cdp.waitForFn(
            `document.querySelector('[role="dialog"]')?.innerText.includes('Mock Naruto')`,
            { timeoutMs: 15000, label: 'debug preview shows Mock Naruto' },
          );
          cdp.assertNoErrors('T1-F12-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F12-05',
      feature: 'F12',
      domain: 'ui',
      title: 'Browser: Admin disables and re-enables a plugin from plugin settings action sheet',
      async run(ctx) {
        await ensureComicMocks(ctx.admin, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.admin,
          '/comic/settings/sources',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Mock MangaDex')`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
          await clickButtonMatching(cdp, [/禁用|disable/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `document.body.innerText.includes('已禁用') || document.body.innerText.match(/disabled/i)`,
            { timeoutMs: 8000, label: 'plugin disable badge reflected' },
          );
          await clickButtonMatching(cdp, [/更多|more/i], { rootSelector: '[data-plugin-row]' });
          await clickButtonMatching(cdp, [/启用|enable/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `!document.body.innerText.includes('已禁用') && !/\bdisabled\b/i.test(document.body.innerText)`,
            { timeoutMs: 8000, label: 'plugin re-enabled reflected' },
          );
          cdp.assertNoErrors('T1-F12-05');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F13: Web UI Domain Switchers & GlobalSearchModal (ui)
    // =======================================================================
    {
      id: 'T1-F13-01',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: /comic/library to Explore updates scope=online and searches mock comics',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library',
        );
        try {
          await cdp.click('[data-nav="explore"]');
          await clickButtonMatching(cdp, [/全部插件|All plugins/i], { rootSelector: 'main' });
          await cdp.waitForFn(`location.search.includes('scope=online')`, { timeoutMs: 8000 });
          await cdp.type('main input[type="text"], main input[type="search"]', 'Naruto');
          await cdp.pressKey('Enter');
          await cdp.waitForFn(`document.body.innerText.includes('Mock Naruto')`, {
            timeoutMs: 10000,
            label: 'online comic search results rendered',
          });
          cdp.assertNoErrors('T1-F13-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F13-02',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: /music/library to Explore searches and renders mock online tracks',
      async run(ctx) {
        await ensureMusicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/music/library',
        );
        try {
          await cdp.click('[data-nav="explore"]');
          await clickButtonMatching(cdp, [/全部插件|All plugins/i], { rootSelector: 'main' });
          await cdp.waitForSelector('main input[type="text"], main input[type="search"]', { visible: true });
          await cdp.type('main input[type="text"], main input[type="search"]', 'Mojito');
          await cdp.pressKey('Enter');
          await cdp.waitForFn(`document.body.innerText.includes('Mock Mojito')`, {
            timeoutMs: 10000,
            label: 'online music track rendered',
          });
          cdp.assertNoErrors('T1-F13-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F13-03',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: /video/library to Explore renders AppleCMS categories and cards',
      async run(ctx) {
        await ensureVideoMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/video/library',
        );
        try {
          await cdp.click('[data-nav="explore"]');
          await clickButtonMatching(cdp, [/全部插件|All plugins/i], { rootSelector: 'main' });
          await cdp.waitForFn(
            `document.body.innerText.includes('电影') && document.body.innerText.includes('动漫')`,
            { timeoutMs: 10000, label: 'AppleCMS categories rendered' },
          );
          await cdp.waitForFn(`document.body.innerText.includes('Mock Wandering Earth')`, {
            timeoutMs: 10000,
            label: 'AppleCMS browse card rendered',
          });
          cdp.assertNoErrors('T1-F13-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F13-04',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: GlobalSearchModal (Ctrl+K) shows online quick actions for all 4 domains',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.member, '/comic/library');
        try {
          await cdp.pressKey('k', { modifiers: 2 }); // Ctrl+K
          await cdp.waitForSelector('[role="dialog"] input', { visible: true });
          await cdp.type('[role="dialog"] input', 'Mock');
          await cdp.waitForFn(
            `(() => {
              const txt = document.querySelector('[role="dialog"]')?.innerText || '';
              return /book|书|图书/i.test(txt) && /comic|漫画/i.test(txt) && /music|音乐/i.test(txt) && /video|影视|视频/i.test(txt);
            })()`,
            { timeoutMs: 8000, label: 'all 4 domain online quick actions shown' },
          );
          cdp.assertNoErrors('T1-F13-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F13-05',
      feature: 'F13',
      domain: 'ui',
      title: 'Browser: Clicking Comic online quick action in GlobalSearchModal opens online results in Comic Explore',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.member, '/music/library');
        try {
          await cdp.pressKey('k', { modifiers: 2 });
          await cdp.waitForSelector('[role="dialog"] input', { visible: true });
          await cdp.type('[role="dialog"] input', 'Naruto');
          await clickButtonMatching(cdp, [/在线漫画|online comic/i], {
            rootSelector: '[role="dialog"]',
          });
          await cdp.waitForFn(
            `location.pathname === '/comic/explore' && location.search.includes('scope=online') && new URLSearchParams(location.search).get('q') === 'Naruto' && document.body.innerText.includes('Mock Naruto')`,
            { timeoutMs: 12000, label: 'navigated and auto-searched online comic' },
          );
          cdp.assertNoErrors('T1-F13-05');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F14: Web UI Comic Online Detail & Reader (ui)
    // =======================================================================
    {
      id: 'T1-F14-01',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Online comic search -> click card -> online detail shows proxied cover & chapters',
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
          await cdp.waitForFn(
            `document.body.innerText.includes('Arrival') && document.body.innerText.includes('Departure')`,
            { timeoutMs: 10000, label: 'comic detail chapters rendered' },
          );
          const coverLoaded = await cdp.waitForFn(
            `[...document.querySelectorAll('img')].some((img) => img.src.includes('image-proxy') && img.complete && img.naturalWidth > 0)`,
            { timeoutMs: 10000, label: 'proxied cover image loaded' },
          );
          assert.equal(coverLoaded, true);
          cdp.assertNoErrors('T1-F14-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F14-02',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Online comic reader renders all chapter pages via image-proxy with naturalWidth > 0',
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
            `(() => {
              if (!location.pathname.includes('/comic/play/online')) return false;
              const imgs = [...document.querySelectorAll('img[alt^="Page "][src*="image-proxy"]')];
              return imgs.length >= 1 && imgs.every((i) => i.complete && i.naturalWidth > 0);
            })()`,
            { timeoutMs: 12000, label: 'comic reader proxied pages decoded' },
          );
          cdp.assertNoErrors('T1-F14-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F14-03',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Switching reading modes in online comic reader updates layout without broken images',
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
          for (const pat of [/条漫|webtoon/i, /双页|double/i, /单页|single/i]) {
            await clickButtonMatching(cdp, [pat], { rootSelector: '[role="dialog"]' });
          }
          const ok = await cdp.evalJs(
            `[...document.querySelectorAll('img[alt^="Page "][src*="image-proxy"]')].every((i) => i.complete && i.naturalWidth > 0)`,
          );
          assert.equal(ok, true);
          cdp.assertNoErrors('T1-F14-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F14-04',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: Adjusting zoom and clicking Next Chapter loads chapter 2 via image-proxy',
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
            { timeoutMs: 12000, label: 'comic reader chapter 1 mounted' },
          );
          await clickButtonMatching(cdp, [/下一话|下一章|next/i]);
          await cdp.waitForFn(
            `document.body.innerText.includes('Departure') || [...document.querySelectorAll('img[alt^="Page "][src*="image-proxy"]')].some((i) => i.src.includes('hash456') && i.naturalWidth > 0)`,
            { timeoutMs: 10000, label: 'chapter 2 loaded' },
          );
          cdp.assertNoErrors('T1-F14-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F14-05',
      feature: 'F14',
      domain: 'ui',
      title: 'Browser: WEBTOON mock chapter renders data-url images in webtoon mode with Referer proxy',
      async run(ctx) {
        await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const cdp = await openAuthenticatedPage(
          ctx.CdpClient,
          ctx.baseUrl,
          ctx.member,
          '/comic/library?scope=online&q=Tower',
        );
        try {
          await cdp.waitForFn(`document.body.innerText.includes('Tower of Mock')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/Tower of Mock/]);
          await clickButtonMatching(cdp, [/Ep\.1 Prologue/]);
          await cdp.waitForFn(
            `(() => {
              if (!location.pathname.includes('/comic/play/online')) return false;
              const imgs = [...document.querySelectorAll('img[alt^="Page "][src*="image-proxy"]')];
              return imgs.length >= 2 && imgs.every((i) => i.complete && i.naturalWidth > 0);
            })()`,
            { timeoutMs: 12000, label: 'WEBTOON 2 pages loaded via image-proxy' },
          );
          cdp.assertNoErrors('T1-F14-05');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F15: Web UI Music Online Player, Lyrics & Queue (ui)
    // =======================================================================
    {
      id: 'T1-F15-01',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: Playing online GDStudio track mounts PlayerBar with audio-proxy src and readyState>=2',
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
          await cdp.waitForFn(
            `(() => {
              const audio = document.querySelector('audio');
              return Boolean(audio && audio.src.includes('audio-proxy') && audio.readyState >= 2 && !audio.error);
            })()`,
            { timeoutMs: 12000, label: 'PlayerBar audio-proxy readyState>=2' },
          );
          cdp.assertNoErrors('T1-F15-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F15-02',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: PlayerBar artwork loads via cover-proxy with naturalWidth > 0',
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
          await cdp.waitForFn(
            `[...document.querySelectorAll('img')].some((img) => img.src.includes('cover-proxy') && img.complete && img.naturalWidth > 0)`,
            { timeoutMs: 12000, label: 'PlayerBar cover-proxy loaded' },
          );
          cdp.assertNoErrors('T1-F15-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F15-03',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: LyricsOverlay displays synced LRC lines and clicking a line seeks audio',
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
          await cdp.waitForFn(`Boolean(document.querySelector('audio')?.src.includes('audio-proxy'))`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/歌词|lyrics/i]);
          await cdp.waitForFn(
            `document.body.innerText.includes('First synced line') && document.body.innerText.includes('Second synced line')`,
            { timeoutMs: 10000, label: 'LyricsOverlay rendered synced lines' },
          );
          await clickButtonMatching(cdp, [/Second synced line/]);
          await cdp.waitForFn(`(document.querySelector('audio')?.currentTime || 0) >= 1.5`, {
            timeoutMs: 8000,
            label: 'clicking lyric line seeks audio',
          });
          cdp.assertNoErrors('T1-F15-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F15-04',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: QueueDrawer enqueues second online track and switches playback',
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
          await cdp.type('main input[type="text"], main input[type="search"]', 'Fragments');
          await cdp.pressKey('Enter');
          await cdp.waitForFn(`document.body.innerText.includes('Fragments Mock')`, { timeoutMs: 10000 });
          await clickButtonMatching(cdp, [/加入队列|加入|enqueue/i]);
          await clickButtonMatching(cdp, [/播放队列|队列|queue/i]);
          await cdp.waitForSelector('[role="dialog"]', { visible: true, timeoutMs: 8000 });
          await cdp.waitForFn(
            `Boolean(document.querySelector('[role="dialog"]')?.innerText.includes('Fragments Mock'))`,
            { timeoutMs: 8000, label: 'Fragments Mock rendered inside QueueDrawer' },
          );
          await clickButtonMatching(cdp, [/Fragments Mock/], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(
            `Boolean(document.querySelector('footer')?.innerText.includes('Fragments Mock')) && Boolean(document.querySelector('audio')?.src.includes('audio-proxy'))`,
            { timeoutMs: 10000, label: 'QueueDrawer track click switched PlayerBar playback to Fragments Mock' },
          );
          cdp.assertNoErrors('T1-F15-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F15-05',
      feature: 'F15',
      domain: 'ui',
      title: 'Browser: PlayerBar persists across Workspace route navigation (/music/library -> /comic)',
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
          await cdp.waitForFn(`Boolean(document.querySelector('audio')?.src.includes('audio-proxy'))`, {
            timeoutMs: 10000,
          });
          await clickButtonMatching(cdp, [/漫画|comic/i]);
          await cdp.waitForFn(
            `location.pathname.includes('/comic') && Boolean(document.querySelector('audio')?.src.includes('audio-proxy'))`,
            { timeoutMs: 10000, label: 'PlayerBar persisted across routes' },
          );
          cdp.assertNoErrors('T1-F15-05');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F16: Web UI Video Online Catalog & Player (ui)
    // =======================================================================
    {
      id: 'T1-F16-01',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Online video detail renders poster-proxy, play-line tabs, and episodes',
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
          await cdp.waitForFn(
            `document.body.innerText.includes('ikm3u8') && document.body.innerText.includes('第1集') && document.body.innerText.includes('第2集')`,
            { timeoutMs: 10000, label: 'video detail lines and episodes rendered' },
          );
          const posterOk = await cdp.waitForFn(
            `[...document.querySelectorAll('img')].some((i) => i.src.includes('poster-proxy') && i.complete && i.naturalWidth > 0)`,
            { timeoutMs: 10000, label: 'poster-proxy loaded' },
          );
          assert.equal(posterOk, true);
          cdp.assertNoErrors('T1-F16-01');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F16-02',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Playing 第1集 uses hls.js + hls-proxy for master/sub m3u8 and TS segments',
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
          const deadline = Date.now() + 10000;
          while (
            Date.now() < deadline &&
            !cdp.networkRequests.some((r) => r.url.includes('/api/v1/video/online/hls-proxy'))
          ) {
            await new Promise((r) => setTimeout(r, 80));
          }
          await cdp.waitForFn(
            `Boolean(document.querySelector('video') && !document.querySelector('video').error)`,
            { timeoutMs: 10000 },
          );
          const hlsSeen = cdp.networkRequests.some((r) => r.url.includes('/api/v1/video/online/hls-proxy'));
          assert.ok(hlsSeen, 'Expected hls-proxy requests in browser network log');
          cdp.assertNoErrors('T1-F16-02');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F16-03',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Switching to 第2集 in online video player fetches new m3u8 via hls-proxy',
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
          await clickButtonMatching(cdp, [/选集|episodes/i]);
          await clickButtonMatching(cdp, [/第2集/], { rootSelector: '[role="dialog"]' });
          const ep2Deadline = Date.now() + 10000;
          while (
            Date.now() < ep2Deadline &&
            !cdp.networkRequests.some((r) => r.url.includes('ep2'))
          ) {
            await new Promise((r) => setTimeout(r, 80));
          }
          await cdp.waitForFn(
            `Boolean(document.querySelector('video') && !document.querySelector('video').error)`,
            { timeoutMs: 10000 },
          );
          const ep2Seen = cdp.networkRequests.some((r) => r.url.includes('ep2'));
          assert.ok(ep2Seen, 'Expected ep2 hls-proxy request after episode switch');
          cdp.assertNoErrors('T1-F16-03');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F16-04',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Playing PeerTube mock video loads MP4 via stream-proxy with readyState >= 1',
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
          await cdp.waitForFn(
            `(() => {
              const v = document.querySelector('video');
              return Boolean(v && v.src.includes('stream-proxy') && v.readyState >= 1 && !v.error);
            })()`,
            { timeoutMs: 12000, label: 'PeerTube stream-proxy MP4 readyState>=1' },
          );
          cdp.assertNoErrors('T1-F16-04');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F16-05',
      feature: 'F16',
      domain: 'ui',
      title: 'Browser: Online video player HUD controls (mute, speed, back) work without exceptions',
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
          await cdp.waitForSelector('video', { visible: true });
          const wasMuted = await cdp.evalJs(`Boolean(document.querySelector('video')?.muted)`);
          await clickButtonMatching(cdp, [/静音|mute/i]);
          await cdp.waitForFn(
            `Boolean(document.querySelector('video')?.muted) !== ${JSON.stringify(wasMuted)}`,
            { timeoutMs: 5000, label: 'video mute state toggled' },
          );
          await clickButtonMatching(cdp, [/返回|back/i]);
          await cdp.waitForFn(`!location.pathname.includes('/play/')`, { timeoutMs: 8000 });
          cdp.assertNoErrors('T1-F16-05');
        } finally {
          await cdp.close();
        }
      },
    },

    // =======================================================================
    // F17: Upstream Resilience (core)
    // =======================================================================
    {
      id: 'T1-F17-01',
      feature: 'F17',
      domain: 'core',
      title: 'Upstream 502 error isolates failing source while returning healthy source results',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const comics = buildMockComicSources(ctx.mockBaseUrl);
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', [comics.xkcd, edges.error502]);
        const ids = imp.sources.map((s) => s.id);

        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'Strip', source_ids: ids },
          expectedStatus: 200,
        });
        const items = res.json.results ?? res.json.items ?? [];
        const errors = res.json.errors ?? [];
        assert.ok(items.some((i) => (i.title ?? i.name) === 'Mock XKCD Strip'));
        assert.ok(errors.length >= 1, 'Expected 502 source error reported in errors[]');
      },
    },
    {
      id: 'T1-F17-02',
      feature: 'F17',
      domain: 'core',
      title: 'Upstream delay/timeout returns bounded response with error while server stays responsive',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', edges.delayTimeout);
        const start = performance.now();
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'slow', source_ids: [imp.sources[0].id] },
          timeoutMs: 40000,
          expectedStatus: 200,
        });
        const elapsed = performance.now() - start;
        assert.ok(elapsed < 35000, `Expected bounded timeout, took ${Math.round(elapsed)}ms`);
        assert.ok((res.json.errors ?? []).length >= 1, 'Expected timeout error reported');

        const health = await ctx.member.failLoudlyRequest('GET', '/api/v1/system/capabilities', {
          expectedStatus: 200,
        });
        assert.ok(Array.isArray(health.json.modules));
      },
    },
    {
      id: 'T1-F17-03',
      feature: 'F17',
      domain: 'core',
      title: 'Malformed JSON upstream returns 200 with error captured in errors[] and no 500 panic',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', edges.malformedJson);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'broken', source_ids: [imp.sources[0].id] },
          expectedStatus: 200,
        });
        assert.equal((res.json.results ?? res.json.items ?? []).length, 0);
        assert.ok((res.json.errors ?? []).length >= 1);
      },
    },
    {
      id: 'T1-F17-04',
      feature: 'F17',
      domain: 'core',
      title: 'Search returning empty result set yields results: [] and errors: []',
      async run(ctx) {
        const comics = await ensureComicMocks(ctx.member, ctx.mockBaseUrl);
        const res = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/search', {
          body: { keyword: 'NonExistentXYZ', source_ids: [comics.mangadex.id] },
          expectedStatus: 200,
        });
        assert.deepEqual(res.json.results ?? res.json.items, []);
        assert.deepEqual(res.json.errors, []);
      },
    },
    {
      id: 'T1-F17-05',
      feature: 'F17',
      domain: 'core',
      title: 'Contract auth password_login persists session cookie in runtime_state for /online/pages',
      async run(ctx) {
        await clearDomainSources(ctx.member, 'comic');
        const edges = buildEdgeMockSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'comic', edges.cookieGated);
        const srcId = imp.sources[0].id;

        const loginRes = await ctx.member.failLoudlyRequest(
          'POST',
          `/api/v1/plugins/${srcId}/auth`,
          {
            body: { action: 'password_login', username: 'alice', password: 'secret' },
            expectedStatus: 200,
          },
        );
        assert.equal(loginRes.json.ok, true);
        assert.ok(loginRes.json.source.cookie_hosts.length >= 1);

        await resetMockRequests(ctx.mockBaseUrl);
        const pagesRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/online/pages', {
          body: {
            source_id: srcId,
            chapter_url: `${ctx.mockBaseUrl}/edge/gated/comic-pages`,
          },
          expectedStatus: 200,
        });
        assert.equal(pagesRes.json.pages.length, 1);
        assert.ok(pagesRes.json.pages[0].image_url.includes('/comic/xkcd/strip.png'));

        const reqs = await getMockRequests(ctx.mockBaseUrl);
        const gatedReq = reqs.find((r) => r.path === '/edge/gated/comic-pages');
        assert.ok(gatedReq?.headers.cookie?.includes('mock_sess=valid_cookie_42'));
      },
    },

    // =======================================================================
    // F18: Non-Regression (nonreg)
    // =======================================================================
    {
      id: 'T1-F18-01',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Local library non-regression: upload, list, and stream/read across comic, music, video, book',
      async run(ctx) {
        // 1. Comic CBZ upload, per-user pool isolation, binding & read
        const cbzBuf = buildMinimalZip([{ name: '001.png', data: MOCK_PNG_BYTES }]);
        const comicForm = buildMultipartForm([
          { filename: 'nonreg_comic.cbz', contentType: 'application/zip', data: cbzBuf },
        ]);
        const upComic = await ctx.admin.failLoudlyRequest('POST', '/api/v1/comic/upload', {
          headers: { 'Content-Type': comicForm.contentType },
          body: comicForm.body,
          expectedStatus: 201,
        });
        assert.ok(upComic.json.uploaded.length === 1);
        const uploadedSeriesId = upComic.json.uploaded[0].series_id;
        const adminComicSeries = (
          await ctx.admin.failLoudlyRequest('GET', '/api/v1/comic/series', { expectedStatus: 200 })
        ).json;
        assert.ok(adminComicSeries.some((s) => s.id === uploadedSeriesId));
        await ctx.member.failLoudlyRequest('POST', '/api/v1/comic/bindings', {
          body: { item_ids: [uploadedSeriesId] },
          expectedStatus: 200,
        });
        const comicSeries = (
          await ctx.member.failLoudlyRequest('GET', '/api/v1/comic/series', { expectedStatus: 200 })
        ).json;
        assert.ok(comicSeries.some((s) => s.id === uploadedSeriesId));

        // 2. Music MP3 upload, binding & stream
        const musicForm = buildMultipartForm([
          { filename: 'nonreg_track.mp3', contentType: 'audio/mpeg', data: MOCK_MP3_BYTES },
        ]);
        const upMusic = await ctx.admin.failLoudlyRequest('POST', '/api/v1/music/upload', {
          headers: { 'Content-Type': musicForm.contentType },
          body: musicForm.body,
          expectedStatus: 201,
        });
        const uploadedTrackId =
          upMusic.json?.uploaded_tracks?.[0]?.id ||
          upMusic.json?.tracks?.[0]?.id ||
          upMusic.json?.uploaded?.[0]?.id;
        assert.ok(uploadedTrackId, 'Expected uploaded track id from /api/v1/music/upload');
        await ctx.member.failLoudlyRequest('POST', '/api/v1/music/bindings', {
          body: { item_ids: [uploadedTrackId] },
          expectedStatus: 200,
        });
        const tracksRes = (
          await ctx.member.failLoudlyRequest('GET', '/api/v1/music/tracks', { expectedStatus: 200 })
        ).json;
        assert.ok(tracksRes.items.some((t) => t.id === uploadedTrackId));
        const streamTrack = await ctx.member.failLoudlyRequest(
          'GET',
          `/api/v1/music/tracks/${uploadedTrackId}/stream`,
          { expectedStatus: 200 },
        );
        assertMp3(streamTrack.buffer, 'local music stream');

        // 3. Video MP4 upload, binding & stream
        const videoForm = buildMultipartForm([
          { filename: 'nonreg_video.mp4', contentType: 'video/mp4', data: MOCK_MP4_BYTES },
        ]);
        const upVideo = await ctx.admin.failLoudlyRequest('POST', '/api/v1/video/upload', {
          headers: { 'Content-Type': videoForm.contentType },
          body: videoForm.body,
          expectedStatus: 201,
        });
        const uploadedVideoId =
          upVideo.json?.uploaded_videos?.[0]?.id ||
          upVideo.json?.videos?.[0]?.id ||
          upVideo.json?.uploaded?.[0]?.id;
        assert.ok(uploadedVideoId, 'Expected uploaded video id from /api/v1/video/upload');
        await ctx.member.failLoudlyRequest('POST', '/api/v1/video/bindings', {
          body: { item_ids: [uploadedVideoId] },
          expectedStatus: 200,
        });
        const videos = (
          await ctx.member.failLoudlyRequest('GET', '/api/v1/video/videos', { expectedStatus: 200 })
        ).json;
        assert.ok(videos.some((v) => v.id === uploadedVideoId));
        const streamVid = await ctx.member.failLoudlyRequest(
          'GET',
          `/api/v1/video/videos/${uploadedVideoId}/stream`,
          { expectedStatus: 200 },
        );
        assertMp4(streamVid.buffer, 'local video stream');

        // 4. Book TXT upload, binding & read chapter
        const txtContent = Buffer.from('Chapter 1\n\nHello xmedia non-regression book.', 'utf8');
        const bookForm = buildMultipartForm([
          { filename: 'nonreg_book.txt', contentType: 'text/plain', data: txtContent },
        ]);
        const upBook = await ctx.admin.failLoudlyRequest('POST', '/api/v1/book/books/upload', {
          headers: { 'Content-Type': bookForm.contentType },
          body: bookForm.body,
          expectedStatus: 201,
        });
        const uploadedBookId = upBook.json?.uploaded?.[0]?.id;
        assert.ok(uploadedBookId, 'Expected uploaded book id from /api/v1/book/books/upload');
        await ctx.member.failLoudlyRequest('POST', '/api/v1/book/bindings', {
          body: { item_ids: [uploadedBookId] },
          expectedStatus: 200,
        });
        const booksRes = (
          await ctx.member.failLoudlyRequest('GET', '/api/v1/book/books', { expectedStatus: 200 })
        ).json;
        assert.ok(booksRes.items.some((b) => b.id === uploadedBookId));
      },
    },
    {
      id: 'T1-F18-02',
      feature: 'F18',
      domain: 'nonreg',
      title: 'xmedia-book online non-regression: import, search, book-info, toc, content, cover-proxy',
      async run(ctx) {
        const books = buildMockBookSources(ctx.mockBaseUrl);
        const imp = await importSources(ctx.member, 'book', books.basicBook);
        const srcId = imp.sources[0].id;

        const searchRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/book/online/search', {
          body: { keyword: 'Tower', source_ids: [srcId], page: 1 },
          expectedStatus: 200,
        });
        assert.ok(searchRes.json.items.length >= 1);
        const bookUrl = searchRes.json.items[0].book.book_url;

        const infoRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/book/online/book-info', {
          body: { source_id: srcId, book_url: bookUrl },
          expectedStatus: 200,
        });
        assert.equal(infoRes.json.detail.name, 'Tower of Mock');

        const tocRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/book/online/toc', {
          body: { source_id: srcId, toc_url: bookUrl },
          expectedStatus: 200,
        });
        assert.ok(tocRes.json.chapters.length >= 2);

        const contentRes = await ctx.member.failLoudlyRequest('POST', '/api/v1/book/online/content', {
          body: { source_id: srcId, chapter_url: tocRes.json.chapters[0].url ?? tocRes.json.chapters[0].chapter_url },
          expectedStatus: 200,
        });
        const contentText = contentRes.json.content.content ?? contentRes.json.content.text;
        assert.equal(typeof contentText, 'string');

        const coverRes = await ctx.member.failLoudlyRequest('GET', '/api/v1/book/online/cover-proxy', {
          query: { url: `${ctx.mockBaseUrl}/comic/xkcd/strip.png` },
          expectedStatus: 200,
        });
        assertPng(coverRes.buffer, 'xmedia-book cover-proxy');
      },
    },
    {
      id: 'T1-F18-03',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Legacy OPDS (/opds/book/v1.2, /opds/comic/v1.2) and OpenSubsonic (/rest/ping.view) stay green',
      async run(ctx) {
        const keyClient = ctx.admin.withAuthMode('api_key');
        const opdsBook = await keyClient.failLoudlyRequest('GET', '/opds/book/v1.2', {
          expectedStatus: 200,
        });
        assert.ok(opdsBook.text.includes('<feed') && opdsBook.text.includes('xmlns'));

        const opdsComic = await keyClient.failLoudlyRequest('GET', '/opds/comic/v1.2', {
          expectedStatus: 200,
        });
        assert.ok(opdsComic.text.includes('<feed'));

        const ping = await ctx.admin.failLoudlyRequest('GET', '/rest/ping.view', {
          authMode: 'none',
          query: { apiKey: ctx.admin.apiKey, f: 'json' },
          expectedStatus: 200,
        });
        assert.equal(ping.json['subsonic-response']?.status, 'ok');
      },
    },
    {
      id: 'T1-F18-04',
      feature: 'F18',
      domain: 'nonreg',
      title: 'Gateway system capabilities & overview expose all 4 domains; optional cargo test gate',
      async run(ctx) {
        const cap = await ctx.member.failLoudlyRequest('GET', '/api/v1/system/capabilities', {
          authMode: 'none',
          expectedStatus: 200,
        });
        assert.deepEqual([...cap.json.modules].sort(), ['book', 'comic', 'music', 'video']);

        const overview = await ctx.admin.failLoudlyRequest('GET', '/api/v1/system/overview', {
          expectedStatus: 200,
        });
        assert.equal(overview.json.domains.length, 4);

        if (process.env.XMEDIA_E2E_RUN_BUILD_GATES === '1') {
          await execFileAsync('cargo', ['test', '--workspace'], {
            cwd: REPO_ROOT,
            timeout: 300000,
          });
        }
      },
    },
    {
      id: 'T1-F18-05',
      feature: 'F18',
      domain: 'nonreg',
      title: 'SPA static HTML, hashed immutable assets, deep-link fallback, and API/OPDS 404 exclusions',
      async run(ctx) {
        const rootRes = await ctx.admin.failLoudlyRequest('GET', '/', {
          authMode: 'none',
          expectedStatus: 200,
        });
        assert.ok((rootRes.headers.get('content-type') || '').includes('text/html'));
        assert.ok(rootRes.text.includes('<div id="app">'));
        assert.ok(rootRes.headers.get('content-security-policy'));

        const scriptMatch = rootRes.text.match(/src="(\/assets\/[^"]+\.js)"/);
        assert.ok(scriptMatch, 'Missing Vite JS bundle script tag in index.html');
        const assetRes = await ctx.admin.failLoudlyRequest('GET', scriptMatch[1], {
          authMode: 'none',
          expectedStatus: 200,
        });
        assert.ok((assetRes.headers.get('cache-control') || '').includes('immutable'));

        const spaDeep = await ctx.admin.failLoudlyRequest('GET', '/comic/library', {
          authMode: 'none',
          expectedStatus: 200,
        });
        assert.ok(spaDeep.text.includes('<div id="app">'));

        for (const missingPath of ['/_app/health', '/api/nonexistent', '/opds/nonexistent', '/rest/nonexistent/deep']) {
          const miss = await ctx.admin.request('GET', missingPath, { authMode: 'none' });
          assert.equal(miss.status, 404, `${missingPath} must return 404, not SPA HTML`);
        }
        const restMiss = await ctx.admin.request('GET', '/rest/nonexistent', { authMode: 'none' });
        assert.ok(
          !restMiss.text.includes('<div id="app">'),
          '/rest/nonexistent must return OpenSubsonic error response, not SPA HTML',
        );

        if (process.env.XMEDIA_E2E_RUN_BUILD_GATES === '1') {
          await execFileAsync('pnpm', ['--dir', 'web', 'run', 'typecheck'], {
            cwd: REPO_ROOT,
            timeout: 180000,
          });
          await execFileAsync('pnpm', ['--dir', 'web', 'run', 'build'], {
            cwd: REPO_ROOT,
            timeout: 180000,
          });
        }
      },
    },
    // =======================================================================
    // F19: xmedia-app (--headless-gateway) Security, Fonts & Mobile Navigation E2E
    // =======================================================================
    {
      id: 'T1-F19-03',
      feature: 'F19',
      domain: 'nonreg',
      sut: 'standalone',
      title: 'xmedia-app --headless-gateway enforces session ACL, encrypts repositories.json, proxies OPDS-PSE & sniffs image magic bytes',
      async run(ctx) {
        const opdsPort = await allocateFreePort('127.0.0.1');
        const expectedAuth = `Basic ${Buffer.from('opds_reader:UltraSecretOpdsPass!').toString('base64')}`;
        const opdsBaseUrl = `http://127.0.0.1:${opdsPort}`;

        const opdsServer = http.createServer((req, res) => {
          if (req.headers.authorization !== expectedAuth) {
            res.writeHead(401, { 'WWW-Authenticate': 'Basic realm="OPDS"' });
            res.end('Unauthorized');
            return;
          }
          const reqUrl = new URL(req.url || '/', opdsBaseUrl);
          if (reqUrl.pathname === '/opds') {
            res.writeHead(200, { 'Content-Type': 'application/atom+xml;profile=opds-catalog' });
            res.end(`<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opds="http://opds-spec.org/2010/catalog" xmlns:pse="http://vaemendis.net/opds-pse/ns">
  <id>urn:xmedia:e2e:opds</id>
  <title>Mock Protected OPDS</title>
  <updated>2026-01-01T00:00:00Z</updated>
  <entry>
    <id>urn:xmedia:e2e:comic:1</id>
    <title>Protected PSE Comic</title>
    <updated>2026-01-01T00:00:00Z</updated>
    <link rel="http://opds-spec.org/image" type="image/png" href="/cover.png" />
    <link rel="http://vaemendis.net/opds-pse/stream" type="image/jpeg" href="/pse/{pageNumber}?maxWidth={maxWidth}" pse:count="18" />
  </entry>
</feed>`);
            return;
          }
          if (reqUrl.pathname === '/cover.png') {
            res.writeHead(200, { 'Content-Type': 'image/png' });
            res.end(MOCK_PNG_BYTES);
            return;
          }
          if (reqUrl.pathname === '/pse/4' && reqUrl.searchParams.get('maxWidth') === '1200') {
            res.writeHead(200, { 'Content-Type': 'image/jpeg' });
            res.end(MOCK_JPEG_BYTES);
            return;
          }
          if (reqUrl.pathname === '/disguised-svg.png') {
            res.writeHead(200, { 'Content-Type': 'image/png' });
            res.end('<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>');
            return;
          }
          res.writeHead(404);
          res.end('Not Found');
        });
        await new Promise((resolve) => opdsServer.listen(opdsPort, '127.0.0.1', resolve));

        const appMgr = new StandaloneGatewayManager({ keepTmp: ctx.keepTmp });
        try {
          const gwUrl = await appMgr.start();
          const gwParsed = new URL(gwUrl);

          // 1. Health check works, while DNS-rebinding Host and cross-origin headers return 403.
          const health = await rawHttpRequest(gwUrl, 'GET', '/_app/health');
          assert.equal(health.status, 200);
          assert.equal(health.json?.mode, 'standalone');

          const rebindRes = await rawHttpRequest(gwUrl, 'GET', '/_app/health', {
            headers: { Host: `attacker.example:${gwParsed.port}` },
          });
          assert.equal(rebindRes.status, 403);

          const csrfOriginRes = await rawHttpRequest(gwUrl, 'POST', '/_app/auto-session', {
            headers: {
              Origin: 'https://attacker.example',
              'X-XMedia-App': 'standalone',
            },
          });
          assert.equal(csrfOriginRes.status, 403);

          const csrfFetchSiteRes = await rawHttpRequest(gwUrl, 'POST', '/_app/auto-session', {
            headers: {
              'Sec-Fetch-Site': 'cross-site',
              'X-XMedia-App': 'standalone',
            },
          });
          assert.equal(csrfFetchSiteRes.status, 403);

          // 2. Protected /_app/* routes reject unauthenticated callers with 401.
          const unauthSources = await rawHttpRequest(gwUrl, 'GET', '/_app/repositories');
          assert.equal(unauthSources.status, 401);
          const unauthIcon = await rawHttpRequest(gwUrl, 'PUT', '/_app/icon', {
            body: { icon: 'obsidian' },
          });
          assert.equal(unauthIcon.status, 401);

          // 3. POST /_app/auto-session requires X-XMedia-App: standalone and sets HttpOnly xmedia_token cookie.
          const noHeaderSession = await rawHttpRequest(gwUrl, 'POST', '/_app/auto-session');
          assert.equal(noHeaderSession.status, 403);

          const autoSession = await rawHttpRequest(gwUrl, 'POST', '/_app/auto-session', {
            headers: {
              Origin: gwUrl,
              'Sec-Fetch-Site': 'same-origin',
              'X-XMedia-App': 'standalone',
            },
          });
          assert.equal(autoSession.status, 200);
          const sessionCookie = extractSetCookiePair(autoSession.rawSetCookies, 'xmedia_token');
          assert.ok(sessionCookie, 'Expected Set-Cookie for xmedia_token');
          assert.ok(sessionCookie.raw.includes('HttpOnly') && sessionCookie.raw.includes('SameSite=Strict'));

          const cookieHeaders = { Cookie: `xmedia_token=${sessionCookie.value}` };

          // 4. Authenticated PUT /_app/icon & POST /_app/repositories succeed, and secrets are encrypted at rest.
          const setIcon = await rawHttpRequest(gwUrl, 'PUT', '/_app/icon', {
            headers: cookieHeaders,
            body: { icon: 'obsidian' },
          });
          assert.equal(setIcon.status, 200);
          assert.equal(setIcon.json?.icon, 'obsidian');

          const createSource = await rawHttpRequest(gwUrl, 'POST', '/_app/repositories', {
            headers: cookieHeaders,
            body: {
              name: 'Protected OPDS',
              protocol: 'opds',
              url: `${opdsBaseUrl}/opds`,
              username: 'opds_reader',
              password: 'UltraSecretOpdsPass!',
            },
          });
          assert.equal(createSource.status, 201);
          const sourceId = createSource.json?.repository?.id;
          assert.ok(sourceId);

          const sourcesFilePath = path.join(appMgr.dataDir, 'repositories.json');
          const rawSourcesJson = readFileSync(sourcesFilePath, 'utf8');
          assert.ok(
            !rawSourcesJson.includes('UltraSecretOpdsPass!'),
            'repositories.json must never store plaintext password',
          );
          const parsedDiskSources = JSON.parse(rawSourcesJson);
          assert.ok(
            String(parsedDiskSources.repositories?.[0]?.password || '').startsWith('enc:v1:'),
            'Expected AES-256-GCM enc:v1: encrypted password on disk',
          );
          if (process.platform !== 'win32') {
            const mode = statSync(sourcesFilePath).mode & 0o777;
            assert.equal(mode, 0o600, `Expected repositories.json mode 0600, got 0${mode.toString(8)}`);
          }

          // 5. Browse OPDS -> verify pse_stream_url is proxied through /_app/opds/{id}/proxy-image and streams page 4.
          const browseRes = await rawHttpRequest(
            gwUrl,
            'GET',
            `/_app/opds/${encodeURIComponent(sourceId)}/browse`,
            { headers: cookieHeaders },
          );
          assert.equal(browseRes.status, 200);
          const entry = browseRes.json?.entries?.[0];
          assert.ok(entry, 'Expected OPDS entry');
          assert.ok(
            entry.pse_stream_url?.startsWith(`/_app/opds/${sourceId}/proxy-image?url=`),
            `Expected pse_stream_url to route through local OPDS proxy, got: ${entry.pse_stream_url}`,
          );
          assert.ok(
            entry.pse_stream_url.includes('{pageNumber}') && entry.pse_stream_url.includes('{maxWidth}'),
            `Expected unescaped template placeholders in pse_stream_url: ${entry.pse_stream_url}`,
          );

          const page4Path = entry.pse_stream_url
            .replace('{pageNumber}', '4')
            .replace('{maxWidth}', '1200');
          const page4Res = await rawHttpRequest(gwUrl, 'GET', page4Path, {
            headers: cookieHeaders,
          });
          assert.equal(page4Res.status, 200);
          assertJpeg(page4Res.buffer);
          assert.ok(String(page4Res.headers['content-security-policy'] || '').includes('sandbox'));

          // 6. SVG payload disguised with Content-Type: image/png is rejected via magic-byte sniffing (415).
          const disguisedRes = await rawHttpRequest(
            gwUrl,
            'GET',
            `/_app/opds/${encodeURIComponent(sourceId)}/proxy-image?url=${encodeURIComponent(`${opdsBaseUrl}/disguised-svg.png`)}`,
            { headers: cookieHeaders },
          );
          assert.equal(disguisedRes.status, 415, 'SVG disguised as image/png must be rejected with 415');
        } finally {
          await appMgr.cleanup();
          await new Promise((resolve) => opdsServer.close(resolve));
        }
      },
    },
    {
      id: 'T1-F19-05',
      feature: 'F19',
      domain: 'ui',
      sut: 'standalone',
      title: 'Browser: xmedia-app --headless-gateway auto-session bootstrap, workspace shell & remote OPDS/Subsonic UI',
      async run(ctx) {
        const opdsPort = await allocateFreePort('127.0.0.1');
        const opdsBaseUrl = `http://127.0.0.1:${opdsPort}`;
        const opdsServer = http.createServer((req, res) => {
          const reqUrl = new URL(req.url || '/', opdsBaseUrl);
          if (reqUrl.pathname === '/opds') {
            res.writeHead(200, { 'Content-Type': 'application/atom+xml;profile=opds-catalog' });
            res.end(`<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>urn:xmedia:e2e:standalone-ui</id>
  <title>Standalone Browser OPDS</title>
  <updated>2026-01-01T00:00:00Z</updated>
  <entry>
    <id>urn:xmedia:e2e:book:nebula</id>
    <title>Nebula Chronicles</title>
    <author><name>Nova Writer</name></author>
    <updated>2026-01-01T00:00:00Z</updated>
    <link rel="http://opds-spec.org/acquisition" type="text/plain" href="/nebula.txt" />
  </entry>
</feed>`);
            return;
          }
          if (reqUrl.pathname === '/nebula.txt') {
            res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8' });
            res.end('Chapter 1\n\nNebula Chronicles standalone import content.');
            return;
          }
          res.writeHead(404);
          res.end('Not Found');
        });
        await new Promise((resolve) => opdsServer.listen(opdsPort, '127.0.0.1', resolve));

        const appMgr = new StandaloneGatewayManager({ keepTmp: ctx.keepTmp });
        let cdp = null;
        try {
          const gwUrl = await appMgr.start({ webDir: ctx.webDir, requireWebUi: true });

          // Seed a remote OPDS source on the standalone gateway
          const seedSession = await rawHttpRequest(gwUrl, 'POST', '/_app/auto-session', {
            headers: {
              Origin: gwUrl,
              'Sec-Fetch-Site': 'same-origin',
              'X-XMedia-App': 'standalone',
            },
          });
          assert.equal(seedSession.status, 200);
          const seedCookie = extractSetCookiePair(seedSession.rawSetCookies, 'xmedia_token');
          assert.ok(seedCookie);
          const createSource = await rawHttpRequest(gwUrl, 'POST', '/_app/repositories', {
            headers: { Cookie: `xmedia_token=${seedCookie.value}` },
            body: {
              name: 'Browser OPDS Feed',
              protocol: 'opds',
              url: `${opdsBaseUrl}/opds`,
            },
          });
          assert.equal(createSource.status, 201);
          const completeOnboarding = await rawHttpRequest(gwUrl, 'POST', '/_app/onboarding/complete', {
            headers: {
              Cookie: `xmedia_token=${seedCookie.value}`,
              Origin: gwUrl,
              'Sec-Fetch-Site': 'same-origin',
              'X-XMedia-App': 'standalone',
            },
            body: {},
          });
          assert.equal(completeOnboarding.status, 200);

          // Launch clean Chromium profile (zero pre-injected cookies/JWT) to test real auto-session bootstrap
          cdp = new ctx.CdpClient({
            allowedErrorUrls: [
              ...DEFAULT_ALLOWED_ERROR_PATTERNS,
              /\/api\/v1\/auth\/me(?:$|\?)/,
              /\/_app\/icon(?:$|\?)/,
            ],
          });
          await cdp.launch();
          await cdp.goto(`${gwUrl}/book/settings/repositories`);

          await cdp.waitForFn(
            `!location.pathname.includes('/login') && !location.pathname.includes('/setup') && Boolean(document.querySelector('#repositories-section')?.innerText.includes('Browser OPDS Feed'))`,
            { timeoutMs: 12000, label: 'standalone auto-session bootstrapped and rendered Browser OPDS Feed card' },
          );

          assert.ok(
            cdp.networkResponses.some((r) => r.url.includes('/_app/health') && r.status === 200),
            'Expected GET /_app/health 200 during standalone bootstrap',
          );
          assert.ok(
            cdp.networkResponses.some((r) => r.url.includes('/_app/auto-session') && r.status === 200),
            'Expected POST /_app/auto-session 200 during standalone bootstrap',
          );

          // Click "Open in Library" on the OPDS source card to browse the feed in Explore
          await clickButtonMatching(cdp, [/库|浏览|打开|library|browse|open/i], {
            rootSelector: '#repositories-section',
          });

          await cdp.waitForFn(
            `location.pathname === '/book/explore' && location.search.includes('scope=remote') && document.body.innerText.includes('Nebula Chronicles')`,
            { timeoutMs: 12000, label: 'RemoteOpdsBrowser rendered Nebula Chronicles entry' },
          );

          // Open the entry and import its download from the OPDS details sheet.
          await clickButtonMatching(cdp, [/Nebula Chronicles/], { rootSelector: 'main' });
          await clickButtonMatching(cdp, [/导入|下载|import/i], {
            rootSelector: '[data-slot="sheet-content"]',
          });
          const importDeadline = Date.now() + 10000;
          while (
            Date.now() < importDeadline &&
            !cdp.networkResponses.some((r) => r.url.includes('/_app/opds/') && r.url.includes('/import') && r.status === 201)
          ) {
            await new Promise((r) => setTimeout(r, 80));
          }
          assert.ok(
            cdp.networkResponses.some((r) => r.url.includes('/_app/opds/') && r.url.includes('/import') && r.status === 201),
            'Expected 201 from POST /_app/opds/{id}/import via LocalMediaImporter',
          );

          // Also verify Subsonic remote server settings section renders cleanly
          await cdp.goto(`${gwUrl}/music/settings/repositories`);
          await cdp.waitForFn(
            `Boolean(document.querySelector('#repositories-section'))`,
            { timeoutMs: 10000, label: 'music Subsonic #repositories-section rendered' },
          );

          cdp.assertNoErrors('T1-F19-05');
        } finally {
          if (cdp) await cdp.close();
          await appMgr.cleanup();
          await new Promise((resolve) => opdsServer.close(resolve));
        }
      },
    },
    {
      id: 'T1-F19-06',
      feature: 'F19',
      domain: 'ui',
      title: 'Custom fonts API upload/list/file/delete, ui_font & book.font_family persistence, and AppearanceSettingsPanel UI',
      async run(ctx) {
        const ttfBuf = buildMinimalE2eTtf('XMedia Custom Sans');
        const meInitial = (
          await ctx.admin.failLoudlyRequest('GET', '/api/v1/auth/me', { expectedStatus: 200 })
        ).json;
        const savedPrefs = meInitial.preferences;
        let uploadedFontId = null;
        let cdp = null;

        try {
          // 1. Disguised non-font payload with .ttf extension must be rejected by magic-byte sniffing.
          const badForm = buildMultipartForm([
            {
              filename: 'disguised.ttf',
              contentType: 'font/ttf',
              data: Buffer.from('<!doctype html><html><body>not a font</body></html>', 'utf8'),
            },
          ]);
          const badRes = await ctx.admin.request('POST', '/api/v1/fonts', {
            headers: { 'Content-Type': badForm.contentType },
            body: badForm.body,
          });
          if (badRes.status === 404 || badRes.status === 405) {
            throw new SutEndpointMissingError('POST', '/api/v1/fonts', badRes.status, badRes.text);
          }
          assert.ok(
            badRes.status >= 400 && badRes.status < 500,
            `Expected 4xx rejecting disguised non-font upload, got ${badRes.status}`,
          );

          // 2. Upload valid TrueType font -> 201 CustomFontDto[] with parsed family name.
          const goodForm = buildMultipartForm([
            {
              filename: 'XMediaCustomSans.ttf',
              contentType: 'font/ttf',
              data: ttfBuf,
            },
          ]);
          const uploadRes = await ctx.admin.failLoudlyRequest('POST', '/api/v1/fonts', {
            headers: { 'Content-Type': goodForm.contentType },
            body: goodForm.body,
            expectedStatus: 201,
          });
          assert.ok(
            Array.isArray(uploadRes.json) && uploadRes.json.length === 1,
            'Expected 1 uploaded CustomFontDto',
          );
          const fontDto = uploadRes.json[0];
          uploadedFontId = fontDto.id;
          assert.ok(uploadedFontId, 'Expected non-empty font id');
          assert.equal(fontDto.name, 'XMedia Custom Sans');
          assert.equal(fontDto.format, 'ttf');
          assert.equal(fontDto.css_format, 'truetype');
          assert.equal(fontDto.mime_type, 'font/ttf');
          assert.equal(fontDto.size_bytes, ttfBuf.length);

          // 3. List & binary file stream roundtrip.
          const listRes = await ctx.admin.failLoudlyRequest('GET', '/api/v1/fonts', {
            expectedStatus: 200,
          });
          assert.ok(
            Array.isArray(listRes.json) && listRes.json.some((f) => f.id === uploadedFontId),
            'GET /api/v1/fonts should list uploaded font',
          );

          const fileRes = await ctx.admin.failLoudlyRequest(
            'GET',
            `/api/v1/fonts/${encodeURIComponent(uploadedFontId)}/file`,
            { expectedStatus: 200 },
          );
          assert.ok(
            String(fileRes.headers.get('content-type') || '').includes('font/ttf'),
            `Expected font/ttf Content-Type, got ${fileRes.headers.get('content-type')}`,
          );
          assert.ok(
            String(fileRes.headers.get('x-content-type-options') || '')
              .toLowerCase()
              .includes('nosniff'),
            'Expected X-Content-Type-Options: nosniff on font file stream',
          );
          assert.ok(fileRes.buffer.equals(ttfBuf), 'Downloaded font bytes must match uploaded TTF');

          // 4. Persist ui_font & book.font_family on /api/v1/auth/preferences.
          const fontSpec = `font:${uploadedFontId}`;
          await ctx.admin.failLoudlyRequest('PUT', '/api/v1/auth/preferences', {
            body: {
              ...savedPrefs,
              // Leave room for the full 1280px panel beside the collapsed rail.
              show_sidebar_labels: false,
              ui_font: fontSpec,
              book: {
                ...savedPrefs.book,
                font_family: fontSpec,
              },
            },
            expectedStatus: 200,
          });
          const meAfter = (
            await ctx.admin.failLoudlyRequest('GET', '/api/v1/auth/me', { expectedStatus: 200 })
          ).json;
          assert.equal(meAfter.preferences.ui_font, fontSpec);
          assert.equal(meAfter.preferences.book.font_family, fontSpec);

          // 5. Browser verification: AppearanceSettingsPanel & DomainSettingsView UI + max-w-7xl alignment.
          cdp = await openAuthenticatedPage(
            ctx.CdpClient,
            ctx.baseUrl,
            ctx.admin,
            '/settings/appearance',
          );
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 1440,
            height: 900,
            deviceScaleFactor: 1,
            mobile: false,
          });

          const expectedCssFamily = `xmedia-font-${uploadedFontId}`;
          await cdp.waitForFn(
            `(() => {
              const sec = document.querySelector('[data-appearance-ui-font]');
              const chip = document.querySelector('[data-uploaded-font-id=${JSON.stringify(uploadedFontId)}]');
              const styleTag = document.getElementById('xmedia-custom-fonts');
              const bodyFont = getComputedStyle(document.body).fontFamily || '';
              return Boolean(
                sec &&
                chip &&
                styleTag &&
                styleTag.textContent.includes(${JSON.stringify(expectedCssFamily)}) &&
                bodyFont.includes(${JSON.stringify(expectedCssFamily)})
              );
            })()`,
            { timeoutMs: 12000, label: 'AppearanceSettingsPanel custom font injected and applied to body' },
          );

          const appearanceWidth = await cdp.evalJs(
            `Math.round(document.querySelector('main .max-w-7xl')?.getBoundingClientRect().width || 0)`,
          );
          assert.equal(appearanceWidth, 1280, 'Expected /settings/appearance container width 1280px at 1440x900');

          // Apply a local font family directly via the unified FontPickerField dropdown combobox, then switch back via chip.
          await cdp.click('[data-appearance-ui-font] [data-font-picker] button[role="combobox"]');
          const fontPopup = '[data-slot="popover-content"]';
          await cdp.waitForSelector(fontPopup + ' input', { visible: true, timeoutMs: 5000 });
          await cdp.type(fontPopup + ' input', 'LXGW WenKai Mono');
          await clickButtonMatching(cdp, [/LXGW WenKai Mono/], { rootSelector: fontPopup });
          await cdp.waitForFn(
            `getComputedStyle(document.body).fontFamily.includes('LXGW WenKai Mono')`,
            { timeoutMs: 8000, label: 'Dropdown local font family applied to body' },
          );

          await cdp.click(
            `[data-appearance-ui-font] [data-uploaded-font-id=${JSON.stringify(uploadedFontId)}] > button:first-child`,
          );
          await cdp.waitForFn(
            `getComputedStyle(document.body).fontFamily.includes(${JSON.stringify(expectedCssFamily)})`,
            { timeoutMs: 8000, label: 'Uploaded font chip re-selected' },
          );

          // Navigate to /book/settings and verify max-w-7xl alignment + FontPickerField in Book preferences.
          await cdp.goto(`${ctx.baseUrl}/book/settings`);
          await cdp.click('#book [data-settings-section="text"] button[aria-expanded]');
          await cdp.waitForFn(
            `Boolean(document.querySelector('#book [data-font-picker] [data-uploaded-font-id=${JSON.stringify(uploadedFontId)}]'))`,
            { timeoutMs: 10000, label: '/book/settings rendered FontPickerField with uploaded font' },
          );
          const bookSettingsWidth = await cdp.evalJs(
            `Math.round(document.querySelector('main .max-w-7xl')?.getBoundingClientRect().width || 0)`,
          );
          assert.equal(bookSettingsWidth, 1280, 'Expected /book/settings container width 1280px at 1440x900');

          // Delete uploaded font via UI chip remove button -> resets active ui_font and deletes on server.
          await cdp.goto(`${ctx.baseUrl}/settings/appearance`);
          await cdp.waitForSelector(
            `[data-appearance-ui-font] [data-delete-font-id=${JSON.stringify(uploadedFontId)}]`,
            { visible: true, timeoutMs: 10000 },
          );
          await cdp.click(
            `[data-appearance-ui-font] [data-delete-font-id=${JSON.stringify(uploadedFontId)}]`,
          );
          await cdp.waitForFn(
            `!document.querySelector('[data-uploaded-font-id=${JSON.stringify(uploadedFontId)}]') && !getComputedStyle(document.body).fontFamily.includes(${JSON.stringify(expectedCssFamily)})`,
            { timeoutMs: 10000, label: 'Deleted custom font removed from DOM and reset from body fontFamily' },
          );

          const listAfterDelete = await ctx.admin.failLoudlyRequest('GET', '/api/v1/fonts', {
            expectedStatus: 200,
          });
          assert.ok(
            Array.isArray(listAfterDelete.json) &&
              !listAfterDelete.json.some((f) => f.id === uploadedFontId),
            'Deleted font must no longer appear in GET /api/v1/fonts',
          );
          uploadedFontId = null;

          cdp.assertNoErrors('T1-F19-06');
        } finally {
          if (cdp) await cdp.close();
          if (uploadedFontId) {
            await ctx.admin
              .request('DELETE', `/api/v1/fonts/${encodeURIComponent(uploadedFontId)}`)
              .catch(() => {});
          }
          await ctx.admin
            .request('PUT', '/api/v1/auth/preferences', { body: savedPrefs })
            .catch(() => {});
        }
      },
    },
    {
      id: 'T1-F19-07',
      feature: 'F19',
      domain: 'ui',
      title: 'Mobile (<600px): MD3 left modal navigation drawer switches domains & library toolbars stay single-row',
      async run(ctx) {
        const meBefore = (
          await ctx.admin.failLoudlyRequest('GET', '/api/v1/auth/me', { expectedStatus: 200 })
        ).json;
        const savedPrefs = meBefore.preferences || {};

        let cdp = null;
        try {
          cdp = await openAuthenticatedPage(
            ctx.CdpClient,
            ctx.baseUrl,
            ctx.admin,
            '/book/library',
          );
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 390,
            height: 844,
            deviceScaleFactor: 2,
            mobile: true,
          });

          await cdp.waitForSelector('[data-mobile-drawer-trigger]', {
            visible: true,
            timeoutMs: 10000,
          });

          // 1. Drawer is hidden initially until clicking the collapse/menu icon.
          const initialDrawerExists = await cdp.evalJs(
            `Boolean(document.querySelector('[data-mobile-domain-drawer]'))`,
          );
          assert.equal(
            initialDrawerExists,
            false,
            'Mobile domain drawer must stay hidden until [data-mobile-drawer-trigger] is clicked',
          );

          // 2. Account menu no longer embeds domain radio buttons.
          await cdp.click('[data-account-menu]');
          await cdp.waitForSelector('[role="menu"]', { visible: true, timeoutMs: 5000 });
          const hasLegacyAccountDomainGrid = await cdp.evalJs(
            `Boolean(document.querySelector('[role="menu"] [data-user-domain-switch]'))`,
          );
          assert.equal(
            hasLegacyAccountDomainGrid,
            false,
            'Account menu must not duplicate domain switching buttons',
          );
          await cdp.click('[data-account-menu]');
          await cdp.waitForFn(`!document.querySelector('[role="menu"]')`, {
            timeoutMs: 5000,
            label: 'Account menu closed',
          });

          // 3. Each library has a horizontally scrollable group strip below the header.
          for (const domain of ['book', 'comic', 'music', 'video']) {
            await cdp.goto(ctx.baseUrl + '/' + domain + '/library');
            await cdp.waitForSelector('main .overflow-x-auto > button', { visible: true });
            const metrics = await cdp.evalJs(`(() => {
              const strip = document.querySelector('main .overflow-x-auto > button').parentElement;
              const buttons = [...strip.children].filter(el => el.offsetWidth);
              const centers = buttons.map(el => {
                const r = el.getBoundingClientRect();
                return r.top + r.height / 2;
              });
              const rect = strip.getBoundingClientRect();
              const main = document.querySelector('main');
              return {
                count: buttons.length,
                spread: Math.max(...centers) - Math.min(...centers),
                height: rect.height,
                belowHeader: rect.top >= document.querySelector('header').getBoundingClientRect().bottom,
                inBounds: rect.left >= 0 && rect.right <= innerWidth &&
                  main.scrollWidth <= main.clientWidth && document.documentElement.scrollWidth <= innerWidth,
              };
            })()`);
            assert.ok(metrics.inBounds && metrics.belowHeader, domain + ' library toolbar outside main');
            const required = { book: 4, comic: 7, music: 4, video: 6 };
            assert.ok(metrics.count >= required[domain], domain + ' missing primary library controls');
            assert.ok(metrics.spread <= 8 && metrics.height <= 48, domain + ' library toolbar wrapped');
          }

          // 4. The header menu opens separate filter and bookshelf layout sheets.
          await cdp.goto(ctx.baseUrl + '/book/library');
          const openLibraryAction = async (pattern) => {
            await clickButtonMatching(cdp, [/更多操作|More actions/i], { rootSelector: 'header' });
            await clickButtonMatching(cdp, [pattern], { rootSelector: '[role="menu"]' });
          };
          await openLibraryAction(/筛选|Filter/i);
          await cdp.waitForSelector('[data-slot="sheet-content"]', {
            visible: true,
            timeoutMs: 8000,
          });
          const sheetText = await cdp.evalJs(
            `document.querySelector('[data-slot="sheet-content"]')?.innerText || ''`,
          );
          assert.match(sheetText, /排序方式|Sort by/i);
          assert.match(sheetText, /排序顺序|排序方向|Sort order/i);
          await clickButtonMatching(cdp, [/完成|Done/i], {
            rootSelector: '[data-slot="sheet-content"]',
          });
          await cdp.waitForFn(`!document.querySelector('[data-slot="sheet-content"]')`, {
            timeoutMs: 5000,
            label: 'Book filter sheet closed',
          });

          await openLibraryAction(/书架布局|Bookshelf Layout/i);
          await cdp.waitForSelector('[role="dialog"]', { visible: true });
          const layoutText = await cdp.evalJs(`document.querySelector('[role="dialog"]').innerText`);
          assert.match(layoutText, /列表视图|Table view/i);
          assert.match(layoutText, /网格视图|Grid view/i);
          await cdp.goto(ctx.baseUrl + '/book/library');
          await cdp.waitForSelector('[data-mobile-drawer-trigger]', { visible: true });

          // 5. Open left MD3 Modal Navigation Drawer via top-left trigger and switch domain to Comic.
          await cdp.click('[data-mobile-drawer-trigger]');
          await cdp.waitForFn(
            `(() => {
              const el = document.querySelector('[data-mobile-domain-drawer]');
              return Boolean(el && Math.round(el.getBoundingClientRect().left) === 0);
            })()`,
            { timeoutMs: 5000, label: 'Mobile MD3 domain drawer slid in to left=0' },
          );
          const drawerFacts = await cdp.evalJs(`(() => {
            const el = document.querySelector('[data-mobile-domain-drawer]');
            const r = el.getBoundingClientRect();
            const kinds = [...el.querySelectorAll('[data-drawer-domain-switch]')].map((b) =>
              b.getAttribute('data-drawer-domain-switch'),
            );
            return {
              left: Math.round(r.left),
              width: Math.round(r.width),
              kinds,
              text: el.innerText || '',
            };
          })()`);
          assert.equal(drawerFacts.left, 0, 'Left MD3 domain drawer must anchor to left edge (0px)');
          assert.ok(
            drawerFacts.width >= 64 && drawerFacts.width <= 340,
            `Expected modal drawer width within MD3 bounds, got ${drawerFacts.width}px`,
          );
          assert.deepEqual(drawerFacts.kinds, ['book', 'comic', 'video', 'music']);
          assert.doesNotMatch(
            drawerFacts.text,
            /当前领域|Active Domain/i,
            'Mobile domain drawer must not show redundant 当前领域 section heading',
          );

          await cdp.click('[data-drawer-domain-switch="comic"]');
          await cdp.waitForFn(
            `location.pathname.startsWith('/comic') && !document.querySelector('[data-mobile-domain-drawer]')`,
            { timeoutMs: 8000, label: 'Switched to /comic and closed mobile drawer' },
          );

          // 6. Verify mobile /book/history heatmap rightmost selected cell has >= 4px right clearance for its selection ring.
          await cdp.goto(`${ctx.baseUrl}/book/history`);
          await clickButtonMatching(cdp, [/活跃热力图|Activity Heatmap/i]);
          await cdp.waitForSelector('[data-slot="sheet-content"] [role="grid"] button[aria-selected="true"]', {
            visible: true,
            timeoutMs: 10000,
          });
          await cdp.waitForFn(
            `(() => {
              const cell = document.querySelector('[data-slot="sheet-content"] [role="grid"] button[aria-selected="true"]');
              const scroller = cell?.closest('.overflow-x-auto');
              if (!cell || !scroller) return false;
              return scroller.getBoundingClientRect().right - cell.getBoundingClientRect().right >= 4;
            })()`,
            {
              timeoutMs: 5000,
              label: 'Heatmap rightmost selected cell scrolled into view with unclipped ring clearance',
            },
          );

          cdp.assertNoErrors('T1-F19-07');
        } finally {
          if (cdp) await cdp.close();
          await ctx.admin
            .request('PUT', '/api/v1/auth/preferences', { body: savedPrefs })
            .catch(() => {});
        }
      },
    },
    {
      id: 'T1-F19-08',
      feature: 'F19',
      domain: 'ui',
      title: 'Narrow settings panels, device pairing and QuickJS editor in both locales',
      async run(ctx) {
        const me = await ctx.admin.failLoudlyRequest('GET', '/api/v1/auth/me', { expectedStatus: 200 });
        const prefs = me.json.preferences;
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/settings');
        try {
          const checkWidths = async (selector) => {
            for (const width of [320, 390, 600, 840, 1280]) {
              await cdp.send('Emulation.setDeviceMetricsOverride', {
                width, height: 740, deviceScaleFactor: 2, mobile: width < 840,
              });
              await cdp.evalJs('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))');
              const fits = await cdp.evalJs(`(() => {
                const panel = document.querySelector(${JSON.stringify(selector)});
                const r = panel.getBoundingClientRect();
                const controls = panel.querySelectorAll('button, img, textarea, input');
                return r.width > 0 && r.left >= 0 && r.right <= innerWidth &&
                  panel.scrollWidth <= panel.clientWidth + 1 &&
                  [...controls].filter(el => el.offsetWidth).every(el => {
                    const box = el.getBoundingClientRect();
                    return box.left >= r.left - 1 && box.right <= r.right + 1;
                  });
              })()`);
              assert.ok(fits, selector + ' overflow at ' + width);
            }
          };
          for (const locale of ['zh-CN', 'en-US']) {
            const zh = locale === 'zh-CN';
            await ctx.admin.failLoudlyRequest('PUT', '/api/v1/auth/preferences', {
              body: { ...prefs, locale, show_sidebar_labels: true }, expectedStatus: 200,
            });
            await cdp.goto(ctx.baseUrl + '/settings/account');
            await clickButtonMatching(cdp, [zh ? /^生成配对码$/ : /^Generate QR$/]);
            await cdp.waitForFn(`document.querySelector('main img[src^="data:image/svg+xml"]')?.naturalWidth > 0`);
            await checkWidths('main');
            const account = await cdp.evalJs('document.querySelector("main").innerText');
            assert.match(account, zh ? /复制配对链接/ : /Copy Pairing Link/);

            await cdp.goto(ctx.baseUrl + '/book/settings/appearance');
            await cdp.waitForSelector('#book [role="radiogroup"]', { visible: true });
            await checkWidths('main');
            await cdp.goto(ctx.baseUrl + '/settings/scraper?tab=plugins');
            await clickButtonMatching(cdp, [zh ? /新建 . 导入脚本/ : /New . Import Script/]);
            const dialog = '[data-slot="dialog-content"]';
            await cdp.waitForSelector(dialog + ' textarea', { visible: true });
            const description = await cdp.evalJs(`document.querySelector('[data-slot="dialog-content"]').innerText`);
            assert.match(description, zh ? /QuickJS 刮削插件/ : /QuickJS Scraper Plugin/);
            assert.ok(description.includes('defineScraper({ id, name, supportedTargets, search, fetchDetail })'));
            assert.match(description, /0 B . 512 KB/);
            assert.ok(await cdp.evalJs(`document.querySelector('[data-slot="dialog-content"] textarea').placeholder.includes('defineScraper({ ... })')`));
            await clickButtonMatching(cdp, [/插入模板|Insert Template/], { rootSelector: dialog });
            await cdp.waitForFn(`document.querySelector('[data-slot="dialog-content"] textarea').value.includes('export default defineScraper(') &&
              !document.querySelector('[data-slot="dialog-footer"] button:last-child').disabled`);
            await checkWidths(dialog);
            await clickButtonMatching(cdp, [/取消|Cancel/], { rootSelector: dialog });
            await cdp.waitForFn(`!document.querySelector('[data-slot="dialog-content"]')`);
          }
          cdp.assertNoErrors('T1-F19-08');
        } finally {
          await cdp.close();
          await ctx.admin.request('PUT', '/api/v1/auth/preferences', { body: prefs });
        }
      },
    },
    {
      id: 'T1-F19-09',
      feature: 'F19',
      domain: 'ui',
      title: 'Music playback controls fit beside the expanded rail and survive navigation',
      async run(ctx) {
        const me = await ctx.admin.failLoudlyRequest('GET', '/api/v1/auth/me', { expectedStatus: 200 });
        const prefs = me.json.preferences;
        const form = buildMultipartForm([{
          filename: 'Mobile_layout_' + 'long_title_'.repeat(6) + '.mp3',
          contentType: 'audio/mpeg',
          data: MOCK_MP3_BYTES,
        }]);
        const upload = await ctx.admin.failLoudlyRequest('POST', '/api/v1/music/upload', {
          headers: { 'Content-Type': form.contentType }, body: form.body, expectedStatus: 201,
        });
        const track = upload.json.uploaded_tracks[0];
        let cdp;
        try {
          await ctx.admin.failLoudlyRequest('PUT', '/api/v1/auth/preferences', {
            body: { ...prefs, locale: 'en-US', show_sidebar_labels: true }, expectedStatus: 200,
          });
          await ctx.admin.failLoudlyRequest('POST', '/api/v1/music/bindings', {
            body: { item_ids: [track.id] }, expectedStatus: 200,
          });
          cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/music/item/' + track.album_id);
          const resize = width => cdp.send('Emulation.setDeviceMetricsOverride', {
            width, height: 844, deviceScaleFactor: 1, mobile: width < 840,
          });
          await resize(320);
          await clickButtonMatching(cdp, [/^Play$/], { rootSelector: 'main' });
          await cdp.waitForFn(`document.querySelector('audio')?.paused === false`);
          for (const width of [320, 390, 599, 600, 824, 840, 1280]) {
            await resize(width);
            if (width === 600) await cdp.goto(ctx.baseUrl + '/book/library');
            await cdp.waitForFn(`(() => {
              const bar = document.querySelector('[data-has-player="1"] footer');
              const rail = document.querySelector('aside');
              if (!bar || rail?.offsetWidth !== ${width < 600 ? 0 : 224}) return false;
              const rect = bar.getBoundingClientRect();
              const buttons = [...bar.querySelectorAll('button')].filter(el => el.offsetWidth);
              const names = buttons.map(el => el.ariaLabel);
              if (!names.includes('Open Lyrics') || !names.includes('Play Queue') ||
                  !names.some(name => name === 'Play' || name === 'Pause')) return false;
              const boxes = buttons.map(el => el.getBoundingClientRect());
              return rect.right <= innerWidth && rect.left >= rail.offsetWidth &&
                bar.scrollWidth <= bar.clientWidth && boxes.every((a, i) =>
                  a.left >= rect.left && a.right <= rect.right && boxes.slice(i + 1).every(b =>
                    a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top));
            })()`, { label: 'No overlapping playback controls at ' + width });
          }
          cdp.assertNoErrors('T1-F19-09');
        } finally {
          if (cdp) await cdp.close();
          await ctx.admin.request('DELETE', '/api/v1/music/tracks/' + track.id);
          await ctx.admin.request('PUT', '/api/v1/auth/preferences', { body: prefs });
        }
      },
    },
    {
      id: 'T1-F19-10',
      feature: 'F19',
      domain: 'ui',
      title: 'Touch selection in short filter sheets and compact library navigation',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/book/library');
        try {
          await cdp.send('Page.bringToFront');
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 320, height: 460, deviceScaleFactor: 1, mobile: true,
          });
          await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: true });
          const tap = async (selector) => {
            const point = await cdp.evalJs(`(() => {
              const el = document.querySelector(${JSON.stringify(selector)});
              const r = el.getBoundingClientRect();
              const x = r.left + r.width / 2;
              const y = r.top + r.height / 2;
              return el.contains(document.elementFromPoint(x, y)) ? { x, y } : null;
            })()`);
            assert.ok(point, selector + ' must be reachable by touch');
            await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
            await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
          };
          const openAction = async pattern => {
            await clickButtonMatching(cdp, [/更多操作|More actions/i], { rootSelector: 'header' });
            await clickButtonMatching(cdp, [pattern], { rootSelector: '[role="menu"]' });
          };
          await openAction(/筛选|Filter/i);
          const format = '[role="combobox"][aria-label="Format"], [role="combobox"][aria-label="格式"]';
          await cdp.waitForSelector(format, { visible: true });
          await cdp.evalJs(`document.querySelector(${JSON.stringify(format)}).scrollIntoView({ block: 'center' })`);
          await tap(format);
          await cdp.waitForFn(`(() => {
            const list = document.querySelector('[role="listbox"]');
            const rect = list?.getBoundingClientRect();
            return rect && rect.height >= 80 && rect.top >= 0 && rect.bottom <= innerHeight &&
              rect.left >= 0 && rect.right <= innerWidth && list.scrollHeight > list.clientHeight;
          })()`, { label: 'Format menu fits the short viewport and can scroll' });
          for (const index of [1, 2]) {
            await tap('[role="listbox"] [role="option"]:nth-child(' + index + ')');
            await cdp.waitForFn(`document.querySelectorAll('[role="option"][aria-selected="true"]').length === ${index}`);
          }
          await tap(format);
          await cdp.waitForFn(`!document.querySelector('[role="listbox"]')`);
          await clickButtonMatching(cdp, [/完成|Done/i], { rootSelector: '[data-slot="sheet-footer"]' });
          await cdp.waitForFn(`!document.querySelector('[data-slot="sheet-content"]')`);
          await tap('main button[title="EPUB"]');
          await cdp.waitForFn(`!document.querySelector('main button[title="EPUB"]') &&
            !!document.querySelector('main button[title="TXT"]')`);
          await tap('main button[title="TXT"]');

          for (const domain of ['book', 'comic', 'video']) {
            await cdp.goto(ctx.baseUrl + '/' + domain + '/library');
            await openAction(/书架管理|片单管理|Manage Bookshelf|Manage List/i);
            await cdp.waitForFn(`(() => {
              const bar = document.querySelector('[data-selection-bar]');
              const main = document.querySelector('main');
              if (!bar || !main) return false;
              const r = bar.getBoundingClientRect();
              return r.bottom <= main.getBoundingClientRect().bottom && r.top >= main.getBoundingClientRect().top &&
                main.scrollWidth <= main.clientWidth && [...bar.querySelectorAll('button')].every(b => {
                  const box = b.getBoundingClientRect();
                  return box.left >= r.left && box.right <= r.right && box.height >= 36;
                });
            })()`, { label: domain + ' batch actions fit the available content area' });
          }
          await cdp.goto(ctx.baseUrl + '/settings/scraper?tab=plugins');
          await cdp.waitForFn(`(() => {
            const tab = document.querySelector('main [role="tab"][aria-selected="true"]');
            if (!tab || !/插件|Plugins/i.test(tab.innerText)) return false;
            const r = tab.getBoundingClientRect();
            const strip = tab.parentElement.getBoundingClientRect();
            return r.left >= strip.left - 1 && r.right <= strip.right + 1;
          })()`, { label: 'Selected tab visible after direct navigation' });
          cdp.assertNoErrors('T1-F19-10');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F19-11',
      feature: 'F19',
      domain: 'ui',
      title: 'Reading styles keep common controls visible and expose one detail group and toolbar position at a time',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/book/settings/appearance');
        try {
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 320, height: 640, deviceScaleFactor: 1, mobile: true,
          });
          await cdp.waitForSelector('#book [data-reader-schemes] [role="combobox"]', { visible: true });
          const visible = async selector => cdp.evalJs(`Array.from(document.querySelectorAll(${JSON.stringify(selector)}))
            .filter(el => el.offsetWidth && el.offsetHeight).length`);
          assert.equal(await visible('#book [role="slider"]'), 2);
          assert.equal(await visible('#book [data-reader-schemes] button'), 2);
          assert.equal(await visible('#book [data-settings-section][data-state="open"]'), 0);
          await cdp.click('#book [data-reader-schemes] [aria-haspopup="menu"]');
          await cdp.waitForSelector('[role="menuitem"]', { visible: true });
          assert.ok(await visible('[role="menuitem"]') >= 6);
          await cdp.pressKey('Escape');
          await cdp.waitForFn(`!document.querySelector('[role="menu"]')`);
          for (const name of ['text', 'colors', 'margins', 'heading', 'toolbar']) {
            const section = '#book [data-settings-section="' + name + '"]';
            await cdp.click(section + ' [aria-expanded="false"]');
            await cdp.waitForSelector(section + '[data-state="open"] [role="region"]', { visible: true });
            assert.equal(await visible('#book [data-settings-section][data-state="open"]'), 1);
            const fits = await cdp.evalJs(`(() => {
              const el = document.querySelector(${JSON.stringify(section)});
              const rect = el.getBoundingClientRect();
              return el.scrollWidth <= el.clientWidth + 1 && [...el.querySelectorAll('button, [role="slider"]')]
                .filter(control => control.offsetWidth).every(control => {
                  const r = control.getBoundingClientRect();
                  return r.left >= rect.left - 1 && r.right <= rect.right + 1;
                });
            })()`);
            assert.ok(fits, name + ' controls fit in a 320px viewport');
          }
          const toolbar = '[data-reader-toolbar-settings]';
          assert.equal(await visible(toolbar + ' [data-toolbar-slot]'), 1);
          await cdp.click(toolbar + ' [role="combobox"]');
          await cdp.waitForFn(`document.querySelectorAll('[role="option"]').length === 6`);
          await cdp.click('[role="option"]:last-child');
          await cdp.waitForSelector('[data-toolbar-slot="bottom_right"]');
          assert.equal(await visible(toolbar + ' [data-toolbar-slot]'), 1);
          cdp.assertNoErrors('T1-F19-11');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F19-12',
      feature: 'F19',
      domain: 'ui',
      title: 'Large phone tasks use a page with pinned actions, state-preserving rotation and back navigation',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/book/settings/libraries');
        try {
          const resize = (width, height) => cdp.send('Emulation.setDeviceMetricsOverride', {
            width, height, mobile: width < 840, deviceScaleFactor: 1,
          });
          const expectPage = async () => cdp.waitForFn(`(() => {
            const page = document.querySelector('[data-mobile-page][role="main"]');
            if (!page || !page.querySelector('[data-page-back]')) return false;
            const r = page.getBoundingClientRect();
            const footer = page.querySelector('[data-slot$="-footer"]')?.getBoundingClientRect();
            return r.left === 0 && r.top === 0 && r.width === innerWidth && r.height === innerHeight &&
              page.scrollWidth <= page.clientWidth + 1 && footer && footer.top > 0 && footer.bottom <= innerHeight + 1;
          })()`, { label: 'Page fills viewport with visible back and footer controls' });
          await resize(320, 560);
          await cdp.send('Emulation.setTouchEmulationEnabled', { enabled: true });
          await clickButtonMatching(cdp, [/^挂载$|^Mount$/i], { rootSelector: 'main' });
          await expectPage();
          const field = '#settings-add-library-form input';
          await cdp.type(field, '/sample/draft');
          await cdp.click('#settings-add-library-form summary');
          await cdp.evalJs(`document.querySelector('[data-mobile-page]').scrollTop = 9999`);
          await expectPage();
          await resize(740, 360);
          await expectPage();
          await resize(1024, 780);
          await cdp.waitForSelector('[role="dialog"] #settings-add-library-form', { visible: true });
          await resize(360, 720);
          await expectPage();
          assert.equal(await cdp.evalJs(`document.querySelector('#settings-add-library-form input').value`), '/sample/draft');
          assert.ok(await cdp.evalJs(`document.querySelector('#settings-add-library-form details').open`));
          await cdp.evalJs('history.back()');
          await cdp.waitForFn(`!document.querySelector('[data-mobile-page]') && location.pathname === '/book/settings/libraries'`);

          await cdp.goto(ctx.baseUrl + '/comic/library');
          await clickButtonMatching(cdp, [/更多操作|More actions/i], { rootSelector: 'header' });
          await clickButtonMatching(cdp, [/筛选|Filter/i], { rootSelector: '[role="menu"]' });
          await cdp.waitForSelector('[data-slot="sheet-content"][role="dialog"] summary', { visible: true });
          await cdp.click('[data-slot="sheet-content"] summary');
          await expectPage();
          await cdp.click('[data-page-back]');
          await cdp.waitForFn(`!document.querySelector('[data-mobile-page]') && location.pathname === '/comic/library'`);
          cdp.assertNoErrors('T1-F19-12');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F19-13',
      feature: 'F19',
      domain: 'ui',
      title: 'User management is separate from personal settings and provider descriptions use the full card',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/settings/account');
        try {
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 320, height: 640, mobile: true, deviceScaleFactor: 1,
          });
          await cdp.waitForSelector('main details', { visible: true });
          assert.equal(await cdp.evalJs(`document.querySelectorAll('main input[autocomplete="new-password"]').length`), 1);
          await cdp.goto(ctx.baseUrl + '/settings/users');
          await cdp.waitForSelector('main li a[href^="/settings/users/"]', { visible: true });
          assert.equal(await cdp.evalJs(`document.querySelectorAll('main input').length`), 0);
          await cdp.click('main li a[href^="/settings/users/"]');
          await cdp.waitForSelector('main input[autocomplete="new-password"]', { visible: true });
          await cdp.click('header button');
          await cdp.waitForFn(`location.pathname === '/settings/users'`);
          await cdp.goto(ctx.baseUrl + '/settings/scraper/providers/tmdb');
          await cdp.waitForFn(`(() => {
            const card = document.querySelector('main h1')?.closest('[data-slot="card"]');
            return card?.querySelector('p')?.clientWidth > 200 && card.scrollWidth <= card.clientWidth;
          })()`, { label: 'TMDB description gets its own row' });
          cdp.assertNoErrors('T1-F19-13');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F19-14',
      feature: 'F19',
      domain: 'ui',
      title: 'Back and Escape dismiss a nested picker before its parent on phones',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/book/library');
        try {
          await cdp.send('Page.bringToFront');
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 360, height: 720, deviceScaleFactor: 1, mobile: true,
          });
          await clickButtonMatching(cdp, [/更多操作|More actions/i], { rootSelector: 'header' });
          await clickButtonMatching(cdp, [/筛选|Filter/i], { rootSelector: '[role="menu"]' });
          const sheet = '[data-slot="sheet-content"]';
          await cdp.waitForSelector(sheet + ' [role="combobox"]', { visible: true });
          const layer = await cdp.evalJs('history.state.__xmediaOverlayId');
          assert.ok(layer);
          for (const [selector, escape] of [
            ['[aria-label="Format"], [aria-label="格式"]', true],
            ['[aria-label="Format"], [aria-label="格式"]', false],
            ['[data-slot="select-trigger"]', false],
          ]) {
            await cdp.click(selector);
            await cdp.waitForSelector('[role="listbox"]', { visible: true });
            if (escape) await cdp.pressKey('Escape');
            else await cdp.evalJs('history.back()');
            await cdp.waitForFn(`!document.querySelector('[role="listbox"]') &&
              history.state.__xmediaOverlayId === ${JSON.stringify(layer)}`);
            assert.ok(await cdp.evalJs(`!!document.querySelector('${sheet}')`));
          }
          await cdp.evalJs('history.back()');
          await cdp.waitForFn(`!document.querySelector('${sheet}') && location.pathname === '/book/library'`);
          await cdp.goto(ctx.baseUrl + '/book/settings/appearance');
          await cdp.click('#book [data-settings-section="colors"] button[aria-expanded]');
          await cdp.click('#book [data-settings-section="colors"] [data-slot="popover-trigger"]');
          await cdp.waitForSelector('[data-slot="popover-content"] [role="slider"]', { visible: true });
          await cdp.evalJs('history.back()');
          await cdp.waitForFn(`!document.querySelector('[data-slot="popover-content"]') && location.pathname === '/book/settings/appearance'`);
          cdp.assertNoErrors('T1-F19-14');
        } finally {
          await cdp.close();
        }
      },
    },
    {
      id: 'T1-F19-15',
      feature: 'F19',
      domain: 'ui',
      title: 'Script editor isolates delayed loads, prevents duplicate creation and confirms replacement',
      async run(ctx) {
        const cdp = await openAuthenticatedPage(ctx.CdpClient, ctx.baseUrl, ctx.admin, '/settings/scraper?tab=plugins');
        const id = 'e2e_' + randomUUID();
        const pluginPath = '/api/v1/scraper/plugins/by-id/' + id;
        const script = name => `export default defineScraper({id:'${id}',name:'${name}',supportedTargets:['book'],search(){return []},fetchDetail(){return {}}})`;
        const editor = '[data-mobile-page]';
        const create = () => clickButtonMatching(cdp, [/新建 . 导入脚本|New . Import Script/i], { rootSelector: 'main' });
        const save = () => cdp.click(editor + ' [data-slot="dialog-footer"] button:last-child');
        const readName = async () => (await ctx.admin.failLoudlyRequest('GET', pluginPath, { expectedStatus: 200 })).json.name;
        try {
          await cdp.send('Page.bringToFront');
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: 360, height: 740, deviceScaleFactor: 1, mobile: true,
          });
          await cdp.waitForSelector('main li button', { visible: true });
          // Hold a completed response until the editor has moved on to a new draft.
          await cdp.evalJs(`(() => {
            const original = window.fetch;
            window.pendingDetail = Promise.withResolvers();
            window.fetch = async (...args) => {
              const response = await original(...args);
              if (response.url.includes('/scraper/plugins/by-id/')) {
                window.detailReady = true;
                await window.pendingDetail.promise;
              }
              return response;
            };
          })()`);
          await clickButtonMatching(cdp, [/查看 . 编辑|View . Edit/i], { rootSelector: 'main li' });
          await cdp.waitForFn('window.detailReady === true');
          await cdp.click('[data-page-back]');
          await cdp.waitForFn(`!document.querySelector('[data-mobile-page]')`);
          await create();
          await cdp.type(editor + ' textarea', script('First'));
          await cdp.evalJs(`new Promise(resolve => {
            window.pendingDetail.resolve();
            requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)));
          })`);
          assert.equal(await cdp.evalJs(`document.querySelector('[data-mobile-page] textarea').value`), script('First'));
          await save();
          await cdp.waitForFn(`!document.querySelector('[data-mobile-page]') && document.querySelector('main').innerText.includes('First')`);
          await create();
          await cdp.type(editor + ' textarea', script('Second'));
          await save();
          await cdp.waitForFn(`document.querySelector('[data-mobile-page] [role="alert"]')?.innerText.includes('${id}')`);
          assert.equal(await readName(), 'First');
          await save();
          await clickButtonMatching(cdp, [/取消|Cancel/i], { rootSelector: '[role="dialog"]' });
          await cdp.waitForFn(`!document.querySelector('[role="dialog"]')`);
          assert.equal(await readName(), 'First');
          await save();
          await cdp.click('[role="dialog"] button[type="submit"]');
          await cdp.waitForFn(`!document.querySelector('[data-mobile-page]')`);
          assert.equal(await readName(), 'Second');
          cdp.assertNoErrors('T1-F19-15');
        } finally {
          await cdp.close();
          await ctx.admin.request('DELETE', pluginPath);
        }
      },
    },
  ];
}

// ---------------------------------------------------------------------------
// Public Runner Entrypoint
// ---------------------------------------------------------------------------

export async function runTier1(context = {}) {
  const {
    baseUrl: externalBaseUrl = null,
    xmediaBin = null,
    webDir = resolveWebDir(),
    keepTmp = false,
    domain = null,
    caseIds = null,
    silent = false,
    MockOriginServer: MockCtor = MockOriginServer,
    XMediaServerManager: ManagerCtor = XMediaServerManager,
    ApiClient: ApiCtor = ApiClient,
    CdpClient: CdpCtor = CdpClient,
  } = context;

  const allCases = buildTier1Cases();
  const selectedCases = allCases.filter(
    (c) => (!domain || c.domain === domain) && (!caseIds || caseIds.includes(c.id)),
  );
  const results = [];

  if (selectedCases.length === 0) {
    return { name: 'tier1', suite: 'tier1', total: 0, passed: 0, failed: 0, cases: [] };
  }

  const mockOrigin = new MockCtor();
  const mockBaseUrl = await mockOrigin.start();

  const needsMockSut = selectedCases.some(
    (c) => c.sut !== 'hardened' && c.sut !== 'standalone',
  );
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
        id: 'T1-BOOTSTRAP',
        feature: 'BOOTSTRAP',
        domain: domain || 'core',
        title: 'Tier 1 SUT startup & auth bootstrap',
        status: 'fail',
        durationMs: 0,
        error: bootErr.stack || bootErr.message,
      });
      if (!silent) {
        console.error(`  [FAIL] T1-BOOTSTRAP: ${bootErr.message}`);
      }
      return {
        name: 'tier1',
        suite: 'tier1',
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
    name: 'tier1',
    suite: 'tier1',
    total: results.length,
    passed,
    failed,
    cases: results,
  };
}

export const runSuite = runTier1;

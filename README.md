<div align="center">
  <img src="web/public/icons/cobalt.svg" width="80" height="80" alt="XMedia Logo" />
  <h1>XMedia</h1>
  <p><strong>自托管多用户一体化数字媒体服务器与跨平台客户端</strong></p>
  <p>Rust 服务端、CPUI 五端原生客户端与 Vue Web 前端，共享书籍、漫画、音乐和视频媒体库。</p>

  <p>
    <img src="https://img.shields.io/badge/Rust-2024_Edition-000000?style=flat-square&logo=rust" alt="Rust 2024" />
    <img src="https://img.shields.io/badge/Frontend-Vue_3_%2B_TypeScript-4FC08D?style=flat-square&logo=vuedotjs&logoColor=white" alt="Vue 3 + TypeScript" />
    <img src="https://img.shields.io/badge/Client-CPUI_0.3-086B61?style=flat-square&logo=rust&logoColor=white" alt="CPUI 0.3" />
    <img src="https://img.shields.io/badge/Protocols-OPDS_%7C_Subsonic_%7C_Jellyfin-3B6EF6?style=flat-square" alt="Open Protocols" />
    <img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="#核心特性">核心特性</a> ·
    <a href="#界面预览">界面预览</a> ·
    <a href="#架构概览">架构概览</a> ·
    <a href="#快速开始">快速开始</a> ·
    <a href="#配置说明">配置说明</a> ·
    <a href="#开放协议生态">开放协议生态</a>
  </p>
</div>

---

## 项目简介

传统自托管媒体方案通常需要为电子书、漫画、音乐和影视分别部署并维护多套独立服务、账号体系与数据库。**XMedia** 将四大媒体域收敛至同一套模块化 Rust 工作空间中：

- **单一服务端与 CLI 程序 (`xmedia`)**：内嵌构建后的 Web 单页应用资源与四域元数据刮削中心，默认零外部依赖启动（SQLite 自动建表与迁移，支持按需编译启用 PostgreSQL 或 MySQL），同时内置 `xmedia serve` 与 `xmedia plugin` 子命令。
- **跨平台原生客户端 (`xmedia-app`)**：采用 Rust + CPUI，共享桌面和移动端界面。可导入本地文件或连接 XMedia 服务器。Android 和 iOS 为实验性支持，详见[原生客户端说明](apps/xmedia-app/README.md)。

---

## 界面预览

### CPUI 原生客户端

原生客户端按首页、书架、发现、我的组织导航，每次只显示一种媒体。参见[原生页面与功能对照](apps/xmedia-app/LEGADO.md)。首次选择主题和媒体目录后进入书架，点击左上角的媒体类型可切换到其他领域，重启后沿用上次选择。媒体库、发现、收藏、搜索和历史记录都跟随当前类型。下图为桌面离屏渲染和 Android 模拟器运行截图，使用示例作品。

<p align="center">
  <img src="docs/screenshots/cpui-desktop.png" width="72%" alt="CPUI 桌面布局" />
  <img src="docs/screenshots/android-library.png" width="22%" alt="CPUI 手机宽度布局" />
</p>

发现页右上角可打开在线源管理。在「插件」中点击启用的插件可直接浏览分区推荐、分类和作品详情，进入「排序」可拖动调整顺序。「商店」用于安装和更新插件。

![系统目录与在线源管理](docs/screenshots/cpui-sources.png)

![胶囊导航、插件排序和内容浏览](docs/screenshots/cpui-plugin-browse.png)

原生阅读器直接打开正文。点中央显示章节进度和常用工具，目录、书签与笔记在同一面板切换。下图来自 Android 15 模拟器。

![原生阅读器的正文、工具栏、目录与设置](docs/screenshots/cpui-reader.png)

小说从书架或在线源进入同一阅读器。长按段落写段评，从章末或工具栏进入章评。漫画支持话内连续滚动。音乐可查看封面和时间同步歌词，Android 系统媒体卡片提供播放控制。视频可一边播放一边查看评论、发送和设置弹幕。

![小说段评和在线章评](docs/screenshots/cpui-comments.png)

![音乐、系统媒体卡片、视频评论与条漫](docs/screenshots/cpui-media.png)

### Web 统一媒体工作区

桌面端采用自适应侧边导航栏与领域子导航结构，聚合跨源继续阅读架、最新入库海报墙与全局快捷检索。

<p align="center">
  <img src="docs/screenshots/overview-desktop.png" width="100%" alt="XMedia 桌面端统一媒体工作区" />
</p>

### Web 沉浸式阅读排版与逐行同步歌词

阅读器支持字体选择与上传、预设及自定义文字与背景配色、字号、首行缩进、字间距、行间距、段间距与四周边距实时调节；音乐播放器支持内嵌与外挂多编码 LRC 逐行同步高亮。

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/reader-typography.png" width="100%" alt="电子书阅读器与精细排版面板" />
      <p align="center"><sub>电子书阅读器：预设配色与全维度间距实时调节</sub></p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/music-lyrics.png" width="100%" alt="音乐播放器与逐行同步歌词视图" />
      <p align="center"><sub>音乐播放器：专辑封面渲染与逐行同步歌词</sub></p>
    </td>
  </tr>
</table>

### Web 移动布局与个性化外观

移动端采用底部当前领域子导航栏（首页、资源、历史、设置），通过右上角用户面板集中切换并持久记忆当前所在媒体域；支持侧边栏与导航栏文字显隐控制。

<p align="center">
  <img src="docs/screenshots/mobile-views.png" width="100%" alt="XMedia 移动端自适应布局与设置预览" />
</p>

---

## 核心特性

下表展示服务端与 Web 的能力。原生客户端当前支持的功能见[客户端说明](apps/xmedia-app/README.md)。

| 模块 | 主要能力 |
| --- | --- |
| **电子书 (`book`)** | 解析 EPUB、PDF、TXT（支持智能分章与多编码识别）；精细化阅读排版与自定义字体上传；跨设备阅读进度与书签同步；支持在线书源检索、缓存追踪与换源；提供 OPDS 1.2 与 OPDS 2.0 订阅源。 |
| **漫画 (`comic`)** | 支持 CBZ、ZIP、EPUB 及图片目录扫描；解析 `ComicInfo.xml` 系列与卷册元数据；支持双页拼接、条漫滚动与阅读方向切换；内置 WebP 缩略图缓存、ETag/304 协商与 OPDS PSE 1.1 页流扩展。 |
| **音乐 (`music`)** | 基于 Lofty 提取 FLAC、MP3、M4A、OGG、OPUS、WAV 标签、内嵌封面与 ReplayGain；支持 SYLT 与多编码 LRC 歌词解析；支持 FFmpeg 流式转码、HTTP Range 分段传输与 OpenSubsonic 1.16.1 接口。 |
| **视频 (`video`)** | 基于 FFprobe 探测多音轨、内封字幕与章节信息；支持直通流式播放与 fMP4 智能重封装或按需转码；自动将 SRT / ASS 字幕转换为 WebVTT；兼容 Jellyfin 客户端协议。 |
| **多用户与权限** | 共享资源池（Pool）与个人媒体库绑定隔离；各用户阅读进度、播放记录、收藏书架、热力图统计与界面偏好完全独立；支持 Cookie、Bearer JWT、HTTP Basic、API Key 与 Subsonic 令牌认证。 |
| **在线插件引擎 (`source`)** | 内置标准 ES2023 模块插件引擎（`definePlugin` QuickJS 沙箱、HTML/CSS 选择器、加密哈希、契约化登录认证与声明式配置），具备并发限流与私有地址 SSRF 防护。 |
| **元数据刮削 (`scraper`)** | 统一四域元数据刮削引擎与 28 个内置 QuickJS 刮削源（`defineScraper`），支持在线编辑覆写、导入自定义脚本、刮削插件市场一键更新与热重载，以及置信度复核与标准旁车写回。 |
| **个性化与多端体验** | 基于 shadcn-vue 与 Tailwind CSS v4 构建的自适应主题系统；支持自定义主题强调色、界面字体（跟随系统原生字体、本机已安装字体枚举、自定义字体上传）及导航文字标签开关。 |

---

## 架构概览

项目按领域驱动边界拆分为独立的 Rust Crate 与前端单页应用，支持通过 Cargo Features 按需裁剪编译目标：

```text
xmedia/
├── crates/
│   ├── xmedia-formats/ # 纯粹底层容器格式读写（EPUB/OPF/NCX、CBZ/ComicInfo、音频标签、NFO）
│   ├── xmedia-core/    # 核心领域模型：多方式鉴权、媒体库与资源池、在线条目、活动统计、字体与流式基础设施
│   ├── xmedia-source/  # 通用在线插件引擎：Plugin v2 QuickJS 沙箱、HTTP/SSRF 防护、CSS 选择器与并发调度
│   ├── xmedia-book/    # 书籍域：EPUB/PDF/TXT 解析、书架与阅读进度持久化、REST API 与 OPDS 1.2 / 2.0
│   ├── xmedia-comic/   # 漫画域：系列扫描器、页面流缓存、阅读进度追踪、REST API 与 OPDS PSE 1.1
│   ├── xmedia-music/   # 音乐域：无损音频元数据、混合歌词解析器、FFmpeg 音频管道与 OpenSubsonic 1.16.1
│   ├── xmedia-video/   # 视频域：FFprobe 多流探测、fMP4 智能重封装/转码、字幕转换与 Jellyfin 兼容层
│   ├── xmedia-scraper/ # 统一四域元数据刮削引擎、内置 QuickJS 刮削插件运行时、多源聚合、置信度评估与缓存层
│   └── xmedia/         # 统一 HTTP 网关、特性开关装配、rust-embed 前端资源托管与 xmedia CLI (serve/plugin) 入口
├── apps/
│   └── xmedia-app/     # Rust + CPUI 五端客户端，独立 Cargo 工程
├── web/                # Vue 3 + TypeScript + Tailwind CSS v4 前端工程
└── e2e/                # 零第三方 npm 依赖的 Node.js 全链路 API 与 Chromium CDP 端到端测试套件
```

---

## 快速开始

### Docker 部署（推荐）

镜像已发布至 GitHub Container Registry（支持 `linux/amd64` 与 `linux/arm64`，内置全媒体域、SQLite / PostgreSQL / MySQL 与 FFmpeg 支持）：

```bash
docker compose up -d
```

或直接运行：

```bash
docker run -d \
  --name xmedia \
  --restart unless-stopped \
  -p 8090:8090 \
  -v ./data:/data \
  -v /path/to/media:/media \
  ghcr.io/waittide/xmedia:latest
```

### 环境要求

- **Rust**：1.85+（支持 Rust 2024 Edition）
- **Node.js & pnpm**：Node.js 20+，pnpm 9+（仅从源码构建前端时需要）
- **FFmpeg / FFprobe**（可选，推荐安装）：用于音乐流式转码及视频流信息探测、重封装与字幕提取

### 从源码构建并运行

```bash
# 1. 安装前端依赖并构建静态资源
pnpm --dir web install
pnpm --dir web run build

# 2. 编译单一可执行程序（自动通过 rust-embed 内嵌前端产物）
cargo build --release

# 3. 启动主媒体服务器（默认监听 http://0.0.0.0:8090，数据与 SQLite 存储于 ./data）
./target/release/xmedia          # 或 ./target/release/xmedia serve

# 本地开发模式直接编译并启动
cargo run

# 离线调试 Plugin v2 (.js) 在线源插件或 QuickJS 刮削源插件（无需启动数据库或 Web 服务）
./target/release/xmedia plugin check /path/to/plugin.js
./target/release/xmedia plugin scraper-check /path/to/scraper.js
./target/release/xmedia plugin scraper-search /path/to/scraper.js "关键词" --target book
./target/release/xmedia plugin scraper-detail /path/to/scraper.js "<external_id>" --target book
```

首次访问 `http://127.0.0.1:8090` 时，系统会自动进入三步初始化向导，完成管理员账号创建、首个媒体目录挂载与后台扫描。

### 按需裁剪编译特性

`xmedia` 默认启用全部四个媒体域（`book`、`comic`、`music`、`video`）与内置 SQLite。你可以根据硬件与场景按需裁剪：

```bash
# 仅编译书籍与音乐模块（适合轻量级阅读与听歌服务）
cargo build --release -p xmedia --no-default-features --features book,music,embed-web

# 启用外部 PostgreSQL 或 MySQL 存储后端支持
cargo build --release -p xmedia --features db-postgres
cargo build --release -p xmedia --features db-mysql
```

### 构建 CPUI 客户端 (`xmedia-app`)

```bash
cargo run --locked --manifest-path apps/xmedia-app/Cargo.toml --bin xmedia-app
```

原生客户端可独立构建，使用系统字体和本地媒体引擎。音视频播放依赖 libmpv。平台版本、移动端构建和当前限制见[客户端说明](apps/xmedia-app/README.md)。

---

## 配置说明

### `xmedia` / `xmedia serve` 参数与环境变量

| 命令行参数 | 环境变量 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `--bind` | `XMEDIA_BIND` | `0.0.0.0:8090` | HTTP 服务监听地址与端口 |
| `--data-dir` | `XMEDIA_DATA_DIR` | `./data` | 托管上传文件、封面缩略图缓存、自定义字体及默认 SQLite 目录 |
| `--database-url` | `XMEDIA_DATABASE_URL` | `sqlite:<data_dir>/xmedia.db` | 数据库连接串；使用 `postgresql://` 或 `mysql://` 需开启对应编译特性 |
| `--secret` | `XMEDIA_SECRET` | 自动生成并持久化 | JWT 签名与 Subsonic 凭据主密钥；未指定时自动生成 256 位随机密钥存于 `<data_dir>/.secret` |
| `--jwt-ttl-secs` | `XMEDIA_JWT_TTL_SECS` | `604800` | Web 登录会话令牌有效期（秒，默认 7 天） |
| `--ffmpeg-bin` | `XMEDIA_FFMPEG_BIN` | `ffmpeg` | `ffmpeg` 可执行文件路径（自动在同目录探测 `ffprobe`） |
| `--web-dir` | `XMEDIA_WEB_DIR` | 无（使用内嵌资源） | 指定外部前端构建目录以覆盖二进制内嵌静态资源 |
| `--cors-allow-origin` | `XMEDIA_CORS_ALLOW_ORIGINS` | 仅同源请求 | 显式允许的跨域来源列表（支持重复传参或逗号分隔） |

---

## 刮削插件管理接口

以下管理接口使用 `/api/v1/scraper` 前缀。脚本编写方式见 [QuickJS 刮削插件 SDK](docs/scraper-sdk.d.ts)。

| 操作 | 方法与路径 | 行为 |
|---|---|---|
| 检查脚本 | `POST /plugin-inspection` | 提交 `script`，返回脚本声明的 `id`，不保存 |
| 新建 | `POST /plugins` | 提交 `script` 和可选的 `source_repo`。ID 与内置或已安装插件重复时返回 409 |
| 读取 | `GET /plugins/by-id/{id}` | 返回脚本和当前内容摘要 `sha256` |
| 更新 | `PUT /plugins/by-id/{id}` | 提交脚本及编辑前读取的 `expected_sha256`。脚本 ID 必须与路径相符。原脚本已变化时返回 409 |
| 删除或还原 | `DELETE /plugins/by-id/{id}` | 删除自定义插件，或移除内置插件的本地覆盖 |

原先用 `POST /plugins` 编辑脚本的客户端需改用读取和更新接口。发生冲突时保留本地草稿，读取最新脚本并比较后再决定是否替换。历史插件 ID 为 `market` 时可直接使用 `/plugins/by-id/market` 管理，无需更名。

市场查询仍使用 `GET /plugins/market`。调用 `POST /plugins/market/install` 时传入市场条目的 `download_url`、`plugin_id` 及可用的下载文件摘要 `sha256`。替换已有插件还需确认目标并传入本机当前脚本的 `installed_sha256`。

## 开放协议生态

XMedia 在提供统一 Web 界面的同时，为各媒体域内置了标准化第三方客户端协议端点，具体完整地址也可在各领域设置页的「开放协议」面板中一键复制：

| 媒体域 | 协议标准 | 挂载端点 | 推荐兼容客户端 |
| --- | --- | --- | --- |
| **书籍** | OPDS 1.2 (Atom XML) | `http://<host>:8090/opds/book/v1.2` | KOReader, Foliate, Moon+ Reader, Cantook |
| **书籍** | OPDS 2.0 (JSON) | `http://<host>:8090/opds/book/v2` | Thorium Reader, Cantook, XMedia App |
| **漫画** | OPDS 1.2 + PSE 1.1 | `http://<host>:8090/opds/comic/v1.2` | Panels, Mihon (OPDS), Chunky, KOReader |
| **音乐** | OpenSubsonic 1.16.1 | `http://<host>:8090`（自动挂载 `/rest/*`） | Symfonium, Feishin, Supersonic, Amperfy |
| **视频** | Jellyfin 兼容 API | `http://<host>:8090/jellyfin` | Infuse, Swiftfin, SenPlayer, VidHub |

---

## 开发与测试验证

代码库包含完整的单元、集成与端到端验证流水线：

```bash
# Rust 代码格式检查、Clippy 静态分析与工作空间测试
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 在一次性测试库上运行跨数据库测试。需先设置 XMEDIA_TEST_POSTGRES_URL 和 XMEDIA_TEST_MYSQL_URL。
# 测试会创建表并写入测试记录，请勿连接现有媒体库。
cargo test --locked -p xmedia --all-features --test database_backends -- --include-ignored

# 前端 TypeScript 类型检查与生产构建校验
pnpm --dir web run typecheck
pnpm --dir web run build

# 运行端到端测试套件（自检与分层测试）
node e2e/run.mjs --self-test
node e2e/run.mjs --tier 1
```

---

## 许可证

本项目基于 [MIT License](LICENSE) 开源发布。

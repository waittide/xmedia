# XMedia 原生客户端

`apps/xmedia-app` 是独立 Cargo 工程，使用 Rust 和 CPUI 0.3。以下命令均在该目录执行。Web 继续由 `web/` 中的 Vue 工程构建，服务端默认通过 `embed-web` 特性嵌入静态资源。原生应用关闭此特性。

## 导航与书架

原生界面使用 CPUI 实现。书架和导航参考 [Legado with MD3 3.26.34](https://github.com/HapeLee/legado-with-MD3/releases/tag/3.26.34)。各主页面左上角切换媒体类型，右侧显示当前操作。手机使用底栏，宽屏使用侧栏。详见[布局与验收说明](DESIGN.md)。

四个主入口依次为首页、书架、发现、我的。首次打开先选择主题和媒体目录，完成后进入书架。收藏位于书架的更多菜单、首页菜单和我的。详见 [上游功能对照和迁移差距](LEGADO.md)。

点击顶栏的「书籍」可切换媒体类型。应用会记住上次选择。媒体库、发现、收藏、搜索、历史记录和媒体库管理中的目录列表都跟随当前类型。

书籍和漫画采用 5:7 封面，音乐和视频分类分别使用方形和横向封面。缺少封面时使用本地原创插画。

- 点击书籍或漫画直接阅读，有记录时回到上次位置。长按或右键可选择「查看目录」。最近使用的作品排在默认网格首位。
- 长按或右键点击作品可查看详情、收藏或加入播放队列。列表模式也可以点击每行的更多按钮。
- 点击右上角的搜索图标可查看最近浏览的作品，输入关键词即可搜索。从旁边的更多菜单导入文件、管理书架、切换布局、筛选、排序或查看历史。应用会记住网格和列表的选择。
- 导入其他类型的文件后，应用会自动切换到对应媒体库。批量导入时，若成功导入的作品包含当前类型，就留在当前媒体库，否则显示首个成功导入的类型。

## 功能与入口

| 入口 | 功能 |
| --- | --- |
| 首页 | 切换最近的作品，查看本机使用时长和每日目标，选择显示的模块。阅读统计在正文获得焦点时累计，长时间挂起的间隔不计入 |
| 书架 → 布局设置 | 调整排序、网格和列表、列数、标题行数及角标。手机使用底部面板，桌面使用右侧面板 |
| 书架 → 选择模式、书架管理 | 多选、全选、反选、新建分组、批量缓存、收藏和删除。删除需要二次确认，可能连同托管文件一起删除 |
| 书架 → 导出清单 | 复制当前类型的 JSON 清单，从剪贴板导入时匹配已有作品。导入结果须手动确认分组，不包含原始文件 |
| 我的 → 规则 | 在线源、替换净化、已有 TXT 章节名调整、点击词条查看本机释义、文本高亮 |
| 我的 → 书签、使用记录、缓存管理 | 跨作品查看和定位书签，查看本机按日时长，按类别查看缓存明细与占用 |
| 我的 → 设置 | 搜索设置项，访问阅读与漫画排版、主题、存储、同步和服务器配置 |
| 媒体库与分类 | 本机导入、拖放、搜索、按标题或最近入库排序、历史记录、收藏、封面缩略图、专辑与系列过滤，每页最多显示 36 张卡片 |
| 长按或右键点击作品 | 详情、标签、元数据编辑、刮削候选与应用前预览、删除确认。音乐的直接编辑仅支持标签 |
| 书架、漫画架、歌单、片单 | 新建、重命名、删除、增删作品，歌单还可排序和整单播放 |
| 我的 → 连接服务器 | 登录 XMedia，切回本机时尝试注销远程会话。登录信息只保留在内存中，建议使用 HTTPS |
| 媒体源 | OPDS、Subsonic、Jellyfin 连接测试与配置管理。OPDS 支持目录浏览和导入，Subsonic 支持专辑浏览、搜索、播放和导入，Jellyfin 支持搜索、剧集浏览与播放 |
| 本机与 XMedia 同步 | 测试、保存、清除配置，设置自动同步间隔，立即同步，按授权上传本机作品 |
| 发现 | 按当前媒体类型搜索，浏览启用的在线源，查看条目、阅读或播放、加入媒体库、缓存已跟踪的内容 |
| 发现或我的 → 在线源管理 → 插件 | 按名称、网址或分组搜索已安装插件，筛选已启用项。点已启用的名称直接浏览内容，停用项打开详情。点「…」修改分组或卸载。点「排序」拖动手柄、使用上下箭头或置顶置底，保存后发现页同步采用新顺序。右上角「导入」可粘贴可信插件的源码 |
| 在线源管理 → 商店 | 添加、编辑或移除仓库索引地址。点击商店浏览当前类型的可用插件，展开说明、搜索、安装或更新。地址按账号保存，移除商店会保留已安装的插件 |
| 我的 → 媒体库管理 | 查看和挂载目录、扫描、改名、移除挂载。远程管理员可管理用户 |
| 我的 → 设置 → 外观与字体 | 主题、强调色、图标、导航文字、胶囊导航、列表视图、系统字体与字体文件导入。字体和桌面窗口图标在下次启动时生效 |

### 商店、插件账号与缓存

- 首次打开商店获取目录。之后优先读取本机副本，重启后仍可用。点击目录右上角的刷新按钮才重新下载。刷新时仍可查看列表、筛选或返回。刷新失败保留已有目录，安装和更新单独进行。
- 插件内容页沿用原客户端的区块约定。根据插件返回的数据展示推荐横幅、横向封面、网格或紧凑列表。手机点顶栏搜索图标展开输入框，宽屏直接显示。插件可提供分类、筛选、更多和独立的封面比例。书籍及漫画支持搜索和反转目录顺序，音乐歌单可浏览曲目并点播。
- 发现页的插件首页、分类、搜索、详情和在线章节在后台加载。切换或退出后，旧请求不会改变新页面。当前会话可复用最近打开的插件首页，最多保留 12 个、每个最多 2 MiB。搜索和分类保持实时查询。
- 在已安装插件右侧点击「登录」或「设置」。也可从发现页选定插件后进入。登录方式、账号资料、会员标记、退出能力、验证码和设置项由插件服务提供。支持二维码、短信、密码、OAuth 和插件声明的 Cookie 登录。OAuth 在系统浏览器授权，返回后粘贴回调地址或授权码。只向信任的插件提供登录信息。连接远程服务器时，插件请求由该服务器处理。
- 「我的 → 设置 → 缓存管理」按当前账号和媒体类型列出商店目录、在线预览章节、插件首页与封面。点击分类查看条目或二次确认清理。磁盘临时文件按文件长度计算，内存数据按首页 JSON 大小与解码后的封面像素量估算，不代表整个进程的内存使用。
- 离线作品单独列出，大小采用媒体服务报告的文件大小。连接远程库时列表对应服务器。书籍显示已缓存章节数，漫画按已缓存话数统计。清理临时缓存不删除离线作品、导入文件、登录状态或插件。可以点「选择作品」为已入库的在线作品启动后台缓存。

### 首次使用与本机数据

- 主题有跟随系统、浅色、深色三种。在首次设置或「我的 → 设置 → 本机存储」点「选择」，通过系统文件管理器选择文件夹。修改位置仅影响后续导入，数据库、配置及字体仍保存在应用数据目录。
- Android 使用系统文件夹授权，无需申请所有文件访问权。可选择 Documents 下的子目录。部分系统禁止直接选择存储根目录和 Download 根目录。选择系统目录后，新导入的媒体会写入对应的 Books、Comics、Music、Videos 子目录。引擎另保留一份本机工作副本，删除库内作品不会移除系统文件夹中的副本。若只需要一份，使用下拉框里的应用专属目录。
- iOS 使用系统「文件」选择器和目录授权书签，也可直接使用应用文稿目录。该路径尚待 Apple 设备验证。
- 开启「胶囊导航」后，手机整条底栏居中显示并保留四周间距。关闭后恢复通栏。导航文字默认始终显示，也可以仅在选中时显示或完全隐藏。Ctrl 或 Command 加数字 1 至 4 切换主页面，书架内用 Ctrl 或 Command 加 F 搜索。
- 字体默认跟随系统。下拉列表显示 CPUI 可用的字体，支持导入 TTF、OTF 和 TTC 文件，单个文件上限 64 MiB。导入时保存应用内副本，切换字体后重启应用生效。
- 搜索历史和阅读规则保存在本机，按 XMedia 账号和媒体类型分别加载。

### 阅读与播放

- 点正文中央或按空格显示工具栏。点两侧或按 Page Up、Page Down 按屏前后移动，也可以直接滚动。左右方向键切章或切换图页。自动翻页可设置间隔，点中间停止。宽屏正文限宽，工具面板靠右显示。
- 拖动进度条选择章节，单章文本在章内定位，漫画在当前话选页。目录可搜索、倒序和定位当前章。书签和笔记从同一面板添加、查找、跳转或删除。笔记保存在书签的备注字段，漫画只提供书签。
- 搜索按钮或 Ctrl/Command + F 可搜索已入库 TXT 和 EPUB 的正文。逐章扫描，按原文精确匹配，每段列一次，最多显示 200 段。选择结果可跳转并高亮，在线书源只查当前章。PDF 和漫画使用目录搜索。
- 阅读设置分为全局、菜单、信息和更多。可调字号、行距、段距、缩进、边距、纸色及页眉页脚。EPUB 插图按原始像素和可用宽度居中显示。PDF 使用 Hayro 本机渲染。漫画支持双页、左右方向和缩放。
- 本地与插件小说使用同一阅读器。长按正文或右键可复制段落、写段评。点段落下方的数量查看回复，点章末「本章评论」或工具栏气泡打开章评。需要选择任意文字时，在阅读设置里打开「长按选择文字」。站内评论支持发表、回复和删除自己的评论。连接远程服务时站内内容保存到该服务。在线源评论只读，是否可用取决于插件。
- 漫画使用深色背景。点击下方模式按钮依次切换左翻、右翻和连续条漫。条漫按宽度拼接，按需加载当前话的相邻页。返回翻页模式可调节缩放和双页显示。
- 视频下方提供弹幕开关、发送和评论面板。弹幕以实际播放时间定位，可调滚动或固定位置、颜色、字号、不透明度和显示区域。兼容本机已有 XML 弹幕与在线源弹幕，发送只写入 XMedia。
- 音乐播放后独立加载封面及歌词。带时间戳的歌词会随播放高亮，点击可跳转。Android 系统媒体卡片可显示封面和歌手。缺少封面或歌词时保留播放控制。
- 文字朗读调用系统语音服务。Linux 需要安装 `espeak-ng`，Windows 通过系统语音合成器朗读，macOS 使用 `say`。移动端使用系统 TTS 引擎。
- 点击底部播放栏展开播放页。支持歌词跟随及定位、列表循环与随机播放、队列排序与恢复、音量、倍速、全屏、音轨和字幕切换、字幕延时。视频尝试硬件辅助解码，使用 libmpv 软件渲染接口将画面交给 CPUI。
- Android 在播放时使用媒体前台服务。桌面和 iOS 接入系统媒体控制。移动端文件选择器导入临时副本，Android 还可从系统的打开方式导入。

### Android 模拟器运行截图

以下截图来自 Android 15 x86_64 模拟器。演示书架使用测试作品，安装后会显示自己的媒体库。

![小说段评、章评与在线阅读](../../docs/screenshots/cpui-comments.png)

![音乐与系统通知、视频评论弹幕和连续漫画](../../docs/screenshots/cpui-media.png)

<p>
  <img src="../../docs/screenshots/android-library.png" width="24%" alt="媒体库" />
  <img src="../../docs/screenshots/android-list.png" width="24%" alt="列表视图" />
  <img src="../../docs/screenshots/android-switch.png" width="24%" alt="左上角切换媒体类型" />
  <img src="../../docs/screenshots/android-settings.png" width="24%" alt="我的" />
</p>
<p>
  <img src="../../docs/screenshots/android-onboarding.png" width="24%" alt="首次设置" />
  <img src="../../docs/screenshots/android-discover.png" width="24%" alt="发现" />
  <img src="../../docs/screenshots/android-layout.png" width="24%" alt="书架布局" />
  <img src="../../docs/screenshots/android-appearance.png" width="24%" alt="外观与字体" />
</p>

<p>
  <img src="../../docs/screenshots/android-reader.png" width="24%" alt="正文" />
  <img src="../../docs/screenshots/android-reader-menu.png" width="24%" alt="阅读工具栏" />
  <img src="../../docs/screenshots/android-reader-toc.png" width="24%" alt="目录" />
  <img src="../../docs/screenshots/android-reader-sheet.png" width="24%" alt="阅读设置" />
</p>

<p>
  <img src="../../docs/screenshots/android-directory.png" width="24%" alt="选择媒体目录" />
  <img src="../../docs/screenshots/android-plugins.png" width="24%" alt="已安装插件" />
  <img src="../../docs/screenshots/android-stores.png" width="24%" alt="商店管理" />
  <img src="../../docs/screenshots/android-catalog.png" width="24%" alt="插件商店" />
</p>

<p>
  <img src="../../docs/screenshots/android-cache.png" width="24%" alt="缓存明细与占用" />
  <img src="../../docs/screenshots/android-cache-store.png" width="24%" alt="已缓存商店" />
  <img src="../../docs/screenshots/android-plugins-login.png" width="24%" alt="插件账号入口" />
  <img src="../../docs/screenshots/android-plugin-account.png" width="24%" alt="插件登录与设置" />
</p>

<p>
  <img src="../../docs/screenshots/android-source-books.png" width="24%" alt="插件分区推荐" />
  <img src="../../docs/screenshots/android-source-category.png" width="24%" alt="分类网格" />
  <img src="../../docs/screenshots/android-plugin-home.png" width="24%" alt="音乐横幅及曲目列表" />
  <img src="../../docs/screenshots/android-order.png" width="24%" alt="插件排序" />
</p>

### 当前边界

- 文字阅读采用连续滚动，按屏移动时保留部分上下文。页脚按内容与视口高度估算屏数，整书进度按章节等权估算。排版或窗口变化按章内滚动比例恢复，无法保证同一行文字始终在屏幕顶部。

- EPUB 以重排后的内容为主，未完整实现出版社 CSS、复杂表格、脚本与嵌入式多媒体。PDF 文件读取上限为 512 MiB，暂不支持输入加密文档密码。视频输出限制在 1280 × 720 以内。
- 独立在线预览不写入书架进度和书签。条漫暂不跨话拼接。插件自定义网页验证、向第三方源发评论、外部弹幕匹配与上传、批量刮削审核、完整的 Web 管理面板与多语言界面尚未全部迁移。
- Android 模拟器已验证媒体导入、阅读、视频显示和系统播放控制。ARM64 真机、长时间后台连续切歌、外部服务兼容性和各系统的 TTS 语音效果需要专项验收。

## 桌面

[CPUI 平台基线](https://cpui.io/zh-cn/guides/roadmap/)为 Windows 10、macOS 13、Linux glibc 2.28。具体二进制还受编译机和动态库版本影响。

```bash
cargo run --locked --bin xmedia-app
cargo build --locked --release --bin xmedia-app
```

桌面进程默认使用系统应用数据目录下的 `app.xmedia.client`。如需隔离测试数据，请设置 `XMEDIA_APP_DATA_DIR`。原生端通过 `LocalEngine` 和进程内 Axum 路由复用业务服务，正常启动不监听 TCP 端口。远程媒体播放期间会为当前媒体创建临时回环转发，支持 Range 和 HLS 分片。播放结束后关闭。`--headless-gateway 127.0.0.1:0` 保留给独立网关测试。

Linux 编译需要 pkg-config 与 D-Bus 开发包（Debian / Ubuntu 为 `libdbus-1-dev`），播放时可安装发行版的 libmpv，Windows 可将 `libmpv-2.dll` 放在程序旁，macOS 可使用 Homebrew 的 mpv。也可用 `XMEDIA_LIBMPV_PATH` 指定动态库路径。未安装动态库时仍可使用媒体浏览与阅读功能。

## Android ARM64（实验性）

使用 JDK 17、Gradle 8.13、Android SDK 36、Build Tools 36.0.0、NDK 28.2.13676358 和 libclang。最低 API 26。Gradle 从 Cargo 元数据定位 CPUI 的 Java 输入法和窗口适配代码。

```bash
rustup target add aarch64-linux-android
cargo install cargo-ndk --locked
sdkmanager 'platform-tools' 'platforms;android-36' 'build-tools;36.0.0' 'ndk;28.2.13676358'
python3 scripts/fetch_libmpv.py --platform android-aarch64 --out mpv-bin/android/arm64-v8a
gradle -p android assembleDebug
```

日常安装测试可运行 `gradle -p android assemblePreview`，输出 `android/build/outputs/apk/preview/XMedia-preview.apk`。它使用 release 的压缩方式和本机调试签名，可覆盖同一调试密钥签名的旧版本。原生库按 Android 专用 Cargo profile 构建，启用体积优化和完整 LTO。默认压缩动态库以减少下载量，安装时系统会解压。若希望减少安装后的磁盘占用，可加 `-PxmediaDirectLoad=true` 直接从 APK 加载库，安装包会增大。

调试包位于 `android/build/outputs/apk/debug/XMedia-debug.apk`。`assembleRelease` 生成未签名包，分发前需使用应用的发布密钥签名。构建时需确保 `cargo ndk` 能使用 NDK 链接器。

Android 15 x86_64 模拟器可单独构建。切换 ABI 后使用 `clean` 重新生成 APK。

```bash
rustup target add x86_64-linux-android
python3 scripts/fetch_libmpv.py --platform android-x86_64 --out mpv-bin/android/x86_64
gradle -p android -PxmediaAbi=x86_64 clean assembleDebug
```

## iOS ARM64（实验性）

需要 macOS、Xcode、XcodeGen 和 iOS 16 以上系统。设备需要开发团队签名。模拟器目标由 `ios/build-rust.sh` 按架构选择，Intel 主机还需要 `x86_64-apple-ios`。

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
python3 scripts/fetch_libmpv.py --platform ios-aarch64 --out ios/Frameworks --optional
cd ios
xcodegen generate
open XMedia.xcodeproj
```

设备构建会尝试嵌入 `Frameworks` 下的 ARM64 动态框架。模拟器构建不嵌入设备框架。实机还需验证框架及其依赖的加载、文件选择、触控、输入法和前后台切换。

## 验证

```bash
cargo fmt -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`native::ui` 使用 CPUI 离屏渲染与模拟点击覆盖 320 到 1920 的 12 种窗口宽度，示例数据仅在测试中创建。设置 `XMEDIA_PREVIEWS` 为已有目录可输出 PPM 预览。`native::client` 使用临时媒体库验证导入、阅读和收藏。视频出帧测试需要 FFmpeg 与 libmpv，缺少依赖时跳过。

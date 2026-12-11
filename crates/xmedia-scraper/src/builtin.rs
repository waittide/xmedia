use std::sync::Arc;

use crate::js_plugin::JsScraperProvider;
use crate::ports::ScraperProviderPort;

/// Bundled official QuickJS scraper plugin shipped inside `xmedia-scraper`.
#[derive(Debug, Clone, Copy)]
pub struct BuiltinScraperSpec {
    pub id: &'static str,
    pub category: &'static str,
    pub script: &'static str,
}

/// Ordered registry of all 28 built-in QuickJS scraper plugins (offline out-of-the-box).
/// Users can override any built-in scraper or install additional scrapers at runtime.
pub const BUILTIN_SCRAPERS: &[BuiltinScraperSpec] = &[
    // Published books (4)
    BuiltinScraperSpec {
        id: "douban",
        category: "book",
        script: include_str!("../scrapers/book/douban.js"),
    },
    BuiltinScraperSpec {
        id: "neodb",
        category: "book",
        script: include_str!("../scrapers/book/neodb.js"),
    },
    BuiltinScraperSpec {
        id: "xinhua",
        category: "book",
        script: include_str!("../scrapers/book/xinhua.js"),
    },
    BuiltinScraperSpec {
        id: "openlibrary",
        category: "book",
        script: include_str!("../scrapers/book/openlibrary.js"),
    },
    // Chinese webnovels (8)
    BuiltinScraperSpec {
        id: "qidian",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/qidian.js"),
    },
    BuiltinScraperSpec {
        id: "fanqie",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/fanqie.js"),
    },
    BuiltinScraperSpec {
        id: "qimao",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/qimao.js"),
    },
    BuiltinScraperSpec {
        id: "17k",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/17k.js"),
    },
    BuiltinScraperSpec {
        id: "ciweimao",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/ciweimao.js"),
    },
    BuiltinScraperSpec {
        id: "sfacg",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/sfacg.js"),
    },
    BuiltinScraperSpec {
        id: "faloo",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/faloo.js"),
    },
    BuiltinScraperSpec {
        id: "jjwxc",
        category: "webnovel",
        script: include_str!("../scrapers/webnovel/jjwxc.js"),
    },
    // Music & lyrics (10)
    BuiltinScraperSpec {
        id: "qq",
        category: "music",
        script: include_str!("../scrapers/music/qq_music.js"),
    },
    BuiltinScraperSpec {
        id: "netease",
        category: "music",
        script: include_str!("../scrapers/music/netease.js"),
    },
    BuiltinScraperSpec {
        id: "kugou",
        category: "music",
        script: include_str!("../scrapers/music/kugou.js"),
    },
    BuiltinScraperSpec {
        id: "kuwo",
        category: "music",
        script: include_str!("../scrapers/music/kuwo.js"),
    },
    BuiltinScraperSpec {
        id: "migu",
        category: "music",
        script: include_str!("../scrapers/music/migu.js"),
    },
    BuiltinScraperSpec {
        id: "taihe",
        category: "music",
        script: include_str!("../scrapers/music/taihe.js"),
    },
    BuiltinScraperSpec {
        id: "qishui",
        category: "music",
        script: include_str!("../scrapers/music/qishui.js"),
    },
    BuiltinScraperSpec {
        id: "itunes",
        category: "music",
        script: include_str!("../scrapers/music/itunes.js"),
    },
    BuiltinScraperSpec {
        id: "musicbrainz",
        category: "music",
        script: include_str!("../scrapers/music/musicbrainz.js"),
    },
    BuiltinScraperSpec {
        id: "lrclib",
        category: "music",
        script: include_str!("../scrapers/music/lrclib.js"),
    },
    // ACGN & video (6)
    BuiltinScraperSpec {
        id: "bangumi",
        category: "acgn",
        script: include_str!("../scrapers/acgn/bangumi.js"),
    },
    BuiltinScraperSpec {
        id: "tmdb",
        category: "acgn",
        script: include_str!("../scrapers/acgn/tmdb.js"),
    },
    BuiltinScraperSpec {
        id: "anilist",
        category: "acgn",
        script: include_str!("../scrapers/acgn/anilist.js"),
    },
    BuiltinScraperSpec {
        id: "mangadex",
        category: "acgn",
        script: include_str!("../scrapers/acgn/mangadex.js"),
    },
    BuiltinScraperSpec {
        id: "nhentai",
        category: "acgn",
        script: include_str!("../scrapers/acgn/nhentai.js"),
    },
    BuiltinScraperSpec {
        id: "hanime1",
        category: "acgn",
        script: include_str!("../scrapers/acgn/hanime1.js"),
    },
];

pub fn find_builtin_scraper(id: &str) -> Option<&'static BuiltinScraperSpec> {
    BUILTIN_SCRAPERS.iter().find(|s| s.id == id)
}

/// Instantiates all built-in QuickJS scraper plugins.
pub fn build_builtin_js_providers() -> Vec<Arc<dyn ScraperProviderPort>> {
    let mut out: Vec<Arc<dyn ScraperProviderPort>> = Vec::with_capacity(BUILTIN_SCRAPERS.len());
    for spec in BUILTIN_SCRAPERS {
        let provider = JsScraperProvider::new(spec.script).unwrap_or_else(|e| {
            panic!(
                "builtin scraper '{}' failed manifest validation: {e}",
                spec.id
            )
        });
        debug_assert_eq!(provider.manifest().id, spec.id);
        out.push(Arc::new(provider));
    }
    out
}

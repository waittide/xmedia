use crate::builtin::BUILTIN_SCRAPERS;
use crate::config::ProviderCredentials;
use crate::js_plugin::inspect_js_scraper_manifest;
use crate::providers::build_default_scraper_providers;

#[test]
fn default_registry_exposes_twenty_eight_providers_and_checks_credentials_and_adult_gate() {
    let providers = build_default_scraper_providers();
    assert_eq!(providers.len(), 28);
    assert_eq!(BUILTIN_SCRAPERS.len(), 28);

    // Every bundled JS scraper must pass strict offline manifest validation and match its declared ID.
    for spec in BUILTIN_SCRAPERS {
        let manifest = inspect_js_scraper_manifest(spec.script)
            .unwrap_or_else(|e| panic!("builtin scraper '{}' failed manifest check: {e}", spec.id));
        assert_eq!(manifest.id, spec.id);
        assert!(!manifest.name.is_empty());
        assert!(!manifest.supported_targets.is_empty());
        assert_eq!(manifest.sha256.len(), 64);
        if spec.category == "webnovel" {
            assert!(
                manifest.webnovel_serial_only,
                "webnovel scraper '{}' must declare webnovelSerialOnly: true",
                spec.id
            );
        }
        if matches!(spec.id, "nhentai" | "hanime1") {
            assert!(
                manifest.adult,
                "adult scraper '{}' must declare adult: true",
                spec.id
            );
        }
        if spec.id == "tmdb" {
            assert!(manifest.requires_api_key);
            assert!(manifest.has_fetch_season_episodes);
        }
    }

    let empty_creds = ProviderCredentials::default();
    let configured_ids: Vec<String> = providers
        .iter()
        .filter(|p| p.is_configured(&empty_creds))
        .map(|p| p.descriptor().id)
        .collect();
    assert_eq!(
        configured_ids,
        vec![
            "douban",
            "neodb",
            "xinhua",
            "openlibrary",
            "qidian",
            "fanqie",
            "qimao",
            "17k",
            "ciweimao",
            "sfacg",
            "faloo",
            "jjwxc",
            "qq",
            "netease",
            "kugou",
            "kuwo",
            "migu",
            "taihe",
            "qishui",
            "itunes",
            "musicbrainz",
            "lrclib",
            "bangumi",
            "anilist",
            "mangadex",
        ]
    );

    let with_tmdb = ProviderCredentials {
        tmdb_api_key: Some("0123456789abcdef0123456789abcdef".into()),
        ..Default::default()
    };
    let without_adult_ids: Vec<String> = providers
        .iter()
        .filter(|p| !p.is_configured(&with_tmdb))
        .map(|p| p.descriptor().id)
        .collect();
    assert_eq!(without_adult_ids, vec!["nhentai", "hanime1"]);

    let with_all = ProviderCredentials {
        tmdb_api_key: Some("0123456789abcdef0123456789abcdef".into()),
        enable_adult_scrapers: true,
        ..Default::default()
    };
    assert!(providers.iter().all(|p| p.is_configured(&with_all)));
}

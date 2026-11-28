use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::user::{User, UserId, UserRole};

use super::*;
use crate::plugin_v2::PluginV2Manifest;

#[derive(Debug, Clone)]
struct SampleSpec {
    manifest: PluginV2Manifest,
    js_code: String,
}

impl SourceSpecAdapter for SampleSpec {
    const MEDIA_KIND: MediaKind = MediaKind::Music;
    const ENTITY_LABEL: &'static str = "测试插件";

    fn from_v2_manifest(manifest: PluginV2Manifest, js_code: String) -> Result<Self, String> {
        Ok(Self { manifest, js_code })
    }

    fn manifest(&self) -> &PluginV2Manifest {
        &self.manifest
    }

    fn js_code(&self) -> &str {
        &self.js_code
    }
}

#[derive(Default)]
struct InMemorySourceRepo {
    rows: Mutex<HashMap<Uuid, SourceRecord>>,
}

#[async_trait]
impl SourceRepository for InMemorySourceRepo {
    async fn list_all(&self) -> DomainResult<Vec<SourceRecord>> {
        Ok(self.rows.lock().unwrap().values().cloned().collect())
    }

    async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<SourceRecord>> {
        Ok(self.rows.lock().unwrap().get(&id).cloned())
    }

    async fn save(&self, record: &SourceRecord) -> DomainResult<()> {
        self.rows.lock().unwrap().insert(record.id, record.clone());
        Ok(())
    }

    async fn update_metadata_if_exists(
        &self,
        id: Uuid,
        patch: SourceMetadataUpdate,
    ) -> DomainResult<Option<SourceRecord>> {
        let mut g = self.rows.lock().unwrap();
        let Some(rec) = g.get_mut(&id) else {
            return Ok(None);
        };
        rec.name = patch.name;
        rec.source_url = patch.source_url;
        rec.group_name = patch.group_name;
        rec.enabled = patch.enabled;
        rec.weight = patch.weight;
        rec.raw_source = patch.raw_source;
        rec.updated_at = patch.updated_at;
        Ok(Some(rec.clone()))
    }

    async fn update_runtime_state(
        &self,
        id: Uuid,
        runtime_state: SourceRuntimeState,
        updated_at: Timestamp,
    ) -> DomainResult<()> {
        if let Some(rec) = self.rows.lock().unwrap().get_mut(&id) {
            rec.runtime_state = runtime_state;
            rec.updated_at = updated_at;
        }
        Ok(())
    }

    async fn update_test_result(
        &self,
        id: Uuid,
        ok: bool,
        message: String,
        updated_at: Timestamp,
    ) -> DomainResult<()> {
        if let Some(rec) = self.rows.lock().unwrap().get_mut(&id) {
            rec.last_test_ok = Some(ok);
            rec.last_test_msg = Some(message);
            rec.updated_at = updated_at;
        }
        Ok(())
    }

    async fn update_weight_if_exists(
        &self,
        id: Uuid,
        weight: i64,
        updated_at: Timestamp,
    ) -> DomainResult<Option<SourceRecord>> {
        let mut g = self.rows.lock().unwrap();
        let Some(rec) = g.get_mut(&id) else {
            return Ok(None);
        };
        rec.weight = weight;
        rec.updated_at = updated_at;
        Ok(Some(rec.clone()))
    }

    async fn update_batch_fields_if_exists(
        &self,
        id: Uuid,
        enabled: Option<bool>,
        group_name: Option<String>,
        updated_at: Timestamp,
    ) -> DomainResult<bool> {
        let mut g = self.rows.lock().unwrap();
        let Some(rec) = g.get_mut(&id) else {
            return Ok(false);
        };
        if let Some(en) = enabled {
            rec.enabled = en;
        }
        if let Some(grp) = group_name {
            rec.group_name = grp.trim().to_string();
        }
        rec.updated_at = updated_at;
        Ok(true)
    }

    async fn delete(&self, id: Uuid) -> DomainResult<()> {
        self.rows.lock().unwrap().remove(&id);
        Ok(())
    }
}

fn make_user(name: &str) -> User {
    let now = Timestamp::now();
    User {
        id: UserId(Uuid::now_v7()),
        username: name.to_string(),
        display_name: name.to_string(),
        password_hash: "h".into(),
        subsonic_secret_enc: String::new(),
        api_key: String::new(),
        role: UserRole::Admin,
        is_active: true,
        preferences: Default::default(),
        created_at: now,
        updated_at: now,
    }
}

fn make_music_js(id: &str, name: &str, base_url: &str, weight: i64) -> String {
    format!(
        r#"
        export default definePlugin({{
          id: "{id}",
          name: "{name}",
          version: "1.2.0",
          domain: "music",
          baseUrl: "{base_url}",
          group: "官方",
          weight: {weight},
          settings: [
            {{ key: "secretKey", label: "密钥", type: "password", default: "" }},
            {{ key: "level", label: "音质", type: "text", default: "lossless" }}
          ],
          search() {{ return []; }},
          getStream() {{ return null; }}
        }});
        "#
    )
}

#[tokio::test]
async fn crud_rejects_json_rules_and_manages_js_plugins_isolated_per_user() {
    let repo = Arc::new(InMemorySourceRepo::default());
    let svc = SourceCrudService::<SampleSpec>::new(repo);
    let alice = make_user("alice");
    let bob = make_user("bob");

    // 1. Reject JSON rule object and array
    let json_err = svc
        .import_sources(
            &alice,
            r#"{"sourceName":"Legacy","sourceUrl":"https://a.test"}"#,
        )
        .await
        .unwrap_err();
    assert!(
        json_err.to_string().contains("不支持 JSON 规则"),
        "got: {json_err}"
    );
    assert!(
        svc.import_sources(&alice, r#"[{"sourceName":"Legacy"}]"#)
            .await
            .is_err()
    );

    // 2. Reject wrong domain
    let book_js = r#"
    export default definePlugin({
      id: "b1",
      name: "Book",
      domain: "book",
      baseUrl: "https://book.test",
      search() { return []; },
      getToc() { return []; },
      getChapterContent() { return ""; }
    });
    "#;
    let domain_err = svc.import_sources(&alice, book_js).await.unwrap_err();
    assert!(domain_err.to_string().contains("不匹配"));

    // 3. Batch import two JS modules for Alice
    let js1 = make_music_js("m1", "Alpha", "https://alpha.test", 10);
    let js2 = make_music_js("m2", "Beta", "https://beta.test", 50);
    let rep = svc
        .import_sources_list(&alice, &[js1.clone(), js2])
        .await
        .unwrap();
    assert_eq!(rep.imported_count, 2);
    assert_eq!(rep.updated_count, 0);

    // Bob sees empty list and cannot access Alice's plugin
    assert!(svc.list_sources(&bob).await.unwrap().is_empty());
    let alpha_id = rep.sources[0].id;
    assert!(svc.get_source(&bob, alpha_id).await.is_err());

    // Re-importing same (baseUrl, name) updates in place preserving ID & settings
    let mut settings = HashMap::new();
    settings.insert("secretKey".into(), serde_json::json!("top-secret"));
    let updated_dto = svc
        .update_plugin_settings(&alice, alpha_id, settings)
        .await
        .unwrap();
    assert_eq!(
        updated_dto.settings_values.get("secretKey"),
        Some(&serde_json::json!(MASKED_SECRET_PLACEHOLDER))
    );

    // Masked secret placeholder must not overwrite persisted password
    let mut masked_submit = HashMap::new();
    masked_submit.insert(
        "secretKey".into(),
        serde_json::json!(MASKED_SECRET_PLACEHOLDER),
    );
    masked_submit.insert("level".into(), serde_json::json!("hires"));
    let after_masked = svc
        .update_plugin_settings(&alice, alpha_id, masked_submit)
        .await
        .unwrap();
    assert_eq!(
        after_masked.settings_values.get("level"),
        Some(&serde_json::json!("hires"))
    );
    let raw_rec = svc.load_owned_source(&alice, alpha_id).await.unwrap();
    assert_eq!(
        raw_rec.runtime_state.settings.get("secretKey"),
        Some(&serde_json::json!("top-secret"))
    );

    // Reorder & export
    let beta_id = rep.sources[1].id;
    let reordered = svc
        .reorder_sources(&alice, vec![alpha_id, beta_id])
        .await
        .unwrap();
    assert_eq!(reordered[0].id, alpha_id);
    assert!(reordered[0].weight > reordered[1].weight);

    let exported = svc.export_source(&alice, alpha_id).await.unwrap();
    assert!(exported.contains("definePlugin"));

    // Read-only auth status check must not write DB or bump updated_at
    let auth_js = r#"
    export default definePlugin({
        id: 'm.auth.status',
        name: 'Auth Status Check',
        version: '1.0.0',
        domain: 'music',
        baseUrl: 'https://auth.music.test',
        auth: {
            cookie: true,
            getProfile(ctx) {
                const ck = ctx.cookies.get('https://auth.music.test');
                return { loggedIn: ck.includes('SID='), nickname: ck ? 'Alice' : undefined };
            }
        },
        search() { return []; }
    });
    "#;
    let auth_src = svc.create_or_upsert_source(&alice, auth_js).await.unwrap();
    let before_status = svc.load_owned_source(&alice, auth_src.id).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let status_res = svc
        .run_plugin_auth(
            &alice,
            auth_src.id,
            crate::plugin_v2::PluginAuthActionRequest::Status,
            crate::http::HttpClientConfig::default(),
        )
        .await
        .unwrap();
    assert!(status_res.ok);
    assert!(!status_res.profile.unwrap().logged_in);
    let after_status = svc.load_owned_source(&alice, auth_src.id).await.unwrap();
    assert_eq!(
        before_status.updated_at, after_status.updated_at,
        "read-only status check must not write DB or advance updated_at"
    );

    // Cookie login mutates cookies and DOES persist + advance updated_at
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let login_res = svc
        .run_plugin_auth(
            &alice,
            auth_src.id,
            crate::plugin_v2::PluginAuthActionRequest::CookieLogin {
                cookie: "SID=ok123".into(),
            },
            crate::http::HttpClientConfig::default(),
        )
        .await
        .unwrap();
    assert!(login_res.ok);
    assert_eq!(login_res.source.cookie_hosts, vec!["auth.music.test"]);
    let after_login = svc.load_owned_source(&alice, auth_src.id).await.unwrap();
    assert!(after_login.updated_at > before_status.updated_at);
}

#[test]
fn merge_runtime_state_with_base_merges_concurrent_cookies_and_storage() {
    let mut base = SourceRuntimeState::default();
    base.cookies
        .insert("a.test".into(), "sid=1; theme=dark".into());
    base.cache.insert("k1".into(), "v1".into());

    let mut current = base.clone();
    current
        .cookies
        .insert("a.test".into(), "sid=2; theme=dark".into());
    current.cache.insert("k2".into(), "v2".into());

    let mut updated = base.clone();
    updated
        .cookies
        .insert("a.test".into(), "sid=1; theme=light".into());
    updated.cache.insert("k3".into(), "v3".into());

    let merged = merge_runtime_state_with_base(&base, Some(current), updated);
    let ck = merged.cookies.get("a.test").unwrap();
    assert!(ck.contains("sid=2"), "ck: {ck}");
    assert!(ck.contains("theme=light"), "ck: {ck}");
    assert_eq!(merged.cache.get("k2").map(String::as_str), Some("v2"));
    assert_eq!(merged.cache.get("k3").map(String::as_str), Some("v3"));
}

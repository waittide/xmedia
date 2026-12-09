use std::collections::BTreeMap;
use std::fs;

use tempfile::TempDir;
use url::Url;

use super::*;

#[test]
fn repository_store_redacts_password_preserves_on_empty_update_and_handles_localized_names() {
    let tmp = TempDir::new().unwrap();
    let file = tmp.path().join("repositories.json");
    let mut store = RepositoryStore::load(file.clone()).unwrap();

    let (created, list) = store
        .create(CreateRepositoryInput {
            name: "Home OPDS".into(),
            localized_names: BTreeMap::from([
                ("zh-CN".into(), "家庭书库".into()),
                ("en-US".into(), "Home OPDS Library".into()),
                ("ja-JP".into(), "   ".into()),
            ]),
            protocol: RepositoryProtocol::Opds,
            url: "http://127.0.0.1:8080/opds/book/v1.2/".into(),
            username: Some("alice".into()),
            password: Some("super-secret".into()),
            allow_insecure_tls: false,
        })
        .unwrap();

    assert_eq!(list.len(), 1);
    assert!(created.has_password);
    assert_eq!(created.url, "http://127.0.0.1:8080/opds/book/v1.2");
    assert_eq!(created.localized_names.len(), 2);
    assert_eq!(
        created.localized_names.get("zh-CN").map(String::as_str),
        Some("家庭书库")
    );
    assert_eq!(
        created.localized_names.get("en-US").map(String::as_str),
        Some("Home OPDS Library")
    );

    // Serialized summary must never contain the raw password.
    let summary_json = serde_json::to_string(&created).unwrap();
    assert!(!summary_json.contains("super-secret"));
    assert!(summary_json.contains("\"has_password\":true"));

    // Updating with None or empty password retains the existing secret.
    let (updated, _) = store
        .update(
            &created.id,
            UpdateRepositoryInput {
                name: Some("Renamed OPDS".into()),
                localized_names: Some(BTreeMap::from([("zh-CN".into(), "重命名书库".into())])),
                protocol: None,
                url: None,
                username: None,
                password: Some(String::new()),
                clear_password: false,
                allow_insecure_tls: Some(true),
            },
        )
        .unwrap();
    assert_eq!(updated.name, "Renamed OPDS");
    assert_eq!(updated.localized_names.len(), 1);
    assert_eq!(
        updated.localized_names.get("zh-CN").map(String::as_str),
        Some("重命名书库")
    );
    assert!(updated.has_password);
    assert!(updated.allow_insecure_tls);
    assert_eq!(store.get(&created.id).unwrap().password, "super-secret");

    // Reload from disk and verify 0600 permissions on Unix.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    let disk_json = fs::read_to_string(&file).unwrap();
    assert!(
        !disk_json.contains("super-secret"),
        "persisted repositories.json must never store plaintext password"
    );
    assert!(
        disk_json.contains("enc:v1:"),
        "persisted repositories.json must store AES-GCM encrypted password"
    );

    let reloaded = RepositoryStore::load(file.clone()).unwrap();
    assert_eq!(reloaded.count(), 1);
    let reloaded_repo = reloaded.get(&created.id).unwrap();
    assert_eq!(reloaded_repo.password, "super-secret");
    assert_eq!(
        reloaded_repo
            .localized_names
            .get("zh-CN")
            .map(String::as_str),
        Some("重命名书库")
    );

    // Explicit clear_password removes the saved secret.
    let (cleared, _) = store
        .update(
            &created.id,
            UpdateRepositoryInput {
                name: None,
                localized_names: None,
                protocol: None,
                url: None,
                username: None,
                password: None,
                clear_password: true,
                allow_insecure_tls: None,
            },
        )
        .unwrap();
    assert!(!cleared.has_password);
    assert!(store.get(&created.id).unwrap().password.is_empty());

    // Throttled mark_ok returns a persist task first time, then throttles immediate repeat.
    let pending = store.mark_ok_throttled(&created.id);
    assert!(pending.is_some());
    pending.unwrap().persist().unwrap();
    assert!(store.mark_ok_throttled(&created.id).is_none());

    // Delete works.
    let after_delete = store.delete(&created.id).unwrap();
    assert!(after_delete.is_empty());
}

#[test]
fn legacy_plaintext_remote_sources_are_migrated_to_repositories_json_on_load() {
    let tmp = TempDir::new().unwrap();
    let legacy_file = tmp.path().join("remote_sources.json");
    let new_file = tmp.path().join("repositories.json");
    let legacy_json = r#"{
  "sources": [
    {
      "id": "src-legacy-1",
      "name": "Legacy Navidrome",
      "protocol": "subsonic",
      "url": "http://127.0.0.1:4533",
      "username": "alice",
      "password": "legacy-plaintext-password",
      "allow_insecure_tls": false
    }
  ]
}"#;
    fs::write(&legacy_file, legacy_json).unwrap();

    let store = RepositoryStore::load(new_file.clone()).unwrap();
    assert_eq!(store.count(), 1);
    assert_eq!(
        store.get("src-legacy-1").unwrap().password,
        "legacy-plaintext-password"
    );
    assert!(
        !legacy_file.exists(),
        "legacy remote_sources.json should be removed after migration"
    );

    let migrated_disk = fs::read_to_string(&new_file).unwrap();
    assert!(
        !migrated_disk.contains("legacy-plaintext-password"),
        "plaintext secret must be migrated out of repositories.json on load"
    );
    assert!(migrated_disk.contains("enc:v1:"));
    assert!(migrated_disk.contains("\"repositories\""));
}

#[test]
fn corrupt_repositories_json_never_writes_plaintext_secrets_to_backup() {
    let tmp = TempDir::new().unwrap();
    let file = tmp.path().join("repositories.json");
    fs::write(
        &file,
        b"{\"repositories\":[{\"password\":\"LEAKED_PLAIN_SECRET\" broken json",
    )
    .unwrap();

    let store = RepositoryStore::load(file.clone()).unwrap();
    assert_eq!(store.count(), 0);
    assert!(!file.exists(), "corrupt file should be removed");

    for entry in fs::read_dir(tmp.path()).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(
            !name.contains(".corrupt."),
            "must not write .corrupt.*.bak files: found {name}"
        );
        let content = fs::read_to_string(entry.path()).unwrap_or_default();
        assert!(!content.contains("LEAKED_PLAIN_SECRET"));
    }
}

#[test]
fn normalize_repository_url_and_same_origin_checks() {
    assert!(normalize_repository_url("").is_err());
    assert!(normalize_repository_url("file:///etc/passwd").is_err());
    assert!(normalize_repository_url("ftp://example.com/opds").is_err());
    assert!(normalize_repository_url("http://user:pass@example.com/opds").is_err());
    assert!(normalize_repository_url("https://example.com/opds#frag").is_err());
    assert_eq!(
        normalize_repository_url("https://example.com/opds/").unwrap(),
        "https://example.com/opds"
    );

    let a = Url::parse("http://example.com:80/a").unwrap();
    let b = Url::parse("http://example.com/b").unwrap();
    let c = Url::parse("https://example.com/b").unwrap();
    let d = Url::parse("http://example.com:8080/b").unwrap();
    assert!(is_same_origin(&a, &b));
    assert!(!is_same_origin(&a, &c));
    assert!(!is_same_origin(&a, &d));
}

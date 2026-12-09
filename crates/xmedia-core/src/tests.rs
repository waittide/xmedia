#[cfg(feature = "server")]
mod server_tests {
    use std::collections::HashMap;
    use std::sync::{Arc, RwLock};

    use async_trait::async_trait;
    use md5::{Digest, Md5};
    use tempfile::TempDir;
    use toasty::Db;
    use toasty::schema::ModelSet;

    use crate::application::auth::AuthService;
    use crate::application::dto::{
        AuthCredential, ChangePasswordInput, CreateLibraryInput, CreateUserInput, SetupAdminInput,
        SubsonicCredentials, UpdateUserInput, UserDto,
    };
    use crate::application::library::LibraryService;
    use crate::application::ports::MediaDomainLifecycle;
    use crate::domain::error::{DomainError, DomainResult};
    use crate::domain::library::{Library, LibraryId, MediaKind};
    use crate::domain::repository::{BindingDeleteScope, LibraryRepository};
    use crate::domain::user::{UserId, UserRole};
    use crate::infra::events::BroadcastEventHub;
    use crate::infra::persistence::repositories::{ToastyLibraryRepository, ToastyUserRepository};
    use crate::infra::security::{JwtTokenService, SecurityManager};

    struct DummyLifecycle(MediaKind);

    #[async_trait]
    impl MediaDomainLifecycle for DummyLifecycle {
        fn media_kind(&self) -> MediaKind {
            self.0
        }
        async fn scan_library(&self, _library: Library) -> DomainResult<()> {
            Ok(())
        }
        async fn count_library_items(&self, _library_id: LibraryId) -> DomainResult<u64> {
            Ok(0)
        }
        async fn on_library_deleted(&self, _library_id: LibraryId) -> DomainResult<()> {
            Ok(())
        }
        async fn on_user_deleted(&self, _user_id: UserId) -> DomainResult<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn core_auth_and_library_persistence_roundtrip() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("test.db");
        let db_url = format!("sqlite:{}", db_path.display());

        let mut models = ModelSet::new();
        crate::register_core_models(&mut models);
        let mut db = Db::builder().models(models).connect(&db_url).await.unwrap();
        crate::ensure_core_schema(&mut db, &db_url).await.unwrap();

        let users = Arc::new(ToastyUserRepository::new(db.clone()));
        let libraries = Arc::new(ToastyLibraryRepository::new(db));
        let lifecycles = Arc::new(RwLock::new(HashMap::new()));
        let security = Arc::new(SecurityManager::new("test-secret-key"));
        let tokens = Arc::new(JwtTokenService::new("test-secret-key", 3600));
        let events = Arc::new(BroadcastEventHub::default());

        let auth = AuthService::new(users, security, tokens, lifecycles.clone());
        let lib_svc = LibraryService::new(libraries, events, lifecycles);

        assert!(auth.setup_status().await.unwrap().needs_setup);
        let session = auth
            .setup_initial_admin(SetupAdminInput {
                username: "admin".into(),
                display_name: Some("Admin".into()),
                password: "password123".into(),
            })
            .await
            .unwrap();
        assert!(!auth.setup_status().await.unwrap().needs_setup);

        let jwt_user = auth
            .authenticate(AuthCredential::Jwt(&session.token), None)
            .await
            .unwrap();
        assert_eq!(jwt_user.username, "admin");

        // Local admin session issuance works without password and survives password changes
        let local_session = auth.issue_local_admin_session(Some("admin")).await.unwrap();
        assert_eq!(local_session.user.username, "admin");
        let verified_local = auth
            .authenticate(AuthCredential::Jwt(&local_session.token), None)
            .await
            .unwrap();
        assert_eq!(verified_local.id, jwt_user.id);

        let fallback_session = auth
            .issue_local_admin_session(Some("missing-username"))
            .await
            .unwrap();
        assert_eq!(fallback_session.user.id, jwt_user.id);

        let basic_user = auth
            .authenticate(
                AuthCredential::Basic {
                    username: "admin",
                    password: "password123",
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(basic_user.id, jwt_user.id);

        let salt = "abc123";
        let mut md5 = Md5::new();
        md5.update(b"password123");
        md5.update(salt.as_bytes());
        let token_hex = hex::encode(md5.finalize());
        let sub_user = auth
            .authenticate(
                AuthCredential::Subsonic(SubsonicCredentials::TokenSalt {
                    username: "admin".into(),
                    token: token_hex,
                    salt: salt.into(),
                }),
                None,
            )
            .await
            .unwrap();
        assert_eq!(sub_user.id, jwt_user.id);

        let book_lib = lib_svc
            .ensure_managed_library(MediaKind::Book)
            .await
            .unwrap();
        let video_lib = lib_svc
            .ensure_managed_library(MediaKind::Video)
            .await
            .unwrap();
        assert_ne!(book_lib.id, video_lib.id);
        assert_eq!(
            lib_svc
                .list_libraries(Some(MediaKind::Book))
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(lib_svc.list_libraries(None).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn auth_setup_race_disabled_user_and_library_mount_guard_and_scan_recovery() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("test.db");
        let db_url = format!("sqlite:{}", db_path.display());

        let mut models = ModelSet::new();
        crate::register_core_models(&mut models);
        let mut db = Db::builder().models(models).connect(&db_url).await.unwrap();
        crate::ensure_core_schema(&mut db, &db_url).await.unwrap();

        let users = Arc::new(ToastyUserRepository::new(db.clone()));
        let libraries_repo = Arc::new(ToastyLibraryRepository::new(db));
        let lifecycles = Arc::new(RwLock::new(HashMap::new()));
        let security = Arc::new(SecurityManager::new("test-secret-key"));
        let tokens = Arc::new(JwtTokenService::new("test-secret-key", 1800));
        let events = Arc::new(BroadcastEventHub::default());

        let auth = AuthService::new(users, security, tokens, lifecycles.clone());
        let lib_svc = LibraryService::new(libraries_repo.clone(), events, lifecycles)
            .with_mount_policy(Some(data_dir.clone()), None);
        lib_svc.register_lifecycle(Arc::new(DummyLifecycle(MediaKind::Book)));

        assert_eq!(auth.token_ttl_seconds(), 1800);

        // Concurrent initial setup should allow only one admin
        let (r1, r2) = tokio::join!(
            auth.setup_initial_admin(SetupAdminInput {
                username: "admin1".into(),
                display_name: None,
                password: "password123".into(),
            }),
            auth.setup_initial_admin(SetupAdminInput {
                username: "admin2".into(),
                display_name: None,
                password: "password123".into(),
            }),
        );
        let success_count = usize::from(r1.is_ok()) + usize::from(r2.is_ok());
        assert_eq!(success_count, 1);
        let admin_session = r1.or(r2).unwrap();
        let admin = auth
            .authenticate(AuthCredential::Jwt(&admin_session.token), None)
            .await
            .unwrap();

        // Create member, verify list_users redacts api_key while get_me returns own api_key,
        // change password reissues token, and disabling yields Forbidden across ALL auth entry points
        let member = auth
            .create_user(
                &admin,
                CreateUserInput {
                    username: "member1".into(),
                    display_name: None,
                    password: "password123".into(),
                    role: UserRole::Member,
                },
            )
            .await
            .unwrap();
        assert!(member.api_key.is_empty());
        let listed_users = auth.list_users(&admin).await.unwrap();
        assert_eq!(listed_users.len(), 2);
        assert!(listed_users.iter().all(|u| u.api_key.is_empty()));
        let admin_me = UserDto::from(admin.clone());
        assert!(!admin_me.api_key.is_empty());

        let member_session = auth.login("member1", "password123", None).await.unwrap();
        assert!(!member_session.user.api_key.is_empty());
        let member_actor = auth
            .authenticate(AuthCredential::Jwt(&member_session.token), None)
            .await
            .unwrap();
        let rotated_session = auth
            .change_own_password(
                &member_actor,
                ChangePasswordInput {
                    current_password: "password123".into(),
                    new_password: "newpassword123".into(),
                },
                None,
            )
            .await
            .unwrap();
        // Old JWT issued before password change must be immediately invalidated
        assert!(matches!(
            auth.authenticate(AuthCredential::Jwt(&member_session.token), None)
                .await,
            Err(DomainError::Unauthorized(_))
        ));
        assert!(
            auth.authenticate(AuthCredential::Jwt(&rotated_session.token), None)
                .await
                .is_ok()
        );

        let updated_member = auth
            .update_user(
                &admin,
                member.id,
                UpdateUserInput {
                    display_name: None,
                    role: None,
                    is_active: Some(false),
                    password: None,
                },
            )
            .await
            .unwrap();
        assert!(updated_member.api_key.is_empty());

        // Wrong credentials on a disabled account must NOT disclose disabled status
        assert!(matches!(
            auth.login("member1", "wrongpassword", None).await,
            Err(DomainError::Unauthorized(_))
        ));

        // Disabled account with valid credentials must consistently return 403 Forbidden
        assert!(matches!(
            auth.login("member1", "newpassword123", None).await,
            Err(DomainError::Forbidden(_))
        ));
        assert!(matches!(
            auth.authenticate(AuthCredential::Jwt(&rotated_session.token), None)
                .await,
            Err(DomainError::Forbidden(_))
        ));
        assert!(matches!(
            auth.authenticate(AuthCredential::ApiKey(&rotated_session.user.api_key), None)
                .await,
            Err(DomainError::Forbidden(_))
        ));
        assert!(matches!(
            auth.authenticate(
                AuthCredential::Basic {
                    username: "member1",
                    password: "newpassword123",
                },
                None,
            )
            .await,
            Err(DomainError::Forbidden(_))
        ));
        let salt = "salt42";
        let mut md5 = Md5::new();
        md5.update(b"newpassword123");
        md5.update(salt.as_bytes());
        let sub_token = hex::encode(md5.finalize());
        assert!(matches!(
            auth.authenticate(
                AuthCredential::Subsonic(SubsonicCredentials::TokenSalt {
                    username: "member1".into(),
                    token: sub_token,
                    salt: salt.into(),
                }),
                None,
            )
            .await,
            Err(DomainError::Forbidden(_))
        ));

        // Mount path validation against data_dir and nested mounts
        let inside_data = data_dir.join("submount");
        std::fs::create_dir_all(&inside_data).unwrap();
        assert!(matches!(
            lib_svc
                .create_local_mount(
                    &admin,
                    CreateLibraryInput {
                        name: "BadDataMount".into(),
                        media_kind: MediaKind::Book,
                        root_path: inside_data.to_string_lossy().into_owned(),
                        localized_names: Default::default(),
                    }
                )
                .await,
            Err(DomainError::Validation(_))
        ));

        let books_root = dir.path().join("books");
        let books_child = books_root.join("child");
        std::fs::create_dir_all(&books_child).unwrap();
        let mounted = lib_svc
            .create_local_mount(
                &admin,
                CreateLibraryInput {
                    name: "Books".into(),
                    media_kind: MediaKind::Book,
                    root_path: books_root.to_string_lossy().into_owned(),
                    localized_names: std::collections::BTreeMap::from([
                        ("zh-CN".into(), "本地书库".into()),
                        ("en-US".into(), "Local Books".into()),
                    ]),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            mounted.localized_names.get("zh-CN").map(String::as_str),
            Some("本地书库")
        );
        assert_eq!(
            mounted.localized_names.get("en-US").map(String::as_str),
            Some("Local Books")
        );
        let updated_loc = lib_svc
            .rename_library(
                &admin,
                mounted.id,
                crate::application::dto::RenameLibraryInput {
                    name: None,
                    localized_names: Some(std::collections::BTreeMap::from([
                        ("zh-CN".into(), "书库一".into()),
                        ("en-US".into(), "   ".into()),
                    ])),
                    settings: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(updated_loc.localized_names.len(), 1);
        assert_eq!(
            updated_loc.localized_names.get("zh-CN").map(String::as_str),
            Some("书库一")
        );
        assert!(matches!(
            lib_svc
                .create_local_mount(
                    &admin,
                    CreateLibraryInput {
                        name: "NestedBooks".into(),
                        media_kind: MediaKind::Book,
                        root_path: books_child.to_string_lossy().into_owned(),
                        localized_names: Default::default(),
                    }
                )
                .await,
            Err(DomainError::Validation(_))
        ));

        // Simulate stale Scanning status on startup recovery
        let mut stale = libraries_repo
            .find_by_id(mounted.id)
            .await
            .unwrap()
            .unwrap();
        stale.set_scan_status(crate::domain::library::ScanStatus::Scanning {
            scanned: 42,
            total: Some(100),
        });
        libraries_repo.save(&stale).await.unwrap();
        lib_svc.recover_interrupted_scans().await.unwrap();
        let recovered = libraries_repo
            .find_by_id(mounted.id)
            .await
            .unwrap()
            .unwrap();
        assert!(!recovered.scan_status.is_scanning());

        // Test injected allowed_mount_prefixes without mutating process env
        let allowed_root = dir.path().join("allowed_only");
        let allowed_sub = allowed_root.join("sub");
        let denied_dir = dir.path().join("denied_dir");
        std::fs::create_dir_all(&allowed_sub).unwrap();
        std::fs::create_dir_all(&denied_dir).unwrap();
        let restricted_lib_svc = lib_svc.with_mount_policy(None, Some(vec![allowed_root]));
        assert!(matches!(
            restricted_lib_svc
                .create_local_mount(
                    &admin,
                    CreateLibraryInput {
                        name: "Denied".into(),
                        media_kind: MediaKind::Book,
                        root_path: denied_dir.to_string_lossy().into_owned(),
                        localized_names: Default::default(),
                    }
                )
                .await,
            Err(DomainError::Forbidden(_))
        ));
        let allowed_lib = restricted_lib_svc
            .create_local_mount(
                &admin,
                CreateLibraryInput {
                    name: "Allowed".into(),
                    media_kind: MediaKind::Book,
                    root_path: allowed_sub.to_string_lossy().into_owned(),
                    localized_names: Default::default(),
                },
            )
            .await
            .unwrap();

        // Test ScanProgressReporter throttled updates + completion + MediaChanged broadcast
        let events_hub = Arc::new(BroadcastEventHub::default());
        let mut rx = events_hub.subscribe();
        let lib_entity = libraries_repo
            .find_by_id(allowed_lib.id)
            .await
            .unwrap()
            .unwrap();
        let mut reporter = crate::application::library::ScanProgressReporter::new(
            lib_entity,
            libraries_repo.clone(),
            events_hub,
            Some(3),
        )
        .with_step(2);
        reporter.start().await;
        reporter.advance().await;
        reporter.advance().await;
        reporter.advance().await;
        let finished = reporter.complete(2, 1, 0).await.unwrap();
        assert!(matches!(
            finished.scan_status,
            crate::domain::library::ScanStatus::Completed {
                scanned: 3,
                added: 2,
                updated: 1,
                missing: 0,
            }
        ));
        let mut seen = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            seen.push(ev);
        }
        // start(0) + step(2) + total(3) + completed + media_changed = 5 events
        assert_eq!(seen.len(), 5);
    }

    #[tokio::test]
    async fn media_binding_service_roundtrip_dedup_and_isolation() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("bindings.db");
        let db_url = format!("sqlite:{}", db_path.display());

        let mut models = ModelSet::new();
        crate::register_core_models(&mut models);
        let mut db = Db::builder().models(models).connect(&db_url).await.unwrap();
        crate::ensure_core_schema(&mut db, &db_url).await.unwrap();

        let repo = Arc::new(
            crate::infra::persistence::repositories::ToastyUserMediaBindingRepository::new(db),
        );
        let events = Arc::new(BroadcastEventHub::default());
        let svc = crate::application::bindings::MediaBindingService::new(repo, Some(events));

        let user_a = UserId::new();
        let user_b = UserId::new();
        let item_1 = uuid::Uuid::now_v7();
        let item_2 = uuid::Uuid::now_v7();

        assert!(svc.bind(user_a, MediaKind::Comic, item_1).await.unwrap());
        assert!(!svc.bind(user_a, MediaKind::Comic, item_1).await.unwrap());
        assert_eq!(
            svc.bind_batch(user_a, MediaKind::Comic, &[item_1, item_2, item_2])
                .await
                .unwrap(),
            1
        );
        assert!(svc.bind(user_b, MediaKind::Comic, item_1).await.unwrap());

        assert!(
            svc.is_bound(user_a, MediaKind::Comic, item_1)
                .await
                .unwrap()
        );
        assert!(
            !svc.is_bound(user_b, MediaKind::Comic, item_2)
                .await
                .unwrap()
        );
        assert!(!svc.is_bound(user_a, MediaKind::Book, item_1).await.unwrap());
        let (removed, remaining, gc_a) = svc
            .unbind_with_gc(user_a, MediaKind::Comic, item_1, || async { Ok(true) })
            .await
            .unwrap();
        assert!(removed);
        assert_eq!(remaining, 1);
        assert!(!gc_a);
        assert!(
            !svc.is_bound(user_a, MediaKind::Comic, item_1)
                .await
                .unwrap()
        );
        assert!(
            svc.is_bound(user_b, MediaKind::Comic, item_1)
                .await
                .unwrap()
        );

        let (removed_b, remaining_b, gc_b) = svc
            .unbind_with_gc(user_b, MediaKind::Comic, item_1, || async { Ok(true) })
            .await
            .unwrap();
        assert!(removed_b);
        assert_eq!(remaining_b, 0);
        assert!(gc_b);

        let purged = svc
            .purge(BindingDeleteScope::UserMedia {
                user_id: user_a,
                media_kind: MediaKind::Comic,
            })
            .await
            .unwrap();
        assert_eq!(purged, vec![item_2]);
        assert!(
            svc.list_bound_ids(user_a, MediaKind::Comic)
                .await
                .unwrap()
                .is_empty()
        );
    }
}

mod lite_tests {
    use std::str::FromStr;

    crate::define_uuid_id!(SampleMediaId);

    #[test]
    fn define_uuid_id_macro_supports_roundtrip_and_serde() {
        let id = SampleMediaId::new();
        let text = id.to_string();
        let parsed = SampleMediaId::from_str(&text).unwrap();
        assert_eq!(id, parsed);

        let json = serde_json::to_string(&id).unwrap();
        let decoded: SampleMediaId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, decoded);
    }
}

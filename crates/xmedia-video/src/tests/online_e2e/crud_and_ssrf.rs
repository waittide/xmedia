use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use axum::routing::get;
use tower::ServiceExt;
use uuid::Uuid;

use super::{
    PNG_1X1, delayed_chunked_response, get_bytes_with_auth, post_json, send_json_with_method,
    setup_test_app, start_mock_video_origin, urlencoding_param,
};

#[tokio::test]
async fn video_online_sources_crud_rbac_v2_plugins_and_proxies_e2e() {
    let (_tmp, app, admin_tok, member_tok) = setup_test_app(true).await;
    let (origin, captured_headers, mock_handle) = start_mock_video_origin().await;

    // 0. Legacy AppleCMS & JSON rule imports are rejected with 400 BAD_REQUEST
    let (st_legacy_cms, _) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &admin_tok,
        serde_json::json!({
            "raw_json": r#"{"sourceName":"LegacyCMS","apiUrl":"https://cms.example.com/api.php/provide/vod/"}"#
        }),
    )
    .await;
    assert_eq!(st_legacy_cms, StatusCode::BAD_REQUEST);

    // 1. Build 5 Plugin v2 video sources hitting our mock video origin
    let vod_main = format!(
        r##"export default definePlugin({{
            id: "mock.vod.main",
            name: "Mock VOD Main",
            version: "2.0.0",
            domain: "video",
            baseUrl: "{origin}",
            group: "测试分组",
            weight: 100,
            headers: {{ "Authorization": "Bearer should-strip-cross-origin" }},
            mediaHeaders: {{
                "Referer": "https://player.example.com/",
                "X-Custom-Token": "secret-media-tok"
            }},
            settings: [{{ key: "token", label: "Token", type: "password" }}],
            auth: {{
                cookie: {{
                    async login(ctx, {{ cookie }}) {{
                        ctx.storage.set("var", cookie);
                        return {{ ok: true, profile: {{ loggedIn: true }} }};
                    }}
                }},
                async getProfile(ctx) {{
                    return {{
                        loggedIn: true,
                        vipLabel: ctx.storage.get("var"),
                        message: ctx.settings.token || ""
                    }};
                }}
            }},
            async getCategories(ctx) {{
                const j = ctx.http.get("{origin}/applecms/api.php/provide/vod/", {{ query: {{ ac: "list" }} }}).json();
                return (j.class || []).map(c => ({{
                    id: String(c.type_id),
                    name: c.type_name,
                    parentId: c.type_pid ? String(c.type_pid) : null
                }}));
            }},
            async search(ctx, {{ keyword, page }}) {{
                const j = ctx.http.get("{origin}/applecms/api.php/provide/vod/", {{
                    query: {{ ac: "detail", wd: keyword, pg: page }}
                }}).json();
                return (j.list || []).map(v => ({{
                    vodId: String(v.vod_id),
                    title: v.vod_name,
                    coverUrl: v.vod_pic,
                    remarks: v.vod_remarks,
                    year: v.vod_year,
                    area: v.vod_area,
                    typeName: v.type_name
                }}));
            }},
            async browse(ctx, {{ categoryId, page }}) {{
                const j = ctx.http.get("{origin}/applecms/api.php/provide/vod/", {{
                    query: {{ ac: "detail", t: categoryId || "33", pg: page }}
                }}).json();
                return {{
                    items: (j.list || []).map(v => ({{
                        vodId: String(v.vod_id),
                        title: v.vod_name,
                        coverUrl: v.vod_pic,
                        remarks: v.vod_remarks
                    }})),
                    total: j.total,
                    pageCount: j.pagecount
                }};
            }},
            async getDetail(ctx, {{ vodId }}) {{
                const j = ctx.http.get("{origin}/applecms/api.php/provide/vod/", {{
                    query: {{ ac: "detail", ids: vodId }}
                }}).json();
                const v = (j.list || [])[0] || {{}};
                const froms = String(v.vod_play_from || "").split("$$$");
                const urls = String(v.vod_play_url || "").split("$$$");
                const groups = [];
                for (let i = 0; i < froms.length; i++) {{
                    if (froms[i] !== "ikm3u8") continue;
                    const episodes = String(urls[i] || "").split("#").filter(Boolean).map(p => {{
                        const [name, playUrl] = p.split("$");
                        return {{ name, playUrl }};
                    }});
                    groups.push({{ name: froms[i], episodes }});
                }}
                return {{
                    id: String(v.vod_id || vodId),
                    title: v.vod_name || "",
                    coverUrl: v.vod_pic,
                    intro: v.vod_content,
                    year: v.vod_year,
                    area: v.vod_area,
                    actors: v.vod_actor,
                    director: v.vod_director,
                    remarks: v.vod_remarks,
                    playGroups: groups
                }};
            }}
        }});"##
    );

    let suoni_nosearch = format!(
        r#"export default definePlugin({{
            id: "mock.suoni.nosearch",
            name: "Mock Suoni NoSearch",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{origin}/suoni",
            group: "测试分组",
            weight: 80,
            async getCategories(ctx) {{
                const j = ctx.http.get("{origin}/suoni/api.php/provide/vod/", {{ query: {{ ac: "list" }} }}).json();
                return (j.class || []).map(c => ({{ id: String(c.type_id), name: c.type_name }}));
            }},
            async browse(ctx) {{
                const j = ctx.http.get("{origin}/suoni/api.php/provide/vod/", {{ query: {{ ac: "detail" }} }}).json();
                return (j.list || []).map(v => ({{ vodId: String(v.vod_id), title: v.vod_name, coverUrl: v.vod_pic }}));
            }},
            async getDetail() {{ return {{ id: "160073", title: "索尼电影", playGroups: [] }}; }}
        }});"#
    );

    let peertube_plugin = format!(
        r#"export default definePlugin({{
            id: "peertube.framatube",
            name: "PeerTube (Framatube)",
            version: "2.0.0",
            domain: "video",
            baseUrl: "{origin}/peertube",
            weight: 70,
            async getCategories(ctx) {{
                const j = ctx.http.get("{origin}/peertube/api/v1/videos/categories").json();
                return Object.entries(j).map(([id, name]) => ({{ id, name: String(name) }}));
            }},
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{origin}/peertube/api/v1/search/videos", {{
                    query: {{ search: keyword }}
                }}).json();
                return (j.data || []).map(v => {{
                    const secs = Number(v.duration || 0);
                    const remarks = Math.floor(secs / 60) + ":" + String(secs % 60).padStart(2, "0");
                    return {{
                        vodId: v.uuid,
                        title: v.name,
                        coverUrl: "{origin}" + v.thumbnailPath,
                        remarks,
                        detailUrl: "{origin}/peertube/api/v1/videos/" + v.uuid
                    }};
                }});
            }},
            async browse(ctx, {{ categoryId }}) {{
                const query = categoryId ? {{ categoryOneOf: categoryId }} : {{}};
                const j = ctx.http.get("{origin}/peertube/api/v1/videos", {{ query }}).json();
                return (j.data || []).map(v => ({{
                    vodId: v.uuid,
                    title: v.name,
                    detailUrl: "{origin}/peertube/api/v1/videos/" + v.uuid
                }}));
            }},
            async getDetail(ctx, {{ detailUrl }}) {{
                const j = ctx.http.get(detailUrl).json();
                const pl = (j.streamingPlaylists || [])[0] || {{}};
                return {{
                    id: j.uuid,
                    title: j.name,
                    intro: j.description,
                    playGroups: [{{
                        name: "HLS",
                        episodes: [{{ name: "Play", playUrl: "{origin}" + pl.playlistUrl }}]
                    }}]
                }};
            }}
        }});"#
    );

    let archive_plugin = format!(
        r#"export default definePlugin({{
            id: "archive.video",
            name: "Internet Archive Video",
            version: "2.0.0",
            domain: "video",
            baseUrl: "{origin}/archive",
            weight: 60,
            exploreCategories: [
                {{ id: "feature_films", title: "Feature Films" }},
                {{ id: "animationandcartoons", title: "Animation" }},
                {{ id: "scifi", title: "Sci-Fi" }},
                {{ id: "opensource_movies", title: "Open Source" }},
                {{ id: "classic_tv", title: "Classic TV" }}
            ],
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{origin}/archive/advancedsearch.php", {{
                    query: {{ q: keyword }}
                }}).json();
                return ((j.response && j.response.docs) || []).map(d => ({{
                    vodId: d.identifier,
                    title: d.title,
                    year: d.year,
                    detailUrl: "{origin}/archive/metadata/" + d.identifier
                }}));
            }},
            async getDetail(ctx, {{ detailUrl }}) {{
                const j = ctx.http.get(detailUrl).json();
                const mp4 = (j.files || []).find(f => String(f.name).endsWith(".mp4"));
                return {{
                    id: j.metadata.identifier,
                    title: j.metadata.title,
                    intro: j.metadata.description,
                    playGroups: [{{
                        name: "MP4",
                        episodes: mp4 ? [{{ name: "720p", playUrl: "{origin}" + j.dir + "/" + mp4.name }}] : []
                    }}]
                }};
            }}
        }});"#
    );

    let disabled_plugin = format!(
        r#"export default definePlugin({{
            id: "disabled.video.src",
            name: "Disabled Source",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{origin}#disabled",
            enabled: false,
            async search() {{ return []; }},
            async getDetail() {{ return {{ id: "1", title: "T", playGroups: [] }}; }}
        }});"#
    );

    let all_plugins = vec![
        vod_main,
        suoni_nosearch,
        peertube_plugin,
        archive_plugin,
        disabled_plugin,
    ];

    let (st_adm, adm_imp) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &admin_tok,
        serde_json::json!({ "sources": all_plugins }),
    )
    .await;
    assert_eq!(st_adm, StatusCode::OK);
    assert_eq!(adm_imp["imported_count"], 5);

    let find_id = |arr: &[serde_json::Value], name: &str| -> String {
        arr.iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("missing source {name}"))["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let adm_sources = adm_imp["sources"].as_array().unwrap();
    let apple_id = find_id(adm_sources, "Mock VOD Main");
    let suoni_id = find_id(adm_sources, "Mock Suoni NoSearch");
    let peertube_id = find_id(adm_sources, "PeerTube (Framatube)");
    let archive_id = find_id(adm_sources, "Internet Archive Video");

    // Admin sets secret settings & auth state
    let (st_set, set_res) = send_json_with_method(
        &app,
        "PUT",
        &format!("/api/v1/plugins/{apple_id}/settings"),
        &admin_tok,
        Some(serde_json::json!({ "values": { "token": "super-secret-val" } })),
    )
    .await;
    assert_eq!(st_set, StatusCode::OK);
    assert_eq!(set_res["settings_values"]["token"], "••••••••");

    let (st_auth, _) = post_json(
        &app,
        &format!("/api/v1/plugins/{apple_id}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "auth=super-secret-val" }),
    )
    .await;
    assert_eq!(st_auth, StatusCode::OK);

    // 2. Member initially sees 0 plugins, then imports their own isolated copies
    let (st, _, member_list_bytes) = get_bytes_with_auth(
        &app,
        "/api/v1/plugins?domain=video",
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let member_initial: Vec<serde_json::Value> =
        serde_json::from_slice(&member_list_bytes).unwrap();
    assert!(member_initial.is_empty());

    let (st_m_imp, _) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &member_tok,
        serde_json::json!({ "sources": all_plugins }),
    )
    .await;
    assert_eq!(st_m_imp, StatusCode::OK);

    let (st, _, member_list_bytes2) = get_bytes_with_auth(
        &app,
        "/api/v1/plugins?domain=video",
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let member_sources2: Vec<serde_json::Value> =
        serde_json::from_slice(&member_list_bytes2).unwrap();
    assert_eq!(member_sources2.len(), 5);

    let m_apple_id = find_id(&member_sources2, "Mock VOD Main");
    let m_suoni_id = find_id(&member_sources2, "Mock Suoni NoSearch");
    let m_peertube_id = find_id(&member_sources2, "PeerTube (Framatube)");
    let m_archive_id = find_id(&member_sources2, "Internet Archive Video");
    assert_ne!(m_apple_id, apple_id);

    let member_apple = member_sources2
        .iter()
        .find(|s| s["name"] == "Mock VOD Main")
        .unwrap();
    assert_eq!(member_apple["settings_values"]["token"], "");

    let (st, _) = send_json_with_method(
        &app,
        "PUT",
        &format!("/api/v1/plugins/{m_apple_id}/settings"),
        &member_tok,
        Some(serde_json::json!({ "values": { "token": "member-own-secret" } })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, m_auth_res) = post_json(
        &app,
        &format!("/api/v1/plugins/{m_apple_id}/auth"),
        &member_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "auth=member-own-secret" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m_auth_res["source"]["settings_values"]["token"], "••••••••");

    let (st, adm_prof) = post_json(
        &app,
        &format!("/api/v1/plugins/{apple_id}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "status" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(adm_prof["profile"]["vip_label"], "auth=super-secret-val");
    assert_eq!(adm_prof["profile"]["message"], "super-secret-val");

    // Reorder / patch / export
    let (st, _) = post_json(
        &app,
        "/api/v1/plugins/reorder?domain=video",
        &admin_tok,
        serde_json::json!({ "ordered_ids": [peertube_id, apple_id] }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let patch_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/plugins/{archive_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_tok}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "weight": 89, "group_name": "归档精选" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_res.status(), StatusCode::OK);

    let (st, exp_hdrs, exp_bytes) = get_bytes_with_auth(
        &app,
        &format!("/api/v1/plugins/{archive_id}/export"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        exp_hdrs.get(header::CONTENT_TYPE).unwrap(),
        "application/javascript; charset=utf-8"
    );
    assert!(
        String::from_utf8(exp_bytes)
            .unwrap()
            .contains("definePlugin")
    );

    // 3. Multi-source Search (searches member's own enabled + searchable plugins; skips Suoni NoSearch & Disabled)
    let (st, search_res) = post_json(
        &app,
        "/api/v1/video/online/search",
        &member_tok,
        serde_json::json!({ "keyword": "流浪", "page": 1 }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let results = search_res["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert!(search_res["errors"].as_array().unwrap().is_empty());
    let pt_hit = results
        .iter()
        .find(|r| r["source_name"] == "PeerTube (Framatube)")
        .unwrap();
    assert_eq!(pt_hit["remarks"], "2:05");

    // Accessing another user's (admin's) source_id on online endpoints returns 404 Not Found
    let (st, _) = post_json(
        &app,
        "/api/v1/video/online/categories",
        &member_tok,
        serde_json::json!({ "source_id": apple_id }),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // 4. Categories, Browse, Detail, Play on Mock VOD Main
    let (st, cats_res) = post_json(
        &app,
        "/api/v1/video/online/categories",
        &member_tok,
        serde_json::json!({ "source_id": m_apple_id }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cats_res["categories"].as_array().unwrap().len(), 2);

    let (st, browse_res) = post_json(
        &app,
        "/api/v1/video/online/browse",
        &member_tok,
        serde_json::json!({ "source_id": m_apple_id, "category_id": "33", "page": 1 }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(browse_res["results"][0]["title"], "科幻精选-33");

    let (st, detail_res) = post_json(
        &app,
        "/api/v1/video/online/detail",
        &member_tok,
        serde_json::json!({ "source_id": m_apple_id, "video_id": "71070" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let groups = detail_res["play_groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["name"], "ikm3u8");
    let play_url = groups[0]["episodes"][0]["play_url"].as_str().unwrap();
    assert!(play_url.ends_with("/applecms/api.php/provide/vod/redir/master.m3u8"));

    let (st, play_res) = post_json(
        &app,
        "/api/v1/video/online/play",
        &member_tok,
        serde_json::json!({ "source_id": m_apple_id, "play_url": play_url, "group_name": "ikm3u8" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(play_res["stream_type"], "hls");
    assert_eq!(play_res["headers_applied"], true);
    let proxy_hls_url = play_res["proxy_stream_url"].as_str().unwrap();
    assert!(proxy_hls_url.starts_with("/api/v1/video/online/hls-proxy?"));

    // 5. PeerTube & Internet Archive Plugin v2
    let (st, pt_cats) = post_json(
        &app,
        "/api/v1/video/online/categories",
        &member_tok,
        serde_json::json!({ "source_id": m_peertube_id }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pt_cats["categories"].as_array().unwrap().len(), 2);

    let (st, pt_browse) = post_json(
        &app,
        "/api/v1/video/online/browse",
        &member_tok,
        serde_json::json!({ "source_id": m_peertube_id, "page": 1 }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pt_browse["results"][0]["title"], "PeerTube Browse Item");

    let (st, pt_detail) = post_json(
        &app,
        "/api/v1/video/online/detail",
        &member_tok,
        serde_json::json!({
            "source_id": m_peertube_id,
            "detail_url": format!("{origin}/peertube/api/v1/videos/pt-uuid-1")
        }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        pt_detail["play_groups"][0]["episodes"][0]["play_url"],
        format!("{origin}/cdn/v2/master.m3u8")
    );

    let (st, ia_cats) = post_json(
        &app,
        "/api/v1/video/online/categories",
        &member_tok,
        serde_json::json!({ "source_id": m_archive_id }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ia_cats["categories"].as_array().unwrap().len(), 5);

    let (st, ia_detail) = post_json(
        &app,
        "/api/v1/video/online/detail",
        &member_tok,
        serde_json::json!({
            "source_id": m_archive_id,
            "detail_url": format!("{origin}/archive/metadata/BigBuckBunny_124")
        }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let ia_ep_url = ia_detail["play_groups"][0]["episodes"][0]["play_url"]
        .as_str()
        .unwrap();
    assert!(ia_ep_url.ends_with("/archive/files/BigBuckBunny_124/Content/big_buck_bunny_720p.mp4"));

    // 6. Test endpoint (`full`, `browse`) for both admin and member on their own plugins
    let (st, full_test) = post_json(
        &app,
        &format!("/api/v1/plugins/{apple_id}/test"),
        &admin_tok,
        serde_json::json!({ "mode": "full", "keyword": "流浪" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(full_test["ok"], true);
    assert_eq!(full_test["play_result"]["stream_type"], "hls");

    let (st, suoni_test) = post_json(
        &app,
        &format!("/api/v1/plugins/{suoni_id}/test"),
        &admin_tok,
        serde_json::json!({ "mode": "browse" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(suoni_test["ok"], true);

    let (st, m_suoni_test) = post_json(
        &app,
        &format!("/api/v1/plugins/{m_suoni_id}/test"),
        &member_tok,
        serde_json::json!({ "mode": "browse" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m_suoni_test["ok"], true);

    // 7. Poster proxy: raster OK + other user's source_id 404 + SVG/HTML rejected
    let (st, hdrs, png_body) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/poster-proxy?url={}&source_id={m_apple_id}",
            urlencoding_param(&format!("{origin}/posters/earth2.png"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(png_body, PNG_1X1);
    assert_eq!(hdrs.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");

    let (st_foreign_poster, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/poster-proxy?url={}&source_id={apple_id}",
            urlencoding_param(&format!("{origin}/posters/earth2.png"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st_foreign_poster, StatusCode::NOT_FOUND);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/poster-proxy?url={}",
            urlencoding_param(&format!("{origin}/posters/evil.svg"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/poster-proxy?url={}",
            urlencoding_param(&format!("{origin}/posters/html.jpg"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 8. Stream proxy: 206 Range + server-side mediaHeaders injection + cross-origin auth strip + 416 + HTML reject
    let (st, hdrs, part_bytes) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={m_apple_id}",
            urlencoding_param(&format!("{origin}/media/movie.mp4"))
        ),
        Some(&member_tok),
        Some("bytes=0-15"),
    )
    .await;
    assert_eq!(st, StatusCode::PARTIAL_CONTENT);
    assert_eq!(part_bytes.len(), 16);
    assert_eq!(&part_bytes[4..12], b"ftypisom");
    assert_eq!(hdrs.get(header::CONTENT_RANGE).unwrap(), "bytes 0-15/4096");
    assert_eq!(hdrs.get(header::ACCEPT_RANGES).unwrap(), "bytes");
    assert_eq!(hdrs.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");

    {
        let cap = captured_headers.lock().unwrap();
        let last = cap.last().unwrap();
        assert_eq!(
            last.get("referer").map(String::as_str),
            Some("https://player.example.com/")
        );
        assert_eq!(
            last.get("x-custom-token").map(String::as_str),
            Some("secret-media-tok")
        );
    }

    let (st, hdrs, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={m_apple_id}",
            urlencoding_param(&format!("{origin}/media/movie.mp4"))
        ),
        Some(&member_tok),
        Some("bytes=999999-"),
    )
    .await;
    assert_eq!(st, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(hdrs.get(header::CONTENT_RANGE).unwrap(), "bytes */4096");

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={m_apple_id}",
            urlencoding_param(&format!("{origin}/media/html-page.mp4"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 9. HLS proxy
    let (st, hdrs, master_bytes) = get_bytes_with_auth(
        &app,
        &format!("{proxy_hls_url}&token={member_tok}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).unwrap(),
        "application/vnd.apple.mpegurl; charset=utf-8"
    );
    let master_text = String::from_utf8(master_bytes).unwrap();
    let expected_sub = format!("{origin}/cdn/v2/5000kb/hls/index.m3u8");
    assert!(master_text.contains(&urlencoding_param(&expected_sub)));
    assert!(master_text.contains(&format!("&token={member_tok}")));
    assert!(
        master_text
            .contains("#EXT-X-SESSION-KEY:METHOD=AES-128,URI=\"/api/v1/video/online/hls-proxy?")
    );
    assert!(master_text.contains("#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"zh\",URI=\"/api/v1/video/online/hls-proxy?"));
    assert!(master_text.contains(
        "#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=60000,URI=\"/api/v1/video/online/hls-proxy?"
    ));

    let sub_proxy_line = master_text
        .lines()
        .find(|l| {
            l.starts_with("/api/v1/video/online/hls-proxy?")
                && l.contains("5000kb%2Fhls%2Findex.m3u8")
        })
        .unwrap();
    let (st, _, media_bytes) = get_bytes_with_auth(&app, sub_proxy_line, None, None).await;
    assert_eq!(st, StatusCode::OK);
    let media_text = String::from_utf8(media_bytes).unwrap();
    assert!(media_text.contains("#EXT-X-KEY:METHOD=AES-128,URI=\"/api/v1/video/online/hls-proxy?"));
    assert!(media_text.contains("#EXT-X-MAP:URI=\"/api/v1/video/online/hls-proxy?"));
    assert!(media_text.contains("#EXT-X-BYTERANGE:376@0"));

    let seg_proxy_line = media_text
        .lines()
        .find(|l| l.starts_with("/api/v1/video/online/hls-proxy?") && l.contains("seg0.ts"))
        .unwrap();
    let (st, hdrs, seg_chunk) =
        get_bytes_with_auth(&app, seg_proxy_line, None, Some("bytes=0-187")).await;
    assert_eq!(st, StatusCode::PARTIAL_CONTENT);
    assert_eq!(seg_chunk.len(), 188);
    assert_eq!(seg_chunk[0], 0x47);
    assert_eq!(hdrs.get(header::CONTENT_TYPE).unwrap(), "video/mp2t");
    assert_eq!(hdrs.get(header::CONTENT_RANGE).unwrap(), "bytes 0-187/376");

    let missing_sid = Uuid::new_v4();
    for endpoint in ["stream-proxy", "hls-proxy", "subtitle-proxy"] {
        let target = urlencoding_param(&format!("{origin}/cdn/v2/master.m3u8"));
        let (st_no_sid, _, _) = get_bytes_with_auth(
            &app,
            &format!("/api/v1/video/online/{endpoint}?url={target}"),
            Some(&member_tok),
            None,
        )
        .await;
        assert_eq!(
            st_no_sid,
            StatusCode::BAD_REQUEST,
            "missing source_id must be rejected on {endpoint}"
        );

        let (st_unknown, _, _) = get_bytes_with_auth(
            &app,
            &format!("/api/v1/video/online/{endpoint}?url={target}&source_id={missing_sid}"),
            Some(&member_tok),
            None,
        )
        .await;
        assert_eq!(
            st_unknown,
            StatusCode::NOT_FOUND,
            "nonexistent source_id must be rejected on {endpoint}"
        );

        let (st_foreign, _, _) = get_bytes_with_auth(
            &app,
            &format!("/api/v1/video/online/{endpoint}?url={target}&source_id={apple_id}"),
            Some(&member_tok),
            None,
        )
        .await;
        assert_eq!(
            st_foreign,
            StatusCode::NOT_FOUND,
            "another user's source_id must return 404 on {endpoint}"
        );
    }

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/hls-proxy?url={}&source_id={m_apple_id}",
            urlencoding_param(&format!("{origin}/cdn/oversized.m3u8"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let del_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/plugins/{suoni_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_tok}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_res.status(), StatusCode::NO_CONTENT);

    mock_handle.abort();
}

#[tokio::test]
async fn ssrf_blocks_loopback_and_redirects_when_allow_private_ips_is_false() {
    let (_tmp, app, admin_tok, member_tok) = setup_test_app(false).await;
    let (origin, _, mock_handle) = start_mock_video_origin().await;

    let loopback_plugin = format!(
        r#"export default definePlugin({{
            id: "loopback.source",
            name: "Loopback Source",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{origin}",
            async getCategories(ctx) {{
                return ctx.http.get("{origin}/applecms/api.php/provide/vod/?ac=list").json();
            }},
            async search() {{ return []; }},
            async getDetail() {{ return {{ id: "1", title: "T", playGroups: [] }}; }}
        }});"#
    );
    let src_payload = serde_json::json!({ "content": loopback_plugin });
    let (st_adm, adm_imp) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &admin_tok,
        src_payload.clone(),
    )
    .await;
    assert_eq!(st_adm, StatusCode::OK);
    let admin_sid = adm_imp["sources"][0]["id"].as_str().unwrap();

    // Member cannot use admin's source_id
    let (st_foreign, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={admin_sid}",
            urlencoding_param(&format!("{origin}/media/movie.mp4"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st_foreign, StatusCode::NOT_FOUND);

    // Member imports their own plugin and hits SSRF guard
    let (st, imp) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &member_tok,
        src_payload,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sid = imp["sources"][0]["id"].as_str().unwrap();

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/media/movie.mp4"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/hls-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/cdn/v2/master.m3u8"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/poster-proxy?url={}",
            urlencoding_param(&format!("{origin}/posters/earth2.png"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    for blocked in [
        "http://localhost/video.mp4",
        "http://169.254.169.254/latest/meta-data/",
        "http://[::1]/video.mp4",
        "http://10.0.0.1/video.mp4",
        "file:///etc/passwd",
    ] {
        let (st, _, _) = get_bytes_with_auth(
            &app,
            &format!(
                "/api/v1/video/online/stream-proxy?url={}&source_id={sid}",
                urlencoding_param(blocked)
            ),
            Some(&member_tok),
            None,
        )
        .await;
        assert_eq!(
            st,
            StatusCode::BAD_REQUEST,
            "expected SSRF rejection for {blocked}"
        );
    }

    let (st, _) = post_json(
        &app,
        "/api/v1/video/online/categories",
        &member_tok,
        serde_json::json!({ "source_id": sid }),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    mock_handle.abort();
}

#[tokio::test]
async fn proxy_prefix_sniffing_and_segment_ct_normalization_e2e() {
    let (_tmp, app, _admin_tok, member_tok) = setup_test_app(true).await;

    let origin_app = Router::new()
        .route(
            "/stream/chunked-bom",
            get(|| async {
                delayed_chunked_response(
                    "application/octet-stream",
                    vec![
                        (b"\xEF\xBB\xBF  \r\n".to_vec(), 0),
                        (
                            b"#EXTM3U\n#EXTINF:5.0,\nseg_chunked.ts\n#EXT-X-ENDLIST\n".to_vec(),
                            15,
                        ),
                    ],
                )
            }),
        )
        .route(
            "/stream/chunked-html",
            get(|| async {
                delayed_chunked_response(
                    "application/octet-stream",
                    vec![
                        (b"<ht".to_vec(), 0),
                        (b"ml><script>alert(1)</script></html>".to_vec(), 15),
                    ],
                )
            }),
        )
        .route(
            "/media/disguised-html.mp4",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "video/mp4")
                    .body(Body::from(
                        "<!DOCTYPE html><html><script>alert(1)</script></html>",
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/media/disguised-svg.bin",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/octet-stream")
                    .body(Body::from(
                        "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/media/chunked-mp4.mp4",
            get(|| async {
                delayed_chunked_response(
                    "Video/MP4",
                    vec![
                        (b"\x00\x00\x00\x18ftyp".to_vec(), 0),
                        (b"isom\x00\x00\x02\x00isomiso2".to_vec(), 10),
                    ],
                )
            }),
        )
        .route(
            "/stream/chunked-ts.ts",
            get(|| async {
                let mut rest = vec![0xAAu8; 184];
                rest[0] = 0x11;
                delayed_chunked_response(
                    "binary/octet-stream",
                    vec![(vec![0x47, 0x40, 0x00, 0x10], 0), (rest, 10)],
                )
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let (st_imp, imp_res) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &member_tok,
        serde_json::json!({
            "content": format!(
                r#"export default definePlugin({{
                    id: "sniff.proxy.source",
                    name: "SniffProxySource",
                    version: "1.0.0",
                    domain: "video",
                    baseUrl: "{origin}",
                    async search() {{ return []; }},
                    async getDetail() {{ return {{ id: "1", title: "T", playGroups: [] }}; }}
                }});"#
            )
        }),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let sid = imp_res["sources"][0]["id"].as_str().unwrap();

    let (st, hdrs, body) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/hls-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/stream/chunked-bom"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).unwrap(),
        "application/vnd.apple.mpegurl; charset=utf-8"
    );
    let playlist = String::from_utf8(body).unwrap();
    assert!(
        playlist.starts_with("#EXTM3U\n"),
        "expected rewritten playlist to start on line 1 with #EXTM3U, got: {playlist:?}"
    );
    assert!(playlist.contains(&format!(
        "/api/v1/video/online/hls-proxy?url={}",
        urlencoding_param(&format!("{origin}/stream/seg_chunked.ts"))
    )));

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/hls-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/stream/chunked-html"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/stream/chunked-html"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/media/disguised-html.mp4"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _, _) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/media/disguised-svg.bin"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, hdrs, mp4_bytes) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/stream-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/media/chunked-mp4.mp4"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdrs.get(header::CONTENT_TYPE).unwrap(), "video/mp4");
    assert_eq!(
        mp4_bytes,
        b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2"
    );

    let (st, hdrs, ts_bytes) = get_bytes_with_auth(
        &app,
        &format!(
            "/api/v1/video/online/hls-proxy?url={}&source_id={sid}",
            urlencoding_param(&format!("{origin}/stream/chunked-ts.ts"))
        ),
        Some(&member_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdrs.get(header::CONTENT_TYPE).unwrap(), "video/mp2t");
    assert_eq!(ts_bytes.len(), 188);
    assert_eq!(&ts_bytes[..5], &[0x47, 0x40, 0x00, 0x10, 0x11]);

    srv.abort();
}

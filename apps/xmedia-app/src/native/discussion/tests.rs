use super::*;
#[tokio::test]
async fn chapter_paragraph_reply_and_video_timelines_are_separate() {
    let tmp = tempfile::tempdir().unwrap();
    let c = Client::open(tmp.path().join("library")).await.unwrap();
    let source =
        json!({"source_id":uuid::Uuid::new_v4(),"book_url":"https://example.org/book?id=1&a=2"});
    let key = Target::new(Kind::Book, None, Some(&source), "ch:3".into()).unwrap();
    assert_eq!(key.scope(), "online");
    let mut v = key.payload();
    v["content"] = json!("本章");
    post(&c, "/interactions/comments", v.clone()).await.unwrap();
    v["anchor_type"] = json!("paragraph");
    v["anchor_value"] = json!("2|4f9f2cab");
    v["content"] = json!("段落");
    let root = post(&c, "/interactions/comments", v.clone()).await.unwrap();
    v["parent_id"] = root["id"].clone();
    v["content"] = json!("回复");
    post(&c, "/interactions/comments", v).await.unwrap();
    let comments = c
        .json(&format!(
            "/interactions/comments?{}&anchor_type=none&anchor_value=",
            key.query()
        ))
        .await
        .unwrap();
    assert_eq!(comments["total"], 1);
    assert_eq!(comments["items"][0]["content"], "本章");
    assert_eq!(key.counts(&c).await.unwrap()["2|4f9f2cab"], 2);
    let mut other = key.clone();
    other.sub = "ch:4".into();
    assert!(other.counts(&c).await.unwrap()["2|4f9f2cab"].is_null());
    c.request(
        Method::DELETE,
        &format!("/interactions/comments/{}", str_at(&root, "id")),
        None,
    )
    .await
    .unwrap();
    assert!(key.counts(&c).await.unwrap()["2|4f9f2cab"].is_null());
    let video = Target::new(Kind::Video, Some(uuid::Uuid::new_v4()), None, String::new()).unwrap();
    let mut v = video.payload();
    v["text"] = json!("测试弹幕");
    v["anchor_ms"] = json!(1234);
    v["mode"] = json!("top");
    post(&c, "/interactions/danmaku", v).await.unwrap();
    let result = c
        .json(&format!("/interactions/danmaku?{}", video.query()))
        .await
        .unwrap();
    assert_eq!(result["items"][0]["anchor_ms"], 1234);
    assert_eq!(result["items"][0]["mode"], "top");
}

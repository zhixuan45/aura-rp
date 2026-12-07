use base64::{engine::general_purpose::STANDARD, Engine};
use mellowlight_context_engine::{
    build_short_term_distill_prompt,
    inline_stickers::{model_message_content, snapshot_stickers},
    parse_st_v2_json, ContextAssembler,
};
use mellowlight_core_types::{Message, MessageBranch, MessageRole, ProviderConfig, Sticker};
use mellowlight_gateway::{classify_sticker_image, FailoverRouter};
use mellowlight_storage::Database;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/abkAAAAASUVORK5CYII=";

// Serve real HTTP to exercise both serialization and parsing without a paid model.
async fn serve_responses(listener: TcpListener, responses: Vec<Value>) -> Vec<Value> {
    let mut requests = Vec::new();
    for response in responses {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = BufReader::new(stream);
        let mut length = None;
        loop {
            let mut header = String::new();
            assert_ne!(socket.read_line(&mut header).await.unwrap(), 0);
            if header == "\r\n" {
                break;
            }
            if let Some((key, val)) = header.split_once(':') {
                if key.eq_ignore_ascii_case("Content-Length") {
                    length = Some(val.trim().parse::<usize>().unwrap());
                }
            }
        }
        let mut body = vec![0; length.unwrap()];
        socket.read_exact(&mut body).await.unwrap();
        requests.push(serde_json::from_slice(&body).unwrap());
        let body = response.to_string();
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        socket.get_mut().write_all(reply.as_bytes()).await.unwrap();
    }
    requests
}

fn completion(text: &str, tool: Option<(&str, &str, Value)>) -> Value {
    let mut message = json!({"role":"assistant","content":text});
    if let Some((id, name, args)) = &tool {
        message["tool_calls"] = json!([{"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}}]);
    }
    json!({"model":"fixture","choices":[{"message":message,"finish_reason":if tool.is_some() {"tool_calls"} else {"stop"}}]})
}

#[tokio::test]
async fn gemini_returns_the_call_identity_and_keeps_stickers_between_text_parts() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider: ProviderConfig = serde_json::from_value(json!({
        "id":"local","name":"local","kind":"gemini","model":"fixture",
        "baseUrl": format!("http://{}/v1beta",listener.local_addr().unwrap()),
        "rpmLimit":0,"tpmLimit":0,"safetyBlockNone":false,"enabled":true,"priority":0
    }))
    .unwrap();
    let parts = json!([
        {"text":"内部思考","thought":true},
        {"text":"早。"},
        {"functionCall":{"name":"send_sticker","id":"call-a","args":{"sticker_id":"wave"}},"thoughtSignature":"signature"},
        {"text":"又见面了。"},
        {"functionCall":{"name":"send_sticker","id":"call-b","args":{"sticker_id":"wave"}}}
    ]);
    let turn = |parts: Value| json!({"candidates":[{"content":{"role":"model","parts":parts},"finishReason":"STOP"}]});
    let server = tokio::spawn(serve_responses(
        listener,
        vec![turn(parts.clone()), turn(json!([{"text":"请进。"}]))],
    ));
    let card = parse_st_v2_json(r#"{"name":"小夏"}"#).unwrap();
    let request = ContextAssembler::default().assemble("s", &card, None, &[], &[], None, None);
    let sticker = Sticker {
        id: "wave".into(),
        category: "问候".into(),
        keywords: vec![],
        description: "挥手".into(),
        mime_type: "image/png".into(),
    };
    let router = FailoverRouter::from_configs(vec![(provider, String::new())])
        .with_chat_stickers(vec![sticker]);
    let reply = router.complete_chat(&request).await.unwrap();
    assert_eq!(
        reply.content,
        "早。[[sticker:wave]]又见面了。[[sticker:wave]]请进。"
    );
    let requests = server.await.unwrap();
    let contents = requests[1]["contents"].as_array().unwrap();
    assert_eq!(contents[contents.len() - 2]["parts"], parts);
    let results = contents.last().unwrap()["parts"].as_array().unwrap();
    assert_eq!(results[0]["functionResponse"]["id"], "call-a");
    assert_eq!(results[1]["functionResponse"]["id"], "call-b");
}

#[tokio::test]
async fn classify_confirm_mix_search_send_and_continue() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider: ProviderConfig = serde_json::from_value(json!({
        "id":"local","name":"local","kind":"openAiCompat","model":"fixture","baseUrl":url,
        "rpmLimit":0,"tpmLimit":0,"safetyBlockNone":false,"enabled":true,"priority":0
    }))
    .unwrap();
    let server = tokio::spawn(serve_responses(
        listener,
        vec![
            completion(
                r#"{"category":"问候","keywords":["挥手"],"description":"挥手"}"#,
                None,
            ),
            completion(
                "",
                Some((
                    "lookup",
                    "search_stickers",
                    json!({"query":"挥手","category":"问候"}),
                )),
            ),
            completion(
                "收到，",
                Some(("send", "send_sticker", json!({"sticker_id":"wave"}))),
            ),
            completion("明天见。", None),
        ],
    ));
    let db = Database::connect("sqlite::memory:").await.unwrap();
    let draft = classify_sticker_image(&provider, "", PNG).await.unwrap();
    assert!(db.list_stickers(None, None).await.unwrap().is_empty());
    let bytes = STANDARD.decode(PNG.split_once(',').unwrap().1).unwrap();
    let sticker = db
        .store_sticker(
            &Sticker {
                id: "wave".into(),
                mime_type: "image/png".into(),
                category: draft.category,
                keywords: draft.keywords,
                description: format!("笑着{}", draft.description),
            },
            &bytes,
        )
        .await
        .unwrap();
    assert_eq!(db.get_sticker_image(&sticker.id).await.unwrap().1, bytes);
    let catalog = db.list_stickers(None, None).await.unwrap();
    let text = "你好[[sticker:wave]]，明天见[[sticker:wave]]！";
    assert!(snapshot_stickers(
        text,
        None,
        db.chat_stickers_enabled().await.unwrap(),
        &catalog
    )
    .is_err());
    db.set_chat_stickers_enabled(true).await.unwrap();
    let user = MessageBranch {
        id: "u1".into(),
        content: text.into(),
        sticker_descriptions: snapshot_stickers(text, None, true, &catalog).unwrap(),
        media_attachments: vec![],
        model_used: None,
        token_usage: None,
        created_at: 1,
    };
    let msg = Message {
        id: "m".into(),
        session_id: "s".into(),
        role: MessageRole::User,
        branches: vec![user.clone()],
        active_branch: 0,
        created_at: 1,
    };
    let history = [msg];
    let card = parse_st_v2_json(r#"{"name":"小夏"}"#).unwrap();
    db.upsert_character(&card).await.unwrap();
    db.create_session(
        &serde_json::from_value(json!({
            "id":"s","characterId":card.id,"title":"对话","pinned":false,"unreadCount":0,
            "lastMessagePreview":"","updatedAt":1
        }))
        .unwrap(),
    )
    .await
    .unwrap();
    db.insert_message(&history[0]).await.unwrap();
    let history = db.list_messages("s").await.unwrap();
    assert_eq!(history[0].branches[0].content, text);
    let request = ContextAssembler::default().assemble("s", &card, None, &[], &history, None, None);
    assert_eq!(
        request.messages[0].content,
        "你好〔表情：笑着挥手〕，明天见〔表情：笑着挥手〕！"
    );
    let distill = build_short_term_distill_prompt("s", "小夏", &history);
    assert!(distill.messages[0]
        .content
        .contains(&request.messages[0].content));

    let router = FailoverRouter::from_configs(vec![(provider, String::new())])
        .with_chat_stickers(catalog.clone());
    let reply = router.complete_chat(&request).await.unwrap();
    assert_eq!(reply.content, "收到，[[sticker:wave]]明天见。");
    let descriptions = snapshot_stickers(&reply.content, None, true, &catalog).unwrap();
    let assistant = MessageBranch {
        content: reply.content,
        sticker_descriptions: descriptions,
        ..user
    };
    assert_eq!(
        model_message_content(&assistant),
        "收到，〔表情：笑着挥手〕明天见。"
    );
    let mut saved_reply = history[0].clone();
    saved_reply.id = "reply".into();
    saved_reply.role = MessageRole::Assistant;
    saved_reply.branches = vec![assistant.clone()];
    db.insert_message(&saved_reply).await.unwrap();
    db.set_chat_stickers_enabled(false).await.unwrap();
    let edited_text = "晚安[[sticker:wave]]";
    let edited = db
        .edit_message_branch_with_stickers("reply", None, edited_text, |branch| {
            snapshot_stickers(edited_text, Some(branch), false, &[])
        })
        .await
        .unwrap();
    assert_eq!(
        model_message_content(&edited.branches[0]),
        "晚安〔表情：笑着挥手〕"
    );
    assert!(snapshot_stickers("[[sticker:missing]]", None, true, &catalog).is_err());
    assert!(snapshot_stickers("[[sticker:]]", None, true, &catalog).is_err());
    assert!(snapshot_stickers("再见[[sticker:wave]]", Some(&assistant), false, &[]).is_ok());
    assert!(snapshot_stickers(
        "[[sticker:wave]][[sticker:wave]]",
        Some(&assistant),
        false,
        &[]
    )
    .is_err());
    let requests = server.await.unwrap();
    assert_eq!(
        requests[0]["messages"][0]["content"][1]["image_url"]["url"],
        PNG
    );
    assert_eq!(requests[1]["tools"].as_array().unwrap().len(), 2);
    for body in &requests[1..] {
        let wire = body.to_string();
        assert!(wire.contains(&request.messages[0].content));
        assert!(!wire.contains("data:image"));
        assert!(!wire.contains("[[sticker:wave]]"));
    }
    for (body, id) in requests[2..].iter().zip(["lookup", "send"]) {
        let result = body["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(result["role"], "tool");
        assert_eq!(result["tool_call_id"], id);
    }
}

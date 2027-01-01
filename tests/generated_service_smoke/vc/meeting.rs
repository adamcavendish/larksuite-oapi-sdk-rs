use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::service::vc::{
    InviteMeetingReqBody, KickoutMeetingReqBody, MeetingUser, NoteTranscriptFormat,
    NoteTranscriptQuery, SearchMeetingsQuery, SetHostMeetingOutcome, SetHostMeetingReqBody,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody};
use serde_json::json;

use super::prelude::{
    GetMeetingListQuery, ListMeetingByNoQuery, PageQuery, RequestOption, client_for, http_response,
    http_response_with_headers, mock_server_with_requests,
};
use crate::common::{check, success};

// VC meeting smoke tests

#[tokio::test]
async fn vc_meeting_list_by_no_query_smoke() {
    let body = r#"{"code":0,"msg":"ok","data":{"meeting_briefs":[{"id":"m-1","topic":"Sprint Review"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let query = ListMeetingByNoQuery::new("meeting-no", "1700000000", "1700000100")
        .page(PageQuery::new().page_size(20).page_token("next-page"))
        .user_id_type("open_id");
    let resp = client
        .vc()
        .meeting
        .list_by_no_query(&query, &RequestOption::default())
        .await
        .unwrap();

    assert!(resp.success());
    assert_eq!(resp.data.unwrap().meeting_briefs.len(), 1);
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/vc/v1/meetings/list_by_no?"));
    assert!(request.contains("meeting_no=meeting-no"));
    assert!(request.contains("start_time=1700000000"));
    assert!(request.contains("end_time=1700000100"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn vc_get_meeting_positional_adapter_smoke() {
    let body = r#"{"code":0,"msg":"ok","data":{"meeting":{"id":"m-1","topic":"Sprint Review"}}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let resp = client
        .vc()
        .meeting_list
        .get(
            "m-1",
            "",
            Some(1),
            Some("meeting-no"),
            Some("user-1"),
            Some("room-1"),
            Some(20),
            Some("next-page"),
            Some("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    assert!(resp.success());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/vc/v1/meeting_list?"));
    assert!(request.contains("start_time=m-1"));
    assert!(request.contains("end_time="));
    assert!(request.contains("meeting_status=1"));
    assert!(request.contains("meeting_no=meeting-no"));
    assert!(request.contains("user_id=user-1"));
    assert!(request.contains("room_id=room-1"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn vc_get_meeting_smoke() {
    let body = r#"{"code":0,"msg":"ok","data":{"meeting":{"id":"m-1","topic":"Sprint Review"}}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let query = GetMeetingListQuery::new("m-1", "")
        .page(PageQuery::new().page_size(20).page_token("next-page"))
        .user_id_type("open_id");
    let resp = client
        .vc()
        .meeting_list
        .get_by_query(&query, &RequestOption::default())
        .await
        .unwrap();

    assert!(resp.success());
    assert!(resp.data.is_some());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/vc/v1/meeting_list?"));
    assert!(request.contains("start_time=m-1"));
    assert!(request.contains("end_time="));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn meeting_detail_keeps_the_note_id_and_links() {
    let body = r#"{"code":0,"data":{"meeting":{"id":"m1","note_id":"note1","app_link":"https://example.org/meeting","calendar_event_id":"evt1"}}}"#;
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;
    let option = user();
    let detail = client_for(addr)
        .vc()
        .meeting
        .get("m1", None, &option)
        .await
        .unwrap();
    let meeting = detail.data.unwrap().meeting.unwrap();
    assert_eq!(meeting.note_id.as_deref(), Some("note1"));
    assert_eq!(
        meeting.app_link.as_deref(),
        Some("https://example.org/meeting")
    );
    assert_eq!(meeting.calendar_event_id.as_deref(), Some("evt1"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "GET /open-apis/vc/v1/meetings/m1",
        "user",
        None,
    );
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    }
}

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn artifact_only_reads_distinguish_unavailable_and_hidden_documents() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"related_artifacts":{"note_doc_token":"note-doc","verbatim_doc_token":""}})),
        success(json!({"related_artifacts":{}})),
    ])
    .await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    let data = meeting
        .related_artifacts("m/中%", &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.meeting.is_none());
    let artifacts = data.related_artifacts.unwrap();
    assert_eq!(artifacts.note_doc_token.as_deref(), Some("note-doc"));
    assert_eq!(artifacts.verbatim_doc_token.as_deref(), Some(""));
    let hidden = meeting
        .related_artifacts("m/中%", &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .related_artifacts
        .unwrap();
    assert!(hidden.note_doc_token.is_none());
    assert!(hidden.verbatim_doc_token.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, token) in requests.iter().zip(["tenant", "user"]) {
        check(
            request,
            "GET /open-apis/vc/v1/meetings/m%2F%E4%B8%AD%25?query_mode=1",
            token,
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn note_detail_preserves_document_types_and_source_without_fetching_content() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"note":{
            "creator_id":"creator","create_time":"1700000000","note_display_type":1,
            "note_source":{"source_type":"meeting","source_entity_id":"m1"},
            "artifacts":[{"artifact_type":2,"doc_token":"transcript"},{"artifact_type":77},{"artifact_type":1,"doc_token":"summary","create_time":"1700000001"}],
            "references":[{"reference_type":10,"doc_token":"ref"}]
        }})),
        success(json!({"note":{"display_type":2,"artifacts":[]}})),
        success(json!({"note":{"note_display_type":17,"display_type":2}})),
    ]).await;
    let client = client_for(addr);
    let notes = client.vc().note();
    let note = notes
        .get("n/中%", Some("union_id"), &tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .note
        .unwrap();
    assert_eq!(note.creator_id.as_deref(), Some("creator"));
    assert_eq!(note.create_time.as_deref(), Some("1700000000"));
    assert_eq!(note.display_type(), Some(1));
    assert_eq!(note.note_doc_token(), Some("summary"));
    assert_eq!(note.verbatim_doc_token(), Some("transcript"));
    assert_eq!(
        note.note_source.unwrap().source_entity_id.as_deref(),
        Some("m1")
    );
    assert_eq!(note.artifacts.unwrap()[1].artifact_type, Some(77));
    assert_eq!(
        note.references.unwrap()[0].doc_token.as_deref(),
        Some("ref")
    );
    let unified = notes
        .get("n", None, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .note
        .unwrap();
    assert!(unified.is_unified());
    assert!(unified.artifacts.unwrap().is_empty());
    let unknown = notes
        .get("n", None, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .note
        .unwrap();
    assert_eq!(unknown.display_type(), Some(17));
    assert!(!unknown.is_unified());
    assert!(unknown.artifacts.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/vc/v1/notes/n%2F%E4%B8%AD%25?user_id_type=union_id",
        "tenant",
        None,
    );
    check(&requests[1], "GET /open-apis/vc/v1/notes/n", "user", None);
    server.abort();
}

#[tokio::test]
async fn meeting_search_retains_filters_and_notices_across_empty_pages_and_errors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[],"notice":"partial","total":200,"has_more":true,"page_token":"page +/"})),
        http_response(200, r#"{"code":123,"msg":"rejected"}"#),
        success(json!({"items":[{"id":"m1","display_info":"<h>review</h>","meta_data":{"app_link":"link","avatar":"cover","description":"desc"}}],"has_more":false,"page_token":"ignore"})),
        success(json!({"items":[]})),
    ]).await;
    let client = client_for(addr);
    let option = tenant();
    let query = SearchMeetingsQuery::new()
        .organizer_ids(&["ou_host"])
        .participant_ids(&["ou_member"])
        .open_room_ids(&["room"])
        .start_time("2026-12-02T00:00:00+08:00")
        .end_time("2026-12-01T16:00:00Z")
        .page_size(30);
    let mut pages = client.vc().meeting.search_pages(query, &option);
    assert!(requests.lock().unwrap().is_empty());
    let page = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(page.total, Some(200));
    assert_eq!(page.notice.as_deref(), Some("partial"));
    assert!(page.items.unwrap().is_empty());
    assert!(matches!(pages.next().await, Err(LarkError::Api(e)) if e.code == 123));
    assert_eq!(pages.next_page_token(), Some("page +/"));
    let page = pages.next().await.unwrap().unwrap().data.unwrap();
    let item = &page.items.unwrap()[0];
    assert_eq!(item.id.as_deref(), Some("m1"));
    assert_eq!(item.display_info.as_deref(), Some("<h>review</h>"));
    assert_eq!(
        item.meta_data.as_ref().unwrap().description.as_deref(),
        Some("desc")
    );
    assert!(pages.next().await.unwrap().is_none());
    let keyword = "会".repeat(50);
    client
        .vc()
        .meeting
        .search(
            &SearchMeetingsQuery::new().query(&keyword).page_size(1),
            &user(),
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let body = json!({"meeting_filter":{"organizer_ids":["ou_host"],"participant_ids":["ou_member"],"open_room_ids":["room"],"start_time":{"start_time":"2026-12-02T00:00:00+08:00","end_time":"2026-12-01T16:00:00Z"}}});
    check(
        &requests[0],
        "POST /open-apis/vc/v1/meetings/search?page_size=30",
        "tenant",
        Some(body.clone()),
    );
    for request in &requests[1..3] {
        check(
            request,
            "POST /open-apis/vc/v1/meetings/search?page_size=30&page_token=page+%2B%2F",
            "tenant",
            Some(body.clone()),
        );
    }
    check(
        &requests[3],
        "POST /open-apis/vc/v1/meetings/search?page_size=1",
        "user",
        Some(json!({"query":keyword})),
    );
    server.abort();
}

#[tokio::test]
async fn transcript_pages_preserve_content_and_large_cursors_across_failed_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"transcript":{"markdown":"# first\n"},"has_more":true,"next_cursor_id":7648924766078847940_u64})),
        http_response(200, r#"{"code":123,"msg":"retry later"}"#),
        success(json!({"has_more":true,"next_cursor_id":"abc +"})),
        success(json!({"transcript":{"markdown":"second\n"},"has_more":false})),
        success(json!({"transcript":{"plain_text":"hello"},"has_more":false})),
    ]).await;
    let client = client_for(addr);
    let option = user();
    let query = NoteTranscriptQuery::new("n/中%", NoteTranscriptFormat::Markdown, "zh_cn");
    let mut pages = client.vc().note().transcript_pages(query, &option);
    assert!(requests.lock().unwrap().is_empty());
    let data = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(
        data.transcript.unwrap().markdown.as_deref(),
        Some("# first\n")
    );
    assert!(matches!(pages.next().await, Err(LarkError::Api(e)) if e.code == 123));
    assert_eq!(pages.next_cursor_id(), Some("7648924766078847940"));
    assert!(
        pages
            .next()
            .await
            .unwrap()
            .unwrap()
            .data
            .unwrap()
            .transcript
            .is_none()
    );
    let data = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(
        data.transcript.unwrap().markdown.as_deref(),
        Some("second\n")
    );
    assert!(pages.next().await.unwrap().is_none());
    let plain =
        NoteTranscriptQuery::new("n", NoteTranscriptFormat::PlainText, "en_us").cursor_id("token");
    let data = client
        .vc()
        .note()
        .transcript(&plain, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.transcript.unwrap().plain_text.as_deref(),
        Some("hello")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (request, prefix) in requests.iter().zip([
        "",
        "cursor_id=7648924766078847940&",
        "cursor_id=7648924766078847940&",
        "cursor_id=abc+%2B&",
    ]) {
        check(
            request,
            &format!(
                "GET /open-apis/vc/v1/notes/n%2F%E4%B8%AD%25/unified_note_transcript?{prefix}format=markdown&locale=zh_cn&page_size=200"
            ),
            "user",
            None,
        );
    }
    check(
        &requests[4],
        "GET /open-apis/vc/v1/notes/n/unified_note_transcript?cursor_id=token&format=plain_text&locale=en_us&page_size=200",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn incomplete_transcript_envelopes_do_not_end_a_traversal_successfully() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(json!({"transcript":{"markdown":"private-chunk"}})),
        success(json!({"has_more":false})),
    ])
    .await;
    let client = client_for(addr);
    let option = user();
    let query =
        NoteTranscriptQuery::new("n", NoteTranscriptFormat::Markdown, "en_us").cursor_id("resume");
    let mut pages = client.vc().note().transcript_pages(query, &option);
    for _ in 0..2 {
        let error = pages.next().await.unwrap_err();
        assert!(!format!("{error:?} {error}").contains("private-chunk"));
        assert_eq!(pages.next_cursor_id(), Some("resume"));
    }
    assert!(pages.next().await.unwrap().is_some());
    assert!(pages.next().await.unwrap().is_none());
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn meeting_and_transcript_traversals_stop_on_cycles_and_missing_continuations() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":"b"})),
        success(json!({"has_more":true,"page_token":"a"})),
        success(json!({"has_more":true})),
        success(json!({"has_more":true,"next_cursor_id":"b"})),
        success(json!({"has_more":true,"next_cursor_id":"a"})),
        success(json!({"has_more":true})),
        success(json!({"has_more":true,"next_cursor_id":0})),
    ])
    .await;
    let client = client_for(addr);
    let option = user();
    let query = SearchMeetingsQuery::new()
        .end_time("2026-12-24T00:00:00Z")
        .page_token("a");
    let mut search = client.vc().meeting.search_pages(query, &option);
    search.next().await.unwrap().unwrap();
    assert!(matches!(
        search.next().await,
        Err(LarkError::RepeatedPageToken)
    ));
    assert!(search.next().await.unwrap().is_none());
    let mut search = client.vc().meeting.search_pages(query, &option);
    assert!(matches!(
        search.next().await,
        Err(LarkError::MissingPageToken)
    ));
    let query =
        NoteTranscriptQuery::new("n", NoteTranscriptFormat::Markdown, "zh_cn").cursor_id("a");
    let mut transcript = client.vc().note().transcript_pages(query, &option);
    transcript.next().await.unwrap().unwrap();
    assert!(matches!(
        transcript.next().await,
        Err(LarkError::RepeatedPageToken)
    ));
    assert!(transcript.next().await.unwrap().is_none());
    for _ in 0..2 {
        let mut transcript = client.vc().note().transcript_pages(query, &option);
        assert!(matches!(
            transcript.next().await,
            Err(LarkError::MissingPageToken)
        ));
        assert!(transcript.next().await.unwrap().is_none());
    }
    assert_eq!(requests.lock().unwrap().len(), 7);
    server.abort();
}

#[tokio::test]
async fn invalid_meeting_reads_fail_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let vc = client.vc();
    let notes = vc.note();
    let option = user();
    let search = SearchMeetingsQuery::new();
    let too_long = "会".repeat(51);
    for query in [
        search,
        search.query(" "),
        search.query(&too_long),
        search.query("k").page_size(0),
        search.query("k").page_size(31),
        search.query("k").page_token(""),
        search.organizer_ids(&["bad"]),
        search.participant_ids(&[]),
        search.participant_ids(&["ou_a"; 129]),
        search.open_room_ids(&["r"; 129]),
        search.open_room_ids(&[" "]),
        search.start_time("2026-12-24"),
        search
            .start_time("2026-12-24T00:00:00Z")
            .end_time("2026-12-24T01:00:00+08:00"),
    ] {
        assert!(matches!(
            vc.meeting.search(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let transcript = NoteTranscriptQuery::new("n", NoteTranscriptFormat::Markdown, "en_us");
    for invalid in ["", " ", ".", ".."] {
        assert!(matches!(
            vc.meeting.get(invalid, None, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            vc.meeting.related_artifacts(invalid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            notes.get(invalid, None, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        let query = NoteTranscriptQuery::new(invalid, NoteTranscriptFormat::Markdown, "en_us");
        assert!(matches!(
            notes.transcript(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for query in [
        transcript.cursor_id("0"),
        transcript.cursor_id(" "),
        NoteTranscriptQuery::new("n", NoteTranscriptFormat::PlainText, " "),
    ] {
        assert!(matches!(
            notes.transcript(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for invalid in [
        tenant(),
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            notes.transcript(&transcript, &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    let override_client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for (sdk, invalid) in [
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..user()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
        (&override_client, user()),
    ] {
        let vc = sdk.vc();
        assert!(matches!(
            vc.meeting.search(&search.query("k"), &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            vc.meeting.related_artifacts("m", &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            vc.note().get("n", None, &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            vc.note().transcript(&transcript, &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn vc_read_diagnostics_protect_typed_raw_and_compatibility_requests() {
    use tracing_subscriber::fmt::MakeWriter;

    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let rejected = http_response_with_headers(
        403,
        "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
        r#"{"code":123,"msg":"private-echo","data":"private-data"}"#,
    );
    let mut responses = vec![rejected; 11];
    responses.push(success(
        json!({"has_more":false,"transcript":{"markdown":"private-transcript"}}),
    ));
    responses.push(success(
        json!({"has_more":true,"next_cursor_id":1.5,"transcript":{"markdown":"private-malformed"}}),
    ));
    responses.push(http_response(200, r#"{"code":456,"msg":"ordinary"}"#));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let vc = client.vc();
    let option = user();
    let search = SearchMeetingsQuery::new()
        .query("private-text")
        .participant_ids(&["ou_private-person"])
        .page_token("private-token");
    let transcript =
        NoteTranscriptQuery::new("private-note", NoteTranscriptFormat::Markdown, "en_us")
            .cursor_id("private-cursor");
    let bridge = client.go_compatibility();
    let mut errors = vec![
        vc.meeting
            .get("private-id", None, &option)
            .await
            .unwrap_err(),
        vc.meeting
            .related_artifacts("private-id", &option)
            .await
            .unwrap_err(),
        vc.meeting.search(&search, &option).await.unwrap_err(),
        vc.note()
            .get("private-note", None, &option)
            .await
            .unwrap_err(),
        vc.note()
            .transcript(&transcript, &option)
            .await
            .unwrap_err(),
        bridge
            .request(
                GoCompatibilityEndpoint::PostVcV1MeetingsSearch,
                [] as [(&str, &str); 0],
                [("page_token", "private-token")],
                Some(ReqBody::json(&search).unwrap()),
                &option,
            )
            .await
            .unwrap_err(),
        bridge
            .request(
                GoCompatibilityEndpoint::GetVcV1NotesByNoteId,
                [("note_id", "private-note")],
                [] as [(&str, &str); 0],
                None,
                &option,
            )
            .await
            .unwrap_err(),
    ];
    for (method, path) in [
        (http::Method::GET, "meetings/private-id?query_mode=1"),
        (http::Method::GET, "notes/private-note/"),
        (
            http::Method::GET,
            "notes/private-note/unified_note_transcript?cursor_id=private-cursor",
        ),
        (
            http::Method::POST,
            "meetings/search?page_token=private-token",
        ),
    ] {
        let mut req = ApiReq::new(
            method.clone(),
            format!("/gateway/open-apis/vc/./v1/extra/%2e%2e/{path}"),
        );
        if method == http::Method::POST {
            req.body = Some(ReqBody::json(&search).unwrap());
        }
        errors.push(
            client
                .raw_request_typed_with_token::<serde_json::Value>(
                    req,
                    AccessTokenType::User,
                    &option,
                )
                .await
                .unwrap_err(),
        );
    }
    for error in errors {
        assert!(!format!("{error} {error:?}").contains("private-"));
        let LarkError::Api(api) = error else {
            panic!("expected a platform error")
        };
        assert_eq!(api.code, 123);
        assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let page = vc.note().transcript(&transcript, &option).await.unwrap();
    assert_eq!(
        page.data.unwrap().transcript.unwrap().markdown.as_deref(),
        Some("private-transcript")
    );
    let malformed = vc
        .note()
        .transcript(&transcript, &option)
        .await
        .unwrap_err();
    assert!(!format!("{malformed:?} {malformed}").contains("private-"));
    let control = ApiReq::new(http::Method::GET, "/open-apis/vc/v1/meetings/list_by_no");
    let error = client
        .raw_request_typed_with_token::<serde_json::Value>(control, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "ordinary"));
    assert_eq!(requests.lock().unwrap().len(), 14);
    drop(guard);
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(!logs.contains("private-"));
    server.abort();
}

fn participant(id: &str) -> MeetingUser {
    MeetingUser {
        id: Some(id.into()),
        user_type: Some(1),
    }
}

fn invitation() -> InviteMeetingReqBody {
    InviteMeetingReqBody {
        invitees: Some(vec![participant("a"), participant("b")]),
    }
}

fn removal() -> KickoutMeetingReqBody {
    KickoutMeetingReqBody {
        kickout_users: Some(vec![participant("a"), participant("b")]),
    }
}

fn host_change() -> SetHostMeetingReqBody {
    SetHostMeetingReqBody {
        host_user: Some(participant("b")),
        old_host_user: Some(participant("a")),
    }
}

#[tokio::test]
async fn participant_removal_accepts_a_user_token_with_or_without_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({})),
        success(json!({"kickout_results":[{"id":"a","result":0}]})),
    ])
    .await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    meeting
        .kickout("m", removal(), None, &user())
        .await
        .unwrap();
    let response = meeting
        .kickout_with_results("m", removal(), None, &user())
        .await
        .unwrap();
    assert_eq!(
        response.data.unwrap().kickout_results.unwrap()[0].result,
        Some(0)
    );
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    for req in sent.iter() {
        check(
            req,
            "POST /open-apis/vc/v1/meetings/m/kickout",
            "user",
            Some(json!({"kickout_users":[{"id":"a","user_type":1},{"id":"b","user_type":1}]})),
        );
    }
}

#[tokio::test]
async fn meeting_operations_keep_individual_results_in_server_order() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"invite_results": [
            {"id": "b", "user_type": 91, "status": 0},
            {"id": "a", "status": 877}
        ]})),
        success(json!({"kickout_results": [
            {"id": "b", "user_type": 8, "result": -1},
            {"id": "a", "result": 0}
        ]})),
    ])
    .await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    let invites = meeting
        .invite_with_results("会/%", invitation(), Some("open_id"), &user())
        .await
        .unwrap();
    assert!(invites.success());
    let results = invites.data.unwrap().invite_results.unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].id.as_deref(), Some("b"));
    assert_eq!(results[0].user_type, Some(91));
    assert_eq!(results[0].status, Some(0));
    assert_eq!(results[1].id.as_deref(), Some("a"));
    assert_eq!(results[1].user_type, None);
    assert_eq!(results[1].status, Some(877));

    let kickout = meeting
        .kickout_with_results("会/%", removal(), Some("union_id"), &tenant())
        .await
        .unwrap();
    assert!(kickout.success());
    let results = kickout.data.unwrap().kickout_results.unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].id.as_deref(), Some("b"));
    assert_eq!(results[0].user_type, Some(8));
    assert_eq!(results[0].result, Some(-1));
    assert_eq!(results[1].id.as_deref(), Some("a"));
    assert_eq!(results[1].result, Some(0));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "PATCH /open-apis/vc/v1/meetings/%E4%BC%9A%2F%25/invite?user_id_type=open_id",
        "user",
        Some(json!({"invitees":[{"id":"a","user_type":1},{"id":"b","user_type":1}]})),
    );
    check(
        &requests[1],
        "POST /open-apis/vc/v1/meetings/%E4%BC%9A%2F%25/kickout?user_id_type=union_id",
        "tenant",
        Some(json!({"kickout_users":[{"id":"a","user_type":1},{"id":"b","user_type":1}]})),
    );
    server.abort();
}

#[tokio::test]
async fn meeting_operations_distinguish_absent_empty_and_partial_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({})),
        success(json!({"invite_results":[]})),
        success(json!({"kickout_results":null})),
        success(json!({"kickout_results":[]})),
        success(json!({"invite_results":[{"id":"only"}]})),
        success(json!({"kickout_results":[{"user_type":2}]})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    for present in [false, true] {
        let data = meeting
            .invite_with_results("m", invitation(), None, &user())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(
            data.invite_results.map(|items| items.len()),
            present.then_some(0)
        );
    }
    for present in [false, true] {
        let data = meeting
            .kickout_with_results("m", removal(), None, &tenant())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(
            data.kickout_results.map(|items| items.len()),
            present.then_some(0)
        );
    }
    let ten = InviteMeetingReqBody {
        invitees: Some((0..10).map(|i| participant(&i.to_string())).collect()),
    };
    let data = meeting
        .invite_with_results("m", ten, None, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let items = data.invite_results.unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].status, None);
    let data = meeting
        .kickout_with_results("m", removal(), None, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    let items = data.kickout_results.unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0].id.is_none() && items[0].result.is_none());
    let response = meeting
        .invite_with_results("m", invitation(), None, &user())
        .await
        .unwrap();
    assert!(response.data.is_none());
    assert_eq!(requests.lock().unwrap().len(), 7);
    server.abort();
}

#[tokio::test]
async fn meeting_operations_surface_the_current_host_on_a_rejected_change() {
    let rejected = http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Tt-Logid: diagnostic-id\r\n",
        r#"{"code":123456,"msg":"private-echo","error":{"message":"private-detail"},"data":{"host_user":{"id":"private-current","user_type":77}}}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"host_user":{"id":"b","user_type":1}})),
        rejected,
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    let updated = meeting
        .set_host_with_result("会/%", host_change(), Some("user_id"), &tenant())
        .await
        .unwrap();
    let SetHostMeetingOutcome::Updated(resp) = updated else {
        panic!("expected accepted change")
    };
    assert!(resp.success());
    let host = resp.data.unwrap().host_user.unwrap();
    assert_eq!(host.id.as_deref(), Some("b"));
    assert_eq!(host.user_type, Some(1));
    let rejected = meeting
        .set_host_with_result("m", host_change(), None, &user())
        .await
        .unwrap();
    assert!(!format!("{rejected:?}").contains("private-"));
    let SetHostMeetingOutcome::Rejected { error, host_user } = rejected else {
        panic!("expected a rejection")
    };
    assert_eq!(host_user.id.as_deref(), Some("private-current"));
    assert_eq!(host_user.user_type, Some(77));
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert_eq!(error.code, 123456);
    assert_eq!(
        error.error.unwrap().log_id.as_deref(),
        Some("diagnostic-id")
    );
    for has_data in [true, false] {
        let outcome = meeting
            .set_host_with_result("m", host_change(), None, &user())
            .await
            .unwrap();
        let SetHostMeetingOutcome::Updated(response) = outcome else {
            panic!("expected accepted change")
        };
        assert_eq!(response.data.is_some(), has_data);
        assert!(response.data.and_then(|d| d.host_user).is_none());
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let body =
        json!({"host_user":{"id":"b","user_type":1},"old_host_user":{"id":"a","user_type":1}});
    check(
        &requests[0],
        "PATCH /open-apis/vc/v1/meetings/%E4%BC%9A%2F%25/set_host?user_id_type=user_id",
        "tenant",
        Some(body.clone()),
    );
    check(
        &requests[1],
        "PATCH /open-apis/vc/v1/meetings/m/set_host",
        "user",
        Some(body),
    );
    server.abort();
}

#[tokio::test]
async fn meeting_operations_keep_business_errors_when_the_host_is_unavailable() {
    let invalid = [
        json!(null),
        json!("private-data"),
        json!({}),
        json!({"host_user":null}),
        json!({"host_user":{"id":" "}}),
        json!({"host_user":{"id":123}}),
        json!({"host_user":{"id":"private-id","user_type":"private-type"}}),
    ];
    let mut responses: Vec<_> = invalid
        .iter()
        .map(|data| {
            http_response(
                200,
                &json!({
                    "code":123456,"msg":"private-echo","error":{"log_id":"safe-id"},"data":data
                })
                .to_string(),
            )
        })
        .collect();
    responses.push(http_response(
        403,
        r#"{"code":321,"msg":{},"error":{"log_id":"safe-id"},"data":{"host_user":{"id":"c"}}}"#,
    ));
    responses.push(success(json!({"host_user":"private-malformed"})));
    responses.push(http_response(
        403,
        r#"{"code":0,"data":{"host_user":{"id":"private-id"}}}"#,
    ));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    let option = user();
    let change = || meeting.set_host_with_result("m", host_change(), None, &option);
    for _ in &invalid {
        let err = change().await.unwrap_err();
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(error) = err else {
            panic!("expected a business error")
        };
        assert_eq!(error.code, 123456);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let SetHostMeetingOutcome::Rejected { host_user, error } = change().await.unwrap() else {
        panic!("expected rejected change")
    };
    assert_eq!(error.code, 321);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    assert_eq!(host_user.id.as_deref(), Some("c"));
    for _ in 0..2 {
        let error = change().await.unwrap_err();
        assert!(matches!(error, LarkError::Transport(_)));
        assert!(!format!("{error:?} {error}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), invalid.len() + 3);
    server.abort();
}

#[tokio::test]
async fn meeting_operations_validate_users_and_credentials_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    let user = user();
    let tenant = tenant();
    for id in ["", " ", ".", ".."] {
        assert!(matches!(
            meeting
                .invite_with_results(id, invitation(), None, &user)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            meeting
                .kickout_with_results(id, removal(), None, &tenant)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            meeting
                .set_host_with_result(id, host_change(), None, &tenant)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let managed = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let managed_meeting = managed.vc().meeting;
    let automatic = RequestOption::default();
    for users in [
        None,
        Some(vec![]),
        Some(vec![participant("a"), participant(" ")]),
        Some(vec![MeetingUser::default()]),
    ] {
        let invite = InviteMeetingReqBody {
            invitees: users.clone(),
        };
        let kickout = KickoutMeetingReqBody {
            kickout_users: users,
        };
        assert!(matches!(
            meeting.invite_with_results("m", invite, None, &user).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            managed_meeting
                .kickout_with_results("m", kickout, None, &automatic)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let too_many = InviteMeetingReqBody {
        invitees: Some(vec![participant("a"); 11]),
    };
    assert!(matches!(
        meeting
            .invite_with_results("m", too_many, None, &user)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    for change in [
        SetHostMeetingReqBody {
            host_user: None,
            ..host_change()
        },
        SetHostMeetingReqBody {
            old_host_user: None,
            ..host_change()
        },
        SetHostMeetingReqBody {
            old_host_user: Some(participant("")),
            ..host_change()
        },
    ] {
        assert!(matches!(
            managed_meeting
                .set_host_with_result("m", change, None, &automatic)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        meeting
            .invite_with_results("m", invitation(), None, &tenant)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        managed_meeting
            .kickout_with_results(
                "m",
                removal(),
                None,
                &RequestOption {
                    user_access_token: Some(" ".into()),
                    ..Default::default()
                }
            )
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    let override_client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for (sdk, user_option, tenant_option) in [
        (&client, RequestOption::default(), RequestOption::default()),
        (
            &client,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..Default::default()
            },
            RequestOption {
                tenant_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &client,
            RequestOption {
                headers: Some(headers.clone()),
                ..user.clone()
            },
            RequestOption {
                headers: Some(headers),
                ..tenant.clone()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..user.clone()
            },
            RequestOption {
                file_download: true,
                ..tenant.clone()
            },
        ),
        (&override_client, user, tenant),
    ] {
        let meeting = sdk.vc().meeting;
        for error in [
            meeting
                .invite_with_results("m", invitation(), None, &user_option)
                .await
                .unwrap_err(),
            meeting
                .kickout_with_results("m", removal(), None, &tenant_option)
                .await
                .unwrap_err(),
            meeting
                .set_host_with_result("m", host_change(), None, &tenant_option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn meeting_operations_do_not_replay_writes_or_refresh_a_rejected_token() {
    let redirect = http_response_with_headers(307, "Location: /unexpected\r\n", "");
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        redirect,
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
        success(json!({})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .build()
        .unwrap();
    let meeting = client.vc().meeting;
    assert!(matches!(
        meeting
            .invite_with_results("m", invitation(), None, &user())
            .await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        meeting
            .set_host_with_result("m", host_change(), None, &tenant())
            .await,
        Err(LarkError::Transport(_))
    ));
    let error = meeting
        .kickout_with_results("m", removal(), None, &RequestOption::default())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(error) if error.code == 99991663));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].starts_with("PATCH /open-apis/vc/v1/meetings/m/invite "));
    assert!(requests[1].starts_with("PATCH /open-apis/vc/v1/meetings/m/set_host "));
    assert!(requests[2].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &requests[3],
        "POST /open-apis/vc/v1/meetings/m/kickout",
        "managed",
        Some(json!({"kickout_users":[{"id":"a","user_type":1},{"id":"b","user_type":1}]})),
    );
    server.abort();
}

#[tokio::test]
async fn meeting_operations_keep_the_original_empty_response_methods() {
    let response =
        success(json!({"host_user":{"id":"c"},"invite_results":[],"kickout_results":[]}));
    let (addr, server, requests) = mock_server_with_requests(vec![
        response.clone(),
        response.clone(),
        response,
        http_response(
            200,
            r#"{"code":123,"msg":"rejected","data":{"host_user":{"id":"c"}}}"#,
        ),
    ])
    .await;
    let client = client_for(addr);
    let meeting = client.vc().meeting;
    let responses: [larksuite_oapi_sdk_rs::service::common::EmptyResp; 3] = [
        meeting
            .invite("m", invitation(), None, &user())
            .await
            .unwrap(),
        meeting
            .kickout("m", removal(), None, &tenant())
            .await
            .unwrap(),
        meeting
            .set_host("m", host_change(), None, &tenant())
            .await
            .unwrap(),
    ];
    for response in responses {
        assert!(response.success());
        let body: serde_json::Value = serde_json::from_slice(&response.api_resp.raw_body).unwrap();
        assert_eq!(body["data"]["host_user"]["id"], "c");
    }
    let rejected = meeting.set_host("m", host_change(), None, &user()).await;
    assert!(matches!(rejected, Err(LarkError::Api(e)) if e.code == 123));
    assert_eq!(requests.lock().unwrap().len(), 4);
    server.abort();
}

#[tokio::test]
async fn meeting_operations_redact_typed_and_raw_diagnostics() {
    use tracing_subscriber::fmt::MakeWriter;
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let rejection = http_response_with_headers(
        403,
        "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
        r#"{"code":321,"msg":"private-echo","data":"private-data"}"#,
    );
    let mut responses = vec![rejection; 6];
    responses.push(success(
        json!({"invite_results":[{"id":"private-person","status":1}]}),
    ));
    responses.push(success(json!({"kickout_results":"private-malformed"})));
    responses.push(http_response(
        200,
        r#"{"code":123,"msg":"private-echo","data":{"host_user":{"id":"private-current"}}}"#,
    ));
    responses.push(http_response(200, r#"{"code":123,"msg":"ordinary"}"#));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let meeting = sdk.vc().meeting;
    let invite = InviteMeetingReqBody {
        invitees: Some(vec![participant("private-person")]),
    };
    let kick = KickoutMeetingReqBody {
        kickout_users: Some(vec![participant("private-person")]),
    };
    let change = SetHostMeetingReqBody {
        host_user: Some(participant("private-host")),
        ..host_change()
    };
    let mut errors = vec![
        meeting
            .invite_with_results("private-meeting", invite.clone(), None, &user())
            .await
            .unwrap_err(),
        meeting
            .kickout_with_results("private-meeting", kick.clone(), None, &tenant())
            .await
            .unwrap_err(),
        meeting
            .set_host_with_result("private-meeting", change.clone(), None, &user())
            .await
            .unwrap_err(),
    ];
    for (method, action, token, option) in [
        (http::Method::PATCH, "invite", AccessTokenType::User, user()),
        (
            http::Method::POST,
            "kickout",
            AccessTokenType::Tenant,
            tenant(),
        ),
        (
            http::Method::PATCH,
            "set_host",
            AccessTokenType::Tenant,
            tenant(),
        ),
    ] {
        let mut req = ApiReq::new(
            method,
            format!(
                "/gateway/open-apis/vc/v1/./meetings/extra/%2e%2e/private-meeting/{action}/?x=private-query"
            ),
        );
        req.body = Some(ReqBody::json(&json!({"id":"private-person"})).unwrap());
        errors.push(
            sdk.raw_request_typed_with_token::<serde_json::Value>(req, token, &option)
                .await
                .unwrap_err(),
        );
    }
    for error in errors {
        assert!(!format!("{error} {error:?}").contains("private-"));
        let LarkError::Api(error) = error else {
            panic!("expected platform error")
        };
        assert_eq!(error.code, 321);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let response = meeting
        .invite_with_results("private-meeting", invite, None, &user())
        .await
        .unwrap();
    assert!(!format!("{response:?}").contains("private-"));
    assert_eq!(
        response.data.unwrap().invite_results.unwrap()[0]
            .id
            .as_deref(),
        Some("private-person")
    );
    let error = meeting
        .kickout_with_results("private-meeting", kick, None, &tenant())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Transport(_)));
    assert!(!format!("{error} {error:?}").contains("private-"));
    let outcome = meeting
        .set_host_with_result("private-meeting", change, None, &user())
        .await
        .unwrap();
    assert!(matches!(outcome, SetHostMeetingOutcome::Rejected { .. }));
    assert!(!format!("{outcome:?}").contains("private-"));
    drop(guard);
    let other = ApiReq::new(http::Method::GET, "/open-apis/vc/v1/meetings/m/invite");
    let error = sdk
        .raw_request_typed_with_token::<serde_json::Value>(other, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "ordinary"));
    assert_eq!(requests.lock().unwrap().len(), 10);
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(!logs.contains("private-"));
    for action in ["invite", "kickout", "set_host"] {
        assert!(logs.contains(&format!("/open-apis/vc/v1/meetings/:meeting_id/{action}")));
    }
    server.abort();
}

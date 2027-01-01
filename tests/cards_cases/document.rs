use std::collections::BTreeMap;

use larksuite_oapi_sdk_rs::card::cardkit::{
    CardDocument as CardKitDocument, CardUpdateMetadata, IdempotencyKey, UpdateSequence,
};
use larksuite_oapi_sdk_rs::card::{PatchableCard, SendReadyCard};
use larksuite_oapi_sdk_rs::card::{TemplateColor, v1, v2};
use larksuite_oapi_sdk_rs::event::CallbackCard;
use larksuite_oapi_sdk_rs::service::im::{Destination, OutboundContent, Recipient, SendMessage};
use larksuite_oapi_sdk_rs::{JsonValue, LarkError};
use serde_json::{Value, json};

use crate::common;

fn shared(body: v2::Body) -> v2::Card {
    v2::Card::new()
        .config(v2::Config::new().update_multi())
        .body(body)
}

fn markdown(content: &str) -> v2::Element {
    v2::Element::Markdown(v2::Markdown::new(content))
}

#[tokio::test]
async fn one_document_has_distinct_im_callback_and_cardkit_envelopes() {
    let expected: Value = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/card_json_v2/stream_controls.json"
    ))
    .unwrap();
    let document = v2::CardDocument::from_json(expected.clone().into()).unwrap();
    let content = document.encoded_content().unwrap();
    assert_eq!(serde_json::from_str::<Value>(&content).unwrap(), expected);
    let (addr, server, requests) = common::mock_server_with_requests(vec![
        common::success(json!({"message_id":"om_sent"})),
        common::success(json!({"message_id":"om_replied"})),
        common::success(json!({})),
    ])
    .await;
    let client = larksuite_oapi_sdk_rs::LarkClient::builder("app", "secret")
        .disable_token_cache()
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let im = client.im();
    let option = common::tenant_option();
    let create = SendMessage::new(
        Destination::Create(Recipient::Chat("oc_test".parse().unwrap())),
        OutboundContent::card(&document).unwrap(),
    );
    let created = im.message.send(&create, &option).await.unwrap();
    let reply = SendMessage::new(
        Destination::reply(created.message_id()),
        OutboundContent::card(&document).unwrap(),
    );
    let replied = im.message.send(&reply, &option).await.unwrap();
    im.message
        .patch(replied.message_id(), &document, &option)
        .await
        .unwrap();
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    common::check(
        &sent[0],
        "POST /open-apis/im/v1/messages?receive_id_type=chat_id",
        "tenant-token",
        Some(json!({"receive_id":"oc_test", "msg_type":"interactive", "content": content})),
    );
    common::check(
        &sent[1],
        "POST /open-apis/im/v1/messages/om_sent/reply",
        "tenant-token",
        Some(json!({"msg_type":"interactive", "content": content})),
    );
    common::check(
        &sent[2],
        "PATCH /open-apis/im/v1/messages/om_replied",
        "tenant-token",
        Some(json!({"content": content})),
    );
    assert_eq!(
        serde_json::to_value(CallbackCard::raw(&document)).unwrap(),
        json!({"type":"raw", "data": expected})
    );

    let cardkit = CardKitDocument::from(&document);
    assert!(std::ptr::eq(document.card(), cardkit.card()));
    let consumed = CardKitDocument::from(document);
    assert!(std::ptr::eq(consumed.card(), cardkit.card()));
    let envelope = json!({"type": "card_json", "data": content});
    assert_eq!(
        serde_json::to_value(cardkit.create_request().unwrap()).unwrap(),
        envelope
    );
    let metadata = CardUpdateMetadata::new(
        IdempotencyKey::new("replace").unwrap(),
        UpdateSequence::new(3).unwrap(),
    );
    assert_eq!(
        serde_json::to_value(consumed.update_request(&metadata).unwrap()).unwrap(),
        json!({"card": envelope, "uuid": "replace", "sequence": 3})
    );
    let mut editing = consumed.into_card();
    editing.body = None;
    assert_eq!(
        v2::CardDocument::new(editing).unwrap_err(),
        v2::ValidationError::MissingBody
    );
    assert_eq!(cardkit.card().to_json().as_value(), &expected);
}

#[test]
fn im_patch_requires_a_shared_v1_replacement() {
    for update in [None, Some(false), Some(true)] {
        let mut draft = v1::Card::new().element(v1::Element::Markdown(v1::Markdown::new("Ready")));
        draft.config = update.map(|enabled| v1::Config::new().update_multi(enabled));
        let document = v1::CardDocument::new(draft).unwrap();
        let create = document.encoded_content().unwrap();
        let patch = document.patch_content();
        if update == Some(true) {
            assert_eq!(patch.unwrap(), create);
        } else {
            assert!(matches!(
                patch,
                Err(LarkError::IllegalParam(reason)) if reason.field == "config.update_multi"
            ));
        }
        let raw = serde_json::to_value(CallbackCard::raw(&document)).unwrap();
        assert_eq!(raw, json!({"type":"raw", "data": document}));
    }
}

#[test]
fn v1_layouts_callbacks_and_localized_fields_survive_editing() {
    let label = v1::Text::plain("Status")
        .i18n_content(BTreeMap::from([(v1::Locale::EnUs, "Status".to_owned())]));
    let extra = v1::Button::new(v1::Text::plain("Open")).url("https://example.com");
    let fields = v1::Div::new(label)
        .field(v1::DivField::new(v1::Text::lark_md("**Key**")).short(true))
        .field(v1::DivField::new(v1::Text::plain("Value")))
        .extra(v1::Extra::Button(extra));
    let callback = v1::Button::new(v1::Text::plain("Choose"))
        .value_typed(&"string data")
        .unwrap();
    let action = v1::Action::new()
        .layout(v1::ActionLayout::Bisected)
        .action(v1::ActionComponent::Button(callback));
    let draft = v1::Card::new()
        .config(v1::Config::new().width_mode(v1::WidthMode::Fill))
        .header(v1::Header::new("Example").template(TemplateColor::Blue))
        .element(v1::Element::Div(fields))
        .element(v1::Element::Action(action));
    let document = v1::CardDocument::new(draft).unwrap();
    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["config"]["width_mode"], "fill");
    assert_eq!(value["header"]["template"], "blue");
    assert_eq!(
        value["elements"][0]["text"]["i18n_content"]["en_us"],
        "Status"
    );
    assert_eq!(value["elements"][0]["fields"][0]["is_short"], true);
    assert_eq!(value["elements"][0]["fields"][1]["is_short"], false);
    assert_eq!(value["elements"][0]["extra"]["url"], "https://example.com");
    assert_eq!(value["elements"][1]["layout"], "bisected");
    assert_eq!(value["elements"][1]["actions"][0]["value"], "string data");
    let parsed = v1::CardDocument::from_json(value.clone().into()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), value);
    let mut editing = document.clone().into_card();
    editing
        .elements
        .push(v1::Element::Action(v1::Action::new()));
    let failure = v1::CardDocument::new_with_diagnostic(editing).unwrap_err();
    assert_eq!(failure.error, v1::ValidationError::EmptyActionRow);
    assert_eq!(failure.diagnostic.path, "/elements/2/actions");
    assert_eq!(serde_json::to_value(document).unwrap(), value);
    let empty = v1::CardDocument::from_json(json!({}).into()).unwrap();
    assert_eq!(serde_json::to_value(empty).unwrap(), json!({}));
}

#[test]
fn dynamic_documents_require_the_selected_version_and_shape() {
    for (value, path) in [
        (json!([]), ""),
        (json!({"config":[]}), "/config"),
        (
            json!({"elements":[{"tag":"hr","element_id":"discarded"}]}),
            "/elements/0",
        ),
    ] {
        let failure = v1::CardDocument::from_json(value.into()).unwrap_err();
        assert_eq!(failure.error, v1::ValidationError::InvalidDocument);
        assert_eq!(failure.diagnostic.code, "invalid_document");
        assert_eq!(failure.diagnostic.path, path);
    }
    let divider = json!({"elements":[{"tag":"hr"}]});
    let document = v1::CardDocument::from_json(divider.clone().into()).unwrap();
    assert_eq!(serde_json::to_value(document).unwrap(), divider);
    for value in [json!({"schema":"2.0"}), json!({"schema": null})] {
        let failure = v1::CardDocument::from_json(value.into()).unwrap_err();
        assert_eq!(failure.error, v1::ValidationError::InvalidSchema);
        assert_eq!(failure.diagnostic.code, "invalid_schema");
        assert_eq!(failure.diagnostic.path, "/schema");
    }
    for (value, rule, path) in [
        (json!([]), "invalid_document", ""),
        (
            json!({"schema":"2.0","config":[]}),
            "invalid_document",
            "/config",
        ),
        (
            json!({"schema":"2.0","body":[]}),
            "invalid_document",
            "/body",
        ),
        (json!({}), "invalid_schema", "/schema"),
        (json!({"schema":"1.0"}), "invalid_schema", "/schema"),
        (
            json!({"schema":"2.0", "body":{"elements":[]}}),
            "v2_requires_shared_card",
            "/config/update_multi",
        ),
        (
            json!({"schema":"2.0", "config":{"update_multi":true}}),
            "missing_body",
            "/body",
        ),
        (
            json!({"schema":"2.0", "config":{"update_multi":true}, "body":{}}),
            "missing_body",
            "/body/elements",
        ),
        (
            json!({"schema":"2.0", "config":{"update_multi":true}, "body":{"elements":null}}),
            "invalid_document",
            "/body/elements",
        ),
        (
            json!({"schema":"2.0", "config":{"update_multi":true}, "body":{"elements":[{"tag":"unknown"}]}}),
            "invalid_document",
            "/body/elements/0",
        ),
        (
            json!({"schema":"2.0", "config":{"update_multi":true}, "body":{"elements":[]}, "x~/y": "private application data"}),
            "invalid_document",
            "",
        ),
    ] {
        let failure = v2::CardDocument::from_json(value.into()).unwrap_err();
        assert_eq!(failure.error.code(), rule);
        assert_eq!(failure.diagnostic.code, rule);
        assert_eq!(failure.diagnostic.path, path);
        assert!(!format!("{failure:?} {failure}").contains("private application data"));
    }
    let invalid_v1 = json!({"elements": [{"tag":"button", "text":{"tag":"plain_text", "content":"Send"}, "behaviors":[]}]});
    assert!(v1::CardDocument::from_json(invalid_v1.into()).is_err());
    let wrong_tag = json!({"tag":"person", "text":{"tag":"plain_text","content":"bad"}});
    assert!(serde_json::from_value::<v2::Div>(wrong_tag).is_err());
}

#[test]
fn diagnostics_identify_private_map_keys_by_container_or_row() {
    const KEY: &str = "UNTRUSTED~/SECRET_COLUMN";
    const VALUE: &str = "PRIVATE_VALUE";
    let assert_private = |rendering: String| {
        assert!(!rendering.contains("UNTRUSTED"));
        assert!(!rendering.contains("SECRET_COLUMN"));
        assert!(!rendering.contains(VALUE));
    };
    for (value, path) in [
        (json!({(KEY): VALUE}), ""),
        (json!({"i18n_elements": {(KEY): []}}), "/i18n_elements"),
        (
            json!({"header":{"title":{"tag":"plain_text","content":"Title"}, (KEY): VALUE}}),
            "/header",
        ),
    ] {
        let failure = v1::CardDocument::from_json(value.into()).unwrap_err();
        assert_eq!(failure.diagnostic.path, path);
        assert_private(format!("{failure:?} {failure}"));
    }
    for (value, path) in [
        (json!({"schema":"2.0", (KEY): VALUE}), ""),
        (
            json!({"schema":"2.0","config":{"summary":{"content":"Title","i18n_content":{(KEY):VALUE}}}}),
            "/config/summary/i18n_content",
        ),
        (
            json!({"schema":"2.0","body":{"elements":[], (KEY):VALUE}}),
            "/body",
        ),
    ] {
        let failure = v2::CardDocument::from_json(value.into()).unwrap_err();
        assert_eq!(failure.diagnostic.path, path);
        assert_private(format!("{failure:?} {failure}"));
    }
    let table = json!({
        "tag":"table", "columns":[{"name":"title"}],
        "rows":[{"title":"Title"}, {(KEY):VALUE}]
    });
    let failure = v1::CardDocument::from_json(json!({"elements":[table]}).into()).unwrap_err();
    assert_eq!(
        failure.error,
        v1::ValidationError::UnknownTableRowColumn { row: 1 }
    );
    assert_eq!(failure.diagnostic.path, "/elements/0/rows/1");
    assert_private(format!("{failure:?} {failure}"));
    let failure = v2::CardDocument::from_json(
        json!({
            "schema":"2.0", "config":{"update_multi":true}, "body":{"elements":[table]}
        })
        .into(),
    )
    .unwrap_err();
    assert_eq!(
        failure.error,
        v2::ValidationError::UnknownTableRowColumn { row: 1 }
    );
    assert_eq!(failure.diagnostic.path, "/body/elements/0/rows/1");
    assert_private(format!("{failure:?} {failure}"));
}

#[test]
fn diagnostics_locate_the_failing_sibling_with_repeated_tags_and_ids() {
    let first = v2::Element::Markdown(v2::Markdown::new("a").element_id("answer"));
    let nested = v2::Element::ColumnSet(
        v2::ColumnSet::new().column(v2::Column::new().element(first.clone())),
    );
    let draft = shared(v2::Body::new().element(first).element(nested));
    let failure = v2::CardDocument::new_with_diagnostic(draft).unwrap_err();
    assert_eq!(
        failure.error,
        v2::ValidationError::DuplicateElementId("answer".into())
    );
    assert_eq!(failure.diagnostic.code, "duplicate_element_id");
    assert_eq!(
        failure.diagnostic.path,
        "/body/elements/1/columns/0/elements/0/element_id"
    );

    let input = v2::Input::new("second").max_length(1001);
    let draft = shared(
        v2::Body::new()
            .element(v2::Element::Input(v2::Input::new("first")))
            .element(v2::Element::Input(input)),
    );
    let failure = draft.validate_with_diagnostic().unwrap_err();
    assert_eq!(failure.code, "invalid_input_max_length");
    assert_eq!(failure.path, "/body/elements/1/max_length");

    let button = v2::Button::new(v2::Text::plain("Next"))
        .behavior(v2::Behavior::open_url("https://example.com"))
        .behavior(v2::Behavior::callback(json!("string")));
    let draft = shared(v2::Body::new().element(v2::Element::Button(button)));
    let failure = draft.validate_with_diagnostic().unwrap_err();
    assert_eq!(failure.code, "invalid_callback_value");
    assert_eq!(failure.path, "/body/elements/0/behaviors/1/value");
}

#[test]
fn checker_buttons_share_card_ids_and_validate_interactions() {
    let checker_card = |button| {
        let mut checker = v2::Checker::new();
        checker.button_area = Some(v2::CheckerButtonArea {
            pc_display_rule: Some(v2::CheckerButtonDisplayRule::Always),
            buttons: vec![v2::Button::new(v2::Text::plain("First")), button],
        });
        let label = v2::HeaderTag::new(v2::Text::plain("Open"), v2::HeaderTagColor::Green)
            .element_id("status");
        shared(v2::Body::new().element(v2::Element::Checker(checker)))
            .header(v2::Header::new(v2::Text::plain("Status")).text_tag(label))
    };
    let button = v2::Button::new(v2::Text::plain("Second"));
    checker_card(button.clone()).validate().unwrap();
    for (button, reason, field) in [
        (
            button.clone().element_id("status"),
            v2::ValidationError::DuplicateElementId("status".into()),
            "element_id",
        ),
        (
            button.clone().behavior(v2::Behavior::callback(json!(42))),
            v2::ValidationError::InvalidCallbackValue,
            "behaviors/0/value",
        ),
        (
            button.form_action(v2::FormActionType::Reset),
            v2::ValidationError::FormActionOutsideForm,
            "form_action_type",
        ),
    ] {
        let failure = v2::CardDocument::new_with_diagnostic(checker_card(button)).unwrap_err();
        assert_eq!(failure.error, reason);
        assert_eq!(
            failure.diagnostic.path,
            format!("/body/elements/0/button_area/buttons/1/{field}")
        );
    }
}

#[test]
fn card_links_allow_a_default_or_all_platform_urls() {
    let links = v1::MultiUrl::default()
        .android_url("https://example.com/android")
        .ios_url("https://example.com/ios");
    assert_eq!(
        v1::Card::new().card_link(links.clone()).validate(),
        Err(v1::ValidationError::InvalidCardLink)
    );
    v1::Card::new()
        .card_link(links.pc_url("https://example.com/pc"))
        .validate()
        .unwrap();
    let links = v2::MultiUrl::default()
        .android_url("https://example.com/android")
        .ios_url("https://example.com/ios")
        .pc_url("https://example.com/pc");
    shared(v2::Body::new()).card_link(links).validate().unwrap();
    let failure = shared(v2::Body::new())
        .card_link(v2::MultiUrl::new("  "))
        .validate_with_diagnostic()
        .unwrap_err();
    assert_eq!(failure.code, "invalid_card_link");
}

#[test]
fn only_supported_interactions_enter_authored_documents() {
    assert!(matches!(
        v2::Behavior::callback_typed(&"not an object"),
        Err(LarkError::IllegalParam(reason)) if reason.field == "value"
    ));
    let input = v2::Input::new("comment").behavior(v2::Behavior::open_url("https://example.com"));
    let failure = shared(v2::Body::new().element(v2::Element::Input(input)))
        .validate_with_diagnostic()
        .unwrap_err();
    assert_eq!(failure.code, "unsupported_open_url");
    assert_eq!(failure.path, "/body/elements/0/behaviors/0/type");

    let button = v1::Button::new(v1::Text::plain("Go")).value(JsonValue::from(json!(42)));
    let action = v1::Action::new().action(v1::ActionComponent::Button(button));
    let failure = v1::Card::new()
        .element(v1::Element::Action(action))
        .validate_with_diagnostic()
        .unwrap_err();
    assert_eq!(failure.code, "invalid_callback_value");
    assert_eq!(failure.path, "/elements/0/actions/0/value");
}

#[test]
fn im_content_limit_is_measured_after_encoding_in_bytes() {
    let document = |content: &str| {
        v2::CardDocument::new(shared(v2::Body::new().element(markdown(content)))).unwrap()
    };
    let overhead = serde_json::to_string(&document("")).unwrap().len();
    let exact = "x".repeat(30 * 1024 - overhead);
    let content = document(&exact);
    assert!(OutboundContent::card(&content).is_ok());
    let too_large = document(&format!("{exact}é"));
    assert!(matches!(
        OutboundContent::card(&too_large),
        Err(LarkError::IllegalParam(reason)) if reason.field == "content"
    ));
    assert!(matches!(
        too_large.patch_content(),
        Err(LarkError::IllegalParam(reason)) if reason.field == "content"
    ));
    assert!(CardKitDocument::from(too_large).create_request().is_ok());
}

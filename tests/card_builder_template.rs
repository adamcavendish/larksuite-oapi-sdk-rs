use std::cell::Cell;
use std::collections::BTreeMap;

use larksuite_oapi_sdk_rs::card::template::{TemplateMessage, TemplateVariables};
use larksuite_oapi_sdk_rs::card::{v1, v2};
use larksuite_oapi_sdk_rs::event::CallbackCard;
use larksuite_oapi_sdk_rs::id::TemplateId;
use larksuite_oapi_sdk_rs::service::im::v1::{
    CreateMessageReqBody, PatchMessageReqBody, Recipient, ReplyMessageReqBody,
};
use larksuite_oapi_sdk_rs::{JsonPhase, LarkError, SubmissionState};
use serde::Serialize;

const PUBLISHED_TEMPLATE_FIXTURE: &str =
    include_str!("fixtures/card_protocol/card_builder/published_template_message.json");

#[derive(Debug, Clone, Serialize)]
struct PublishedTemplateVariables {
    title: String,
    looping: Vec<Product>,
}

#[derive(Debug, Clone, Serialize)]
struct Product {
    title: String,
    image: Image,
}

#[derive(Debug, Clone, Serialize)]
struct Image {
    img_key: String,
}

#[test]
fn published_template_message_matches_the_im_template_contract() {
    let template = TemplateMessage::new("AAqi6xJ8rabcd".parse().unwrap())
        .template_version_name("1.0.0")
        .unwrap()
        .template_variables(serde_json::json!({
            "looping": [
                {"title": "和风陶韵", "image": {"img_key": "img_v3_xxx"}},
                {"title": "匠心之作", "image": {"img_key": "img_v3_yyy"}}
            ]
        }))
        .unwrap()
        .template_variable("title", serde_json::json!("Products"))
        .unwrap();

    let expected: serde_json::Value = serde_json::from_str(PUBLISHED_TEMPLATE_FIXTURE).unwrap();
    let content: serde_json::Value = serde_json::from_str(&template.to_content().unwrap()).unwrap();
    assert_eq!(content, expected);

    let create = CreateMessageReqBody::interactive_card(
        Recipient::Chat("oc_card".parse().unwrap()),
        &template,
    )
    .unwrap();
    let reply = ReplyMessageReqBody::interactive_card(&template).unwrap();
    assert_eq!(create.msg_type.as_deref(), Some("interactive"));
    assert_eq!(reply.msg_type.as_deref(), Some("interactive"));
    assert_eq!(create.content, reply.content);
    assert_eq!(
        create.content,
        PatchMessageReqBody::interactive_card(&template)
            .unwrap()
            .content
    );
    assert_eq!(
        serde_json::to_value(CallbackCard::template(template)).unwrap(),
        expected
    );
}

#[test]
fn published_template_message_rejects_invalid_bindings() {
    assert!(matches!(
        "".parse::<TemplateId>(),
        Err(LarkError::IllegalParam(message)) if message.field == "template_id"
    ));
    assert!(matches!(
        TemplateMessage::new("tpl".parse().unwrap())
            .template_version_name(""),
        Err(LarkError::IllegalParam(message)) if message.field == "template_version_name"
    ));
    assert!(matches!(
        TemplateMessage::new("tpl".parse().unwrap())
            .template_variables(serde_json::json!(["not", "an", "object"])),
        Err(LarkError::IllegalParam(message)) if message.field == "template_variable"
    ));
    assert!(matches!(
        TemplateMessage::new("tpl".parse().unwrap())
            .template_variable("", serde_json::json!("value")),
        Err(LarkError::IllegalParam(message)) if message.field == "template_variable_name"
    ));
}

#[test]
fn published_template_message_retains_caller_variable_type() {
    let template: TemplateMessage<PublishedTemplateVariables> = TemplateMessage::with_variables(
        "AAqi6xJ8rabcd".parse().unwrap(),
        PublishedTemplateVariables {
            title: "Products".to_string(),
            looping: vec![
                Product {
                    title: "和风陶韵".to_string(),
                    image: Image {
                        img_key: "img_v3_xxx".to_string(),
                    },
                },
                Product {
                    title: "匠心之作".to_string(),
                    image: Image {
                        img_key: "img_v3_yyy".to_string(),
                    },
                },
            ],
        },
    )
    .unwrap()
    .template_version_name("1.0.0")
    .unwrap();

    let expected: serde_json::Value = serde_json::from_str(PUBLISHED_TEMPLATE_FIXTURE).unwrap();
    let content: serde_json::Value = serde_json::from_str(&template.to_content().unwrap()).unwrap();
    assert_eq!(content, expected);

    let create = CreateMessageReqBody::interactive_card(
        Recipient::Chat("oc_card".parse().unwrap()),
        &template,
    )
    .unwrap();
    assert_eq!(create.msg_type.as_deref(), Some("interactive"));
    assert_eq!(
        serde_json::to_value(CallbackCard::template(template)).unwrap(),
        expected
    );
}

#[test]
fn typed_template_variables_must_serialize_to_an_object() {
    assert!(matches!(
        TemplateMessage::with_variables("tpl".parse().unwrap(), vec!["not", "an", "object"]),
        Err(LarkError::IllegalParam(message)) if message.field == "template_variable"
    ));
}

#[test]
fn template_ids_versions_and_all_variable_names_must_be_nonblank() {
    for blank in ["", " ", "\n\t"] {
        assert!(matches!(
            blank.parse::<TemplateId>(),
            Err(LarkError::IllegalParam(reason)) if reason.field == "template_id"
        ));
        assert!(matches!(
            TemplateMessage::new("template".parse().unwrap())
                .template_version_name(blank),
            Err(LarkError::IllegalParam(reason)) if reason.field == "template_version_name"
        ));
        assert!(matches!(
            TemplateMessage::with_variables("template".parse().unwrap(), BTreeMap::from([(blank, false)])),
            Err(LarkError::IllegalParam(reason)) if reason.field == "template_variable_name"
        ));
        assert!(matches!(
            TemplateVariables::new(serde_json::json!({(blank): false}).into()),
            Err(LarkError::IllegalParam(reason)) if reason.field == "template_variable_name"
        ));
    }
    assert_eq!(
        serde_json::to_value(TemplateMessage::new("latest".parse().unwrap())).unwrap(),
        serde_json::json!({"type":"template","data":{"template_id":"latest"}}),
    );
}

struct Failing;

impl Serialize for Failing {
    fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom(
            "application data must not escape",
        ))
    }
}

#[test]
fn serialization_failures_are_reported_without_the_application_payload() {
    let failures = [
        TemplateMessage::with_variables("template".parse().unwrap(), &Failing).unwrap_err(),
        TemplateVariables::from_serializable(&Failing).unwrap_err(),
        v1::Button::new(v1::Text::plain("Save"))
            .value_typed(&Failing)
            .unwrap_err(),
        v2::Behavior::callback_typed(&Failing).unwrap_err(),
    ];
    assert_eq!(failures[0], failures[1]);
    assert_ne!(failures[0], failures[2]);
    for failure in failures {
        assert!(matches!(failure, LarkError::CardSerialization { .. }));
        assert_eq!(failure.submission_state(), SubmissionState::NotSubmitted);
        let reason = failure.json_error().unwrap();
        assert_eq!(reason.phase, JsonPhase::Encode);
        assert_eq!((reason.line, reason.column), (None, None));
        assert!(!format!("{failure:?} {failure}").contains("application data must not escape"));
    }
}

struct Once<'a>(&'a Cell<usize>);

impl Serialize for Once<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let calls = self.0.get();
        self.0.set(calls + 1);
        if calls != 0 {
            return Err(serde::ser::Error::custom("repeated serialization"));
        }
        BTreeMap::from([("count", calls)]).serialize(serializer)
    }
}

#[test]
fn typed_template_bindings_are_serialized_once_before_delivery() {
    let calls = Cell::new(0);
    let template =
        TemplateMessage::with_variables("template".parse().unwrap(), Once(&calls)).unwrap();
    assert_eq!(calls.get(), 1);
    let snapshot = template.clone();
    assert!(!format!("{snapshot:?}").contains("count"));
    let create = CreateMessageReqBody::interactive_card(
        Recipient::Chat("oc_test".parse().unwrap()),
        &template,
    )
    .unwrap();
    let reply = ReplyMessageReqBody::interactive_card(&template).unwrap();
    let patch = PatchMessageReqBody::interactive_card(&template).unwrap();
    assert_eq!(create.content, reply.content);
    assert_eq!(create.content, patch.content);
    let callback = CallbackCard::template(snapshot);
    assert!(!format!("{callback:?}").contains("count"));
    let content: serde_json::Value =
        serde_json::from_str(create.content.as_deref().unwrap()).unwrap();
    assert_eq!(serde_json::to_value(callback).unwrap(), content);
    assert_eq!(
        content["data"]["template_variable"],
        serde_json::json!({"count":0})
    );
    assert_eq!(calls.get(), 1);
}

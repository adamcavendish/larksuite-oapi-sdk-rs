# Cards

Choose the input that matches the operation. A Card JSON draft is editable.
Validating it produces a read-only document. IM, callbacks and CardKit each
encode that document for their own wire format.

| Input | IM create or reply | IM PATCH | Callback replacement | CardKit entity |
| --- | --- | --- | --- | --- |
| `v1::CardDocument` | Yes | Shared only | `raw` 1.0 | Unsupported |
| `v2::CardDocument` | Yes | Yes | `raw` 2.0 | Create or replace |
| `TemplateMessage<T>` | Yes | Shared template | `template` | Create from a new-generation template |
| `CardEntityMessage` | Send the entity once | Unsupported | Unsupported | Update by entity ID |

## Validate once and reuse a 2.0 card

```rust
use larksuite_oapi_sdk_rs::card::{cardkit, v2, PatchableCard, SendReadyCard};
use larksuite_oapi_sdk_rs::event::CallbackCard;
use larksuite_oapi_sdk_rs::service::im::v1::{
    Destination, OutboundContent, Recipient, SendMessage,
};

let body = v2::Body::new().element(v2::Element::Markdown(
    v2::Markdown::new("Ready").element_id("answer"),
));
let document = v2::CardDocument::new(
    v2::Card::new().config(v2::Config::new().update_multi()).body(body),
)?;

let send = SendMessage::new(
    Destination::Create(Recipient::Chat("oc_chat".parse()?)),
    OutboundContent::card(&document)?,
);
let reply = SendMessage::new(
    Destination::reply(&"om_parent".parse()?),
    OutboundContent::card(&document)?,
);
let callback = CallbackCard::raw(&document);
let entity = cardkit::CardDocument::from(&document);
let create = entity.create_request()?;

assert_eq!(document.encoded_content()?, document.patch_content()?);
assert_eq!(Some(document.encoded_content()?), create.data);
assert_eq!(create.r#type.as_deref(), Some("card_json"));
assert_eq!(serde_json::to_value(callback)?["data"]["schema"], "2.0");
assert!(std::ptr::eq(document.card(), entity.card()));
# Ok::<(), Box<dyn std::error::Error>>(())
```

IM create and reply send `msg_type: "interactive"` with a JSON string in
`content`. PATCH sends only `content`. CardKit create sends `type: "card_json"`
with a JSON string in `data`. Full replacement nests the same envelope in
`card` with a sequence and idempotency key. A `raw` callback carries the
document as a JSON **object** in `data`. Preserve the original card version
when answering a card action. The callback itself may lack that information.

`cardkit::CardDocument::from(document)` consumes the document. Passing a
reference shares the same immutable card. Use `document.card()` to inspect
it, or `document.into_card()` to resume editing. The latter copies the tree
only if another owner still shares it. Validate an edited draft again.

IM PATCH requires a shared original and replacement, the original sending
identity, and a message sent within 14 days. The platform also enforces the
update rate and checks published template settings. Use IM PUT for text or
rich text. IM checks the full escaped request against 150 KiB for text and
30 KiB for rich text and cards. Encoded card content must also fit within
30 KiB. The server can count expanded template data and styling. CardKit
limits the encoded `data` field to 3,000,000 characters on create and
1,000,000 on replacement.

## Compose controls without handwritten JSON

Run `cargo run --example card_controls` offline. The
[example](../examples/card_controls.rs) prints three complete cards.

* `ColumnSet::equal_buttons` gives each button a weight of one, sets
  `flex_mode` to `none` and fills its column. A `CollapsiblePanel` holds details.
* `Form` combines `StaticSelect`, `MultiStaticSelect`, multiline `Input` and a
  named submit button. Give every form a unique name. Give every control in
  a form a nonblank name unique across the card, even across different forms.
* A streaming Markdown element has the ID `answer` and the separate button
  row has the ID `actions`. Replace the whole row by ID to change the actions
  without overwriting the answer.

For unequal widths, use a checked layout constructor.

```rust
use larksuite_oapi_sdk_rs::card::v2::{
    AutoColumn, Body, Card, CardDocument, ColumnSet, ColumnWeight, Config,
    Element, FixedColumn, FixedColumnWidth, Markdown, WeightedColumn,
};

let automatic = Element::ColumnSet(ColumnSet::automatic([
    AutoColumn::new().element(Element::Markdown(Markdown::new("auto"))),
]));
let fixed = Element::ColumnSet(ColumnSet::fixed([
    FixedColumn::new(FixedColumnWidth::pixels(160)?)
        .element(Element::Markdown(Markdown::new("fixed"))),
]));
let weighted = Element::ColumnSet(ColumnSet::weighted([
    WeightedColumn::new(ColumnWeight::new(3)?)
        .element(Element::Markdown(Markdown::new("weighted"))),
]));
let card = Card::new()
    .config(Config::new().update_multi())
    .body(Body::new().element(automatic).element(fixed).element(weighted));
let document = CardDocument::new(card)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

An outbound 2.0 callback behavior carries an object. Use
`Behavior::callback_typed(&action)?` for a serializable application type, or
`Behavior::callback(value)` for dynamic data checked when the card is
validated. Buttons and interactive containers also support `open_url`.
Form buttons use `form_action` instead of `behaviors`. Incoming actions may
carry legacy strings. Preserve those strings verbatim.

## Decode actions and forms

Keep the button value and submitted form in separate application types.
The same enum can author a 2.0 button and decode an incoming object. A
business type decides how to handle unknown variants.

```rust
use larksuite_oapi_sdk_rs::CallbackAction;
use larksuite_oapi_sdk_rs::card::v2::{Behavior, Button, Text};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TicketAction {
    Assign { ticket: u32 },
}

#[derive(Deserialize)]
struct Fields<'a> {
    assignee: &'a str,
}

let command = TicketAction::Assign { ticket: 7 };
let button = Button::new(Text::plain("Assign"))
    .behavior(Behavior::callback_typed(&command)?);
let button = serde_json::to_value(&button)?;

let action: CallbackAction = serde_json::from_value(serde_json::json!({
    "value": button["behaviors"][0]["value"],
    "form_value": {"assignee":"Ada"},
    "checked": false
}))?;
let TicketAction::Assign { ticket } = action.decode_value()?;
let fields: Fields<'_> = action.decode_form()?;
assert_eq!((ticket, fields.assignee), (7, "Ada"));
assert_eq!(action.checked()?, Some(false));
# Ok::<(), Box<dyn std::error::Error>>(())
```

| Previous access | Current access |
| --- | --- |
| Required `request.action` | Match `Some(action)` or handle a missing action explicitly. The operator and context can also be absent. |
| `action.value` map or `action.raw_value` | Borrow `action.value()`, then call `as_object()` or `as_str()` on the supplied JSON. A JSON-looking string stays a string. |
| `action.form_value` | Borrow `action.form_value()` or use `decode_form::<Fields>()?` independently of the action value. |
| Public control fields | Call `tag()?`, `name()?`, `option()?`, `options()?`, `input_value()?`, `timezone()?` or `checked()?`. Absence gives `None`, empty values and false remain present. |
| Channel projection fields | Inspect `request.operator`, `request.context` and `request.action`. `action.raw()` includes unknown extensions. |

Explicit null and invalid types produce [field errors](api-errors.md#card-callback-errors).
Neither decoder removes the original value. Avoid logging raw controls or
form fields. The interaction guide gives no separate byte limit for
`action.value`. The card and chosen delivery operation still have size limits.

## Reply to an interaction

Start with `CardActionTriggerResponse::acknowledge()` for an empty JSON
object. Add a toast, a replacement, or both. `Toast::new(text)?` requires
nonblank text and defaults to `ToastLevel::Info`. Use `.level(...)` for
`Success`, `Warning` or `Error`. `Toast::localized(ToastI18n { ... })?`
sends translations alone. Use `.i18n(...)?` to keep fallback text too.

```rust
use larksuite_oapi_sdk_rs::{CallbackCard, CardActionTriggerResponse, Toast, ToastLevel};
use larksuite_oapi_sdk_rs::card::template::TemplateMessage;

let template = TemplateMessage::with_variables(
    "tpl_example".parse()?,
    std::collections::BTreeMap::from([("count", 1)]),
)?;
let reply = CardActionTriggerResponse::acknowledge()
    .replace(CallbackCard::template(template))
    .toast(Toast::new("Saved")?.level(ToastLevel::Success));
assert_eq!(serde_json::to_value(reply)?["card"]["data"]["template_variable"]["count"], 1);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Use `CallbackCard::raw(&document)` for a validated document of the
original version. The replacement is a JSON object, including for URL
previews. A failed template binding returns an error before constructing
the reply. See [card action callbacks](events-and-channels.md#card-action-callbacks)
for authentication, legacy HTTP responses and the three-second deadline.

## Validate dynamic input offline

Select the version explicitly. A 1.0 card has top-level `elements` and may
omit `schema`. The SDK requires `schema: "2.0"`, `config.update_multi: true`
and `body.elements` when authoring 2.0 cards. A received payload can contain
server fields outside this authoring schema.

```rust
use larksuite_oapi_sdk_rs::JsonValue;
use larksuite_oapi_sdk_rs::card::v2::{CardDocument, ValidationError};

let value: JsonValue = serde_json::from_str(r#"{
    "schema":"2.0", "config":{"update_multi":true},
    "body":{"elements":[
        {"tag":"markdown","content":"First","element_id":"status"},
        {"tag":"markdown","content":"Second","element_id":"status"}
    ]}
}"#)?;
let failure = CardDocument::from_json(value).unwrap_err();
assert!(matches!(failure.error, ValidationError::DuplicateElementId(_)));
assert_eq!(failure.diagnostic.code, "duplicate_element_id");
assert_eq!(failure.diagnostic.path, "/body/elements/1/element_id");
# Ok::<(), serde_json::Error>(())
```

`CardDocument::new_with_diagnostic(draft)` returns the same typed failure
for an editable model. `Card::validate_with_diagnostic()` checks a borrowed
draft. A pointer identifies the failing field or the closest known container
when the decoder cannot descend any further. Unknown field names and locale
keys stop the pointer at their container. An undeclared table column identifies
its row by index. The empty pointer denotes the root. Use the error variant
or diagnostic code for control flow. Raw request
bodies remain available when a platform feature requires its own wire format.

## Send a published template

```rust
use larksuite_oapi_sdk_rs::card::template::TemplateMessage;
use larksuite_oapi_sdk_rs::event::CallbackCard;
use larksuite_oapi_sdk_rs::service::im::v1::{Destination, OutboundContent, Recipient, SendMessage};
use serde::Serialize;

#[derive(Serialize)]
struct Values<'a> {
    title: &'a str,
    count: u32,
}

let template = TemplateMessage::with_variables(
    "template-id".parse()?, Values { title: "Open items", count: 0 },
)?.template_version_name("1.0.0")?;
let send = SendMessage::new(
    Destination::Create(Recipient::Chat("oc_chat".parse()?)),
    OutboundContent::card(&template)?,
);
let replacement = CallbackCard::template(template);
assert_eq!(serde_json::to_value(replacement)?["data"]["template_variable"]["count"], 0);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Parse the template identifier as a [TemplateId](identifiers.md). Omitting the version selects the latest published version. Template IDs,
versions and binding names must be nonblank. The SDK serializes the variables
once and requires a JSON object. Serialization or validation errors propagate
before a request or callback response exists. Dynamic callers can start with
`TemplateMessage::new(id)` and use `template_variables(object)?` or
`template_variable(name, value)?`.

For CardKit, `client.cardkit_cards().create_from_template(&template, &option)`
creates an entity from a new-generation template. The server checks the
template generation and permissions.

The SDK also retains separate template instance APIs that take
`cardkit::CardTemplate` for creation and `TemplateVariables` for updates.
The current [CardKit resource list](https://open.feishu.cn/document/cardkit-v1/feishu-card-resource-overview)
omits `card_instances`. Check availability for your deployment before using
those methods. Their fixtures test the SDK's existing request format only.
Use `TemplateVariables::from_serializable(values)?` or
`TemplateVariables::new(json)?` to construct those bindings.

## Migrate 1.0 builders

```rust
use std::collections::BTreeMap;
use larksuite_oapi_sdk_rs::card::v1::{
    Action, ActionComponent, ActionLayout, Button, Card, CardDocument, Config,
    Element, Header, Markdown, Text, WidthMode,
};
use larksuite_oapi_sdk_rs::service::im::v1::{Destination, OutboundContent, Recipient, SendMessage};

let button = Button::new(Text::plain("Approve"))
    .value_typed(&BTreeMap::from([("action", "approve")]))?;
let row = Action::new()
    .layout(ActionLayout::Flow)
    .action(ActionComponent::Button(button));
let document = CardDocument::new(
    Card::new()
        .config(Config::new().width_mode(WidthMode::Fill).update_multi(true))
        .header(Header::new("Request"))
        .element(Element::Markdown(Markdown::new("Ready for review")))
        .element(Element::Action(row)),
)?;
let send = SendMessage::new(
    Destination::Create(Recipient::Chat("oc_chat".parse()?)),
    OutboundContent::card(&document)?,
);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The retired unversioned builders map to these `card::v1` APIs.

| Previous API | Replacement |
| --- | --- |
| `MessageCard`, `card::Card`, arbitrary `.element(impl Serialize)` | `Card` with `Element` variants, then `CardDocument::new`. For complete dynamic cards, use `CardDocument::from_json`. |
| `MessageCardConfig`, `CardConfig`, `wide_screen_mode` | `Config` with `width_mode(WidthMode::Fill)` for a wide card or `WidthMode::Default` for the client default. |
| `MessageCardHeader`, `CardHeader`, `TemplateColor` | `Header` with `HeaderText` and `TemplateColor`. |
| `MessageCardPlainText`, `MessageCardLarkMd`, `TextObject` | `Text::plain` and `Text::lark_md`. Use `TextTag`, `TextAlign` and `lines(u32)`. |
| `MessageCardI18nElements`, `I18nElements`, localized text structs | `BTreeMap<Locale, Vec<Element>>` or `BTreeMap<Locale, String>`. Use `i18n_elements`, `i18n_content` or `HeaderText::i18n`. |
| `CardUrl`, `MessageCardURL` | `MultiUrl::new(url)` or `MultiUrl::default()` with all three platform URLs. |
| `div`, `DivElement`, `md`, `MarkdownElement`, `hr` | `Element::Div(Div::new(text))`, `Element::Markdown(Markdown::new(content))` and `Element::Hr`. Use `DivField::short(true)` for compact fields. |
| `ImgElement`, `ImageMode`, `NoteElement`, `NoteContent` | `Image::new(key, alt)` with `ImageScale` or the historical `mode: Some(LegacyImageMode::…)` field. Put `NoteElement::Text` and `NoteElement::Image` inside `Note`. |
| `ColumnSetElement`, `ColumnElement`, `FormElement` | `ColumnSet`, `Column` and `Form`, with versioned `ColumnFlexMode`. |
| `ChartElement`, `ChartMdElement` | `Chart::new(spec)` with a `JsonValue` chart specification and `ChartColorTheme`. |
| `ActionElement`, `MessageCardAction`, `MessageCardActionLayout` | `Action::new().action(component)`, `ActionComponent` variants and `ActionLayout`. |
| `button`, `ButtonComponent`, `MessageCardActionConfirm` | `Button::new(text)`, `ButtonType`, `value_typed(&data)?` and `Confirm::new(title, text)`. |
| `MessageCardEmbedSelectOption`, `MessageCardEmbedSelectMenuBase` and its static, multi and person variants | `SelectOption`, `StaticSelect`, `MultiStaticSelect`, `PersonSelect` or `MultiPersonSelect`. Use `selected_values` for multiple initial selections. |
| `OverflowComponent` and date/time picker components | `Overflow`, `DatePicker`, `TimePicker` or `DatetimePicker` with `PickerBase`. |
| `TemplateCard`, arbitrary `CallbackCard::raw` values | `CallbackCard::template(template)` or `CallbackCard::raw(&document)`. |

## Operations rejected at compile time

The positive examples above construct each input before using it. These
counterexamples illustrate the type boundaries.

An editable draft cannot be sent directly.

```compile_fail
use larksuite_oapi_sdk_rs::card::v2::Card;
use larksuite_oapi_sdk_rs::service::im::OutboundContent;

let _ = OutboundContent::card(&Card::new());
```

CardKit document creation and replacement require a validated 2.0 card.

```compile_fail
use larksuite_oapi_sdk_rs::card::{cardkit, v1};

let old = v1::CardDocument::new(v1::Card::new()).unwrap();
let _ = cardkit::CardDocument::from(&old);
```

A published template has its own creation operation.

```compile_fail
use larksuite_oapi_sdk_rs::card::{cardkit, template::TemplateMessage};

let template = TemplateMessage::new("template-id".parse().unwrap());
let _ = cardkit::CardDocument::from(&template);
```

An existing entity goes through IM creation or reply, then CardKit updates.

```rust
use larksuite_oapi_sdk_rs::card::cardkit::CardEntityMessage;
use larksuite_oapi_sdk_rs::service::im::v1::{Destination, OutboundContent, Recipient, SendMessage};

let entity = CardEntityMessage::new("card-id".parse()?);
let send = SendMessage::new(
    Destination::Create(Recipient::Chat("oc_chat".parse()?)),
    OutboundContent::card(&entity)?,
);
# Ok::<(), larksuite_oapi_sdk_rs::LarkError>(())
```

```compile_fail
use larksuite_oapi_sdk_rs::card::cardkit::CardEntityMessage;
use larksuite_oapi_sdk_rs::card::PatchableCard;

let entity = CardEntityMessage::new("card-id".parse().unwrap());
let _ = entity.patch_content();
```

```compile_fail
use larksuite_oapi_sdk_rs::card::cardkit::CardEntityMessage;
use larksuite_oapi_sdk_rs::event::CallbackCard;

let entity = CardEntityMessage::new("card-id".parse().unwrap());
let _ = CallbackCard::raw(&entity);
```

## Run a live example

The following examples use application credentials and send real requests.
Set `APP_ID`, `APP_SECRET` and `CHAT_ID` in the environment first.

* [card_send](../examples/card_send.rs) sends a validated 1.0 card.
* [cardkit_stream](../examples/cardkit_stream.rs) creates a 2.0 entity,
  sends it once and replaces the complete content of a Markdown element.
  Keep a single update session per entity. CardKit entities expire after 14 days.
* [card_template_send](../examples/card_template_send.rs) sends a published
  template and additionally requires `CARD_TEMPLATE_ID`.

For inbound interactions, see the
[card action handler](../examples/card_action_handler.rs). Authorization,
deduplication and application state remain the caller's responsibility.

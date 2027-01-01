# Card protocol alignment

Message cards are an embedded JSON protocol: IM and CardKit APIs transport a
card as opaque content, so REST route parity cannot establish card-schema
coverage. This guide defines the required reference and verification workflow
for every change to the SDK's card support.

## Source roles

Use each reference for the thing it can prove:

1. **Official Lark card documentation** is the wire-contract authority. It
   defines Card JSON 1.0 and 2.0 roots, component tags, field names, value
   domains, constraints, client-version requirements, and deprecations.
2. **The Lark CLI card references and fixtures** are an operational
   cross-check. They supply representative valid payloads and callback/update
   lifecycle details, including `card.action.trigger`.
3. **The official Go SDK** is an implementation cross-check and compatibility
   reference. Its card model may deliberately represent a different layer or
   expose a different surface from a particular documentation page; an apparent
   gap is a discrepancy to investigate, not evidence that the Go SDK is
   obsolete or incomplete.
4. **The existing Rust SDK** is a regression baseline only. An existing
   serializer or a test that repeats its output is not evidence of protocol
   correctness.

When sources disagree, record the discrepancy in the protocol inventory and
investigate its version, schema, and transport context. The official
documentation defines the wire contract, while current Go SDK and CLI behavior
are required implementation evidence; do not assume that either implementation
is stale, or silently preserve a conflicting spelling.

## Required workflow

Before implementing or accepting an embedded-protocol change:

1. Classify it. REST resources and typed events use the Go compatibility
   workflow; message cards use this workflow. A change touching both must pass
   both sets of checks.
2. Refresh the pinned Go SDK and Lark CLI references, and record the source
   revision plus official-documentation URLs and access date in the protocol
   inventory.
3. Update the version-specific inventory before implementation. Card JSON 1.0
   and 2.0 have separate roots and must have separate component, field,
   enumeration, validation, and client-version entries.
4. Add or update exact JSON fixtures for every changed wire shape. Fixtures
   must cover the tag, required fields, optional fields, enum spelling, and at
   least one invalid cross-field combination where the protocol defines one.
5. Cross-check each changed card component against the CLI and Go references.
   Record an absence from either reference as an absence, not as permission to
   omit a documented capability.
6. Run the aggregate reference-alignment check and the focused Rust tests. A
   new card feature cannot merge with only a builder unit test that asserts the
   implementation's own JSON.

## Document and transport boundaries

The [1.0](../tests/fixtures/card_protocol/card_json_v1.json),
[2.0](../tests/fixtures/card_protocol/card_json_v2.json),
[Card Builder](../tests/fixtures/card_protocol/card_builder.json) and
[CardKit](../tests/fixtures/card_protocol/cardkit_v1.json) inventories
record the official URLs, access dates, implementation revisions and
observed discrepancies. See [Cards](cards.md) for the operation matrix and
migration examples.

A 1.0 document may omit its schema or use the explicit `"1.0"` discriminator.
The 2.0 schema describes a shared default and allows an omitted body in some
contexts. The SDK retains its stricter authoring contract of explicit
`config.update_multi: true` and `body.elements`. Both versions support a
default card link or all three platform-specific links. Button callback
values in 1.0 support strings and objects. In 2.0, authored callback
behaviors carry objects. Received callbacks can still contain strings.

IM create and reply accept documents, published templates and CardKit
entity references. The IM PATCH preconditions require shared cards before
and after replacement, even though a short request example omits the flag.
A 1.0 replacement must explicitly opt in. For published templates the
server determines the shared setting. IM PUT only supports text and rich
text, consistent with both pinned implementations. A callback replacement
must preserve the original JSON version. These rules apply to typed helpers.
Raw request models deliberately expose the wire fields.

## Received message cards

The [receive inventory](../tests/fixtures/card_protocol/received_cards.json)
covers the simplified title and element rows documented for inbound IM,
direct 1.0 and 2.0 documents, and the pinned CLI's `json_card` wrapper.
The Go SDK models both message bodies as encoded strings. The CLI fixture
demonstrates one possible representation of raw card content. A particular
read method or tenant may return a different shape.

The [message decoder](im-chat-and-feed-groups.md#reading-received-messages)
extracts visible content. It keeps the encoded string, skips unknown tags
and never constructs an outbound document from unvalidated input. Use the
version-specific authoring API for replacements and replies.

## Callback and update coverage

The [callback inventory](../tests/fixtures/card_protocol/card_callbacks.json)
covers the modern HTTP and WebSocket payloads and legacy signed HTTP
actions. Authoring and inbound decoding share a typed action round trip.
The CLI flattens maps to strings for display, while the Go SDK models
action values as maps. The official contract permits both strings and
objects. The SDK retains the original field and decodes the form separately.
A missing checkbox state remains distinct from an explicit false.

A modern reply embeds the replacement in `card.data` as an object. The
legacy reply places a 1.0 card or template at the top level. Exact fixtures
cover the optional toast, the empty acknowledgement and both replacements.
The [delivery guide](events-and-channels.md#card-action-callbacks) covers
the three-second response window and limits for delayed updates.

Card JSON 2.0 and CardKit are separate tracks. CardKit's typed Card JSON 2.0
document transport and ordered text-content streaming have their own manifest
and transport fixtures; they are not optional extensions of a Card JSON 1.0
fixture. CardKit settings, element mutation, and batch-action helpers remain
separate protocol surfaces with their own exact transport fixtures.

## Gate status

The Card JSON 1.0 inventory and fixture corpus extend the deterministic
`reference-alignment-check` command with card fixtures and validation. The
aggregate command receives pinned Go and Lark CLI checkout paths, verifies
their revisions, and checks recorded source artifacts before it runs the Rust
fixture tests. Card checks remain one part of this aggregate gate, alongside
REST, event, and future protocol alignment; they do not get a separate command
or CI job.

The Card JSON 2.0 inventory is separate from the 1.0 corpus. It records the
incompatible root, every documented handwritten component, the root and
cross-field constraints that the typed AST must enforce, and exact valid and
invalid wire fixtures. `partial` means that a component has a typed wire shape
but is not yet eligible to be marked complete: its optional fields, validation,
and exact fixtures must still be covered. The documented Card-Builder-only
recycling container is recorded as a known divergence because it has no
handwritten Card JSON tag.

Card Builder is not a Card JSON AST. The SDK does not replicate the visual
editor or represent builder-only components. It supports delivery of a published
template through `card::template::TemplateMessage<T>`. `T` is a caller-defined
`Serialize` variable object, validated before delivery; `TemplateMessage` uses
`JsonValue` by default as the dynamic JSON escape hatch. The template-delivery
manifest keeps that envelope, its IM transport, and the builder-only
recycling-container example in the same aggregate alignment check.

`implemented` is reserved for a component whose field-level inventory, valid
fixture, invalid constraint fixture where applicable, and direct serde
round-trip coverage are all present. A complete component group does not imply
that the incompatible Card JSON 2.0 root or unrelated interaction and update
surfaces are complete.

## CardKit document, mutation, and instance coverage

`card::cardkit::CardDocument` accepts only a locally validated Card JSON 2.0
document and emits CardKit's escaped `type: "card_json"` payload. Both the
borrowing and consuming conversions reuse a versioned 2.0 document without
revalidating its component tree. The typed `LarkClient::cardkit_cards()`
helper also creates an entity from a new-generation template using
`create_from_template`. Its `type: "template"` envelope encodes just the
inner template data as a JSON string. Full document replacement accepts
`card_json` only.

Creation returns a CardKit entity ID, not an IM message. Send it through an IM
`interactive` request with `card::cardkit::CardEntityMessage`, which emits the
separate `{"type":"card","data":{"card_id":"..."}}` content envelope.
Do not reuse the CardKit `card_json` REST envelope for this step.

An entity supports one IM delivery and expires 14 days after creation.
Use a distinct IM delivery UUID. The `messaging` feature adds a serializable
`CardDelivery` and a buffer for the latest unsent text. Each content request
carries the full current value. Lark renders a prefix extension incrementally.
A separate settings update sets `streaming_mode` to `false` after the final
content is confirmed.

Each mutation carries a positive, increasing sequence. REST callers may omit
the CardKit UUID. A `CardKitUpdateSession` requires it, holds one exact pending
request and advances only on confirmation. A batch consumes one sequence.
Each CardKit submission makes at most one resource attempt. A timeout or
cancellation requires reconciliation or an explicit replay of the original
operation. The platform does not document a mutation deduplication window.
See [recovery and migration](cards.md#recover-an-ordered-cardkit-update).

The typed mutation surface retains Card JSON 2.0 settings and full elements,
validates partial-element and insertion constraints, and encodes the nested
objects required by CardKit batch actions exactly once. It also covers template
instance creation and variable updates (a name-keyed object with open JSON
values). The public CardKit resource overview, pinned Go SDK and CLI omit
`card_instances`. Its fixtures document the SDK's existing requests only.
Confirm availability separately. The raw generated resource methods
remain available for any future CardKit endpoint not yet given a typed
composition layer.

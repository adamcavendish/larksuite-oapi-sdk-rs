# Mindnote nodes

Use `client.mindnote().node` with the document token of an existing Mindnote.
For a Wiki entry, resolve the underlying document token first. A node ID
identifies a location within that document. Both operations accept user
or tenant credentials.

| Operation | Scope | Result |
| --- | --- | --- |
| `list(mindnote_id, user_id_type, &option)` | `mindnote:node:read` | A flat node list with optional parent IDs |
| `create(mindnote_id, &body, user_id_type, &option)` | `mindnote:node:create` | The returned client token and created IDs when available |

For `user_id_type`, pass `None` to use the service default, or select
`open_id`, `user_id` or `union_id`. The listing has no pagination parameters.

## Creating children and editing nodes

Use [MindnoteNode](../src/service/mindnote/v1.rs) to prepare each edit.
Start a child with `MindnoteNode::child(parent_id)` or an edit to an existing
node with `MindnoteNode::update(node_id)`. Starting from a fresh edit keeps
unrelated fields out of the request. The SDK preserves explicit `false` and
empty arrays. Pass a nonempty slice of edits to `CreateNodesReqBody::new`.

- Both `texts` and `notes` take ordered lists of `MindnoteElement`. For plain
  text, use `MindnoteElement::text("Review budget")`. Styles, links, user
  mentions and document mentions use `JsonValue` objects to preserve the
  service's nested fields. Match on `element.content` to inspect the
  `MindnoteContent` variant. The SDK retains the element type and fields of
  unknown elements when reading and rejects them when writing.
- For images, pass the uploaded image token to `MindnoteImage::new`.
- Supported highlight colors are `red`, `yellow`, `pink`, `blue`, `cyan`,
  `olive` and `grey`.

Use a unique `client_token` for each edit batch. The SDK sends the write once
without following redirects. If the result is uncertain, list the nodes to
check the outcome before retrying the same edit with the same token.
The service describes `ids` as an array without an item schema. Each entry is
available as a `JsonValue`.

# Whiteboard SVG export

Use `client.board().whiteboard.export_svg(whiteboard_id, &option)` to get a
vector image. Supply the whiteboard token and a user or tenant identity with
`board:whiteboard:node:read` and read access to the board. For a preview
image, use the existing `download_as_image` method.

The export sends `{"export_type":"svg"}` to
`POST /open-apis/board/v1/whiteboards/{whiteboard_id}/export`. This is a
read operation and follows the client's normal retry policy. Leave
`RequestOption::file_download` disabled so the SDK can read the JSON envelope.

The [response](../src/service/board/v1.rs) provides decoded bytes in `data`
and the server's optional `mime_type`. The SDK checks for HTTP and platform
errors before decoding the Base64 content. Missing, empty or malformed
content returns an error. See [API errors](api-errors.md) for diagnostics.

The SDK keeps the original JSON in `api_resp.raw_body`. Both the JSON and
the decoded bytes contain the document. Keep them out of logs. The SDK
does not parse or sanitize SVG markup. Sanitize untrusted documents before
embedding them in a web page.

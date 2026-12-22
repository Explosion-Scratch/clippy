# get_clipboard API

A local HTTP API for the clipboard history. The app, the dashboard and your own scripts all use it.

```bash
get_clipboard api                # {{URL}}
get_clipboard api --port 4000
```

The API only listens on `127.0.0.1`. Requests from other websites are rejected with `403`, so web pages can't read your history. Scripts and command-line tools need no authentication.

## Conventions

- Responses are JSON with `camelCase` keys, except the documentation (`/`) and the dashboard.
- Errors have the form `{"error": "message"}` with status `400` (invalid request), `403` (foreign website), `404` (unknown item) or `500`.
- A **selector** is a position in the history (`0` is the most recent item) or the item's full `id`. Positions change whenever something is copied, so use ids in scripts.
- Work stops when the client disconnects. Abort requests whose result you no longer need.

## Endpoints

| Method | Path | Purpose |
|--------|------|---------|
| GET | [`/items`](#list-and-search) | List items |
| GET | [`/search`](#list-and-search) | Same as `/items`, 50 results by default |
| DELETE | [`/items?confirm=true`](#delete) | Delete the whole history |
| GET | [`/item/:selector`](#get-an-item) | One item with its main content |
| GET | [`/item/:selector/data`](#get-an-item) | One item with all formats |
| GET | [`/item/:selector/text`](#get-an-item) | Text of an item |
| GET | [`/item/:selector/preview`](#preview) | HTML previews |
| POST | [`/item/:selector/copy`](#copy-and-paste) | Put an item on the clipboard |
| POST | [`/item/:selector/copy_plain`](#copy-and-paste) | The same, as plain text |
| POST | [`/item/:selector/paste`](#copy-and-paste) | Copy, then press ⌘V |
| POST | [`/item/:selector/paste_plain`](#copy-and-paste) | The same, as plain text |
| PUT | [`/item/:selector`](#copy-and-paste) | Count a use without touching the clipboard |
| PATCH | [`/item/:selector`](#edit) | Edit an item |
| DELETE | [`/item/:selector`](#delete) | Delete an item |
| POST | [`/save`](#save-and-copy-your-own-data) | Add an item to the history |
| POST | [`/copy`](#save-and-copy-your-own-data) | Put data on the clipboard |
| GET | [`/stats`](#statistics) | Statistics over the whole history |
| GET | [`/changes`](#follow-changes) | Wait for the history to change |
| GET | [`/mtime`](#follow-changes) | Time and id of the most recent item |
| GET | [`/export`](#export-and-import) | Export everything |
| POST | [`/import`](#export-and-import) | Import an export |
| GET, POST | [`/dir`](#data-directory) | Show or change the data directory |
| GET | `/version` | Version and start time of the API |
| GET | `/dashboard` | Web dashboard |
| GET | `/` | This document |

## List and search

`GET /items` and `GET /search` take the same parameters. Without `count`, `/items` returns every item.

| Parameter | Description |
|-----------|-------------|
| `query` | Words that must all occur, in any order and case. Also `@link`, `@email`, `@color`, `@path`, `@image`, `@file`, `@html`, or `@[regex]` |
| `offset`, `count` | Page of the results |
| `formats` | Comma-separated: `text`, `image`, `file`, `html`, `rtf`, `other` |
| `sort` | `date` (default), `copies`, `size`, `type` or `relevance` |
| `order` | `desc` (default) or `asc` |
| `added_from`, `added_to` | Only items first copied between these local days, inclusive (`YYYY-MM-DD`) |
| `added_hours` | Only items first copied in these local hours, `0` to `23`: `9-17` is 09:00 to 17:59, `22-2` continues after midnight |
| `added_weekdays` | Only items first copied on these days of the week, from `1` for Monday to `7` for Sunday: `1-5` |
| `compact` | `true` returns thumbnails and text excerpts instead of full contents. Recommended for lists |
| `ids` | `/items` only: comma-separated selectors to return. The filters above are ignored |

```bash
curl "{{URL}}/items?count=20&compact=true"
curl "{{URL}}/search?query=meeting+notes&sort=relevance"
curl "{{URL}}/items?added_from=2026-01-01&added_to=2026-01-31&formats=image&compact=true"
```

```json
[
  {
    "index": 0,
    "_index": 0,
    "id": "a1b2c3…",
    "date": "2026-05-31T09:41:00Z",
    "firstDate": "2026-05-30T16:20:00Z",
    "type": "text",
    "size": 5,
    "dataPath": "/Users/you/Library/Application Support/com.clippy.get_clipboard/objects/a1/b2/a1b2c3…",
    "data": "Hello",
    "summary": "Hello",
    "copyCount": 2,
    "detectedFormats": ["text", "html"]
  }
]
```

`index` is the position in these results and `_index` the position in the whole history. `type` is `text`, `image`, `file` or `other`. In compact items, `data` is a PNG data URL for images, a list of paths for files, and an excerpt for everything else.

## Get an item

`GET /item/:selector` returns an item in the form shown above.

`GET /item/:selector/data` returns every stored format:

```json
{
  "index": 0,
  "id": "a1b2c3…",
  "date": "2026-05-31T09:41:00Z",
  "firstDate": "2026-05-30T16:20:00Z",
  "summary": "Hello",
  "type": "text",
  "size": 5,
  "copyCount": 2,
  "detectedFormats": ["text", "html"],
  "sources": [],
  "dataPath": "…",
  "formats": [
    { "pluginId": "text", "kind": "text", "priority": 2, "entryKind": "Text", "data": "Hello", "metadata": {} },
    { "pluginId": "html", "kind": "text", "priority": 3, "entryKind": "Text", "data": "<b>Hello</b>", "metadata": {} }
  ]
}
```

Both accept `formats` to count positions among matching items only. `/item/0?formats=image` is the most recent image.

`GET /item/:selector/text` returns `{"text": "Hello"}`. For items without plain text it returns their HTML with `"isRaw": true`, or `{"text": null}` if there is none.

## Preview

`GET /item/:selector/preview` renders each format as a complete HTML document. `interactive=false` leaves out controls such as copy buttons.

```json
{
  "kind": "text",
  "formatsOrder": ["text", "html"],
  "data": {
    "text": { "html": "<!DOCTYPE html>…", "text": "Hello" },
    "html": { "html": "<!DOCTYPE html>…", "text": "<b>Hello</b>" }
  }
}
```

Previews contain copied markup, so show them in an `<iframe srcdoc sandbox="allow-scripts">` without `allow-same-origin`.

## Copy and paste

```bash
curl -X POST {{URL}}/item/0/copy
curl -X POST {{URL}}/item/0/paste_plain
```

These requests and `PUT /item/:selector` move the item to the top, count a use and return the compact item. Pasting requires the accessibility permission.

## Edit

`PATCH /item/:selector` replaces the text of one or more formats and returns the full item. **The `id` changes** because it is derived from the contents.

```bash
curl -X PATCH {{URL}}/item/0 \
  -H "Content-Type: application/json" \
  -d '{"formats": {"text": "New text", "html": null}}'
```

`null` removes a format. Formats that are not mentioned keep their old contents, and most apps prefer HTML or RTF over plain text when pasting. With `"keepOriginal": true` the edited version becomes a new item and the original stays.

## Delete

```bash
curl -X DELETE {{URL}}/item/a1b2c3…              # 204
curl -X DELETE "{{URL}}/items?confirm=true"      # {"deleted": 1523}
```

Deleted items can't be restored. Export first if you may need them.

## Save and copy your own data

`POST /save` adds an item to the history and returns it. `POST /copy` puts it on the clipboard and returns `204`. Both take a full item, of which only `formats` is required:

```bash
curl -X POST {{URL}}/save \
  -H "Content-Type: application/json" \
  -d '{"formats": [{"pluginId": "text", "data": "Hello"}]}'
```

| `pluginId` | `data` |
|------------|--------|
| `text` | Text |
| `html` | HTML source |
| `rtf` | RTF source |
| `image` | Image as a data URL |
| `files` | List of absolute paths |

## Statistics

`GET /stats` covers the whole history. Days and hours are in local time.

| Field | Description |
|-------|-------------|
| `totalItems`, `totalCopies`, `totalSize` | Items, copies including repeated ones, and bytes |
| `typeCounts` | Items per type. `html` overlaps with the others |
| `history` | New items per day from the first day to today, without gaps: `{date, text, image, file, other, total}` |
| `activity` | New items per hour, for hours that have any: `[day, hour, text, image, file, other]`, where `day` is a position in `history` |
| `activeDays`, `averagePerDay`, `busiestDay` | `busiestDay` is an entry of `history` |
| `currentStreak`, `longestStreak` | Consecutive days with new items |
| `byHour`, `byWeekday` | 24 counts, and 7 counts starting on Monday |
| `topCopied`, `largest` | 20 items each: `{index, id, type, summary, copyCount, size}` |

## Follow changes

`GET /changes` returns `{"revision": 1780220460000}` immediately. With `since`, it waits until the revision differs, for up to 25 seconds:

```javascript
let { revision } = await fetch("{{URL}}/changes").then((r) => r.json());
while (true) {
  const next = await fetch(`{{URL}}/changes?since=${revision}`).then((r) => r.json());
  if (next.revision !== revision) reload();
  revision = next.revision;
}
```

`GET /mtime` returns `{"lastModified": "2026-05-31T09:41:00Z", "id": "a1b2c3…"}`, with `null` for an empty history.

## Export and import

`GET /export` returns `{"version", "recommendedFileName", "data"}`, where `data` is a JSON string with all items. `POST /import` takes `{"data": "…"}` and returns `{"imported": 1523, "errors": 0}`. Items that already exist are merged, not duplicated.

```bash
curl -s {{URL}}/export | jq -r .data > backup.json
jq -Rs '{data: .}' backup.json | curl -X POST {{URL}}/import \
  -H "Content-Type: application/json" -d @-
```

`get_clipboard export` and `get_clipboard import` do the same from the command line.

## Data directory

`GET /dir` returns `{"path": "…"}`. `POST /dir` changes it to an absolute path:

```bash
curl -X POST {{URL}}/dir -H "Content-Type: application/json" \
  -d '{"mode": "move", "path": "/Users/you/Documents/ClipboardItems"}'
```

`move` takes the existing items along. `update` only switches to the other directory.

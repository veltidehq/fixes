# The Signal format

A Signal describes one report of a tool: one issue, one group of errors or one alert. It is one JSON object, and it has the
same form for each tool. This page is for the author of a program that turns the events of a tool into Signals.

- [`v1/signal.schema.json`](v1/signal.schema.json) is the format, as a JSON Schema (draft 2020-12). It describes each field.
- [`v1/samples/`](v1/samples/) has an event of six tools (`event.json`) and the list of Signals that it becomes
  (`signals.json`). The data is invented.

The smallest Signal:

```json
{ "format_version": "1.0", "key": "444500041", "title": "CSV export returns 500" }
```

## Rules for the writer

- **One report, one Signal.** An event with three alerts becomes three Signals.
- **Leave out what the tool does not supply.** Never invent a value, and never write `null`. Only the `value` of a name and a
  line of code can be an empty text, because an empty value or line is information.
- **Use only the fields of the schema.** The reader refuses a Signal with an unknown field. All other data goes into
  `details`, as names and texts: `{ "name": "request.method", "value": "GET" }`. Write a number as a text there.
- **`key` is the same for each repeat** of a report. Use the ID of the issue or the fingerprint of the alert, and never the ID
  of one event, a time or a measured value. Never cut a key, because two reports could then have the same one. When it is too
  long, use a hash of it.
- **`title` is always there.** When the tool has no text for it, use the name of the alert rule or the type of the error.
- **`event_id` can come from a header.** GitHub, for example, sends it only as `X-GitHub-Delivery`.
- **Turn lists around where necessary.** In `errors`, the first error is the one that the tool reports, and each next one
  caused the one before it. In a group of errors, `cause_of` gives the position of the error that this one caused, counted
  from 0. In `frames`, the call that failed is first. In `history`, the oldest step is first.
- **A time has an offset** (RFC 3339): `2026-04-15T15:50:20+02:00` or `2026-04-15T13:50:20Z`. The second has at
  most 9 decimal places.
- **An address** starts with `http://` or `https://` and a host. It has no user name and no password, and each sign that an
  address does not permit is percent-encoded.
- **No text has the sign NUL** (`U+0000`).

### What to leave out

- The zero time of an alert. Alertmanager and Grafana send `0001-01-01T00:00:00Z` as the end of an alert that is still active.
  Then the Signal has no `ended_at`.
- An empty address, an empty text or `null`, which some tools send for "not known".
- A credential in a header or a variable, for example the value of `Authorization` or `Cookie`.
- Data about the delivery and not about the report, for example the name of the receiver.

### The state

| What the tool says | `state` |
| --- | --- |
| An open issue; an alert that fires, also again | `active` |
| A warning of a monitor | `active` |
| "No data" of a monitor, because nobody knows that all is well | `active` |
| A closed issue; an alert or a monitor that recovered | `ended` |
| Nothing | No `state`. The reader takes it as active |

The words of the tool, for example `Warn` or `No Data`, go into `details` or `severity`.

## Limits

The JSON text of one Signal has at most 1 MiB (1,048,576 bytes). A sign is one Unicode code point.

| Part | Limit |
| --- | --- |
| `key`, `reference`, `event_id`, `title`, `severity`, `release`, `environment`, the ID and name of a rule, a category, each name | 1,000 signs |
| Each other text | 65,536 signs |
| An address | 8,192 signs |
| A time | 40 signs |
| `labels`, `details`, `variables` | 1,000 entries for each list |
| `errors` | 100 |
| `frames` of one error | 500 |
| `history` | 500 steps |
| Lines of code of one frame | 100 |
| A line or column number | 0 to 2,147,483,647 |

A writer that must cut something sets `is_shortened` to `true`. Cut the data that helps least: the oldest steps of the
history, then the frames in the middle.

## What the reader does

The reader refuses a Signal that is too large or does not match the schema. The reason has the place and the rule of the
schema, for example `/errors/0/frames/3/line` and `maximum`, and never a text of the Signal.

The reader adds what it knows from the connection: which tool sent the report, what sort of report it is, and how far to trust it.
These are not fields of the format, so a Signal that has them is refused.

To tell a repeat from the same event that arrived two times, the reader compares `event_id`. When a Signal has none, it
compares `key`, `state`, `started_at` and `occurred_at`. When all four are equal and one of the times is there, the second
Signal says nothing new, as when a tool sends an active alert again. Without both times, nothing shows the difference. Then
the reader takes the Signal as a repeat and never drops it.

When `state` and `ended_at` do not agree, `state` counts.

The schema cannot say that `cause_of` points to an error in the list. When the position is not there, or leads back to the
same error, the reader does not know what this error caused.

## Versions

`format_version` has two numbers. A new optional field raises the second one, and the reader compares the version first. So an
older reader refuses the version `1.1` by its number, and not because of an unknown field. A reader of `1.1` also accepts
`1.0`. A change that breaks a Signal
of today raises the first number and gets its own folder, for example `v2/`.

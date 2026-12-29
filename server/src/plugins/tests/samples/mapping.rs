//! Where each value of an event is in its Signals, and the values that only one side has.

/// A value of the event that a label or detail has under its own name needs no row here.
pub struct Mapping {
    /// The place in the event, and the place in the Signals with the same value.
    pub same: &'static [(&'static str, &'static str)],
    /// With the reason.
    pub only_in_event: &'static [(&'static str, &'static str)],
    /// The place, the value, and where it comes from.
    pub only_in_signals: &'static [(&'static str, &'static str, &'static str)],
}

const DELIVERY: &str = "about the delivery, not about the report";
const NUMBER: &str = "the tool's own number; the name or address is in the Signal";
const EMPTY: &str = "an empty text, which says \"not known\"";
const LOOK: &str = "how to show the text";
const STATE: &str = "the state in the words of the tool";
const TIME: &str = "the same time in another form";

pub const GITHUB: Mapping = Mapping {
    same: &[
        ("/issue/id", "/0/key"),
        ("/issue/number", "/0/reference"),
        ("/issue/title", "/0/title"),
        ("/issue/body", "/0/text"),
        ("/issue/html_url", "/0/url"),
        ("/issue/created_at", "/0/started_at"),
        ("/issue/updated_at", "/0/occurred_at"),
        ("/issue/labels/0/name", "/0/labels/0/name"),
    ],
    only_in_event: &[
        ("/issue/labels/0/color", LOOK),
        (
            "/issue/labels/0/default",
            "about the label, not about the report",
        ),
        (
            "/issue/labels/0/description",
            "about the label, not about the report",
        ),
        ("/issue/labels/0/id", NUMBER),
        ("/issue/node_id", "the ID of the issue in another form"),
        ("/issue/state", STATE),
        ("/issue/user/id", NUMBER),
        (
            "/issue/user/type",
            "about the account, not about the report",
        ),
        ("/repository/id", NUMBER),
        ("/repository/name", "a part of full_name"),
        ("/sender/id", NUMBER),
        ("/sender/type", "about the account, not about the report"),
    ],
    only_in_signals: &[
        (
            "/0/event_id",
            "72d3162e-cc78-11e3-81ab-4c9367dc0958",
            "the header X-GitHub-Delivery",
        ),
        ("/0/state", "active", "open"),
    ],
};

pub const SENTRY: Mapping = Mapping {
    same: &[
        ("/data/event/issue_id", "/0/key"),
        ("/data/event/event_id", "/0/event_id"),
        ("/data/event/title", "/0/title"),
        ("/data/event/web_url", "/0/url"),
        ("/data/event/level", "/0/severity"),
        ("/data/event/datetime", "/0/occurred_at"),
        ("/data/event/release", "/0/release"),
        ("/data/event/environment", "/0/environment"),
        ("/data/issue_alert/id", "/0/rule/id"),
        ("/data/issue_alert/title", "/0/rule/name"),
        ("/data/triggered_rule", "/0/rule/name"),
        ("/data/event/metadata/type", "/0/errors/0/type"),
        ("/data/event/metadata/value", "/0/errors/0/message"),
        ("/data/event/metadata/filename", "/0/errors/0/frames/0/file"),
        ("/data/event/exception/values/1/type", "/0/errors/0/type"),
        (
            "/data/event/exception/values/1/value",
            "/0/errors/0/message",
        ),
        (
            "/data/event/exception/values/1/module",
            "/0/errors/0/module",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/1/filename",
            "/0/errors/0/frames/0/file",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/1/function",
            "/0/errors/0/frames/0/function",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/1/lineno",
            "/0/errors/0/frames/0/line",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/1/in_app",
            "/0/errors/0/frames/0/is_application_code",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/0/filename",
            "/0/errors/0/frames/1/file",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/0/function",
            "/0/errors/0/frames/1/function",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/0/lineno",
            "/0/errors/0/frames/1/line",
        ),
        (
            "/data/event/exception/values/1/stacktrace/frames/0/in_app",
            "/0/errors/0/frames/1/is_application_code",
        ),
        ("/data/event/exception/values/0/type", "/0/errors/1/type"),
        (
            "/data/event/exception/values/0/value",
            "/0/errors/1/message",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/filename",
            "/0/errors/1/frames/0/file",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/function",
            "/0/errors/1/frames/0/function",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/lineno",
            "/0/errors/1/frames/0/line",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/in_app",
            "/0/errors/1/frames/0/is_application_code",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/abs_path",
            "/0/errors/1/frames/0/path",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/module",
            "/0/errors/1/frames/0/module",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/colno",
            "/0/errors/1/frames/0/column",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/pre_context/0",
            "/0/errors/1/frames/0/code/lines/0",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/context_line",
            "/0/errors/1/frames/0/code/lines/1",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/1/post_context/0",
            "/0/errors/1/frames/0/code/lines/2",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/0/filename",
            "/0/errors/1/frames/1/file",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/0/function",
            "/0/errors/1/frames/1/function",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/0/lineno",
            "/0/errors/1/frames/1/line",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/0/in_app",
            "/0/errors/1/frames/1/is_application_code",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/0/abs_path",
            "/0/errors/1/frames/1/path",
        ),
        (
            "/data/event/exception/values/0/stacktrace/frames/0/module",
            "/0/errors/1/frames/1/module",
        ),
        (
            "/data/event/breadcrumbs/values/0/category",
            "/0/history/0/category",
        ),
        (
            "/data/event/breadcrumbs/values/0/level",
            "/0/history/0/severity",
        ),
        (
            "/data/event/breadcrumbs/values/0/message",
            "/0/history/0/message",
        ),
        (
            "/data/event/breadcrumbs/values/1/category",
            "/0/history/1/category",
        ),
        (
            "/data/event/breadcrumbs/values/1/level",
            "/0/history/1/severity",
        ),
    ],
    only_in_event: &[
        ("/action", DELIVERY),
        ("/actor/id", DELIVERY),
        ("/actor/name", DELIVERY),
        ("/actor/type", DELIVERY),
        ("/data/event/breadcrumbs/values/0/timestamp", TIME),
        ("/data/event/breadcrumbs/values/1/timestamp", TIME),
        (
            "/data/event/contexts/runtime/type",
            "the name of the context",
        ),
        (
            "/data/event/fingerprint/0",
            "the default way to group, which says nothing",
        ),
        ("/data/event/logger", EMPTY),
        ("/data/event/message", EMPTY),
        ("/data/event/received", DELIVERY),
        ("/data/event/timestamp", TIME),
        ("/data/issue_alert/sentry_app_id", DELIVERY),
        ("/data/issue_alert/settings/0/name", DELIVERY),
        ("/data/issue_alert/settings/0/value", DELIVERY),
        ("/installation/uuid", DELIVERY),
    ],
    only_in_signals: &[
        (
            "/0/errors/1/frames/0/code/first_line",
            "11",
            "the line of the call less the lines before it",
        ),
        ("/0/history/0/occurred_at", "2026-08-19T21:06:09.25Z", TIME),
        ("/0/history/1/occurred_at", "2026-08-19T21:06:10.5Z", TIME),
    ],
};

pub const GLITCHTIP: Mapping = Mapping {
    same: &[
        ("/attachments/0/title", "/0/title"),
        ("/attachments/0/title_link", "/0/url"),
        ("/attachments/0/text", "/0/text"),
        ("/attachments/0/fields/0/title", "/0/details/0/name"),
        ("/attachments/0/fields/0/value", "/0/details/0/value"),
        ("/attachments/0/fields/1/value", "/0/environment"),
        ("/attachments/0/fields/2/title", "/0/labels/0/name"),
        ("/attachments/0/fields/2/value", "/0/labels/0/value"),
        ("/attachments/0/fields/3/value", "/0/release"),
        ("/attachments/0/color", "/0/details/1/value"),
        ("/attachments/1/title", "/1/title"),
        ("/attachments/1/title_link", "/1/url"),
        ("/attachments/1/fields/0/title", "/1/details/0/name"),
        ("/attachments/1/fields/0/value", "/1/details/0/value"),
        ("/attachments/1/color", "/1/details/1/value"),
    ],
    only_in_event: &[
        ("/attachments/0/fields/0/short", LOOK),
        ("/attachments/0/fields/1/short", LOOK),
        (
            "/attachments/0/fields/1/title",
            "the name of the field environment",
        ),
        ("/attachments/0/fields/2/short", LOOK),
        ("/attachments/0/fields/3/short", LOOK),
        (
            "/attachments/0/fields/3/title",
            "the name of the field release",
        ),
        ("/attachments/0/mrkdown_in/0", LOOK),
        ("/attachments/1/fields/0/short", LOOK),
        ("/attachments/1/mrkdown_in/0", LOOK),
        ("/text", DELIVERY),
    ],
    only_in_signals: &[
        ("/0/key", "1234", "the end of title_link"),
        ("/1/key", "1240", "the end of title_link"),
    ],
};

pub const ALERTMANAGER: Mapping = Mapping {
    same: &[
        ("/alerts/0/fingerprint", "/0/key"),
        ("/alerts/0/annotations/summary", "/0/title"),
        ("/alerts/0/annotations/description", "/0/text"),
        ("/alerts/0/startsAt", "/0/started_at"),
        ("/alerts/0/generatorURL", "/0/rule/url"),
        ("/alerts/0/labels/alertname", "/0/rule/name"),
        ("/alerts/0/labels/severity", "/0/severity"),
        ("/alerts/0/labels/service", "/0/labels/1/value"),
        ("/alerts/1/fingerprint", "/1/key"),
        ("/alerts/1/annotations/summary", "/1/title"),
        ("/alerts/1/annotations/description", "/1/text"),
        ("/alerts/1/startsAt", "/1/started_at"),
        ("/alerts/1/generatorURL", "/1/rule/url"),
        ("/alerts/1/labels/alertname", "/1/rule/name"),
        ("/alerts/1/labels/severity", "/1/severity"),
        ("/alerts/1/labels/service", "/1/labels/1/value"),
        ("/alerts/1/endsAt", "/1/ended_at"),
    ],
    only_in_event: &[
        ("/alerts/0/endsAt", "the zero time: the alert is active"),
        ("/alerts/0/status", STATE),
        ("/alerts/1/status", STATE),
        ("/externalURL", DELIVERY),
        ("/groupKey", DELIVERY),
        ("/notification_reason", DELIVERY),
        ("/receiver", DELIVERY),
        ("/status", "the state of the group, not of one alert"),
        ("/truncatedAlerts", DELIVERY),
        ("/version", DELIVERY),
    ],
    only_in_signals: &[
        ("/0/state", "active", "firing"),
        ("/1/state", "ended", "resolved"),
    ],
};

pub const GRAFANA: Mapping = Mapping {
    same: &[
        ("/alerts/0/fingerprint", "/0/key"),
        ("/alerts/0/annotations/summary", "/0/title"),
        ("/commonAnnotations/summary", "/0/title"),
        ("/alerts/0/annotations/description", "/0/text"),
        ("/commonAnnotations/description", "/0/text"),
        ("/alerts/0/panelURL", "/0/url"),
        ("/alerts/0/startsAt", "/0/started_at"),
        ("/alerts/0/ruleUID", "/0/rule/id"),
        ("/alerts/0/labels/alertname", "/0/rule/name"),
        ("/alerts/0/generatorURL", "/0/rule/url"),
    ],
    only_in_event: &[
        ("/alerts/0/endsAt", "the zero time: the alert is active"),
        ("/alerts/0/status", STATE),
        ("/externalURL", DELIVERY),
        ("/groupKey", DELIVERY),
        ("/message", "about the group, not about one alert"),
        ("/receiver", DELIVERY),
        ("/state", "the state of the group, not of one alert"),
        ("/status", "the state of the group, not of one alert"),
        ("/title", "about the group, not about one alert"),
        ("/truncatedAlerts", DELIVERY),
        ("/version", DELIVERY),
    ],
    only_in_signals: &[("/0/state", "active", "firing")],
};

pub const DATADOG: Mapping = Mapping {
    same: &[
        ("/id", "/0/event_id"),
        ("/title", "/0/title"),
        ("/text", "/0/text"),
        ("/link", "/0/url"),
        ("/alert_type", "/0/severity"),
        ("/alert_id", "/0/rule/id"),
        ("/alert_query", "/0/rule/query"),
    ],
    only_in_event: &[
        ("/body", "the text with the address of the delivery"),
        ("/date", TIME),
        ("/last_updated", TIME),
        ("/tags", "in the labels, one for each tag"),
    ],
    only_in_signals: &[
        (
            "/0/key",
            "1234 host:web-1",
            "alert_id and alert_scope, because one monitor reports each scope",
        ),
        ("/0/labels/0/name", "monitor", "a part of tags"),
        ("/0/labels/1/name", "host", "a part of tags"),
        ("/0/labels/1/value", "web-1", "a part of tags"),
        ("/0/labels/2/name", "service", "a part of tags"),
        ("/0/labels/2/value", "shop", "a part of tags"),
        ("/0/occurred_at", "2026-08-19T21:06:17Z", TIME),
        ("/0/state", "active", "Triggered"),
    ],
};

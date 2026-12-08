use amm_core::structs::descriptor::{ListItemField, ListSummary};

/// What a collapsed record of a list field shows: a title, a detail line and the name of a picture, from the record's
/// values and the field's `summary`. Without a summary the title is the first item's value and the rest is empty.
pub struct RecordSummary {
    pub title: String,
    pub detail: String,
    pub picture: String,
}

impl RecordSummary {
    pub fn new(record: Option<&hcl::Value>, item: &[ListItemField], summary: Option<&ListSummary>) -> Self {
        let value = |key: &str| match record {
            Some(hcl::Value::Object(map)) => map.get(key).map(Self::text).unwrap_or_default(),
            _ => String::new(),
        };
        let first = item.first().map(|field| field.name.as_str()).unwrap_or_default();
        let Some(summary) = summary else {
            return Self { title: value(first), detail: String::new(), picture: String::new() };
        };
        Self {
            title: value(&summary.title),
            detail: summary.detail.as_deref().map(|template| Self::fill(template, &value)).unwrap_or_default(),
            picture: summary.picture.as_deref().map(&value).unwrap_or_default(),
        }
    }

    // `template` with each `{key}` replaced by that key's value; an unclosed brace stays as it is
    fn fill(template: &str, value: &impl Fn(&str) -> String) -> String {
        let mut out = String::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else {
                break;
            };
            out.push_str(&rest[..open]);
            out.push_str(&value(&rest[open + 1..open + close]));
            rest = &rest[open + close + 1..];
        }
        out.push_str(rest);
        out
    }

    fn text(value: &hcl::Value) -> String {
        match value {
            hcl::Value::String(text) => text.clone(),
            hcl::Value::Number(number) => number.to_string(),
            hcl::Value::Bool(on) => on.to_string(),
            _ => String::new(),
        }
    }
}

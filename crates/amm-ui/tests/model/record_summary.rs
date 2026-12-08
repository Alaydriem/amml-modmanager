use amm_core::structs::descriptor::{FieldKind, ListItemField, ListSummary};
use amm_ui::model::RecordSummary;
use hcl::Value;

fn item(name: &str, kind: FieldKind) -> ListItemField {
    ListItemField {
        name: name.to_owned(),
        label: name.to_owned(),
        kind,
        default: Value::from(""),
        hint: None,
        row: None,
    }
}

fn items() -> Vec<ListItemField> {
    let text = FieldKind::Text { placeholder: None, format: None, lines: 1 };
    vec![item("name", text.clone()), item("host", text), item("card", FieldKind::Image)]
}

fn record() -> Value {
    let mut map = hcl::Map::new();
    map.insert("name".to_owned(), Value::from("Truly Bedrock"));
    map.insert("host".to_owned(), Value::from("play.trulybedrock.com"));
    map.insert("port".to_owned(), Value::from(19132));
    map.insert("card".to_owned(), Value::from("card.png"));
    Value::Object(map)
}

fn summary(detail: &str) -> ListSummary {
    ListSummary { title: "name".to_owned(), detail: Some(detail.to_owned()), picture: Some("card".to_owned()) }
}

#[test]
fn the_detail_template_takes_each_key_from_the_record() {
    let shown = RecordSummary::new(Some(&record()), &items(), Some(&summary("{host}:{port}")));

    assert_eq!(shown.title, "Truly Bedrock");
    assert_eq!(shown.detail, "play.trulybedrock.com:19132");
    assert_eq!(shown.picture, "card.png");
}

#[test]
fn a_missing_key_is_empty_and_an_unclosed_brace_stays() {
    let shown = RecordSummary::new(Some(&record()), &items(), Some(&summary("{nope}|{host")));

    assert_eq!(shown.detail, "|{host");
}

#[test]
fn without_a_summary_the_title_is_the_first_item() {
    let shown = RecordSummary::new(Some(&record()), &items(), None);

    assert_eq!((shown.title.as_str(), shown.detail.as_str(), shown.picture.as_str()), ("Truly Bedrock", "", ""));
}

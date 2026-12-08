use amm_core::structs::descriptor::{FieldKind, ListItemField};
use amm_ui::model::ListEdit;
use hcl::Value;

fn item(name: &str, kind: FieldKind, default: Value) -> ListItemField {
    ListItemField { name: name.to_owned(), label: name.to_owned(), kind, default, hint: None, row: None }
}

fn fields() -> Vec<ListItemField> {
    vec![
        item("name", FieldKind::Text { placeholder: None, format: None, lines: 1 }, Value::from("New")),
        item("port", FieldKind::Int { min: 1, max: 65535, step: 1 }, Value::from(19132)),
        item("logo", FieldKind::Image, Value::from("")),
    ]
}

fn record(name: &str) -> Value {
    let mut map = hcl::Map::new();
    map.insert("name".to_owned(), Value::from(name));
    map.insert("port".to_owned(), Value::from(19132));
    map.insert("logo".to_owned(), Value::from(""));
    Value::Object(map)
}

fn list(names: &[&str]) -> Value {
    Value::Array(names.iter().map(|name| record(name)).collect())
}

fn names(list: &Value) -> Vec<String> {
    let Value::Array(records) = list else { panic!("not an array: {list:?}") };
    records
        .iter()
        .map(|record| match record {
            Value::Object(map) => map.get("name").and_then(Value::as_str).unwrap_or("?").to_owned(),
            other => panic!("not a record: {other:?}"),
        })
        .collect()
}

#[test]
fn add_appends_a_record_of_item_defaults() {
    let result = ListEdit::add(&list(&["a"]), &fields());

    assert_eq!(names(&result), ["a", "New"]);
    let Value::Array(records) = &result else { panic!("not an array") };
    assert_eq!(records[1], {
        let mut map = hcl::Map::new();
        map.insert("name".to_owned(), Value::from("New"));
        map.insert("port".to_owned(), Value::from(19132));
        map.insert("logo".to_owned(), Value::from(""));
        Value::Object(map)
    });
}

#[test]
fn add_to_something_that_is_not_a_list_starts_a_list() {
    let result = ListEdit::add(&Value::Null, &fields());

    assert_eq!(names(&result), ["New"]);
}

#[test]
fn remove_drops_one_record() {
    assert_eq!(names(&ListEdit::remove(&list(&["a", "b", "c"]), 1)), ["a", "c"]);
}

#[test]
fn remove_out_of_range_changes_nothing() {
    let before = list(&["a", "b"]);

    assert_eq!(ListEdit::remove(&before, 2), before);
}

#[test]
fn move_up_swaps_with_the_record_before() {
    assert_eq!(names(&ListEdit::move_up(&list(&["a", "b", "c"]), 2)), ["a", "c", "b"]);
}

#[test]
fn move_up_of_the_first_record_changes_nothing() {
    let before = list(&["a", "b"]);

    assert_eq!(ListEdit::move_up(&before, 0), before);
}

#[test]
fn move_down_swaps_with_the_record_after() {
    assert_eq!(names(&ListEdit::move_down(&list(&["a", "b", "c"]), 0)), ["b", "a", "c"]);
}

#[test]
fn move_down_of_the_last_record_changes_nothing() {
    let before = list(&["a", "b"]);

    assert_eq!(ListEdit::move_down(&before, 1), before);
    assert_eq!(ListEdit::move_down(&before, 9), before);
}

#[test]
fn set_changes_one_key_of_one_record() {
    let result = ListEdit::set(&list(&["a", "b"]), 1, "port", Value::from(25565));

    let Value::Array(records) = &result else { panic!("not an array") };
    let Value::Object(second) = &records[1] else { panic!("not a record") };
    assert_eq!(second.get("port"), Some(&Value::from(25565)));
    assert_eq!(second.get("name"), Some(&Value::from("b")));
    assert_eq!(records[0], record("a"));
}

#[test]
fn set_out_of_range_changes_nothing() {
    let before = list(&["a"]);

    assert_eq!(ListEdit::set(&before, 3, "port", Value::from(1)), before);
}

#[test]
fn move_to_moves_one_record() {
    let before = list(&["a", "b", "c"]);

    assert_eq!(names(&ListEdit::move_to(&before, 0, 2)), ["b", "c", "a"]);
    assert_eq!(names(&ListEdit::move_to(&before, 2, 0)), ["c", "a", "b"]);
    assert_eq!(names(&ListEdit::move_to(&before, 1, 1)), ["a", "b", "c"]);
}

#[test]
fn move_to_out_of_range_changes_nothing() {
    let before = list(&["a", "b"]);

    assert_eq!(ListEdit::move_to(&before, 2, 0), before);
    assert_eq!(ListEdit::move_to(&before, 0, 2), before);
    assert_eq!(ListEdit::move_to(&Value::Null, 0, 1), Value::Array(Vec::new()));
}

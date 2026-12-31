use amm_core::services::settings::DraftBook;
use amm_core::structs::settings::HclDocument;

#[test]
fn the_revision_grows_with_each_change_of_a_draft_and_only_then() {
    let mut book = DraftBook::new(2, 10);
    let mut seen = vec![book.revision()];

    book.edit(0, "map.zoom", hcl::Value::from(2), 0);
    seen.push(book.revision());
    book.apply_game_change(1, "map.zoom", hcl::Value::from(3));
    seen.push(book.revision());
    book.reset(0, HclDocument::empty());
    seen.push(book.revision());

    assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");

    book.edit(0, "map.zoom", hcl::Value::from(2), 0);
    let edited = book.revision();
    let due = book.is_due(0, 100);
    book.take(0);

    assert!(due);
    assert_eq!(book.revision(), edited, "a save changes no value");
}

use amm_ui::AmmId;
use amm_ui::model::ListOpen;
use egui::Id;

fn servers() -> Id {
    Id::unique(AmmId::Setting(0))
}

#[test]
fn add_opens_the_new_record() {
    let mut open = ListOpen::new();
    open.toggle(servers(), 0);

    open.added(servers(), 3);

    assert_eq!(open.index(servers()), Some(3));
}

#[test]
fn removing_the_open_record_closes_it() {
    let mut open = ListOpen::new();
    open.toggle(servers(), 1);

    open.removed(servers(), 1);

    assert_eq!(open.index(servers()), None);
}

#[test]
fn removing_a_record_before_the_open_one_keeps_that_record_open() {
    let mut open = ListOpen::new();
    open.toggle(servers(), 2);

    open.removed(servers(), 0);

    assert_eq!(open.index(servers()), Some(1));
}

#[test]
fn a_moved_record_stays_open() {
    let mut open = ListOpen::new();
    open.toggle(servers(), 0);

    open.moved(servers(), 0, 2);

    assert_eq!(open.index(servers()), Some(2));
}

#[test]
fn moving_another_record_past_the_open_one_shifts_it() {
    let mut open = ListOpen::new();
    open.toggle(servers(), 1);

    open.moved(servers(), 0, 2);
    assert_eq!(open.index(servers()), Some(0));
    open.moved(servers(), 2, 0);
    assert_eq!(open.index(servers()), Some(1));
}

#[test]
fn opening_a_record_closes_the_one_open_and_toggling_it_again_closes_it() {
    let mut open = ListOpen::new();
    open.toggle(servers(), 0);

    open.toggle(servers(), 1);
    assert_eq!(open.index(servers()), Some(1));
    open.toggle(servers(), 1);
    assert_eq!(open.index(servers()), None);
}

#[test]
fn each_list_keeps_its_own_open_record_and_the_book_is_bounded() {
    let mut open = ListOpen::new();
    open.toggle(Id::unique(AmmId::Setting(1)), 1);
    open.toggle(Id::unique(AmmId::Setting(2)), 2);
    assert_eq!(open.index(Id::unique(AmmId::Setting(1))), Some(1));
    assert_eq!(open.index(Id::unique(AmmId::Setting(2))), Some(2));

    for list in 0..ListOpen::CAPACITY + 5 {
        open.toggle(Id::unique(AmmId::Setting(100 + list)), 0);
    }

    assert_eq!(open.len(), ListOpen::CAPACITY);
    assert_eq!(open.index(Id::unique(AmmId::Setting(1))), None);
    assert_eq!(open.index(Id::unique(AmmId::Setting(100 + ListOpen::CAPACITY + 4))), Some(0));
}

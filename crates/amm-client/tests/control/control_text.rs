use amm_client::control::ControlText;

#[test]
fn a_long_text_is_cut_after_16_characters() {
    let text = ControlText::new(format_args!("{}{}", "ééééééééééééééé", "日本語"));

    assert_eq!(text.as_str(), "ééééééééééééééé日");
}

#[test]
fn a_cut_text_takes_nothing_from_later_parts() {
    let text = ControlText::new(format_args!("{}{}{}", "0123456789abcdef", "g", "h"));

    assert_eq!(text.as_str(), "0123456789abcdef");
}

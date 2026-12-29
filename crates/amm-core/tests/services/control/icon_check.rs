use amm_core::services::control::IconCheck;

#[test]
fn an_icon_is_svg_text_of_at_most_8_kib() {
    let sized = |len: usize| format!("<svg>{}</svg>", "a".repeat(len - 11));
    assert!(IconCheck::allows(&sized(8192)));
    assert!(!IconCheck::allows(&sized(8193)));
}

#[test]
fn an_icon_starts_with_svg_and_holds_no_script_and_no_link() {
    assert!(IconCheck::allows("<svg viewBox=\"0 0 24 24\"><path d=\"M0 0\"/></svg>"));
    for bad in [
        "",
        " <svg/>",
        "<?xml version=\"1.0\"?><svg/>",
        "<html/>",
        "<svg><script>x</script></svg>",
        "<svg><SCRIPT/></svg>",
        "<svg><a href=\"x\"/></svg>",
        "<svg><use xlink:href=\"#a\"/></svg>",
    ] {
        assert!(!IconCheck::allows(bad), "{bad}");
    }
}

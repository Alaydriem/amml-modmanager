use amm_core::config::{HubSettings, ManagerConfig};
use amm_ui::model::PanelPage;

use crate::support::{FourMods, MINIMAP, PanelHarness};

fn settings_with_port(port: u16) -> PanelHarness {
    let config = ManagerConfig { hub: HubSettings { port }, ..ManagerConfig::default() };
    let mut harness = PanelHarness::new(FourMods::with_config(MINIMAP, config), "");
    harness.show_page(PanelPage::ManagerSettings);
    harness
}

#[test]
fn hub_row_shows_url_for_configured_port() {
    let harness = settings_with_port(28260);

    assert!(harness.text_rect("http://127.0.0.1:28260/mcp").is_some(), "{:?}", harness.texts());
    assert!(harness.text_rect("Copy config").is_some(), "{:?}", harness.texts());
}

#[test]
fn hub_row_copy_button_puts_the_snippet_on_the_clipboard() {
    let mut harness = settings_with_port(28260);
    let button = harness.text_rect("Copy config").unwrap_or_else(|| panic!("no copy button"));

    harness.click(button.center());

    let expected = r#"{"mcpServers":{"amml":{"type":"http","url":"http://127.0.0.1:28260/mcp"}}}"#;
    assert_eq!(harness.copied_text(), Some(expected.to_owned()));
}

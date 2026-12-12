use amm_core::config::ManagerConfig;

#[test]
fn port_below_1024_falls_back_to_default() {
    let config: ManagerConfig = hcl::from_str("hub {\n  port = 80\n}\n").unwrap();

    assert_eq!(config.hub.port, 28250);
}

#[test]
fn port_above_65535_or_not_a_number_falls_back_to_default() {
    let high: ManagerConfig = hcl::from_str("hub {\n  port = 70000\n}\n").unwrap();
    let text: ManagerConfig = hcl::from_str("hub {\n  port = \"abc\"\n}\n").unwrap();

    assert_eq!(high.hub.port, 28250);
    assert_eq!(text.hub.port, 28250);
}

#[test]
fn a_port_from_1024_is_kept() {
    let config: ManagerConfig = hcl::from_str("hub {\n  port = 1024\n}\n").unwrap();

    assert_eq!(config.hub.port, 1024);
}

#[test]
fn missing_hub_block_gives_28250() {
    let config: ManagerConfig = hcl::from_str("telemetry = true\n").unwrap();

    assert_eq!(config.hub.port, 28250);
}

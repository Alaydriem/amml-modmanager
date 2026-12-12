use amm_client::hub::HubRegistrar;
use amm_client::test_support::FakeHubTable;
use amml_api::testing::FakeGame;

/// A fake loader with the fake hub table provided into its registry.
pub struct HubSetup {
    game: FakeGame,
}

impl HubSetup {
    pub fn new() -> HubSetup {
        let game = FakeGame::new();
        if let Err(error) = FakeHubTable::provide(&game.ctx()) {
            panic!("provide failed: {error}");
        }
        HubSetup { game }
    }

    pub fn registrar(&self) -> HubRegistrar {
        match HubRegistrar::open(&self.game.ctx().registry(), "positions") {
            Ok(registrar) => registrar,
            Err(error) => panic!("open failed: {error}"),
        }
    }
}

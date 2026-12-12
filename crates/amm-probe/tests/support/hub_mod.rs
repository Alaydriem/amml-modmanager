use amm_client::test_support::FakeHubTable;
use amml_api::{AmmlMod, ApiError, Ctx, DisableCtx};

/// A mod whose `enable` provides the fake hub table, as the manager provides its own.
pub struct HubMod;

impl AmmlMod for HubMod {
    const NAMESPACE: &'static str = "amml";
    const NAME: &'static str = "hubfake";

    fn enable(ctx: &Ctx) -> Result<(), ApiError> {
        FakeHubTable::provide(ctx)
    }

    fn disable(_ctx: &Ctx, _how: &DisableCtx) {}
}

use amm_client::hub::{HubError, HubRoute, RouteInput, RouteMethod};

use crate::ProbePong;

/// The hub route `GET /mods/probe/ping`: answers `{"pong":true}`.
pub struct ProbePing;

impl HubRoute for ProbePing {
    type Request = ();
    type Response = ProbePong;
    const METHOD: RouteMethod = RouteMethod::Get;
    const PATH: &'static str = "/ping";
    const SUMMARY: &'static str = "Answers pong. A test route of the probe mod.";

    fn call(&self, _input: RouteInput<()>) -> Result<ProbePong, HubError> {
        Ok(ProbePong { pong: true })
    }
}

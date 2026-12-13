//! The consumer test mod of the Alaydriem Mod Manager (`@amml/managerprobe`). It uses the manager through
//! `amm-client` only, runs one check after another in the game and logs one line per step. The in-game task reads
//! those lines and passes on `probe ok`.

#![deny(unsafe_code)]

pub mod probe_ack;
pub mod probe_checks;
pub mod probe_echo;
pub mod probe_hub;
pub mod probe_layer;
pub mod probe_mod;
pub mod probe_no_args;
pub mod probe_ping;
pub mod probe_pong;
pub mod probe_request;
pub mod probe_run;
pub mod probe_start;
pub mod probe_step;
pub mod probe_stop;
pub mod probe_switch;
pub mod probe_text;

pub use probe_ack::ProbeAck;
pub use probe_checks::ProbeChecks;
pub use probe_echo::ProbeEcho;
pub use probe_hub::ProbeHub;
pub use probe_layer::ProbeLayer;
pub use probe_mod::ProbeMod;
pub use probe_no_args::ProbeNoArgs;
pub use probe_ping::ProbePing;
pub use probe_pong::ProbePong;
pub use probe_request::ProbeRequest;
pub use probe_run::ProbeRun;
pub use probe_start::ProbeStart;
pub use probe_step::ProbeStep;
pub use probe_stop::ProbeStop;
pub use probe_switch::ProbeSwitch;
pub use probe_text::ProbeText;

amml_api::amml_mod!(ProbeMod);

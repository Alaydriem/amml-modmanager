use std::sync::Mutex;

use amml_hub::LocalNode;
use amml_hub_protocol::{
    CallBody, CallFailure, CallReply, CallRequest, ControlGroup, ControlKind, ControlSpec, ControlState, NodeCatalog,
};

// A local node with one toggle that is on, which keeps the presses it gets.
pub struct OneControlNode {
    pressed: Mutex<Vec<String>>,
}

impl OneControlNode {
    pub const MOD_ID: &'static str = "@test/demo";
    pub const CONTROL: &'static str = "record";

    pub fn new() -> Self {
        Self { pressed: Mutex::new(Vec::new()) }
    }

    pub fn pressed(&self) -> Vec<String> {
        self.pressed.lock().map(|pressed| pressed.clone()).unwrap_or_default()
    }
}

impl LocalNode for OneControlNode {
    fn catalog(&self) -> NodeCatalog {
        let control = ControlSpec {
            id: Self::CONTROL.to_owned(),
            label: "Record".to_owned(),
            kind: ControlKind::Toggle,
            icon: None,
            icon_on: None,
            accent: None,
            target: None,
        };
        let group = ControlGroup {
            mod_id: Self::MOD_ID.to_owned(),
            name: "Demo".to_owned(),
            icon_png: None,
            controls: vec![control],
        };
        NodeCatalog { mods: Vec::new(), controls: vec![group] }
    }

    fn catalog_version(&self) -> u64 {
        1
    }

    fn control_states(&self) -> Vec<ControlState> {
        vec![ControlState {
            mod_id: Self::MOD_ID.to_owned(),
            control: Self::CONTROL.to_owned(),
            on: true,
            text: None,
            available: true,
        }]
    }

    fn control_version(&self) -> u64 {
        1
    }

    fn call(&self, request: CallRequest) -> CallReply {
        match (request.body, self.pressed.lock()) {
            (CallBody::Control(press), Ok(mut pressed)) => {
                pressed.push(press.control);
                CallReply::Done
            }
            _ => CallReply::Failed(CallFailure::NotFound),
        }
    }
}

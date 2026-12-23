use amm_ffi::types::AmmHostLayer;

/// The log lines a renderer writes about draw commands it cannot draw and about the manager layer, each once.
#[derive(Default)]
pub(crate) struct DrawLog {
    shader_logged: bool,
    sampler_logged: bool,
    oversize_logged: bool,
    // the manager layer's drawn and skipped lines were written for this open
    manager_drawn_logged: bool,
    manager_skip_logged: bool,
}

impl DrawLog {
    pub(crate) fn unknown_shader(&mut self, shader: u8) {
        if !self.shader_logged {
            curia::warn!("draw command names an unknown pixel shader, skipped", { shader: shader });
        }
        self.shader_logged = true;
    }

    pub(crate) fn unknown_sampler(&mut self, sampler: u8) {
        if !self.sampler_logged {
            curia::warn!("draw command names an unknown sampler, skipped", { sampler: sampler });
        }
        self.sampler_logged = true;
    }

    pub(crate) fn oversize(&mut self, vertices: usize, indices: usize) {
        if !self.oversize_logged {
            curia::warn!("frame geometry does not fit the layer buffers, frame not drawn", {
                vertices: vertices,
                indices: indices
            });
        }
        self.oversize_logged = true;
    }

    /// One line per panel open when a frame first carries the manager layer; `usable` says it has geometry.
    pub(crate) fn manager_drawn(&mut self, layer: &AmmHostLayer, usable: bool) {
        if self.manager_drawn_logged {
            return;
        }
        self.manager_drawn_logged = true;
        curia::debug!("manager layer drawn", {
            vertices: layer.mesh.vertex_count,
            cmds: layer.mesh.cmd_count,
            usable: usable
        });
    }

    /// One line per panel open when a draw command of the manager layer is skipped.
    pub(crate) fn skipped(&mut self, owner: u8, reason: &'static str) {
        if owner != AmmHostLayer::MANAGER || self.manager_skip_logged {
            return;
        }
        self.manager_skip_logged = true;
        curia::info!("manager draw skipped", { reason: reason });
    }

    /// Re-arms the once-per-open lines of the manager layer.
    pub(crate) fn manager_closed(&mut self) {
        self.manager_drawn_logged = false;
        self.manager_skip_logged = false;
    }
}

pub mod clip_rect;
pub mod d3d12;
pub(crate) mod d3d12_path;
pub(crate) mod draw_log;
pub(crate) mod draw_pass;
pub mod draw_report;
pub mod draw_rules;
pub mod game_picture;
pub(crate) mod held_frame;
pub mod layer_renderer;
pub(crate) mod layer_texture;
pub(crate) mod mesh_slices;
pub mod overlay_error;
pub mod overlay_host;
pub(crate) mod pace_clock;
pub(crate) mod pace_state;
pub mod pace_summary;
pub mod pace_window;
pub mod present_pace;
pub mod surface_renderer;
pub mod texture_rules;
pub mod textures;

pub use clip_rect::ClipRect;
pub use d3d12::{
    D3d12GamePicture, D3d12LayerRenderer, D3d12Pipelines, D3d12Textures, DescriptorSlots, FrameTarget, PipelineMaker,
    UploadRing, UploadSpan,
};
pub use draw_report::DrawReport;
pub use draw_rules::DrawRules;
pub use game_picture::GamePicture;
pub use layer_renderer::LayerRenderer;
pub use overlay_error::OverlayError;
pub use overlay_host::OverlayHost;
pub use present_pace::PresentPace;
pub use surface_renderer::SurfaceRenderer;
pub use texture_rules::TextureRules;
pub use textures::TextureRegistry;

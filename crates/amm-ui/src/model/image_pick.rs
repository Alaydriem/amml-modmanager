use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::thread;

use amm_core::errors::ImageImportError;
use amm_core::services::settings::ImageImporter;
use amm_core::structs::descriptor::FieldKind;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::AmmMessage;
use crate::model::{ImageTarget, ListEdit, PanelAction, PanelModel};

/// One image choice at a time. The file dialog opens on its own thread, so the render thread never waits
/// on it; each frame the panel asks `finish` whether the person has chosen. A chosen file is copied into
/// the mod's `images` folder and the setting is set to the copy's file name.
#[derive(Debug)]
pub struct ImagePick {
    chooser: fn() -> Option<PathBuf>,
    pending: Option<(Receiver<Option<PathBuf>>, ImageTarget)>,
    // why the last chosen file was refused; cleared by the next pick
    refusal: Option<AmmMessage>,
}

impl ImagePick {
    pub fn new() -> Self {
        Self::with_chooser(Self::dialog)
    }

    /// A pick whose file comes from `chooser`, called on the pick's own thread.
    pub fn with_chooser(chooser: fn() -> Option<PathBuf>) -> Self {
        Self { chooser, pending: None, refusal: None }
    }

    /// True while a dialog is open.
    pub fn is_open(&self) -> bool {
        self.pending.is_some()
    }

    /// The message that says why the last chosen file was refused, until the next pick starts or one succeeds.
    pub fn refusal(&self) -> Option<AmmMessage> {
        self.refusal
    }

    /// Opens the chooser for `target` on a new thread. A second start while one is open does nothing.
    pub fn start(&mut self, target: ImageTarget) {
        if self.pending.is_some() {
            return;
        }
        self.refusal = None;
        let (sender, receiver) = sync_channel(1);
        let chooser = self.chooser;
        let spawned = thread::Builder::new().name("amm-image-pick".to_owned()).spawn(move || {
            // a receiver that is gone means the panel stopped asking
            let _ = sender.send(chooser());
        });
        if spawned.is_ok() {
            self.pending = Some((receiver, target));
        }
    }

    /// The edit for a finished pick, or `None` while the dialog is open and after it was cancelled. A file that
    /// is not a PNG or JPEG, is too large or cannot be copied gives `None` and sets `refusal`.
    pub fn finish(&mut self, model: &PanelModel) -> Option<PanelAction> {
        let (receiver, _) = self.pending.as_ref()?;
        let chosen = match receiver.try_recv() {
            Ok(chosen) => chosen,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        let (_, target) = self.pending.take()?;
        let source = chosen?;
        let Some(config_dir) = model.config_dir(target.mod_index) else {
            self.refusal = Some(AmmMessage::ImageNotSaved);
            return None;
        };
        let name = match ImageImporter::import(&source, config_dir) {
            Ok(name) => name,
            Err(error) => {
                self.refusal = Some(Self::message(&error));
                return None;
            }
        };
        self.refusal = None;
        let value = Self::value(model, &target, name)?;
        Some(PanelAction::Edit { mod_index: target.mod_index, path: target.path, value })
    }

    fn message(error: &ImageImportError) -> AmmMessage {
        match error {
            ImageImportError::Unreadable(_) => AmmMessage::ImageUnreadable,
            ImageImportError::TooLarge => AmmMessage::ImageTooLarge,
            ImageImportError::NotAnImage => AmmMessage::ImageNotAnImage,
            ImageImportError::Write(_) => AmmMessage::ImageNotSaved,
        }
    }

    // the whole value of the field once `name` is in it
    fn value(model: &PanelModel, target: &ImageTarget, name: String) -> Option<hcl::Value> {
        let name = hcl::Value::from(name);
        let Some((index, key)) = &target.record else {
            return Some(name);
        };
        let registered = model.registered(target.mod_index)?;
        let field = registered
            .descriptor
            .settings
            .iter()
            .flat_map(|section| &section.fields)
            .find(|field| field.path == target.path && matches!(field.kind, FieldKind::List { .. }))?;
        Some(ListEdit::set(&model.field_value(target.mod_index, field), *index, key, name))
    }

    /// The file dialog with no owner window. Windows places it where it likes, which can be another screen or
    /// behind the game, so the manager gives the dialog an owner with `owned_dialog` when it has one.
    pub fn dialog() -> Option<PathBuf> {
        Self::file_dialog().pick_file()
    }

    /// The file dialog owned by `owner`: it opens centred over that window, stays above it and blocks its input
    /// until it closes.
    pub fn owned_dialog<W: HasWindowHandle + HasDisplayHandle>(owner: &W) -> Option<PathBuf> {
        Self::file_dialog().set_parent(owner).pick_file()
    }

    // the Windows file dialog, PNG and JPEG only; the filter has no name, so the dialog shows only its patterns
    fn file_dialog() -> rfd::FileDialog {
        rfd::FileDialog::new().add_filter("", &["png", "jpg", "jpeg"])
    }
}

impl Default for ImagePick {
    fn default() -> Self {
        Self::new()
    }
}

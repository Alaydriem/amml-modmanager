use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::thread::JoinHandle;

use windows::Win32::Graphics::Direct3D12::ID3D12Device;

use crate::d3d12::d3d12_pipelines::D3d12Pipelines;
use crate::overlay_error::OverlayError;

// the release count at the ask, the device and the format
type Request = (u64, ID3D12Device, u32);
type Made = (u64, u32, Result<D3d12Pipelines, OverlayError>);
type Make = dyn Fn(&ID3D12Device, u32) -> Result<D3d12Pipelines, OverlayError> + Send + Sync;

/// Makes `D3d12Pipelines` on a thread of its own, so the render thread never waits for them: it asks each frame and
/// takes them once they are ready. Holds the pipelines of at most `MAX_FORMATS` formats. Dropping it joins the
/// thread.
pub struct PipelineMaker {
    // runs on the thread
    make: Arc<Make>,
    requests: Option<SyncSender<Request>>,
    results: Option<Receiver<Made>>,
    thread: Option<JoinHandle<()>>,
    // each format asked for, with its pipelines once they are ready
    formats: Vec<(u32, Option<D3d12Pipelines>)>,
    // raised by each release, so what was asked for before it is not taken
    releases: u64,
    failed: bool,
    limit_logged: bool,
}

impl PipelineMaker {
    pub const MAX_FORMATS: usize = 8;

    pub fn new() -> Self {
        Self::with_make(D3d12Pipelines::new)
    }

    /// A maker that calls `make` on its thread for the pipelines of each format.
    pub fn with_make(
        make: impl Fn(&ID3D12Device, u32) -> Result<D3d12Pipelines, OverlayError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            make: Arc::new(make),
            requests: None,
            results: None,
            thread: None,
            formats: Vec::with_capacity(Self::MAX_FORMATS),
            releases: 0,
            failed: false,
            limit_logged: false,
        }
    }

    /// Starts making the pipelines for targets of `format` on `device`, unless they are made or being made. Returns
    /// at once. Every call between two `release` calls has the same device.
    pub fn ask(&mut self, device: &ID3D12Device, format: u32) {
        if self.failed || self.formats.iter().any(|(asked, _)| *asked == format) {
            return;
        }
        if self.formats.len() == Self::MAX_FORMATS {
            if !self.limit_logged {
                curia::warn!("too many target formats, no overlay pipelines for a further one", { format: format });
            }
            self.limit_logged = true;
            return;
        }
        if self.requests.is_none() {
            self.start();
        }
        let Some(requests) = &self.requests else {
            return;
        };
        match requests.try_send((self.releases, device.clone(), format)) {
            Ok(()) => self.formats.push((format, None)),
            // released asks still wait for the thread: ask again in a later frame
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => {
                self.failed = true;
                curia::error!("the overlay pipeline thread ended, no layers are drawn", { format: format });
            }
        }
    }

    /// The pipelines for `format`, once they are ready.
    pub fn ready(&mut self, format: u32) -> Option<&D3d12Pipelines> {
        self.collect();
        self.formats.iter().find(|(asked, _)| *asked == format).and_then(|(_, made)| made.as_ref())
    }

    /// True once pipelines could not be made, until `release`.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Drops every pipeline, for a surface loss: the GPU has finished with them. The thread lives on.
    pub fn release(&mut self) {
        self.releases += 1;
        self.formats.clear();
        self.collect();
        self.failed = false;
        self.limit_logged = false;
    }

    // takes what the thread has finished, without waiting
    pub(crate) fn collect(&mut self) {
        let Some(results) = &self.results else {
            return;
        };
        loop {
            let (releases, format, made) = match results.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => break,
                // the sender closes only when the thread ended, which it does not do while requests are open
                Err(TryRecvError::Disconnected) => {
                    if !self.failed {
                        curia::error!("the overlay pipeline thread ended, no layers are drawn");
                    }
                    self.failed = true;
                    break;
                }
            };
            if releases != self.releases {
                continue;
            }
            match made {
                Ok(pipelines) => {
                    if let Some(entry) = self.formats.iter_mut().find(|(asked, _)| *asked == format) {
                        entry.1 = Some(pipelines);
                    }
                }
                Err(error) => {
                    if !self.failed {
                        curia::error!("overlay pipelines could not be made, no layers are drawn", {
                            format: format,
                            error: error.to_string()
                        });
                    }
                    self.failed = true;
                }
            }
        }
    }

    fn start(&mut self) {
        let (requests, asked) = sync_channel(Self::MAX_FORMATS);
        let (made, results) = sync_channel(Self::MAX_FORMATS);
        let make = self.make.clone();
        match std::thread::Builder::new().name("amm-pipelines".into()).spawn(move || Self::work(&*make, asked, made)) {
            Ok(thread) => {
                self.requests = Some(requests);
                self.results = Some(results);
                self.thread = Some(thread);
            }
            Err(error) => {
                self.failed = true;
                curia::error!("the overlay pipeline thread did not start, no layers are drawn", {
                    error: error.to_string()
                });
            }
        }
    }

    fn work(make: &Make, requests: Receiver<Request>, made: SyncSender<Made>) {
        while let Ok((releases, device, format)) = requests.recv() {
            if made.send((releases, format, make(&device, format))).is_err() {
                break;
            }
        }
    }
}

impl Default for PipelineMaker {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PipelineMaker {
    fn drop(&mut self) {
        // with both channels closed the thread ends after what it is making
        self.requests = None;
        self.results = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            curia::error!("the overlay pipeline thread panicked");
        }
    }
}

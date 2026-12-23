/// Objects that the list of a frame may still use, each kept until the GPU has finished that frame. The owner bounds
/// how many wait here.
pub(crate) struct RetiredObjects<T> {
    // each object with the number of the last frame that may use it
    entries: Vec<(u64, T)>,
}

impl<T> RetiredObjects<T> {
    pub(crate) fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub(crate) fn retire(&mut self, frame: u64, object: T) {
        self.entries.push((frame, object));
    }

    /// Hands each object whose frame is at most `completed` to `release`.
    pub(crate) fn release(&mut self, completed: u64, mut release: impl FnMut(T)) {
        for (_, object) in self.entries.extract_if(.., |(frame, _)| *frame <= completed) {
            release(object);
        }
    }
}

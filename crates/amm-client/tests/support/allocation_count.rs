use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

/// The allocator of the test binary: the system allocator, with a count of the allocations of each thread.
pub struct AllocationCount;

#[global_allocator]
static ALLOCATOR: AllocationCount = AllocationCount;

impl AllocationCount {
    pub fn of_thread() -> u64 {
        COUNT.try_with(Cell::get).unwrap_or(0)
    }

    fn count() {
        let _ = COUNT.try_with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: every call goes to the system allocator unchanged; the count allocates nothing
unsafe impl GlobalAlloc for AllocationCount {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::count();
        // SAFETY: the caller's contract is that of the system allocator
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract is that of the system allocator
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::count();
        // SAFETY: the caller's contract is that of the system allocator
        unsafe { System.realloc(pointer, layout, size) }
    }
}

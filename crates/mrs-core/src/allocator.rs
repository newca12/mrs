//! Allocator choices for large, append-only core arenas.

// The explicit Allocator implementation in tikv-jemallocator 0.8 can use
// jemalloc's xallocx path to grow or shrink these vectors in place when their
// size classes permit it. Other collections keep using the process allocator;
// MSVC builds retain the portable default.
#[cfg(all(feature = "jemalloc-allocator-api", not(target_env = "msvc")))]
pub(crate) type ArenaVec<T> = std::vec::Vec<T, tikv_jemallocator::Jemalloc>;

#[cfg(not(all(feature = "jemalloc-allocator-api", not(target_env = "msvc"))))]
pub(crate) type ArenaVec<T> = std::vec::Vec<T>;

#[cfg(all(feature = "jemalloc-allocator-api", not(target_env = "msvc")))]
pub(crate) fn new_arena_vec<T>() -> ArenaVec<T> {
    std::vec::Vec::new_in(tikv_jemallocator::Jemalloc)
}

#[cfg(not(all(feature = "jemalloc-allocator-api", not(target_env = "msvc"))))]
pub(crate) fn new_arena_vec<T>() -> ArenaVec<T> {
    std::vec::Vec::new()
}

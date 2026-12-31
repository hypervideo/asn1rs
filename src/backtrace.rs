#[cfg(not(target_arch = "wasm32"))]
pub use ::backtrace::Backtrace;

/// Stands in for `backtrace::Backtrace` on wasm32.
///
/// The `backtrace` crate cannot capture anything there. The stand-in keeps the errors the same on
/// every target, without the dependency.
#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
pub struct Backtrace;

#[cfg(target_arch = "wasm32")]
impl Backtrace {
    pub fn new() -> Self {
        Self
    }

    pub fn new_unresolved() -> Self {
        Self
    }

    pub fn resolve(&mut self) {}
}

#[cfg(target_arch = "wasm32")]
impl std::fmt::Debug for Backtrace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<unsupported>")
    }
}

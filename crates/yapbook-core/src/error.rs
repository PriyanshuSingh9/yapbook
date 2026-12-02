use serde::{Deserialize, Serialize};
use thiserror::Error;
/*
1. Type Safety vs. Stringly-Typed Errors:
   - Returning standard Result<T, String> destroys compiler-enforced error handling.
   - Callers cannot pattern-match on specific failure modes to decide whether to
     retry, display a warning, fall back, or abort.
   - An enum groups bounded failure domains into a single closed type that the
     compiler checks for exhaustiveness.
2. The Rust Standard Error Traits (TRPL Ch 9):
   - Any production Rust error type must implement two standard traits:
     a) std::fmt::Display: Human-readable error messages for users and UI toasts.
     b) std::error::Error: Low-level inspection, backtraces, and source chains.
   - Implementing Display and Error manually for multi-variant enums requires
     repetitive boilerplate match statements across every variant.
3. Why `thiserror` over `anyhow`:
   - `thiserror` is a macro crate designed for domain and library code. It generates
     Display and Error trait implementations at compile time with zero runtime overhead.
   - `anyhow` is intended for application binaries where errors are only printed
     to the console; it erases concrete types into dynamic trait objects (Box<dyn Error>),
     preventing callers from inspecting the underlying variant.
4. Cross-Boundary IPC Serialization via Serde:
   - In memory, Rust enums are tagged unions (discriminant byte + variant payload).
   - A webview frontend runs in a separate JS process and cannot read
     native Rust memory structures directly.
   - Serde serializes Rust types to JSON strings when crossing a webview IPC seam,
     whereas native Rust UI frameworks consume `AppError` directly in-process.
5. Adjacent Tagging Strategy (tag = "kind", content = "message"):
   - Default Serde enum serialization produces external tags: {"Io": "..."}.
   - Adjacent tagging serializes variants as: { "kind": "io", "message": "..." }.
   - `rename_all = "camelCase"` aligns field names with TypeScript discriminated unions.
6. Error Propagation via the `?` Operator and the `From` Trait:
   - `From<std::io::Error>` allows filesystem failures to propagate as `AppError::Io`.
*/
#[derive(Debug, Error, Serialize, Deserialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum AppError {
    #[error("io error: {0}")]
    Io(String),
    #[error("database error: {0}")]
    Database(String),
    #[error("parser error: {0}")]
    Parser(String),
    #[error("inference error: {0}")]
    Inference(String),
    #[error("security error: {0}")]
    Security(String),
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::Io(err.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

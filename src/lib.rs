// Copyright 2026 WritersLogic. All rights reserved.
// Licensed under the Apache License, Version 2.0 or the MIT license,
// at your option.

//! C2PA manifest embedding for WARC web archive files (ISO 28500).
//!
//! Stores the C2PA Manifest Store as a WARC record of a dedicated
//! `c2pa-provenance` type with `Content-Type: application/c2pa`, as the last
//! record in the file. A file carries at most one manifest record; updating
//! removes the existing one and appends the replacement.
//!
//! Implements C2PA Technical Specification 2.5, "Embedding manifests into WARC
//! files" (anchor `embedding_manifests_into_warc`) and "Special Considerations
//! for WARC" (`locating_active_manifest_warc`). Collection data hash
//! computation and validation are not provided.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
mod error;
mod reader;
mod record;
mod writer;

#[cfg(all(feature = "python", not(target_arch = "wasm32")))]
mod python;

#[cfg(target_arch = "wasm32")]
mod wasm;

pub use error::Error;
pub use reader::{read_manifest, read_records};
pub use record::{build_record, build_record_with_version, WarcRecord};
pub use writer::{append_manifest, replace_manifest};

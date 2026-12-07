use crate::error::Error;
use crate::record::{build_record_with_version, parse_records};

/// Embed a C2PA Manifest Store in a WARC archive, replacing any existing one.
///
/// Implements C2PA Technical Specification 2.5, "Placement of the Manifest
/// Store" (anchor `warc_placement`): a WARC file contains at most one C2PA
/// manifest record and it is the last record. Every existing C2PA manifest
/// record is removed and the new one is appended as the new last record. All
/// other records keep their bytes (only their offsets move if a removed
/// manifest record preceded them), so their hashes are unchanged.
///
/// Callers keeping an external CDX index must rebuild it for any record that
/// followed a removed manifest record.
pub fn replace_manifest(
    warc_data: &[u8],
    manifest_bytes: &[u8],
    record_id: &str,
) -> Result<Vec<u8>, Error> {
    append_manifest(warc_data, manifest_bytes, record_id)
}

/// Embed a C2PA Manifest Store in a WARC archive as its last record.
///
/// Despite the name, this follows the 2.5 update procedure and is identical to
/// [`replace_manifest`]: an existing C2PA manifest record is removed before the
/// new one is appended. Leaving a superseded record in place would make the
/// archive contain more than one manifest record, which a validator treats as
/// no manifest located (see [`crate::read_manifest`]). The name is kept for API
/// compatibility; prefer [`replace_manifest`].
pub fn append_manifest(
    warc_data: &[u8],
    manifest_bytes: &[u8],
    record_id: &str,
) -> Result<Vec<u8>, Error> {
    if warc_data.is_empty() {
        return Err(Error::InvalidRecord("empty WARC data".into()));
    }
    // Parsing validates the archive and locates the manifest records to drop;
    // every other record is copied byte-for-byte. The appended manifest record declares the same WARC version as the archive's first
    // record (WARC/1.0 or WARC/1.1), so a legal-deposit archive captured
    // under the older version doesn't end up with a mismatched version line
    // on its newest record.
    let records = parse_records(warc_data)?;
    let version = records
        .first()
        .map(|r| r.version.as_str())
        .unwrap_or(crate::record::VERSION);
    let mut out = Vec::with_capacity(warc_data.len() + manifest_bytes.len());
    let mut keep_from = 0;
    for r in records.iter().filter(|r| r.is_c2pa_manifest()) {
        out.extend_from_slice(&warc_data[keep_from..r.raw_offset]);
        keep_from = r.raw_offset + r.raw_length;
    }
    out.extend_from_slice(&warc_data[keep_from..]);
    let record = build_record_with_version(
        version,
        "c2pa-provenance",
        "application/c2pa",
        record_id,
        None,
        manifest_bytes,
    );
    out.extend_from_slice(&record);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::read_manifest;
    use crate::record::build_record;

    /// Appending to an archive captured under WARC/1.0 (ISO 28500:2009, the
    /// version still used by many legal-deposit and national-library
    /// collections) must not silently upgrade the file to WARC/1.1 on its
    /// newest record.
    #[test]
    fn appending_to_a_warc_1_0_archive_matches_its_version() {
        let r1 = crate::record::build_record_with_version(
            "WARC/1.0",
            "response",
            "text/html",
            "urn:uuid:aaa",
            Some("https://example.com/"),
            b"<html></html>",
        );
        let warc = append_manifest(&r1, b"\xCA\xFE", "urn:uuid:m1").unwrap();
        let records = crate::record::parse_records(&warc).unwrap();
        assert_eq!(records[0].version, "WARC/1.0");
        assert_eq!(
            records.last().unwrap().version,
            "WARC/1.0",
            "the appended manifest record must match the archive's own version"
        );
    }

    #[test]
    fn append_and_read_roundtrip() {
        let r1 = build_record(
            "response",
            "text/html",
            "urn:uuid:aaa",
            Some("https://example.com/"),
            b"<html></html>",
        );
        let manifest = b"\xCA\xFE\xBA\xBE";

        let warc = append_manifest(&r1, manifest, "urn:uuid:manifest-1").unwrap();
        let extracted = read_manifest(&warc).unwrap();
        assert_eq!(extracted, manifest);
    }

    #[test]
    fn manifest_record_headers() {
        let r1 = build_record(
            "response",
            "text/html",
            "urn:uuid:aaa",
            Some("https://example.com/"),
            b"<html></html>",
        );
        let warc = append_manifest(&r1, b"\x00\x01", "urn:uuid:m1").unwrap();
        let records = crate::record::parse_records(&warc).unwrap();
        let manifest = records.last().unwrap();
        assert!(manifest.is_c2pa_manifest());
        assert_eq!(manifest.headers.get("warc-target-uri"), None);
        assert_eq!(
            manifest.headers.get("warc-record-id").map(String::as_str),
            Some("<urn:uuid:m1>")
        );
    }

    #[test]
    fn replacing_removes_every_old_manifest_and_leaves_other_records_untouched() {
        let rec = |id: &str, uri: &str| {
            build_record("response", "text/html", id, Some(uri), b"<html></html>")
        };
        let (a, b) = (
            rec("urn:uuid:a", "https://a.example/"),
            rec("urn:uuid:b", "https://b.example/"),
        );
        let old = build_record(
            "c2pa-provenance",
            "application/c2pa",
            "urn:uuid:m0",
            None,
            b"old",
        );

        // Pre-2.5 archive shape: a manifest in the middle and one at the end.
        let mut warc = Vec::new();
        warc.extend_from_slice(&a);
        warc.extend_from_slice(&old);
        warc.extend_from_slice(&b);
        warc.extend_from_slice(&old);

        let out = replace_manifest(&warc, b"new", "urn:uuid:m1").unwrap();
        let records = crate::record::parse_records(&out).unwrap();
        let manifests: Vec<_> = records.iter().filter(|r| r.is_c2pa_manifest()).collect();
        assert_eq!(manifests.len(), 1, "at most one manifest record");
        assert_eq!(manifests[0].body, b"new");
        assert_eq!(records.last().unwrap().body, b"new", "manifest is last");
        assert_eq!(read_manifest(&out).unwrap(), b"new");
        assert!(out.starts_with(&a));
        assert_eq!(
            &out[a.len()..a.len() + b.len()],
            &b[..],
            "other records keep their bytes"
        );
        assert_eq!(out.len(), a.len() + b.len() + manifests[0].raw_length);
    }

    #[test]
    fn repeated_updates_keep_exactly_one_readable_manifest() {
        let r1 = build_record(
            "response",
            "text/html",
            "urn:uuid:aaa",
            Some("https://example.com/"),
            b"<html></html>",
        );
        let warc = append_manifest(&r1, b"old", "urn:uuid:m1").unwrap();
        let warc = append_manifest(&warc, b"new", "urn:uuid:m2").unwrap();
        assert_eq!(read_manifest(&warc).unwrap(), b"new");
        let records = crate::record::parse_records(&warc).unwrap();
        assert_eq!(records.iter().filter(|r| r.is_c2pa_manifest()).count(), 1);
        assert_eq!(records[0].raw_offset, 0);
        assert_eq!(&warc[..r1.len()], &r1[..]);
    }
}

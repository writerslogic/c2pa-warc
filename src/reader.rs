use crate::error::Error;
use crate::record::{parse_records, WarcRecord};

/// Read the archive's embedded C2PA Manifest Store.
///
/// Implements "Special Considerations for WARC" in the C2PA Technical
/// Specification 2.5 (Locating the Active Manifest, anchor
/// `locating_active_manifest_warc`; embedding in
/// `embedding_manifests_into_warc`). The manifest record is the record whose
/// `WARC-Type` is `c2pa-provenance` and whose `Content-Type` is
/// `application/c2pa`.
///
/// - No such record: [`Error::NotFound`].
/// - More than one such record: the specification says the asset "shall be
///   treated as if no manifests were located", so this also returns
///   [`Error::NotFound`]. Use [`read_records`] to inspect the duplicates.
/// - Exactly one: its block.
pub fn read_manifest(data: &[u8]) -> Result<Vec<u8>, Error> {
    let records = parse_records(data)?;
    let mut found = records.iter().filter(|r| r.is_c2pa_manifest());
    match (found.next(), found.next()) {
        (Some(r), None) => Ok(r.body.clone()),
        _ => Err(Error::NotFound),
    }
}

/// Parse every record in the archive, in file order.
pub fn read_records(data: &[u8]) -> Result<Vec<WarcRecord>, Error> {
    parse_records(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::build_record;

    #[test]
    fn read_manifest_from_warc() {
        let r1 = build_record(
            "response",
            "text/html",
            "urn:uuid:aaa",
            Some("https://example.com/"),
            b"<html></html>",
        );
        let manifest_bytes = b"\x00\x01\x02\x03";
        let r2 = build_record(
            "c2pa-provenance",
            "application/c2pa",
            "urn:uuid:bbb",
            None,
            manifest_bytes,
        );
        let mut warc = Vec::new();
        warc.extend_from_slice(&r1);
        warc.extend_from_slice(&r2);

        let result = read_manifest(&warc).unwrap();
        assert_eq!(result, manifest_bytes);
    }

    #[test]
    fn more_than_one_manifest_record_means_none_located() {
        let m = |id: &str, body: &[u8]| {
            build_record("c2pa-provenance", "application/c2pa", id, None, body)
        };
        let mid = build_record(
            "response",
            "text/html",
            "urn:uuid:mid",
            Some("https://example.com/"),
            b"<html></html>",
        );
        let mut warc = m("urn:uuid:old", b"old");
        warc.extend_from_slice(&mid);
        assert_eq!(read_manifest(&warc).unwrap(), b"old");
        warc.extend_from_slice(&m("urn:uuid:new", b"new"));
        assert!(matches!(read_manifest(&warc), Err(Error::NotFound)));
    }

    #[test]
    fn no_manifest() {
        let r1 = build_record(
            "response",
            "text/html",
            "urn:uuid:aaa",
            Some("https://example.com/"),
            b"<html></html>",
        );
        assert!(matches!(read_manifest(&r1), Err(Error::NotFound)));
    }
}

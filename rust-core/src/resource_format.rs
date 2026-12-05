//! Versioned resource envelope, not a semantic mesh/model/scene decoder.
//! Fixed header, sorted stable references, opaque payload, CRC-32/ISO-HDLC.
use crate::{budget::{Budget, BudgetExceeded, Reservation}, identity::StableId};

pub const VERSION: u16 = 1;
pub const HEADER_SIZE: usize = 40;
const MAGIC: &[u8; 4] = b"OERF";

#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Mesh = 1, Texture = 2, Material = 3, Scene = 4, Audio = 5,
    Tensor = 16, Model = 17, AssistantMemory = 18, Opaque = 255,
}
impl ResourceKind {
    fn decode(n: u16) -> Result<Self, FormatError> {
        Ok(match n {
            1 => Self::Mesh, 2 => Self::Texture, 3 => Self::Material,
            4 => Self::Scene, 5 => Self::Audio, 16 => Self::Tensor,
            17 => Self::Model, 18 => Self::AssistantMemory, 255 => Self::Opaque,
            _ => return Err(FormatError::UnknownKind(n)),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FormatLimits {
    pub max_payload_bytes: usize,
    pub max_references: usize,
}
impl Default for FormatLimits {
    fn default() -> Self { Self { max_payload_bytes: 64 * 1024 * 1024, max_references: 4096 } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatError {
    Truncated, TrailingData, BadMagic, UnsupportedVersion(u16), UnknownKind(u16),
    InvalidId, InvalidReferences, LimitExceeded, SizeOverflow, ChecksumMismatch,
    Budget(BudgetExceeded), Allocation,
}

fn size(payload: usize, refs: usize, limits: FormatLimits) -> Result<usize, FormatError> {
    if payload > limits.max_payload_bytes || refs > limits.max_references {
        return Err(FormatError::LimitExceeded);
    }
    let refs_bytes = refs.checked_mul(16).ok_or(FormatError::SizeOverflow)?;
    HEADER_SIZE.checked_add(refs_bytes).and_then(|n| n.checked_add(payload))
        .ok_or(FormatError::SizeOverflow)
}
fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for part in parts {
        for &byte in *part {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
            }
        }
    }
    !crc
}
fn validate_refs(id: StableId, refs: impl IntoIterator<Item = StableId>) -> Result<(), FormatError> {
    let mut previous = None;
    for r in refs {
        if r == id || previous.is_some_and(|p| p >= r) {
            return Err(FormatError::InvalidReferences);
        }
        previous = Some(r);
    }
    Ok(())
}

/// Encoded bytes retain a logical reservation for their entire lifetime.
pub struct EncodedResource {
    bytes: Vec<u8>,
    _reservation: Reservation,
}
impl EncodedResource {
    pub fn as_bytes(&self) -> &[u8] { &self.bytes }
}

/// References must be strictly ascending, unique, nonzero, and not self.
/// Payload is opaque. No compression or cryptographic authenticity.
pub fn encode(id: StableId, kind: ResourceKind, references: &[StableId], payload: &[u8],
    limits: FormatLimits, budget: &Budget) -> Result<EncodedResource, FormatError>
{
    let total = size(payload.len(), references.len(), limits)?;
    let payload_len = u64::try_from(payload.len()).map_err(|_| FormatError::SizeOverflow)?;
    let count = u32::try_from(references.len()).map_err(|_| FormatError::SizeOverflow)?;
    validate_refs(id, references.iter().copied())?;
    let reservation = budget.reserve(total).map_err(FormatError::Budget)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(total).map_err(|_| FormatError::Allocation)?;
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&VERSION.to_be_bytes());
    bytes.extend_from_slice(&(kind as u16).to_be_bytes());
    bytes.extend_from_slice(&id.to_bytes());
    bytes.extend_from_slice(&payload_len.to_be_bytes());
    bytes.extend_from_slice(&count.to_be_bytes());
    bytes.extend_from_slice(&[0; 4]);
    for r in references { bytes.extend_from_slice(&r.to_bytes()); }
    bytes.extend_from_slice(payload);
    let checksum = crc32(&[&bytes[..36], &bytes[40..]]);
    bytes[36..40].copy_from_slice(&checksum.to_be_bytes());
    Ok(EncodedResource { bytes, _reservation: reservation })
}

/// Borrowed validated view: decoding makes no allocations.
/// References are syntactically validated, not resolved against a catalog.
#[derive(Debug)]
pub struct ResourceView<'a> {
    id: StableId,
    kind: ResourceKind,
    references: &'a [u8],
    payload: &'a [u8],
}
impl<'a> ResourceView<'a> {
    pub fn id(&self) -> StableId { self.id }
    pub fn kind(&self) -> ResourceKind { self.kind }
    pub fn payload(&self) -> &'a [u8] { self.payload }
    pub fn reference_count(&self) -> usize { self.references.len() / 16 }
    pub fn references(&self) -> impl Iterator<Item = StableId> + '_ {
        self.references.chunks_exact(16).map(|chunk| {
            StableId::from_bytes(chunk.try_into().expect("fixed reference width"))
                .expect("validated nonzero reference")
        })
    }
}

pub fn decode(bytes: &[u8], limits: FormatLimits) -> Result<ResourceView<'_>, FormatError> {
    if bytes.len() < HEADER_SIZE { return Err(FormatError::Truncated); }
    if &bytes[..4] != MAGIC { return Err(FormatError::BadMagic); }
    let version = u16::from_be_bytes(bytes[4..6].try_into().unwrap());
    if version != VERSION { return Err(FormatError::UnsupportedVersion(version)); }
    let kind = ResourceKind::decode(u16::from_be_bytes(bytes[6..8].try_into().unwrap()))?;
    let id = StableId::from_bytes(bytes[8..24].try_into().unwrap()).map_err(|_| FormatError::InvalidId)?;
    let payload_len = usize::try_from(u64::from_be_bytes(bytes[24..32].try_into().unwrap()))
        .map_err(|_| FormatError::SizeOverflow)?;
    let count = usize::try_from(u32::from_be_bytes(bytes[32..36].try_into().unwrap()))
        .map_err(|_| FormatError::SizeOverflow)?;
    let total = size(payload_len, count, limits)?;
    if bytes.len() < total { return Err(FormatError::Truncated); }
    if bytes.len() > total { return Err(FormatError::TrailingData); }
    let expected = u32::from_be_bytes(bytes[36..40].try_into().unwrap());
    if crc32(&[&bytes[..36], &bytes[40..]]) != expected {
        return Err(FormatError::ChecksumMismatch);
    }
    // size() has already checked multiplication and addition.
    let end = HEADER_SIZE + count * 16;
    let references = &bytes[HEADER_SIZE..end];
    let mut previous = None;
    for chunk in references.chunks_exact(16) {
        let r = StableId::from_bytes(chunk.try_into().unwrap()).map_err(|_| FormatError::InvalidReferences)?;
        if r == id || previous.is_some_and(|p| p >= r) { return Err(FormatError::InvalidReferences); }
        previous = Some(r);
    }
    Ok(ResourceView { id, kind, references, payload: &bytes[end..] })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(n: u128) -> StableId { StableId::new(n).unwrap() }
    fn limits() -> FormatLimits { FormatLimits { max_payload_bytes: 128, max_references: 4 } }
    fn packet(b: &Budget) -> EncodedResource {
        encode(id(10), ResourceKind::Model, &[id(1),id(2)], b"weights", limits(), b).unwrap()
    }
    fn repair_crc(bytes: &mut [u8]) {
        let crc = crc32(&[&bytes[..36], &bytes[40..]]);
        bytes[36..40].copy_from_slice(&crc.to_be_bytes());
    }

    #[test]
    fn standard_crc_vector() { assert_eq!(crc32(&[b"123",b"456789"]), 0xcbf4_3926); }

    #[test]
    fn roundtrip_and_budget_lifetime() {
        let b = Budget::new(256);
        let p = packet(&b);
        assert_eq!(b.used(), 79);
        let v = decode(p.as_bytes(), limits()).unwrap();
        assert_eq!(v.id(), id(10));
        assert_eq!(v.kind(), ResourceKind::Model);
        assert_eq!(v.reference_count(), 2);
        assert_eq!(v.references().collect::<Vec<_>>(), vec![id(1),id(2)]);
        assert_eq!(v.payload(), b"weights");
        assert_eq!(&p.as_bytes()[..8], b"OERF\x00\x01\x00\x11");
        drop(p);
        assert_eq!(b.used(), 0);
    }

    #[test]
    fn empty_payload_and_all_kinds() {
        let b = Budget::new(40);
        for kind in [ResourceKind::Mesh, ResourceKind::Texture, ResourceKind::Material,
            ResourceKind::Scene, ResourceKind::Audio, ResourceKind::Tensor, ResourceKind::Model,
            ResourceKind::AssistantMemory, ResourceKind::Opaque] {
            let p = encode(id(1), kind, &[], &[], limits(), &b).unwrap();
            let v = decode(p.as_bytes(), limits()).unwrap();
            assert_eq!(v.kind(), kind);
            assert!(v.payload().is_empty());
            assert_eq!(v.references().count(), 0);
        }
        assert_eq!(b.used(), 0);
    }

    #[test]
    fn truncation_trailing_and_corruption() {
        let b = Budget::new(256);
        let p = packet(&b);
        for n in 0..p.as_bytes().len() {
            assert!(decode(&p.as_bytes()[..n], limits()).is_err(), "prefix {n}");
        }
        let mut bytes = p.as_bytes().to_vec();
        bytes.push(0);
        assert_eq!(decode(&bytes, limits()).unwrap_err(), FormatError::TrailingData);
        bytes.pop();
        for index in [23,40,78] {
            let mut corrupt = bytes.clone();
            corrupt[index] ^= 1;
            assert_eq!(decode(&corrupt, limits()).unwrap_err(), FormatError::ChecksumMismatch);
        }
    }

    #[test]
    fn unsupported_headers_and_huge_lengths() {
        let b = Budget::new(256);
        let p = packet(&b);
        let mut bytes = p.as_bytes().to_vec();
        bytes[0] = 0;
        assert_eq!(decode(&bytes, limits()).unwrap_err(), FormatError::BadMagic);
        bytes = p.as_bytes().to_vec();
        bytes[5] = 2;
        assert_eq!(decode(&bytes, limits()).unwrap_err(), FormatError::UnsupportedVersion(2));
        bytes = p.as_bytes().to_vec();
        bytes[7] = 99;
        assert_eq!(decode(&bytes, limits()).unwrap_err(), FormatError::UnknownKind(99));
        bytes = p.as_bytes().to_vec();
        bytes[8..24].fill(0);
        assert_eq!(decode(&bytes, limits()).unwrap_err(), FormatError::InvalidId);
        bytes = p.as_bytes().to_vec();
        bytes[24..32].fill(255);
        assert!(matches!(decode(&bytes, limits()), Err(FormatError::LimitExceeded | FormatError::SizeOverflow)));
        bytes = p.as_bytes().to_vec();
        bytes[32..36].fill(255);
        assert!(matches!(decode(&bytes, limits()), Err(FormatError::LimitExceeded | FormatError::SizeOverflow)));
    }

    #[test]
    fn limits_and_budget_before_allocation() {
        let b = Budget::new(39);
        assert!(matches!(encode(id(1),ResourceKind::Mesh,&[],&[],limits(),&b), Err(FormatError::Budget(_))));
        assert!(matches!(encode(id(1),ResourceKind::Mesh,&[],&[0;129],limits(),&b), Err(FormatError::LimitExceeded)));
        assert_eq!(b.used(), 0);
        let b = Budget::new(256);
        let p = packet(&b);
        assert_eq!(decode(p.as_bytes(),FormatLimits {max_payload_bytes:6,max_references:4}).unwrap_err(),FormatError::LimitExceeded);
        assert_eq!(decode(p.as_bytes(),FormatLimits {max_payload_bytes:128,max_references:1}).unwrap_err(),FormatError::LimitExceeded);
    }

    #[test]
    fn reject_invalid_references_even_with_valid_crc() {
        let b = Budget::new(256);
        for refs in [[id(2),id(1)],[id(1),id(1)],[id(1),id(10)]] {
            assert!(matches!(encode(id(10),ResourceKind::Scene,&refs,&[],limits(),&b),Err(FormatError::InvalidReferences)));
        }
        assert_eq!(b.used(),0);
        let p = packet(&b);
        for bad in [[0;16],id(1).to_bytes(),id(10).to_bytes()] {
            let mut bytes = p.as_bytes().to_vec();
            bytes[56..72].copy_from_slice(&bad);
            repair_crc(&mut bytes);
            assert_eq!(decode(&bytes,limits()).unwrap_err(),FormatError::InvalidReferences);
        }
    }
}

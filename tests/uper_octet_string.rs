mod test_utils;

use test_utils::*;

asn_to_rust!(
    r#"TransparentConsts DEFINITIONS AUTOMATIC TAGS ::=
    BEGIN
    
    Container ::= SEQUENCE {
        value OCTET STRING
    }

    BoundedContainer ::= SEQUENCE {
        value OCTET STRING (SIZE(0..60000)),
        next INTEGER (0..255)
    }
  
    END"#
);

#[test]
pub fn octet_string_fragmented_16383() {
    octet_string_fragmented(
        16383,
        8 * 16385,
        include_bytes!("uper_octet_string_fragmented_16383.uper"),
    );
}

#[test]
pub fn octet_string_fragmented_16384() {
    octet_string_fragmented(
        16384,
        8 * 16386,
        include_bytes!("uper_octet_string_fragmented_16384.uper"),
    );
}

#[test]
pub fn octet_string_fragmented_65536() {
    octet_string_fragmented(
        65536,
        8 * 65538,
        include_bytes!("uper_octet_string_fragmented_65536.uper"),
    );
}

pub fn octet_string_fragmented(value_len: usize, bits: usize, bytes: &[u8]) {
    let container = Container {
        value: vec![0u8; value_len],
    };
    serialize_and_deserialize_uper(bits, bytes, &container);
}

#[test]
fn octet_string_with_256_times_16k() {
    // The number of fragments used to wrap around at 256.
    let value = vec![0x5A; 256 * 16 * 1024 + 5];
    let mut bytes = Vec::new();
    for fragment in value.chunks(4 * 16 * 1024) {
        bytes.push(if fragment.len() == 5 { 5 } else { 0xC4 });
        bytes.extend_from_slice(fragment);
    }
    serialize_and_deserialize_uper(8 * bytes.len(), &bytes, &Container { value });
}

#[test]
fn bounded_octet_string_is_not_fragmented() {
    for len in [16383_u16, 16384, 20000, 60000] {
        let value = vec![0x5A; usize::from(len)];
        let mut bytes = len.to_be_bytes().to_vec();
        bytes.extend_from_slice(&value);
        bytes.push(0xA5);
        serialize_and_deserialize_uper(
            8 * bytes.len(),
            &bytes,
            &BoundedContainer { value, next: 0xA5 },
        );
    }
}

#![recursion_limit = "512"]

mod test_utils;

use asn1rs::descriptor::bitstring::BitVec;
use test_utils::*;

asn_to_rust!(
    r"BasicBitString DEFINITIONS AUTOMATIC TAGS ::=
    BEGIN
    
    Unconstrained ::= SEQUENCE {
        abc BIT STRING
    }
    
    BasicConstrained ::= SEQUENCE {
        abc BIT STRING (SIZE(8))
    }
    
    BasicConstrainedSmall ::= SEQUENCE {
        abc BIT STRING (SIZE(4..6))
    }
    
    BasicConstrainedExtensible ::= SEQUENCE {
        abc BIT STRING (SIZE(4..6,...))
    }
    
    UnconstrainedFollowed ::= SEQUENCE {
        abc BIT STRING,
        next INTEGER (0..255)
    }

    ExtensibleFollowed ::= SEQUENCE {
        abc BIT STRING (SIZE(4..6,...)),
        next INTEGER (0..255)
    }

    LargeConstrainedFollowed ::= SEQUENCE {
        abc BIT STRING (SIZE(0..60000)),
        next INTEGER (0..255)
    }

    SomeContainer ::= SEQUENCE {
        some-value BIT STRING {
            very-important-flag  (0),
            not-so-important-flag(1)
        } (SIZE(2))
    }
    
    END"
);

#[test]
fn test_some_container_flag_set() {
    let mut c = SomeContainer {
        some_value: BitVec::with_len(2),
    };
    c.some_value
        .set_bit(SomeContainer::SOME_VALUE_VERY_IMPORTANT_FLAG);
    serialize_and_deserialize_uper(2, &[0x80], &c);
}

#[test]
fn test_unconstrained_6_bits() {
    // from playground
    serialize_and_deserialize_uper(
        14,
        &[0x06, 0xAC],
        &Unconstrained {
            abc: BitVec::from_bytes(vec![0b1010_1100], 6),
        },
    );
}

#[test]
fn test_unconstrained_5_bytes() {
    // from playground
    serialize_and_deserialize_uper(
        48,
        &[0x28, 0x12, 0x34, 0x56, 0x78, 0x90],
        &Unconstrained {
            abc: BitVec::from_all_bytes(vec![0x12, 0x34, 0x56, 0x78, 0x90]),
        },
    );
}

#[test]
fn test_fixed_size() {
    // from playground
    serialize_and_deserialize_uper(
        8,
        &[0x12],
        &BasicConstrained {
            abc: BitVec::from_all_bytes(vec![0x12]),
        },
    );
}

#[test]
#[should_panic(expected = "SizeNotInRange(8, 4, 6)")]
fn test_too_large() {
    // from playground
    serialize_and_deserialize_uper(
        8,
        &[0x12],
        &BasicConstrainedSmall {
            abc: BitVec::from_all_bytes(vec![0x12]),
        },
    );
}

#[test]
fn test_small_max() {
    // from playground
    serialize_and_deserialize_uper(
        8,
        &[0xBF],
        &BasicConstrainedSmall {
            abc: BitVec::from_bytes(vec![0xff], 6),
        },
    );
}

#[test]
fn test_extensible_small() {
    // from playground
    serialize_and_deserialize_uper(
        9,
        &[0x55, 0x80],
        &BasicConstrainedExtensible {
            abc: BitVec::from_bytes(vec![0xaf], 6),
        },
    );
}

#[test]
fn test_extensible_extended_1() {
    // from playground
    serialize_and_deserialize_uper(
        16,
        &[0x83, 0xD6],
        &BasicConstrainedExtensible {
            abc: BitVec::from_bytes(vec![0b1010_1100], 7),
        },
    );
}

#[test]
fn test_extensible_extended_7() {
    // from playground
    serialize_and_deserialize_uper(
        23,
        &[0x87, 0x56, 0xAC],
        &BasicConstrainedExtensible {
            abc: BitVec::from_bytes(vec![0b1010_1101, 0b0101_1000], 14),
        },
    );
}

#[test]
fn test_unconstrained_fragments() {
    // The length determinant of every fragment, and how many bits follow it.
    let cases: [&[(&[u8], usize)]; 6] = [
        &[(&[0xBF, 0xF8], 16376)],
        &[(&[0xC1], 16384), (&[0x00], 0)],
        &[(&[0xC1], 16384), (&[0x8E, 0x20], 3616)],
        &[(&[0xC4], 65536), (&[0x00], 0)],
        &[(&[0xC4], 65536), (&[0xC2], 32768), (&[0x08], 8)],
        &[(&[0xC4], 65536), (&[0xC4], 65536), (&[0x91, 0x70], 4464)],
    ];
    for fragments in cases {
        let mut bits = Vec::new();
        let mut bytes = Vec::new();
        for (length_determinant, bit_len) in fragments {
            let start = bits.len();
            bits.extend((start..start + bit_len / 8).map(|byte| (byte % 251) as u8));
            bytes.extend_from_slice(length_determinant);
            bytes.extend_from_slice(&bits[start..]);
        }
        bytes.push(0xA5);
        serialize_and_deserialize_uper(
            8 * bytes.len(),
            &bytes,
            &UnconstrainedFollowed {
                abc: BitVec::from_all_bytes(bits),
                next: 0xA5,
            },
        );
    }
}

#[test]
fn test_unconstrained_last_fragment_ends_within_a_byte() {
    // One bit follows the first fragment.
    let bytes = [&[0xC1][..], &[0x5A; 2048], &[0x01, 0x80]].concat();
    serialize_and_deserialize_uper(
        8 * (1 + 2048 + 1) + 1,
        &bytes,
        &Unconstrained {
            abc: BitVec::from_bytes([&[0x5A; 2048][..], &[0x80]].concat(), 16385),
        },
    );
}

#[test]
fn test_extended_fragments() {
    let bits = (0..2500).map(|byte| (byte % 251) as u8).collect::<Vec<_>>();
    let (first, last) = bits.split_at(2048);
    let after_extension_bit = [&[0xC1], first, &[0x8E, 0x20], last, &[0xA5]].concat();

    // The extension bit shifts everything after it by one bit.
    let mut bytes = Vec::new();
    let mut previous = 1;
    for byte in after_extension_bit.iter().copied().chain([0]) {
        bytes.push(previous << 7 | byte >> 1);
        previous = byte;
    }
    serialize_and_deserialize_uper(
        1 + 8 * after_extension_bit.len(),
        &bytes,
        &ExtensibleFollowed {
            abc: BitVec::from_all_bytes(bits),
            next: 0xA5,
        },
    );
}

#[test]
fn test_large_constrained_is_not_fragmented() {
    let bits = vec![0x5A; 2500];
    let bytes = [&20000_u16.to_be_bytes()[..], &bits, &[0xA5]].concat();
    serialize_and_deserialize_uper(
        8 * bytes.len(),
        &bytes,
        &LargeConstrainedFollowed {
            abc: BitVec::from_all_bytes(bits),
            next: 0xA5,
        },
    );
}

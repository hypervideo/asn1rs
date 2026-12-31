//! Lengths of 16K and more items, see ITU-T X.691 | ISO/IEC 8825-2:2015, chapter 11.9.3.8

#![recursion_limit = "512"]

mod test_utils;

use asn1rs::descriptor::bitstring::BitVec;
use test_utils::*;

asn_to_rust!(
    r"UperFragmentedItems DEFINITIONS AUTOMATIC TAGS ::=
    BEGIN

    Unbounded ::= SEQUENCE {
        items SEQUENCE OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    Bounded ::= SEQUENCE {
        items SEQUENCE (SIZE(0..60000)) OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    LowerBound ::= SEQUENCE {
        items SEQUENCE (SIZE(1..MAX)) OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    UpperBoundBelow64K ::= SEQUENCE {
        items SEQUENCE (SIZE(1..65535)) OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    UpperBound64K ::= SEQUENCE {
        items SEQUENCE (SIZE(1..65536)) OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    Fixed64K ::= SEQUENCE {
        items SEQUENCE (SIZE(65536)) OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    LargeOctetString ::= SEQUENCE {
        octets OCTET STRING (SIZE(1..100000)),
        next INTEGER (0..255)
    }

    LargeBitString ::= SEQUENCE {
        bits BIT STRING (SIZE(1..100000)),
        next INTEGER (0..255)
    }

    Extensible ::= SEQUENCE {
        items SEQUENCE (SIZE(0..3,...)) OF INTEGER (0..255),
        next INTEGER (0..255)
    }

    Strings ::= SEQUENCE {
        ia5 IA5String,
        numeric NumericString,
        printable PrintableString,
        visible VisibleString,
        next INTEGER (0..255)
    }

    END"
);

#[test]
fn unbounded_sequence_of() {
    // The length determinant of every fragment, and how many items follow it.
    let cases: [&[(&[u8], usize)]; 6] = [
        &[(&[0xBF, 0xFF], 16383)],
        &[(&[0xC1], 16384), (&[0x00], 0)],
        &[(&[0xC1], 16384), (&[0x8E, 0x20], 3616)],
        &[(&[0xC4], 65536), (&[0x00], 0)],
        &[(&[0xC4], 65536), (&[0xC2], 32768), (&[0x05], 5)],
        &[(&[0xC4], 65536), (&[0xC4], 65536), (&[0x91, 0x70], 4464)],
    ];
    for fragments in cases {
        let mut items = Vec::new();
        let mut bytes = Vec::new();
        for (length_determinant, len) in fragments {
            let start = items.len();
            items.extend((start..start + len).map(|item| (item % 251) as u8));
            bytes.extend_from_slice(length_determinant);
            bytes.extend_from_slice(&items[start..]);
        }
        bytes.push(0xA5);
        serialize_and_deserialize_uper(8 * bytes.len(), &bytes, &Unbounded { items, next: 0xA5 });
    }
}

#[test]
fn bounded_sequence_of_is_not_fragmented() {
    let items = (0..20000)
        .map(|item| (item % 251) as u8)
        .collect::<Vec<_>>();
    let bytes = [&20000_u16.to_be_bytes()[..], &items, &[0xA5]].concat();
    serialize_and_deserialize_uper(8 * bytes.len(), &bytes, &Bounded { items, next: 0xA5 });
}

#[test]
fn sizes_without_an_upper_bound_below_64k() {
    // Such a size is encoded like one without any bounds.
    let one = [0x01, 0x00, 0xA5];
    let items = (0..65536)
        .map(|item| (item % 251) as u8)
        .collect::<Vec<_>>();
    let long = [&[0xC1][..], &items[..16384], &[0x8E, 0x20]].concat();
    let long = [&long[..], &items[16384..20000], &[0xA5]].concat();
    let longest = [&[0xC4][..], &items, &[0x00, 0xA5]].concat();

    for (items, bytes) in [(&items[..1], &one[..]), (&items[..20000], &long)] {
        let bits = 8 * bytes.len();
        let (items, next) = (items.to_vec(), 0xA5);
        let octets = items.clone();
        serialize_and_deserialize_uper(bits, bytes, &LargeOctetString { octets, next });
        serialize_and_deserialize_uper(bits, bytes, &LowerBound { items, next });
    }
    for (items, bytes) in [(&items[..1], &one[..]), (&items, &longest)] {
        let (items, next) = (items.to_vec(), 0xA5);
        serialize_and_deserialize_uper(8 * bytes.len(), bytes, &UpperBound64K { items, next });
    }
    let next = 0xA5;
    serialize_and_deserialize_uper(8 * longest.len(), &longest, &Fixed64K { items, next });

    // One bit, and 20000 bits.
    let bits = BitVec::from_bytes(vec![0x80], 1);
    serialize_and_deserialize_uper(17, &[0x01, 0xD2, 0x80], &LargeBitString { bits, next });
    let bits = BitVec::from_all_bytes(vec![0x5A; 2500]);
    let bytes = [&[0xC1][..], &[0x5A; 2048], &[0x8E, 0x20], &[0x5A; 452]].concat();
    let bytes = [&bytes[..], &[0xA5]].concat();
    serialize_and_deserialize_uper(8 * bytes.len(), &bytes, &LargeBitString { bits, next });
}

#[test]
fn upper_bound_below_64k() {
    let (items, next) = (vec![0x5A], 0xA5);
    let value = UpperBoundBelow64K { items, next };
    serialize_and_deserialize_uper(8 * 4, &[0x00, 0x00, 0x5A, 0xA5], &value);
}

#[test]
fn extended_sequence_of() {
    let value = Extensible {
        items: (0..20000).map(|item| (item % 251) as u8).collect(),
        next: 0xA5,
    };
    let (bits, bytes) = serialize_uper(&value);
    // The extension bit, 0xC1, and the first three items, which are 0, 1 and 2.
    assert_eq!([0xE0, 0x80, 0x00, 0x81], bytes[..4]);
    assert_eq!(1 + 8 * (1 + 16384 + 2 + 3616 + 1), bits);
    assert_eq!(value, deserialize_uper(&bytes, bits));
}

#[test]
fn strings() {
    let letters = "ABCDEFGH".repeat(2500);
    let value = Strings {
        ia5: letters.clone(),
        numeric: "01234567".repeat(2500),
        printable: letters.clone(),
        visible: letters,
        next: 0xA5,
    };
    // Eight characters of 7 bits, or of 4 bits for a NumericString.
    let letters = [0x83, 0x0A, 0x1C, 0x48, 0xB1, 0xA3, 0xC8];
    let digits = [0x12, 0x34, 0x56, 0x78];
    let mut bytes = Vec::new();
    for characters in [&letters[..], &digits, &letters, &letters] {
        bytes.push(0xC1);
        bytes.extend(characters.repeat(16384 / 8));
        bytes.extend([0x8E, 0x20]);
        bytes.extend(characters.repeat(3616 / 8));
    }
    bytes.push(0xA5);
    serialize_and_deserialize_uper(8 * bytes.len(), &bytes, &value);
}

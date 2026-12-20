mod test_utils;

use asn1rs::descriptor::Reader;
use asn1rs::macros::asn_to_rust;
use asn1rs::rw::UperReader;
use test_utils::{deserialize_uper, serialize_uper};

asn_to_rust!(
    r#"ExtensionCompatibility DEFINITIONS AUTOMATIC TAGS ::=
    BEGIN
    Initial ::= SEQUENCE { flag BOOLEAN, ... }
    Earlier ::= SEQUENCE { flag BOOLEAN, ..., first BOOLEAN }
    Latest ::= SEQUENCE { flag BOOLEAN, ..., first BOOLEAN, second BOOLEAN, third OCTET STRING }
    Inner ::= SEQUENCE { value INTEGER (0..255), present BOOLEAN OPTIONAL }
    Wrapped ::= SEQUENCE { flag BOOLEAN, ..., inner Inner }
    Wrapper ::= SEQUENCE { nested Wrapped, tail INTEGER (0..255) }
    InitialOuter ::= SEQUENCE { nested Initial, tail INTEGER (0..255) }
    EarlierOuter ::= SEQUENCE { nested Earlier, tail INTEGER (0..255) }
    LatestOuter ::= SEQUENCE { nested Latest, tail INTEGER (0..255) }
    END"#
);

#[test]
fn skips_additions_before_the_next_field() {
    for first in [Some(false), Some(true)] {
        for second in [Some(false), Some(true)] {
            let (bits, data) = serialize_uper(&LatestOuter {
                nested: Latest {
                    flag: true,
                    first,
                    second,
                    third: Some(vec![0x35; 190]),
                },
                tail: 0xab,
            });
            let earlier = deserialize_uper::<EarlierOuter>(&data, bits);
            assert_eq!(earlier.nested.first, first);
            assert!(earlier.nested.flag);
            assert_eq!(earlier.tail, 0xab);
            let initial = deserialize_uper::<InitialOuter>(&data, bits);
            assert!(initial.nested.flag);
            assert_eq!(initial.tail, 0xab);
        }
    }
}

#[test]
fn missing_additions_are_absent_without_reading_the_payload_as_flags() {
    let (bits, data) = serialize_uper(&EarlierOuter {
        nested: Earlier {
            flag: false,
            first: Some(true),
        },
        tail: 0xf7,
    });
    let latest = deserialize_uper::<LatestOuter>(&data, bits);
    assert_eq!(latest.nested.first, Some(true));
    assert_eq!(latest.nested.second, None);
    assert_eq!(latest.nested.third, None);
    assert_eq!(latest.tail, 0xf7);
}

// Extension marker, flag, bitmap length minus one (6), then seven flags.
// Use independent vectors because the writer only emits a present prefix.
#[test]
fn sparse_bitmap_preserves_the_next_field() {
    let data = [0xc3, 0x21, 1, 0x80, 2, 0x11, 0x22, 0xab];
    let earlier = deserialize_uper::<EarlierOuter>(&data, data.len() * 8);
    assert_eq!(earlier.nested.first, None);
    assert_eq!(earlier.tail, 0xab);
    #[cfg(feature = "bytes")]
    {
        let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(&data));
        assert_eq!(reader.read::<InitialOuter>().unwrap().tail, 0xab);
        assert_eq!(reader.bits_remaining(), 0);
    }
}

#[test]
fn fragmented_unknown_addition() {
    for terminal in [0, 3] {
        let mut data = vec![0xc3, 1, 0xc1];
        data.extend(vec![42; 16 * 1024]);
        assert!(UperReader::from((&data[..], data.len() * 8))
            .read::<Initial>()
            .is_err());
        data.push(terminal);
        data.extend(vec![42; terminal as usize]);
        data.push(0xab);
        assert_eq!(
            deserialize_uper::<InitialOuter>(&data, data.len() * 8).tail,
            0xab
        );
    }
}

#[test]
fn truncated_unknown_additions_fail() {
    let data = [0xc3, 1, 2, 0x81, 0x82];
    for end in 2..data.len() * 8 {
        let mut reader = UperReader::from((&data[..], end));
        assert!(reader.read::<Earlier>().is_err(), "accepted {end} bits");
    }
}

#[test]
fn invalid_fragment_counts_fail() {
    for prefix in [0xc0, 0xc5, 0xff] {
        let mut data = vec![0xc3, 1, prefix];
        data.resize(4 + 64 * 1024, 0);
        assert!(UperReader::from((&data[..], data.len() * 8))
            .read::<Initial>()
            .is_err());
    }
}

#[test]
fn nested_extensions_cannot_consume_the_enclosing_tail() {
    // Declare a known open type with no payload, followed by a nonempty tail.
    let data = [0xc3, 0x40, 0, 0xab];
    assert!(UperReader::from((&data[..], data.len() * 8))
        .read::<EarlierOuter>()
        .is_err());
    // The open type claims more octets than remain in the input.
    let data = [0xc3, 0x40, 2, 0x80];
    assert!(UperReader::from((&data[..], data.len() * 8))
        .read::<Earlier>()
        .is_err());
}

#[test]
fn a_short_open_type_cannot_borrow_a_bit_from_the_next_field() {
    // The optional bitmap plus the eight-bit integer need nine bits.
    let data = [0xc3, 0x40, 1, 0, 0xab];
    assert!(UperReader::from((&data[..], data.len() * 8))
        .read::<Wrapper>()
        .is_err());
    #[cfg(feature = "bytes")]
    assert!(UperReader::from(bytes::Bytes::copy_from_slice(&data))
        .read::<Wrapper>()
        .is_err());
}

#[test]
fn narrowing_the_visible_input_never_exposes_the_tail() {
    use asn1rs::protocol::per::{unaligned::ScopedBitRead, Error};

    fn check(mut bits: impl ScopedBitRead) {
        let mut dst = [0x55];
        bits.set_pos(8);
        bits.set_len(7);
        assert_eq!(bits.remaining(), 0);
        assert_eq!(
            bits.read_bits(&mut dst),
            Err(Error::insufficient_data_in_source_buffer())
        );
        assert!(bits.read_octets::<Vec<u8>>(1).is_err());
        assert!(bits.read_bits_u64(1).is_err());
        assert_eq!(
            bits.read_bits_with_offset(&mut dst, 9),
            Err(Error::insufficient_space_in_destination_buffer())
        );
        assert_eq!(
            bits.read_bits_with_offset_len(&mut dst, usize::MAX, 1),
            Err(Error::insufficient_space_in_destination_buffer())
        );
        assert_eq!(dst, [0x55]);
        bits.set_len(16);
        assert_eq!(bits.read_bits_u64(8).unwrap(), 0xab);
    }

    check(asn1rs::rw::Bits::from(&[0, 0xab][..]));
    #[cfg(feature = "bytes")]
    check(asn1rs::protocol::per::unaligned::shared::SharedBits::from(
        bytes::Bytes::from_static(&[0, 0xab]),
    ));
}

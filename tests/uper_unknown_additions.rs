mod test_utils;

use asn1rs::descriptor::Reader;
use asn1rs::macros::asn_to_rust;
use asn1rs::rw::UperReader;
use test_utils::{deserialize_uper, serialize_and_deserialize_uper, serialize_uper};

asn_to_rust!(
    r#"ExtensionCompatibility DEFINITIONS AUTOMATIC TAGS ::=
    BEGIN
    Initial ::= SEQUENCE { flag BOOLEAN, ... }
    NullRoot ::= SEQUENCE { flag BOOLEAN, empty NULL, ... }
    NullOuter ::= SEQUENCE { nested NullRoot, tail INTEGER (0..255) }
    NullLatest ::= SEQUENCE { flag BOOLEAN, empty NULL, ..., first BOOLEAN, second BOOLEAN }
    NullLatestOuter ::= SEQUENCE { nested NullLatest, tail INTEGER (0..255) }
    Earlier ::= SEQUENCE { flag BOOLEAN, ..., first BOOLEAN }
    Latest ::= SEQUENCE { flag BOOLEAN, ..., first BOOLEAN, second BOOLEAN, third OCTET STRING }
    Defaulted ::= SEQUENCE { flag BOOLEAN, ..., level INTEGER (0..255) DEFAULT 5 }
    DefaultedOuter ::= SEQUENCE { nested Defaulted, tail INTEGER (0..255) }
    DefaultedLatest ::= SEQUENCE {
        flag BOOLEAN,
        ...,
        first BOOLEAN OPTIONAL,
        level INTEGER (0..255) DEFAULT 5
    }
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
        // A peek at a visible bit must restore even a hidden position.
        assert!(!bits.with_read_position_at(0, |b| b.read_bit()).unwrap());
        assert_eq!(bits.pos(), 8);
        assert_eq!(bits.len(), 7);
        assert!(bits.with_read_position_at(8, |b| b.read_bit()).is_err());
        assert_eq!(bits.pos(), 8);
        assert_eq!(bits.len(), 7);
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

#[test]
fn mandatory_null_counts_as_a_root_field_without_consuming_a_bit() {
    let data = [0xc3, 1, 1, 0x80, 0xab];
    let outer = deserialize_uper::<NullOuter>(&data, 40);
    assert_eq!(outer.tail, 0xab);
    #[cfg(feature = "bytes")]
    {
        let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(&data));
        assert_eq!(reader.read::<NullOuter>().unwrap().tail, 0xab);
        assert_eq!(reader.bits_remaining(), 0);
    }
}

#[test]
fn bitmap_length_changes_encoding_after_64_additions() {
    use asn1rs::protocol::per::unaligned::{buffer::BitBuffer, BitWrite};

    // Independent vectors. Only the final addition is present. The last case
    // is the older asn1rs integer encoding of 65 - 1.
    for (count, header, width) in [
        (64, 63, 7),
        (65, 0x141, 9),
        (127, 0x17f, 9),
        (128, 0x18080, 17),
        (65, 0x10140, 17),
    ] {
        let mut bits = BitBuffer::default();
        bits.write_bits_u64(3, 2).unwrap();
        bits.write_bits_u64(header, width).unwrap();
        for _ in 1..count {
            bits.write_bit(false).unwrap();
        }
        bits.write_bit(true).unwrap();
        bits.write_bits(&[1, 0x80, 0xab]).unwrap();
        let outer = deserialize_uper::<EarlierOuter>(bits.content(), bits.bit_len());
        assert_eq!(outer.nested.first, None);
        assert_eq!(outer.tail, 0xab);
        #[cfg(feature = "bytes")]
        {
            let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(bits.content()));
            assert_eq!(reader.read::<InitialOuter>().unwrap().tail, 0xab);
            assert!(reader.bits_remaining() < 8);
        }
    }
}

#[test]
fn truncated_or_invalid_bitmap_lengths_fail() {
    use asn1rs::protocol::per::unaligned::{buffer::BitBuffer, BitWrite};
    // A long length cannot be zero or 64. A legacy integer must represent
    // at least 65 flags. In all cases the actual bitmap must fit the input.
    for (header, width) in [
        (0x100, 9),
        (0x140, 9),
        (0x10102, 17),
        (0x141, 9),
        (0x180, 9),
    ] {
        let mut bits = BitBuffer::default();
        bits.write_bits_u64(3, 2).unwrap();
        bits.write_bits_u64(header, width).unwrap();
        bits.write_bits_u64(0, 32).unwrap();
        assert!(UperReader::from((bits.content(), bits.bit_len()))
            .read::<Initial>()
            .is_err());
    }
}

#[test]
fn requested_scope_cannot_exceed_the_backing_storage() {
    use asn1rs::protocol::per::unaligned::ScopedBitRead;
    fn check(mut bits: impl ScopedBitRead) {
        assert_eq!(bits.remaining(), 8);
        assert!(bits.read_bits_u64(9).is_err());
        assert!(bits.read_bits(&mut [0; 2]).is_err());
        assert_eq!(bits.read_bits_u64(8).unwrap(), 0xab);
    }
    check(asn1rs::rw::Bits::from((&[0xab][..], usize::MAX)));
    #[cfg(feature = "bytes")]
    check(asn1rs::protocol::per::unaligned::shared::SharedBits::from(
        (bytes::Bytes::from_static(&[0xab]), usize::MAX),
    ));
}

#[test]
fn hidden_cursor_allows_zero_width_reads_without_moving() {
    use asn1rs::protocol::per::unaligned::ScopedBitRead;
    fn check(mut bits: impl ScopedBitRead) {
        for pos in [8, 9] {
            bits.set_len(16);
            bits.set_pos(pos);
            bits.set_len(7);
            bits.read_bits(&mut []).unwrap();
            assert_eq!(bits.read_bits_u64(0).unwrap(), 0);
            assert!(bits.read_octets::<Vec<u8>>(0).unwrap().is_empty());
            assert_eq!(bits.pos(), pos);
            assert_eq!(bits.len(), 7);
        }
    }

    check(asn1rs::rw::Bits::from(&[0, 0xab][..]));
    #[cfg(feature = "bytes")]
    check(asn1rs::protocol::per::unaligned::shared::SharedBits::from(
        bytes::Bytes::from_static(&[0, 0xab]),
    ));
}

#[test]
fn fragmented_bitmap_is_rejected_before_skipping_the_first_chunk() {
    use asn1rs::protocol::per::unaligned::{buffer::BitBuffer, BitWrite};
    use asn1rs::protocol::per::ErrorKind;
    let mut bits = BitBuffer::default();
    bits.write_bits_u64(0b111, 3).unwrap();
    bits.write_bits(&[0xc1]).unwrap();
    // Supply the whole 16K-bit bitmap and terminator, so truncation cannot
    // make this pass if the length of the first fragment is accepted.
    bits.write_bits(&[0; 2049]).unwrap();
    let mut reader = UperReader::from((bits.content(), bits.bit_len()));
    assert_eq!(
        reader.read::<Initial>().unwrap_err().kind(),
        &ErrorKind::SizeNotInRange(16384, 65, 16383)
    );
}

#[test]
fn mandatory_null_root_is_counted_by_the_writer() {
    serialize_and_deserialize_uper(
        51,
        &[0xc0, 0xe0, 0x30, 0x00, 0x30, 0x15, 0x60],
        &NullLatestOuter {
            nested: NullLatest {
                flag: true,
                empty: Null,
                first: Some(true),
                second: Some(true),
            },
            tail: 0xab,
        },
    );
    // The presence of the additions must not end up in the flag.
    serialize_and_deserialize_uper(
        10,
        &[0x6a, 0xc0],
        &NullLatestOuter {
            nested: NullLatest {
                flag: true,
                empty: Null,
                first: None,
                second: None,
            },
            tail: 0xab,
        },
    );
}

#[test]
fn default_addition_is_an_open_type() {
    let data = [0xc0, 0x40, 0x59, 0x2a, 0xc0];
    serialize_and_deserialize_uper(
        34,
        &data,
        &DefaultedOuter {
            nested: Defaulted {
                flag: true,
                level: 100,
            },
            tail: 0xab,
        },
    );
    // A reader that does not know the addition skips it.
    let initial = deserialize_uper::<InitialOuter>(&data, 34);
    assert!(initial.nested.flag);
    assert_eq!(initial.tail, 0xab);
}

#[test]
fn default_addition_after_an_absent_one_is_an_open_type() {
    // The extension bit and the flag, 7 bits for the number of additions, the presence bits 01, and
    // the level with its length.
    serialize_and_deserialize_uper(
        27,
        &[0xc0, 0xa0, 0x2c, 0x80],
        &DefaultedLatest {
            flag: true,
            first: None,
            level: 100,
        },
    );
}

#[test]
fn unread_root_field_is_an_error() {
    use asn1rs::descriptor::{boolean, common, sequence, Writer};
    use asn1rs::model::asn::Tag;
    use asn1rs::protocol::per::ErrorKind;

    /// Declares two root fields, but reads only one of them.
    struct Miscounted;

    impl common::Constraint for Miscounted {
        const TAG: Tag = Tag::DEFAULT_SEQUENCE;
    }

    impl sequence::Constraint for Miscounted {
        const NAME: &'static str = "Miscounted";
        const STD_OPTIONAL_FIELDS: u64 = 0;
        const FIELD_COUNT: u64 = 2;
        const EXTENDED_AFTER_FIELD: Option<u64> = Some(1);

        fn read_seq<SequenceReader: Reader>(
            reader: &mut SequenceReader,
        ) -> Result<Self, SequenceReader::Error> {
            reader.read_boolean::<boolean::NoConstraint>()?;
            Ok(Self)
        }

        fn write_seq<SequenceWriter: Writer>(
            &self,
            _writer: &mut SequenceWriter,
        ) -> Result<(), SequenceWriter::Error> {
            Ok(())
        }
    }

    // One present addition with a single octet.
    let data = [0xc0, 0x40, 0x60, 0x00];
    let error = UperReader::from((&data[..], 26))
        .read_sequence::<Miscounted, _, _>(<Miscounted as sequence::Constraint>::read_seq)
        .err()
        .unwrap();
    assert!(matches!(error.kind(), ErrorKind::UnsupportedOperation(_)));
}

mod test_utils;
use test_utils::*;

asn_to_rust!(
    r#"KnownFragments DEFINITIONS AUTOMATIC TAGS ::=
    BEGIN
    Fixed ::= SEQUENCE { flag BOOLEAN, ..., payload OCTET STRING (SIZE(16384)) }
    Outer ::= SEQUENCE { nested Fixed, tail INTEGER (0..255) }
    LargeChoice ::= CHOICE { small BOOLEAN, ..., payload OCTET STRING }
    Envelope ::= SEQUENCE { selected LargeChoice, tail INTEGER (0..255) }
    Trailing ::= [PER: TRAILING] OCTET STRING
    TrailingChoice ::= CHOICE { small BOOLEAN, ..., payload Trailing }
    Nested ::= SEQUENCE { flag BOOLEAN, ..., selected LargeChoice }
    NestedOuter ::= SEQUENCE { nested Nested, tail INTEGER (0..255) }
    Defaulted ::= SEQUENCE { flag BOOLEAN, ..., text UTF8String DEFAULT "short" }
    DefaultedOuter ::= SEQUENCE { nested Defaulted, tail INTEGER (0..255) }
    Node ::= SEQUENCE { flag BOOLEAN, ..., children SEQUENCE OF Node, payload OCTET STRING }
    END"#
);

#[test]
fn known_extension_consumes_terminal_length() {
    let value = Outer {
        nested: Fixed {
            flag: true,
            payload: Some(vec![0x35; 16384]),
        },
        tail: 0xab,
    };
    let (bits, data) = serialize_uper(&value);
    // 10 header bits, fragment length, payload, zero terminator, tail.
    assert_eq!(bits, 10 + 8 * (1 + 16384 + 1 + 1));
    let decoded = deserialize_uper::<Outer>(&data, bits);
    assert_eq!(decoded.tail, value.tail);
    assert_eq!(decoded.nested.payload, value.nested.payload);
    #[cfg(feature = "bytes")]
    {
        let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(&data));
        assert_eq!(reader.read::<Outer>().unwrap().tail, 0xab);
        assert!(reader.bits_remaining() < 8);
    }
    // The payload alone is not a complete open type.
    let mut reader = UperReader::from((&data[..], bits - 16));
    assert!(reader.read::<Fixed>().is_err());
}

#[test]
fn fragmented_choice_reassembles_inner_lengths_across_boundaries() {
    for len in [16384 + 3, 65536 + 16384 + 7] {
        let value = Envelope {
            selected: LargeChoice::Payload((0..len).map(|n| n as u8).collect()),
            tail: 0xab,
        };
        let (bits, data) = serialize_uper(&value);
        let decoded = deserialize_uper::<Envelope>(&data, bits);
        assert_eq!(decoded.tail, 0xab);
        assert_eq!(decoded.selected, value.selected);
        #[cfg(feature = "bytes")]
        {
            let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(&data));
            assert_eq!(reader.read::<Envelope>().unwrap(), value);
            assert_eq!(reader.bits_remaining(), 0);
        }
    }
}

#[test]
fn fragmented_payload_still_forbids_trailing_octets() {
    use asn1rs::protocol::per::ErrorKind;
    // First extension choice, 16 KiB of content, then terminal length 0.
    let mut data = vec![0x80, 0xc1];
    data.resize(2 + 16384, 0x35);
    data.push(0);
    let mut reader = UperReader::from((&data[..], data.len() * 8));
    assert_eq!(
        reader.read::<TrailingChoice>().unwrap_err().kind(),
        &ErrorKind::TrailingOctetStringInOpenType
    );
    #[cfg(feature = "bytes")]
    {
        let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(&data));
        assert_eq!(
            reader.read::<TrailingChoice>().unwrap_err().kind(),
            &ErrorKind::TrailingOctetStringInOpenType
        );
    }
}

#[test]
fn fragmented_choice_inside_a_fragmented_sequence_extension() {
    let value = NestedOuter {
        nested: Nested {
            flag: true,
            selected: Some(LargeChoice::Payload(vec![0x35; 16385])),
        },
        tail: 0xab,
    };
    let (bits, data) = serialize_uper(&value);
    let actual = deserialize_uper::<NestedOuter>(&data, bits);
    assert_eq!(actual.tail, 0xab);
    assert_eq!(actual.nested, value.nested);
    #[cfg(feature = "bytes")]
    {
        let mut reader = UperReader::from(bytes::Bytes::copy_from_slice(&data));
        assert_eq!(reader.read::<NestedOuter>().unwrap(), value);
        assert!(reader.bits_remaining() < 8);
    }
}

#[test]
fn default_addition_is_read_to_its_last_fragment() {
    let value = DefaultedOuter {
        nested: Defaulted {
            flag: true,
            text: "x".repeat(16385),
        },
        tail: 0xab,
    };
    let (bits, data) = serialize_uper(&value);
    assert_eq!(deserialize_uper::<DefaultedOuter>(&data, bits), value);
}

#[test]
fn nesting_of_fragmented_open_types_is_limited() {
    use asn1rs::protocol::per::ErrorKind;
    let limit = UperReader::<Bits>::MAX_NESTED_FRAGMENTED_OPEN_TYPES;
    // The payload of the innermost node is the first fragmented open type.
    let mut value = Node {
        flag: true,
        children: Some(Vec::new()),
        payload: Some(vec![0x35; 16384]),
    };
    for _ in 1..limit {
        value = Node {
            flag: true,
            children: Some(vec![value]),
            payload: None,
        };
    }
    let (bits, data) = serialize_uper(&value);
    assert_eq!(deserialize_uper::<Node>(&data, bits), value);

    let (bits, data) = serialize_uper(&Node {
        flag: true,
        children: Some(vec![value]),
        payload: None,
    });
    let mut reader = UperReader::from((&data[..], bits));
    assert_eq!(
        reader.read::<Node>().unwrap_err().kind(),
        &ErrorKind::NestedFragmentedOpenTypesExceedLimit(limit)
    );
}

#[cfg(feature = "descriptive-deserialize-errors")]
#[test]
fn error_description_contains_the_fragments_and_their_content() {
    let (bits, mut data) = serialize_uper(&LargeChoice::Payload(vec![0x35; 16385]));

    // Without the last octet, the last fragment is incomplete.
    let mut reader = UperReader::from((&data[..], bits - 8));
    let error = reader.read::<LargeChoice>().unwrap_err();
    assert!(error
        .scope_description()
        .contains(&ScopeDescription::BitsFragmentedOctets {
            result: Err(error.kind().clone().into()),
        }));

    // The content is complete, but starts with a length that it does not have.
    assert_eq!(data[2], 0xc1);
    data[2] = 0xc2;
    let mut reader = UperReader::from((&data[..], bits));
    let error = reader.read::<LargeChoice>().unwrap_err();
    let content = 1 + 16384 + 1 + 1;
    assert!(error
        .scope_description()
        .contains(&ScopeDescription::BitsFragmentedOctets {
            result: Ok(content),
        }));
    assert!(error
        .scope_description()
        .contains(&ScopeDescription::ReadWholeSubSlice {
            length_bytes: content,
            write_position: content * 8,
            write_original: content * 8,
            len: content * 8,
            result: Err(error.kind().clone().into()),
        }));
}

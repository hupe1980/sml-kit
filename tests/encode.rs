//! Writing messages: what an LMN client sends, framed, decodes back to the same values.
//!
//! A round trip proves the encoder and decoder agree with each other, nothing more;
//! the corpus test re-writes real captures for the other half of the argument.

use sml_kit::{
    Attention, Body, CloseRequest, Decoder, GetListRequest, Message, OpenRequest, ServerId, Writer,
    attention, encode_frame, messages,
};

const METER: &[u8] = &[0x0a, 0x01, b'E', b'M', b'H', 0x00, 0x00, 0x41, 0xf0, 0x45];

fn round_trip(bodies: &[Body<'_>]) {
    let mut payload = [0u8; 1024];
    let mut w = Writer::new(&mut payload);
    let written: Vec<Message<'_>> = bodies
        .iter()
        .enumerate()
        .map(|(i, &body)| {
            let m = Message {
                transaction_id: &[0x42, 0, 0, 0],
                group_no: 0,
                abort_on_error: u8::from(i == 0),
                body,
            };
            m.write(&mut w).unwrap();
            m
        })
        .collect();
    let n = w.position();
    let mut wire = [0u8; 2048];
    let m = encode_frame(&payload[..n], &mut wire).unwrap();

    let mut decoder = Decoder::new([0u8; 1024]);
    let mut seen = 0;
    decoder.push_slice(&wire[..m], |frame| {
        let decoded: Vec<_> = messages(frame.unwrap()).collect::<Result<_, _>>().unwrap();
        assert_eq!(decoded, written);
        seen += 1;
    });
    assert_eq!(seen, 1);
}

#[test]
fn a_client_session_round_trips() {
    round_trip(&[
        Body::OpenRequest(OpenRequest {
            codepage: None,
            client_id: b"hems-1",
            req_file_id: b"F42",
            server_id: Some(ServerId::new(METER)),
            username: Some(b"user"),
            password: Some(b"pin"),
            sml_version: Some(1),
        }),
        Body::GetListRequest(GetListRequest {
            client_id: b"hems-1",
            server_id: Some(ServerId::new(METER)),
            username: None,
            password: None,
            list_name: Some(&[1, 0, 98, 10, 255, 255]),
        }),
        Body::CloseRequest(CloseRequest { global_signature: None }),
    ]);
}

#[test]
fn every_optional_field_absent_round_trips() {
    round_trip(&[
        Body::OpenRequest(OpenRequest {
            codepage: None,
            client_id: b"c",
            req_file_id: b"",
            server_id: None,
            username: None,
            password: None,
            sml_version: None,
        }),
        Body::GetListRequest(GetListRequest {
            client_id: b"c",
            server_id: None,
            username: None,
            password: None,
            list_name: None,
        }),
        Body::CloseRequest(CloseRequest { global_signature: Some(&[0xAA; 20]) }),
    ]);
}

#[test]
fn an_attention_with_details_round_trips() {
    // attentionDetails is an SML_Tree; kept as raw bytes: List(3) { name, absent, absent }.
    let details = [0x73, 0x02, 0x07, 0x01, 0x01];
    round_trip(&[Body::Attention(Attention {
        server_id: ServerId::new(METER),
        number: &attention::AUTHENTICATION,
        message: Some(b"wrong password"),
        details: Some(&details),
    })]);
    round_trip(&[Body::Attention(Attention {
        server_id: ServerId::new(METER),
        number: &attention::OK,
        message: None,
        details: None,
    })]);
}

#[test]
fn an_untyped_body_round_trips_as_raw_bytes() {
    // A GetCosem.Res body (tag 0x801), which this crate keeps raw (no real use found).
    let raw = [0x73, 0x02, 0x01, 0x71, 0x02, 0x02, 0x73, 0x02, 0x03, 0x01, 0x01];
    round_trip(&[Body::Other { tag: 0x0000_0801, raw: &raw }]);
}

#[test]
fn an_attention_is_described() {
    let a = Attention {
        server_id: ServerId::new(METER),
        number: &attention::CHECKSUM,
        message: None,
        details: None,
    };
    assert_eq!(a.description(), Some("checksum faulty"));
}

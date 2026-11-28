//! Writing a whole SML file: what a gateway or service tool sends to a meter.

use std::collections::HashSet;

use sml_kit::{
    Body, CloseRequest, CloseResponse, Decoder, Error, GetListRequest, ListEntry, Message, Obis, OpenRequest,
    OpenResponse, ServerId, SmlFile, Unit, encode_frame, messages, sim::Telegram,
};

const METER: &[u8] = &[0x0a, 0x01, b'E', b'M', b'H', 0x00, 0x00, 0x41, 0xf0, 0x45];

fn open(password: Option<&'static [u8]>) -> Body<'static> {
    Body::OpenRequest(OpenRequest {
        codepage: None,
        client_id: b"gw-1",
        req_file_id: b"F42",
        server_id: Some(ServerId::new(METER)),
        username: password.map(|_| &b"admin"[..]),
        password,
        sml_version: None,
    })
}

fn get_list(password: Option<&'static [u8]>) -> Body<'static> {
    Body::GetListRequest(GetListRequest {
        client_id: b"gw-1",
        server_id: Some(ServerId::new(METER)),
        username: password.map(|_| &b"admin"[..]),
        password,
        list_name: None,
    })
}

const CLOSE: Body<'static> = Body::CloseRequest(CloseRequest { global_signature: None });

fn decode(payload: &[u8]) -> Vec<Message<'_>> {
    messages(payload).collect::<Result<_, _>>().unwrap()
}

#[test]
fn a_request_file_frames_and_decodes_back() {
    let bodies = [open(None), get_list(None), CLOSE];
    let mut payload = [0u8; 256];
    let n = SmlFile { file_id: b"F42", messages: &bodies }.write(&mut payload).unwrap();

    let mut wire = [0u8; 600];
    let len = encode_frame(&payload[..n], &mut wire).unwrap();
    let mut decoder = Decoder::new([0u8; 600]);
    let mut frames = 0;
    decoder.push_slice(&wire[..len], |frame| {
        let decoded = decode(frame.unwrap());
        let got: Vec<_> = decoded.iter().map(|m| m.body).collect();
        assert_eq!(got, bodies);
        let ids: Vec<_> = decoded.iter().map(|m| m.transaction_id).collect();
        assert_eq!(ids, [&b"F42\x00"[..], b"F42\x01", b"F42\x02"]);
        assert!(decoded.iter().all(|m| m.group_no == 0 && m.abort_on_error == 0));
        frames += 1;
    });
    assert_eq!(frames, 1);
}

// 004-client-streaming/SR-002
#[test]
fn transaction_ids_are_distinct_up_to_256_messages() {
    let mut bodies = vec![open(None)];
    bodies.extend(std::iter::repeat_n(get_list(None), 254));
    bodies.push(CLOSE);
    assert_eq!(bodies.len(), 256);
    let mut payload = vec![0u8; 16 * 1024];
    let file = SmlFile { file_id: b"ABCDEFGH", messages: &bodies };
    let n = file.write(&mut payload).unwrap();
    let decoded = decode(&payload[..n]);
    assert_eq!(decoded.len(), 256);
    let ids: HashSet<_> = decoded.iter().map(|m| m.transaction_id).collect();
    assert_eq!(ids.len(), 256);
    // The prefix is the first seven bytes of the file ID.
    assert!(decoded.iter().all(|m| m.transaction_id.starts_with(b"ABCDEFG") && m.transaction_id.len() == 8));

    bodies.insert(1, get_list(None));
    let file = SmlFile { file_id: b"ABCDEFGH", messages: &bodies };
    assert_eq!(file.write(&mut payload), Err(Error::InvalidFile));
}

// 004-client-streaming/SR-003
#[test]
fn a_file_opens_first_and_closes_last() {
    let mut out = [0u8; 256];
    for bodies in [&[get_list(None), CLOSE][..], &[open(None), get_list(None)], &[open(None)], &[CLOSE], &[]]
    {
        assert_eq!(SmlFile { file_id: b"F", messages: bodies }.write(&mut out), Err(Error::InvalidFile));
    }
    // A meter's answer is a file too.
    let answer = [
        Body::OpenResponse(OpenResponse {
            codepage: None,
            client_id: None,
            req_file_id: b"F",
            server_id: ServerId::new(METER),
            ref_time: None,
            sml_version: None,
        }),
        Body::CloseResponse(CloseResponse { global_signature: None }),
    ];
    assert!(SmlFile { file_id: b"F", messages: &answer }.write(&mut out).is_ok());
}

#[test]
fn small_output_and_empty_file_ids() {
    let bodies = [open(None), CLOSE];
    assert_eq!(
        SmlFile { file_id: b"F", messages: &bodies }.write(&mut [0u8; 10]),
        Err(Error::OutputTooSmall)
    );
    let mut out = [0u8; 128];
    let n = SmlFile { file_id: b"", messages: &bodies }.write(&mut out).unwrap();
    let ids: Vec<_> = decode(&out[..n]).iter().map(|m| m.transaction_id).collect();
    assert_eq!(ids, [&[0u8][..], &[1u8]]);
}

// 004-client-streaming/SR-001
#[test]
fn debug_of_a_file_never_shows_the_password() {
    let bodies = [open(Some(b"hunter2")), get_list(Some(b"hunter2")), CLOSE];
    let file = SmlFile { file_id: b"F", messages: &bodies };
    for shown in [format!("{file:?}"), format!("{file:#?}")] {
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(!shown.contains("104, 117, 110"), "password bytes as a list: {shown}");
        assert_eq!(shown.matches("<redacted>").count(), 2, "{shown}");
    }
}

#[test]
fn an_answer_is_matched_to_its_request_by_transaction_id() {
    let bodies = [open(None), get_list(None), CLOSE];
    let mut request = [0u8; 256];
    let n = SmlFile { file_id: b"F7", messages: &bodies }.write(&mut request).unwrap();
    let sent = decode(&request[..n]);

    // A simulated meter answers the get-list request, repeating its transaction ID.
    let entries = [ListEntry::number(Obis::ENERGY_IMPORT, Unit::WH, -1, 42)];
    let mut answer = [0u8; 256];
    let m = Telegram { server_id: METER, file_id: b"F7", entries: &entries }.write(&mut answer).unwrap();
    let received = decode(&answer[..m]);

    let get_list_tx = sent.iter().find(|m| matches!(m.body, Body::GetListRequest(_))).unwrap().transaction_id;
    let reply = received.iter().find(|m| m.transaction_id == get_list_tx).unwrap();
    assert!(matches!(reply.body, Body::GetListResponse(_)));
}

#[test]
fn the_simulator_writes_through_the_file_writer() {
    let entries = [ListEntry::number(Obis::POWER, Unit::W, 0, 1337)];
    let telegram = Telegram { server_id: METER, file_id: b"SIM", entries: &entries };
    let mut a = [0u8; 256];
    let n = telegram.write(&mut a).unwrap();
    let decoded = decode(&a[..n]);
    let bodies: Vec<Body<'_>> = decoded.iter().map(|m| m.body).collect();
    let mut b = [0u8; 256];
    let m = SmlFile { file_id: b"SIM", messages: &bodies }.write(&mut b).unwrap();
    assert_eq!(a[..n], b[..m]);
}

//! Reading frames that arrive in pieces: the README example and the documented async
//! loop, with no runtime and no dependency.

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use sml_kit::{Decoder, ListEntry, Obis, Unit, encode_frame, readout, sim::Telegram};

const METER: &[u8] = &[0x0a, 0x01, b'E', b'M', b'H', 0x00, 0x00, 0x41, 0xf0, 0x45];

/// One framed meter telegram with A+ = 1234.5 Wh.
fn telegram() -> Vec<u8> {
    let entries = [ListEntry::number(Obis::ENERGY_IMPORT, Unit::WH, -1, 12_345)];
    let mut payload = [0u8; 256];
    let n = Telegram { server_id: METER, file_id: b"F", entries: &entries }.write(&mut payload).unwrap();
    let mut wire = vec![0u8; 600];
    let len = encode_frame(&payload[..n], &mut wire).unwrap();
    wire.truncate(len);
    wire
}

// ---- the README example, as printed there (with a counter instead of println!) ----

fn on_bytes(decoder: &mut Decoder<[u8; 1024]>, bytes: &[u8], seen: &mut Vec<String>) {
    decoder.push_slice(bytes, |frame| {
        let Ok(list) = frame.and_then(readout) else { return };
        if let Some(a_plus) = list.quantity(Obis::ENERGY_IMPORT) {
            seen.push(format!("{}: A+ = {a_plus}", list.server_id));
        }
    });
}

// 004-client-streaming/SR-004
#[test]
fn the_readme_example_reads_a_frame_split_across_two_reads() {
    let wire = telegram();
    let (first, second) = wire.split_at(wire.len() / 2);
    let mut decoder = Decoder::new([0u8; 1024]);
    let mut seen = Vec::new();
    on_bytes(&mut decoder, first, &mut seen);
    assert!(seen.is_empty());
    on_bytes(&mut decoder, second, &mut seen);
    assert_eq!(seen, ["1 EMH00 04321349: A+ = 1234.5 Wh"]);
}

// 004-client-streaming/SR-004
#[test]
fn the_readme_keeps_its_decoder_across_reads() {
    let readme = include_str!("../README.md");
    let example = readme.split("```rust").nth(1).unwrap().split("```").next().unwrap();
    assert!(example.contains("fn on_bytes(decoder: &mut Decoder<[u8; 1024]>, bytes: &[u8])"), "{example}");
    let body = example.split("fn on_bytes").nth(1).unwrap();
    assert!(!body.contains("Decoder::new"), "the example must not make a decoder per read:\n{example}");
}

// ---- the async loop from the Embedded page ----

/// A source like an Embassy UART or a Tokio serial port: it hands out the bytes in
/// uneven pieces, and every read is pending once before it completes.
struct Uart {
    data: Vec<u8>,
    sizes: std::iter::Cycle<std::array::IntoIter<usize, 3>>,
    pending: usize,
}

impl Uart {
    async fn read(&mut self, buf: &mut [u8]) -> usize {
        Yield(false).await;
        self.pending += 1;
        let n = self.sizes.next().unwrap().min(buf.len()).min(self.data.len());
        buf[..n].copy_from_slice(&self.data[..n]);
        self.data.drain(..n);
        n
    }
}

/// Pending on the first poll, ready on the second.
struct Yield(bool);

impl Future for Yield {
    type Output = ();
    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

/// Stands in for a channel to the rest of the application; awaiting it is the point.
async fn publish(readings: &mut Vec<String>, reading: String) {
    Yield(false).await;
    readings.push(reading);
}

/// The loop as documented: the runtime reads, the decoder frames, readings are awaited on.
async fn read_meter(uart: &mut Uart, readings: &mut Vec<String>) {
    let mut decoder = Decoder::new([0u8; 1024]);
    let mut chunk = [0u8; 64];
    loop {
        let n = uart.read(&mut chunk).await;
        if n == 0 {
            break; // end of input
        }
        for &byte in &chunk[..n] {
            match decoder.push(byte) {
                Ok(Some(frame)) => {
                    if let Some(a_plus) = readout(frame).ok().and_then(|l| l.quantity(Obis::ENERGY_IMPORT)) {
                        publish(readings, a_plus.to_string()).await;
                    }
                }
                Ok(None) => {}
                Err(_) => {} // a damaged frame: the decoder has already moved on
            }
        }
    }
}

/// The smallest executor there is.
fn block_on<F: Future>(future: F) -> (F::Output, usize) {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    let mut polls = 0;
    loop {
        polls += 1;
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return (out, polls);
        }
    }
}

// 004-client-streaming/SR-004
#[test]
fn the_async_loop_reads_frames_split_into_uneven_pieces() {
    let mut data = vec![0x00, 0x42];
    data.extend(telegram());
    data.extend(telegram());
    let mut uart = Uart { data, sizes: [1, 7, 13].into_iter().cycle(), pending: 0 };
    let mut readings = Vec::new();
    let ((), polls) = block_on(read_meter(&mut uart, &mut readings));
    assert_eq!(readings, ["1234.5 Wh", "1234.5 Wh"]);
    assert!(
        uart.pending > 10 && polls > uart.pending,
        "reads were pending: {polls} polls, {} reads",
        uart.pending
    );
}

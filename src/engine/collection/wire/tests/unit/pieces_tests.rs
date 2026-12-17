// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::io::Read;

use flate2::read::ZlibDecoder;

use super::*;

fn sum(text: &[u8]) -> (u32, u64) {
    let mut adler = Adler::new();
    adler.update(text);
    (adler.value(), text.len() as u64)
}

#[test]
fn the_sum_of_a_join_is_the_sum_of_the_whole_text() {
    // Texts that are shorter than, equal to and longer than the step of the sum.
    for (first, second) in [(0, 0), (1, 0), (0, 7), (100, 5_552), (6_000, 70_000)] {
        let a: Vec<u8> = (0..first).map(|n| (n * 7 % 251) as u8).collect();
        let b: Vec<u8> = (0..second).map(|n| (n * 13 % 253) as u8).collect();
        let whole = [a.clone(), b.clone()].concat();
        let (left, right) = (sum(&a).0, sum(&b));
        assert_eq!(Adler::join(left, right.0, right.1), sum(&whole).0);
    }
}

#[test]
fn pieces_that_are_joined_are_one_zlib_stream() {
    let texts: [&[u8]; 3] = [b"{\"a\":[", &[b'x'; 200_000], b"]}"];
    let mut packed = Vec::new();
    for (index, text) in texts.into_iter().enumerate() {
        let mut piece = Piece::new();
        piece.write_all(text).unwrap();
        packed.push(piece.close(index == 2).unwrap());
    }
    let inner = Adler::join(packed[0].adler, packed[1].adler, packed[1].length);
    let whole = Adler::join(inner, packed[2].adler, packed[2].length);
    let mut stream = ZLIB_HEADER.to_vec();
    for part in &packed {
        stream.extend_from_slice(&part.bytes);
    }
    stream.extend_from_slice(&whole.to_be_bytes());
    let mut text = Vec::new();
    ZlibDecoder::new(stream.as_slice())
        .read_to_end(&mut text)
        .unwrap();
    assert_eq!(text, texts.concat());
}

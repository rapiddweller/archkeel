// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{HYPERLINK, INERT, NAVIGABLE, SUBMITTER};
use crate::outside_page::script_sources;

/// The offsets of the start tags of `page` that can load another document.
fn documents(page: &str) -> Vec<usize> {
    script_sources(page.as_bytes()).documents
}

#[test]
fn the_inert_elements_are_sorted_and_unique_for_their_binary_search() {
    assert!(INERT.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn each_name_of_the_index_has_one_kind() {
    let mut names: Vec<&str> = [
        NAVIGABLE.as_slice(),
        &HYPERLINK,
        &SUBMITTER,
        &["link"],
        &INERT,
    ]
    .concat();
    names.sort_unstable();
    assert_eq!(names.len(), 116);
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn an_element_that_can_load_another_document_is_recorded() {
    for page in [
        r#"<embed src="../outside.html" type="text/html">"#,
        "<EMBED SRC=../outside.html>",
        "<embed>",
        "<embed/>",
        r#"<frameset><frame src="../outside.html"></frameset>"#,
        r#"<iframe src="../outside.html"></iframe>"#,
        "<iframe></iframe>",
        r#"<object data="../outside.html"></object>"#,
        r#"<portal src="../outside.html"></portal>"#,
        r#"<fencedframe src="../outside.html"></fencedframe>"#,
        r#"<x-frame src="../outside.html"></x-frame>"#,
        r#"<foo data-src="../outside.html"></foo>"#,
        r#"<div is="x-frame"></div>"#,
        r#"<a href="../opener.html" target="w">go</a>"#,
        r#"<area href="../opener.html" target="w">"#,
        r#"<form action="../opener.html" target="w"></form>"#,
        r#"<button formtarget="w">go</button>"#,
        r#"<input type="submit" formtarget="_blank">"#,
        r#"<a href="../opener.html" target="_blank" rel="noreferrer opener">go</a>"#,
        r#"<link rel="import" href="../outside.html">"#,
        r#"<link rel="stylesheet prerender" href="../outside.html">"#,
    ] {
        assert!(!documents(page).is_empty(), "{page}");
    }
}

#[test]
fn an_element_that_loads_no_other_document_is_not_recorded() {
    for page in [
        "<html><body><p>Hello</p></body></html>",
        r#"<img src="../outside.html" srcset="../a.png 2x" alt="x">"#,
        r#"<video src="../v.mp4" poster="../p.png"></video><audio src="../a.mp3"></audio>"#,
        r#"<link rel="stylesheet" href="../site.css"><link rel="icon" href="../f.ico">"#,
        "<link>",
        r##"<a href="#top">top</a>"##,
        r#"<a href="../outside.html">go</a><a href="../x.html" target="_self">x</a>"#,
        r#"<a href="../outside.html" target="_blank" rel="noreferrer">go</a>"#,
        r#"<form action="../outside.html"><button>go</button></form>"#,
        r#"<meta http-equiv="refresh" content="0; URL=../outside.html">"#,
        r#"<div data-x="../outside.html"></div>"#,
        r#"<x-card class="c" aria-label="card"></x-card>"#,
        "</embed>",
        r#"<div title="<embed src=x>"></div>"#,
    ] {
        assert!(documents(page).is_empty(), "{page}");
    }
}

#[test]
fn each_document_keeps_its_own_offset() {
    let page = r#"<p>x</p><embed src="a.html"><img src="b.png"><frame src="c.html">"#;
    assert_eq!(documents(page), [8, 45]);
}

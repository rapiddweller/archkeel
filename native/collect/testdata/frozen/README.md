# Frozen pre-PR artifacts

Both files come from `fixture()` in `rust_witness_tests.rs`, built and written by `release/5.0` at commit
`65896d117dfa7658093d9e7ea8e42654dd4d5783`, before Facts 15 and archive 16 existed.

- `facts-13.reply.zlib`: the Facts 13 reply, zlib-compressed JSON.
- `archive-14.bin`: the archive 14 that `archkeel_store::save_reply` wrote from that reply.

Do not regenerate them. A change of the reader must keep reading these bytes.

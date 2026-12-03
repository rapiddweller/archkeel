# AD-2613: Report unread outside Python files

The outside survey reports a collection gap if it cannot read, decode or parse a Python source.
The gap names the file and the cause. The survey has no evidence that the file cannot write a
scanned module. For example, CPython accepts source encodings that the collector cannot decode.

An outside import-system operation is still a gap under [AD-2426](ad-2426-outside-python-import-state-needs-process-evidence.md).
The reason says that it holds import edges across the whole scan and holds the window inventory.
The listed sources define the hold. They are not observed targets.

The alternatives are to skip unread files or to mark them as windows. Skipping can hide a writer.
A window claims an observed runtime effect, which an unread file cannot provide.

`outside_tests.rs` checks oversized source, invalid UTF-8, an unsupported encoding and syntax that
does not parse. It also checks the scope and the kind of the import-system gap.

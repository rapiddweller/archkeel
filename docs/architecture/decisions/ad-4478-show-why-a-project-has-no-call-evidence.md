# AD-4478 Show why a project has no call evidence

Status: Accepted

The TypeScript collector keeps the 64 MiB limit from AD-4067. It counts all
serialized bytes without keeping the serialized text. A refusal names the
project configuration, the size, the limit, and how to get a smaller scan.
Round the size up to one decimal in MiB so it cannot appear equal to the limit.
Stopping the count at the limit cannot tell the user the project size.

Explorer puts project gaps before file gaps in the existing bounded coverage
answer. A project gap can explain why a caller search gives no results.
A file gap must not use that space first. All gaps still count.

The compiler test checks the limit and the refusal text. The caller coverage
test checks that a project gap comes before many file gaps.

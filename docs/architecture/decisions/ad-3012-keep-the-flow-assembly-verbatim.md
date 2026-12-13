# AD-3012 Keep the Flow assembly verbatim

The Flow runtime is the verbatim assembly of the ordered parts and wrapper in
`native/report/assets/explorer/flow.assembly.json`. The generator and its check read that manifest.
The editable parts remain the scan roots, as in AD-2500.

The report embeds the runtime in an inline script. The generator rejects a closing script marker
or an HTML comment opening in the assembled bytes. The report build calculates its CSP hash from
the embedded artifact.

The uncompressed artifact grows by 24,616 bytes for the current source. This removes the minifier
from the artifact path; the pinned tooling stays in place. The manifest does not yet change the
TypeScript producer. The producer still needs an explicit context input and verified source spans.
The assembled artifact also needs the report browser test before release.

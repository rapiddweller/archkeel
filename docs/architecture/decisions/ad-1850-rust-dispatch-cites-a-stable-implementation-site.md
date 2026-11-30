# AD-1850: Rust dispatch cites a stable implementation site

Status: accepted (2026-11-30).

## Decision

Order the runnable implementation candidates of each scan module by source file and numeric line.
Put candidates with no source file last. The reach model keeps its existing configuration order and
cause priority. It uses the first candidate that satisfies the chosen cause.

The compiler facts use local string IDs. Their record order can change when the driver assigns
different IDs or rebuilds its cache. Order candidates after decoding those IDs and resolving their
scan module. This also works with facts that are already in a cache.

The cited implementation is evidence of one candidate. It does not prove dispatch. The window ID
still comes from the reason, the syntax evidence ID and the caller module. The chosen implementation
does not enter this ID.

## Alternatives and limits

Keep one citation. Listing all candidates would change the report shape and add repeated evidence.
Sorting compiler files alone would leave the choice sensitive to old caches and record order.

The CLI test compares cold and warm scans of the same Rust fixture. Both scans must cite the
earliest reachable implementation, with the same window IDs and evidence IDs. Repeated self scans
compare the full JSON bytes. Timings are a separate, optional measurement.

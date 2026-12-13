# AD-3013 Keep the inline script byte range

The HTML reader keeps the exact byte range of each inline script body. The page reader checks that
the range matches its parser input before it records the script load. A mismatch is unresolved.
The existing line padding and page-load facts do not change.

The TypeScript source reader also locates a verified byte range in its own source. This preserves
UTF-16 columns for a future assembly span mapping. The caller must establish ownership and bounds.
This decision does not admit an assembled context or change the scan roots.

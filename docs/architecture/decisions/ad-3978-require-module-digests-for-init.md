# AD-3978: Require a source digest for each module before init drafts proposals

`init --from-snapshot` must refuse a module without a source digest.
The file name alone cannot show whether the source changed after the scan.
Reading a new digest now cannot recover the old one.

Use the existing location digests. Other locations need not name module files.
This check protects proposals. It does not decide a verdict.
`tests/test_init_discovery.py` checks a changed file with and without a digest.

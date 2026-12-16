# AD-4099: Verify production sources only

Status: accepted by the owner. Replaces the optional verification scope of AD-1119.

Collect selects production sources before it requests facts for verification.
Use the existing language profiles for test identification. Report the exclusions.
Reject an explicit request to evaluate tests. Discovery can still index tests.
In Python, explicit exclusions replace the file name convention. Test directories stay excluded.
Use Cargo's normal targets for production. The code index still requests all targets.
Separate the cache keys so an old test build cannot supply production evidence.

A display filter cannot prevent test calls from proving use of a production API.
Do not count those calls. Keep evidence of production imports into excluded code.
A test-like name alone cannot establish that a Rust feature is test-only.

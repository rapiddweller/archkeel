# AD-2634: Release receipts hold Rust written coverage

A release build can bind a door that the check build does not see.
The written inventory is complete only when each check configuration
also has a verified release receipt. A missing, incomplete, duplicate
or invalid release receipt holds coverage. Verified check facts and
other verified configurations still supply their doors.

Keeping check coverage alone let a release-only forbidden dependency
give PASS. The CLI control removes, fails and corrupts the release
receipt after the check build succeeds. The release door then gives
UNKNOWN. A forbidden door from the check build still gives FAIL.
With only the feature-enabled release receipts missing, the feature
door gives UNKNOWN and a door from the verified release builds still
gives FAIL.

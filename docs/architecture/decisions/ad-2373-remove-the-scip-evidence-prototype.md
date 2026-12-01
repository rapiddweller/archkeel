# AD-2373: Remove the SCIP evidence prototype

## Decision

Remove the SCIP evidence worker and its Explorer integration.
AD-2260 rule 5 makes rustc the one resolver for Rust.
The Explorer no longer imports SCIP indexes or shows separate SCIP call evidence.
Native call views remain.

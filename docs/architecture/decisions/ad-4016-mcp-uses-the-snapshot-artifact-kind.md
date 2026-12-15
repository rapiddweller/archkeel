# AD-4016: MCP uses the snapshot artifact kind

The overview query returns the `ArtifactKind` that the snapshot reader measured.
MCP uses that value for session capabilities and for a rescan summary without a verification frame.
The session mode describes how MCP opened the snapshot. It does not identify the artifact.

Do not infer the artifact kind from the verification response when the overview lacks metadata.
The summary then fails and names the published snapshot. It does not report a successful verification.
The transport still sends the same text values for valid snapshots.

`tests/test_mcp_initialization.py` checks the missing artifact.
The transport and Discovery tests check Target, Verification and Discovery.

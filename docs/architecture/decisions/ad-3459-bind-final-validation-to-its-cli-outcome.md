# AD-3459 Bind final validation to its CLI outcome

The final ArchKeel and DATAMIMIC CE release checks accept a frame only when
the candidate's `validate` command delivered the verdict. The process exit,
reported exit and reported status must agree with the frame.

A delivery failure can return a PASS frame with exit 2. Reading only the
inner frame accepted that failure on the ArchKeel release path.
Both checks now use the CLI exit table. The release checker verifies delivery
and leaves the architectural decision to the candidate Core.

`test_cli_release_system.py` covers failed delivery, a different command,
inconsistent verdicts and the accepted PASS and CONDITIONAL PASS paths.

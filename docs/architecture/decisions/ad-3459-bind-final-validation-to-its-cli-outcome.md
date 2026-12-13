# AD-3459 Bind final validation to its CLI outcome

The final ArchKeel and DATAMIMIC CE release checks accept a frame only when
the candidate's `validate` command delivered the verdict. The process exit,
reported exit and reported status must agree with the frame.

A delivery failure can return a PASS frame with exit 2. Reading only the
inner frame accepted that failure on the ArchKeel release path.
Both checks use the CLI exit table and native frame reader. Each conditional
rule needs its own approved premises. The published revision must match the
checkout. Every marker returned by the candidate Core's Contract reader
needs a digest in the frame. The frame can also attest configuration files.

`test_cli_release_system.py` covers failed delivery, a different command,
inconsistent rule views, missing markers, missing or foreign premises, and
the accepted PASS and CONDITIONAL PASS paths.

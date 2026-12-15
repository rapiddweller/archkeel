# AD-4037 Read the gate output in the self-check summary

When a run sets `SYSTEM_RESULT`, the gate writes that file. The summary
read the default file instead. It could show an old PASS for a failed run.

Make passes the same path to both commands. If the file is absent, the
summary reports unavailable measurements. Only the gate sets the exit status.

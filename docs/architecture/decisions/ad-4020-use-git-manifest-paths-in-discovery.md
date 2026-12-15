# AD-4020 Use Git manifest paths in Discovery

AD-3999 limits automatic Discovery to Git-visible projects. Keeping only
directory names let an ignored manifest hide a visible sibling. Probing
the root unconditionally also admitted ignored projects.

Collect groups the exact names from Git by directory, including the root.
It checks membership before inspecting a candidate. The same detector
list supplies the Git patterns and the priority within each language.
Rechecking ignore rules separately would duplicate Git's decision and
could exclude tracked files.

This decision covers project selection only. Standalone detection still
uses the filesystem. Discovery does not issue verdicts.

`project_detect::discovery_only_probes_git_visible_manifests` checks an
ignored root, a visible root, and a malformed Python manifest beside
`setup.py`. When Git lists the malformed manifest, Collect reports its
failure instead of falling back to `setup.py`.

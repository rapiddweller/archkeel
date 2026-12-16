# AD-4095 Keep Discovery within the selected project

The repository boundary alone lets one Python project claim a sibling's
sources. Collect checks the normalized source root against both boundaries.
A repository escape still stops the scan. A project escape or an invalid
Dart package name reports a project failure. Valid siblings stay visible.

Collect stops the ancestor search for Cargo and Node commands at the
selected manifest directory. Without a project selection, the repository
remains the scope. A shared parent does not establish a command owner.

`test_siblings_cannot_claim_another_projects_sources` checks ownership and
both project failures. `nested_package_does_not_inherit_the_repository_command`
checks the selected command and its manifest.

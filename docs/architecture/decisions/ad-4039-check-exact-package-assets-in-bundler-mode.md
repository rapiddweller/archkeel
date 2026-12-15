# AD-4039 Check exact package assets in bundler mode

The architect selects AD-260 bundler mode for Studio. Its esbuild entry
loads the global diagram stylesheet once. Development and production
remain in scope.

Use the embedded tsrs resolver for package directories, scope and exports.
It does not retain the browser field. Read that field from the captured
manifest with serde. Do not run project code or emulate the bundler.

For unresolved side-effect imports, accept only an exact export to the
same asset in the installed package. Capture the file and manifest as
scan inputs. This replaces the existence check in AD-260 for this case.
Keep the gap on a competing self-reference, browser override, alias,
missing file or unsupported export. A resolved script still goes through
the installed code checks. Asset evidence proves no loader behavior.

# AD-4094: Publish the Python source directory

Status: accepted by the owner.

The Python collector reads the Maturin source directory from the project manifest.
Collect uses `public.python_source` to locate project sources during Discovery.
Keep the manifest parser in the Python collector. A second parser in Collect can disagree
on malformed or missing input.

The isolated comparison on `b71522486` removed two interface violations and one missing
grant. It added no findings. The permission covers only this operation.

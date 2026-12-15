# AD-4091 Keep the fixture directory reader private

Only `fixture_contract` reads a directory into a test repository.
Keep `repo_of_directory` private to the Contract test module (AD-746).
The Model and Eval tests use the fixture constructors.

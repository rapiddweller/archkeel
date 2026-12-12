# AD-2470: Refuse contract fields without a check

**Decision.** ArchKeel 5.0 refuses component `role`, `namespace`, and `capability_id`.
It also refuses `declarations.capabilities`, `review_scopes`, `public_commands`, `paths`,
`spot_owners`, and `modules`. The loader names the field and a migration action.
The contract schemas no longer accept these fields.

The UML component name is its only package. A component with multiple packages uses its label.
A component without packages also uses its label.

**Reason.** These fields do not enforce the guarantees their names suggest. The contract must not
accept a claim that the core cannot check. The package list already states component ownership.

**Rejected.** Keep the fields as descriptions. Their use in a contract does not prove that they
add value, and a reader can mistake them for checked claims. Add new checks for the fields. No
evidence requires those checks.

**Limit.** `requires`, `public`, and assignment rules check written boundaries and ownership.
They do not prove a single source of truth, a runtime path, a command, or a responsibility.
The caller must move those descriptions to documentation when needed.

**Tests.** `tests/test_cli_retired_contract_fields.py` checks each refusal through the CLI and
loads the migrated F and E fixtures. The contract graph test checks single and multiple packages.

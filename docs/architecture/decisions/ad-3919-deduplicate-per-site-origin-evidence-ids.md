# AD-3919 Deduplicate per-site origin evidence IDs

**Status.** Accepted. Part of #2644 (Q17, Q18).

**Reason.** The topology edge projection stored the evidence IDs of each origin site in a list.
Each time the same site was added again, the same IDs were appended again. The 5.0 system scan
stores 551,019 evidence references for 24,493 origin entries, and 526,526 of them are repeats.
The Python reader already merges repeated IDs, so the repeats add size and no information.

**Decision.** In `src/engine/report/src/topology/edge_rows.rs`, the evidence IDs of each site are a `BTreeSet<String>`.
Each ID appears once in `origin_facts[].evidence_ids`. The IDs are emitted in sorted order.

**Unchanged.** `origin_facts_complete`, `evidence_total` and the cap of five `evidence`
locations stay independent of this change. The JSON schema and the UI see the same field type.

**Limit.** This change removes repeats inside one site only. The same ID in two different sites
stays in both lists. A shared evidence table needs a schema change and is not part of this record.
The 5.0 scan count after this change is not measured yet.

**Rejected.** A shared evidence table now. No evidence shows that repeats across sites are the
larger part of the 526,526.

**Checks.** The test `origin_facts_keep_all_evidence_and_count_each_site_once` adds one site twice.
It checks that the six distinct IDs appear once each, that none is lost, and that `evidence_total`
is still 6.

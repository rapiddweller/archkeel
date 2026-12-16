# AD-4080 Read the Model graph and observed owners

The owner approved `Model.graph` and `Model.module_owners` for Eval.
At `66e70dabb`, the shared findings query reports 110 and three denied
accesses respectively. Both operations are on the published Model type.

Model derives the graph and assigns observed modules. Eval uses this
evidence to select subjects and decide rules. Do not rebuild ownership
in Eval or substitute a list of declared modules for observed modules.
Returning a graph does not grant access to its members.

Check the exact finding IDs before and after the change. The nested type
test checks that a transport grant alone cannot permit member access.

# AD-2616: Keep unbound Rust callbacks visible

A generic invocation can name a trait without naming its callback. Keep
the trait binding and record the missing callback binding at the invocation.
Cargo's compiled instances sample the callers of one build. They do not
prove that the site has a written binding or that all callers are known.

The compiler still reports each written function item and the body of
each written closure. The callback coverage tests compile both forms.
They check that a forbidden written use is still FAIL and that the
unbound invocation still holds coverage.

An erased callback handover is a window even when the code names its
receiver. Optimized MIR can inline that receiver and contain no indirect
call at the handover. Record the handover at the written site before
optimization. A constructor still names a data value. A written function
item still gives a door.

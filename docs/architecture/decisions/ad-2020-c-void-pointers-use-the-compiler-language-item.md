# AD-2020: `c_void` pointers use the compiler language item

The Rust driver treats a raw pointer to `c_void` as an erased value carrier.
Rustc identifies `c_void` by the `CVoid` language item. A diagnostic item lookup
misses it and can let the reach filter discard a destructor window (#2393).

Use rustc's `Ty::is_c_void` check on the pointee. The compiler identifies the
same type behind an alias. Matching a written name would miss aliases and
could include a user type with the same name.

The check uses the existing erased-pointer reach model (AD-1047). It does not
prove which value goes through a pointer.

`tests/test_collector_false_pass_rust_c_void.py` compiles and runs mutable,
const, and aliased `c_void` round trips through a C ABI function. Each run
invokes the destructor once. The compiler keeps the destructor window open,
as it does for the `*mut ()` control.

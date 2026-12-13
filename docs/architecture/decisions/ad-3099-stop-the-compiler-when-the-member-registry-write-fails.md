# AD-3099: Stop the compiler when the member registry write fails

The compiler driver writes a marker for each verified workspace member. A later
unit uses that marker to identify definitions from that member. A failed write
must stop the compiler before it writes a receipt. Cargo then cannot build a
dependent unit from the failed compilation.

Ignoring the error can classify a workspace definition as external. A diagnostic
without a failure is not sufficient. The driver uses the receipt writer's
existing I/O failure path.

The registry failure test forces a missing parent directory and checks the exit
and receipt directory. The warm and cold scan test checks a resolved workspace
dependency. This decision does not prove that every later validation detects
other missing or stale markers.

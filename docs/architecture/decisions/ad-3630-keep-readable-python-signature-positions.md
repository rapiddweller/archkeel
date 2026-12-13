# AD-3630 Keep readable Python signature positions

A default that the collector cannot render is different from an absent
default. Retrying the whole signature with a simpler text reader lost
other annotations and reported the unread default as known.

The Python reader writes each parameter and the return type once.
It sets default_known to false only for an unread default. A missing
default is known. An unread position still makes the signature incomplete
under AD-550. The model cannot use it to prove signature conformity.

The mixed signature test checks a raw format specifier, readable types,
defaults, the receiver and both variadic parameters in the same method.

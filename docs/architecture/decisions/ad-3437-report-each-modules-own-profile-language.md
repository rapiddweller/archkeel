# AD-3437: Report each module's own profile language

Topology reads a module's language from its model profile (AD-3432). A system's first
profile does not name every module's language. If profile evidence is missing, the frame
writes `null`; it does not guess. The frame schema now permits `null`, so strict older
consumers must accept the widened type. Studio already displays an unknown language.
An empty string would invent an undocumented wire value.

The mixed-profile scan test checks Python and TypeScript module rows. The report test
checks serialization of known and unknown languages.

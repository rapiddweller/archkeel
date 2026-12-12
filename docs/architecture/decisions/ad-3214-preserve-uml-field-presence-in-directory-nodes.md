# AD-3214: Preserve UML field presence in directory nodes

The directory node keeps typed field-presence data for the UML declaration.
It keeps presence for each entity, relationship, scope, signature and parameter.
The serializer reads the values from the existing typed UML model.
It uses the presence data only to select the fields to write.

An absent field and a field with `null` or an empty list remain distinct.
The serializer refuses a mismatch between values and presence data.
It does not retain a second copy of the UML values.
The existing UML parser remains the authority for validation.

The directory node tests check nested roundtrips and reject malformed UML.
This decision does not authorize or implement repository writes.

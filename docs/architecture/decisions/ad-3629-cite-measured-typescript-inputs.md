# AD-3629 Cite measured TypeScript inputs

AD-3420 requires each declaration to cite the source that the compiler read.
A second read for each field can cite different bytes. An empty excerpt
can also hide an invalid position.

Collect checks the provider digest and each available scan digest against
one read of each input. A citation requires both digests. Collect keeps
only the requested lines. If a check fails, it reports the cause in the
scan premise and publishes no provider symbols. Import coverage stays
unchanged.

An alias cites its export site. The original interface owns its fields.
The provider measures local declaration files because they can define
an alias target. It does not publish those files as modules.

The provider, admission and CLI tests cover a local declaration file,
both UTF-16 byte orders, changed bytes, missing lines and a re-export.

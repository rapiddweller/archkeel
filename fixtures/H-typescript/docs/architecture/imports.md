# Import-only dependency contract

The data adapter depends on the domain. The domain does not depend on data.

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
    data --> domain
```

| Case (one field changed in a valid tree) | Today's Core | Schema | Rust reader | Same | Reason |
|---|---|---|---|---|---|
| `id = 'eval'` | accepts | accepts | accepts | yes |  |
| `id = 'Eval'` | refuses | refuses | refuses | yes |  |
| `id = 'my dir'` | refuses | refuses | refuses | yes |  |
| `id = ''` | refuses | refuses | refuses | yes |  |
| `id = '-x'` | refuses | refuses | refuses | yes |  |
| `id = 'ev al'` | refuses | refuses | refuses | yes |  |
| `id = 'a_b-1'` | accepts | accepts | accepts | yes |  |
| `id = 'eval\n'` | refuses | refuses | refuses | yes |  |
| `id = 'é'` | refuses | refuses | refuses | yes |  |
| `responsibilities = []` | accepts | accepts | accepts | yes |  |
| `responsibilities = ['a']` | accepts | accepts | accepts | yes |  |
| `responsibilities = ['a', 'a']` | refuses | refuses | refuses | yes |  |
| `responsibilities = [' ']` | refuses | refuses | refuses | yes |  |
| `responsibilities = ['\x1c']` | refuses | refuses | refuses | yes |  |
| `responsibilities = ['']` | refuses | refuses | refuses | yes |  |
| `responsibilities = ['a b', ' a b']` | accepts | accepts | accepts | yes |  |
| `responsibilities = ['\ufeff']` | accepts | accepts | accepts | yes |  |
| `responsibilities = ['\x85']` | refuses | refuses | refuses | yes |  |
| `responsibilities = ['\xa0']` | refuses | refuses | refuses | yes |  |
| `responsibilities = ['\u3000']` | refuses | refuses | refuses | yes |  |
| `forbidden_responsibilities absent` | accepts | accepts | accepts | yes |  |
| `requires[0].through = ['a.b']` | accepts | accepts | accepts | yes |  |
| `requires[0].through = ['a.b', 'a.b']` | refuses | refuses | refuses | yes |  |
| `requires[0].through = ['']` | refuses | refuses | refuses | yes |  |
| `requires[0].through = [' ']` | refuses | refuses | refuses | yes |  |
| `requires[0].through = []` | accepts | accepts | accepts | yes |  |
| `requires[0].through = ['a']` | accepts | refuses | refuses | NO | today free text; the proposal needs interface.operation (SM3) |
| `requires[0].rationale = '  '` | refuses | refuses | refuses | yes |  |
| `requires[0].rationale = ''` | refuses | refuses | refuses | yes |  |
| `requires[0].through absent` | accepts | refuses | refuses | NO | today an absent `through` means every operation (flat: every port); the proposal refuses it: a provider that gains an operation must not widen a grant |
| `requires: two grants for one provider` | accepts | accepts | accepts | yes |  |
| `requires[0].component = ''` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['native']` | accepts | accepts | accepts | yes |  |
| `scan.roots = ['native/']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['a//b']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['./native']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['native/./x']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['my dir']` | accepts | accepts | accepts | yes |  |
| `scan.roots = ['café']` | accepts | accepts | accepts | yes |  |
| `scan.roots = ['.']` | accepts | accepts | accepts | yes |  |
| `scan.roots = ['..']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['a..b']` | accepts | accepts | accepts | yes |  |
| `scan.roots = ['/etc']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['a\\b']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['a:b']` | refuses | refuses | refuses | yes |  |
| `scan.roots = []` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['a', 'a']` | refuses | refuses | refuses | yes |  |
| `scan.roots = ['']` | refuses | refuses | refuses | yes |  |
| `scan.language = 'rust'` | accepts | accepts | accepts | yes |  |
| `scan.language = 'go'` | accepts | accepts | accepts | yes |  |
| `scan.language = ' '` | refuses | refuses | refuses | yes |  |
| `scan.language = ''` | refuses | refuses | refuses | yes |  |
| `scan.namespace = ''` | accepts | accepts | accepts | yes |  |
| `scan.namespace = ' '` | accepts | accepts | accepts | yes |  |
| `scan.namespace = 'x'` | accepts | accepts | accepts | yes |  |
| `scan.tsconfig = 'tsconfig.json'` | accepts | accepts | accepts | yes |  |
| `scan.tsconfig = '../x'` | refuses | refuses | refuses | yes |  |
| `scan.tsconfig = '.'` | refuses | refuses | refuses | yes |  |
| `rules[0].id = 'REQ'` | accepts | accepts | accepts | yes |  |
| `rules[0].id = 'REQ-COMPLETE'` | accepts | accepts | accepts | yes |  |
| `rules[0].id = 'req'` | accepts | accepts | accepts | yes |  |
| `rules[0].id = ''` | refuses | refuses | refuses | yes |  |
| `rules[0].id = ' '` | refuses | refuses | refuses | yes |  |
| `rules[0].rationale = ' '` | refuses | refuses | refuses | yes |  |
| `rules = []` | accepts | accepts | accepts | yes |  |
| `rules[0] with an unknown field` | refuses | refuses | refuses | yes |  |
| `rules[0] kind unused_public (needs source)` | refuses | refuses | refuses | yes |  |
| `rules[0] kind file_size without source` | refuses | refuses | refuses | yes |  |
| `rules[0] kind no_such_kind` | refuses | refuses | refuses | yes |  |
| `layer = 'evaluation'` | accepts | accepts | accepts | yes |  |
| `layer = ''` | refuses | refuses | refuses | yes |  |
| `layer = ' '` | refuses | refuses | refuses | yes |  |
| `decided_by = 'architect'` | accepts | accepts | accepts | yes |  |
| `decided_by = 'agent'` | accepts | accepts | accepts | yes |  |
| `decided_by = 'intern'` | refuses | refuses | refuses | yes |  |
| `decided_by = ''` | refuses | refuses | refuses | yes |  |
| `planned = ['a.b:C']` | accepts | refuses | refuses | NO | the `planned` list is replaced by `lifecycle: planned` on the declaration itself (one declaration, one state) |
| `planned = ['a.b']` | accepts | refuses | refuses | NO | the `planned` list is replaced by `lifecycle: planned` on the declaration itself (one declaration, one state) |
| `planned = ['a b']` | refuses | refuses | refuses | yes |  |
| `planned = ['a.b', 'a.b']` | refuses | refuses | refuses | yes |  |
| `planned = []` | accepts | refuses | refuses | NO | the `planned` list is replaced by `lifecycle: planned` on the declaration itself (one declaration, one state) |
| `requires[0].decided_by = 'intern'` | refuses | refuses | refuses | yes |  |
| `rules[0] file_size max_lines = 'x' (typed)` | refuses | refuses | refuses | yes |  |
| `rules[0] file_size max_lines = 0 (typed)` | refuses | refuses | refuses | yes |  |
| `rules[0] without provenance` | refuses | refuses | refuses | yes |  |
| `rules[0] provenance = []` | refuses | refuses | refuses | yes |  |
| `rules[0] decided_by absent` | refuses | refuses | refuses | yes |  |
| `declarations = {premises: []}` | accepts | accepts | accepts | yes |  |
| `declarations = {premises: 'x'}` | refuses | refuses | refuses | yes |  |
| `declarations with an unknown key` | refuses | refuses | refuses | yes |  |
| `declarations = null` | accepts | refuses | refuses | NO | today reads null as absent (presence tracking); the proposal: leave the key out |
| `rules = null` | refuses | refuses | refuses | yes |  |
| `layer = null` | accepts | refuses | refuses | NO | today reads null as absent (presence tracking); the proposal: leave the key out |
| `unknown key `zz` in a node` | refuses | refuses | refuses | yes |  |
| ``rules` in a child` | refuses | refuses | refuses | yes |  |
| ``scan` in a child` | accepts | refuses | refuses | NO | today accepts `scan` in a child (battery S18); the proposal: root only |
| `marker archkeel-contract-6 vs 5` | True (marker 5) / False (marker 6) | accepts | accepts | – | marker bump (breaking) |

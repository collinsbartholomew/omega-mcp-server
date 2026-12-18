# junie — vendored evidence excerpts

Junie is two products: the account-gated IDE plugin / Air / web / mobile surfaces, and the
**Junie CLI**, whose launcher/installer is open source at `JetBrains/junie`. That repository
is the citation of record for the installer rows (it is public and pinned — see the
interpretation note in `rust/docs/software/junie/`; it is not vendored here). What this
directory holds is the other half: the **Junie documentation pages** the 2026-12-14 audit
read live from `junie.jetbrains.com/docs`. The original snapshot (`~/research/junie.git` is
gone from that disk; the docs pages were fetched live). The pages were re-fetched on
2026-12-17 and vendored as text extracts with their sha256.

| | |
|---|---|
| Upstream (docs) | junie.jetbrains.com/docs/ (JetBrains Help for Junie) |
| Upstream (installer) | github.com/JetBrains/junie @ `cf897aed0b3d376e6905851a3cdefe4e6106eda6` (public; not vendored — anyone can browse it at the pinned commit) |
| License | © JetBrains s.r.o. — proprietary help pages; quoted here as evidence for the corpus's own verification rows |
| Source on this disk | *(none — the original `~/research/junie.git` clone is not on this machine)* |
| Reference | live pages as fetched 2026-12-17 |
| Vendored on | 2026-12-17 |

## Provenance of each excerpt

| fixture | upstream page | page revision (footer) | sha256 of raw HTML |
|---|---|---|---|
| `parameters.txt` | /docs/parameters.html | 15 December 2026 | `92b7e19def9bbdbfbf060d09c3d88818a906c76f9d999305739041d74f9ddd5e` |
| `environment-variables.txt` | /docs/environment-variables.html | 15 December 2026 | `c56bece64be5e1528c71396982a24cc9222d7daca289a84b4bf60640d896c96a` |
| `byok.txt` | /docs/byok.html | 15 December 2026 | `ea2b612bd8bfa738ffb607f775ecc926574379a6aa01dd822d7756692bc8c66f` |
| `custom-llm-models.txt` | /docs/custom-llm-models.html | 15 December 2026 | `03c48685c3bec603ba53c01ff673aa508167708a6dafb13a67c1cf0a4b866629` |
| `junie-cli-configuration.txt` | /docs/junie-cli-configuration.html | 15 December 2026 | `60b4da30c7c0ba8dea8cd0fe58e2f46b636de40556bf90700753a5a5d0e0de92` |
| `junie-cli-mcp-configuration.txt` | /docs/junie-cli-mcp-configuration.html | 15 December 2026 | `0dbbb6d6ca14dd10b0833d17aba56d27e70a841684460b1363c3137ab0392f00` |
| `junie-cli.txt` | /docs/junie-cli.html | 15 December 2026 | `30dd36b7dc2f64dd12e7814bfb1c65e1975dbcd24b60ecf26c7e02f7cc1d038c` |
| `junie-cli-worktrees.txt` | /docs/junie-cli-worktrees.html | 15 December 2026 | `47c0e60e43f3ef830055077dd3eff15e31772972d1f015f94ec9382f305e6865` |
| `junie-headless.txt` | /docs/junie-headless.html | 15 December 2026 | `5132e6c6ccb3ebc0b40d39a5cd4feb56a7a41a4dfa34dbb84114a61354733c60` |

Each extract is the complete text of the page's main content region; site navigation, scripts
and styles were dropped and headings were preserved. `junie-cli-worktrees` was not on the
2026-12-14 page list — the "Start another session" section links to it, and the corpus's
worktrees row rests on it, so it is vendored with the set.

## Page drift seen while vendoring

- Every page's footer date moved from "09 December 2026" (the 2026-12-14 fetch) to
  "15 December 2026" — the pages were revised in between; the corpus's claims were
  re-verified against the current text.
- **Cross-client contamination removed:** the custom-models row's "TTL order:
  `FACTORY_API_KEY_HELPER_TTL_MS` env → per-model `apiKeyHelperTtlMs` → 5-minute default"
  is **Droid's** `apiKeyHelper` vocabulary — no junie.jetbrains.com page mentions
  `apiKeyHelper`, `apiKeyHelperTtlMs` or that variable. Junie's documented command-auth
  fields are `command`, `args`, `header`, `scheme`, `timeoutMs` (5000) and
  `refreshIntervalMs` (300000, `0` = refresh only after 401/403), which the vendored
  `custom-llm-models.txt` carries. The row now states Junie's own fields.
- The "parallel sessions use worktrees" row cited `junie-cli.html#start-another-session`,
  which only links onward; the claim itself lives on `junie-cli-worktrees.html`
  ("Parallel sessions share the file system of the project or worktree they are running
  in… use Git worktrees so each task works in its own checkout"), now vendored and cited.

## Where the port stands

Junie has provider config files the port writes (`~/.junie/config.json`, custom model
profiles, `mcp.json`), but these fixtures are the *documentation* evidence behind the rows:
JetBrains publishes no JSON Schema for them, so there is nothing schema-shaped to vendor and
nothing for a config test to parse. The installer rows are cited against the pinned public
repository instead.
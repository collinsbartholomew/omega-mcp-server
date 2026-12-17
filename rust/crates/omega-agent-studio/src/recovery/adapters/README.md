# One file per client, and why

Every agent in this directory owns **exactly one** file: `adapters/<slug>.rs`
for the client named in `ADAPTER-BUILD-TRACKER.md`.

The reason is mechanical. `../adapters.rs` is a single 1,739-line file holding
one `pub fn <slug>(home: &str) -> Adapter` per client, and fifteen agents
appending sixty lines each to one shared file is how work gets orphaned. AGENTS.md
rule 31 exists because concurrent writes did clobber each other before it was
written down. A per-client file removes the contention instead of managing it.

## Ownership

| You own | You never touch |
| --- | --- |
| `adapters/<your-slug>.rs` | any other agent's `<slug>.rs` |
| your client's tests | `adapters.rs` (the existing 22 adapters) |
| your tracker row | `mod.rs` registration lines that are not yours |

If your client needs a change to shared code — a new `Shape` variant, a field
on `Artifact`, a helper in `adapters.rs` — **do not make it.** Report it in your
final message with the exact signature you need, and the coordinator applies it
once for everyone. Fifteen agents each inventing their own field on `Artifact`
is how the struct grew 17 fields in a day and broke every initializer.

## What a file contains

The module for one client: its `Adapter`, built the way the existing adapters in
`../adapters.rs` are built, with

- the client's `slug`, exactly as it appears in `rust/docs/software/<slug>/`
- its declared `Shape`, which decides the verb ceiling (design section 2)
- its artifact roots and credential keys, resolved per platform — never an
  absolute path from any one machine (rule 54)
- every failure class the client documents, each either covered or named
- the hard blocks named explicitly, each with the operator's exact action and
  destination

Rule 33 binds this: no stub, no `todo!()`, no function that returns a placeholder
and is described as finished. A client the tool cannot write reports a status;
that is a real behaviour and a complete one. A function that exists to be filled
in later is not.

## Registration is not yours

A file in this directory that no `mod` declaration names is simply not compiled —
it causes no error and breaks nothing. That is deliberate: it lets fifteen agents
write in parallel without putting the crate in a red state for someone else who
is mid-fix.

The coordinator registers each module as it lands and verifies it on the build
box, then sends the owning agent back any failure. **Write your file as though it
will be compiled the moment you finish, because it will be.** Read
`../adapters.rs` first and match its conventions exactly; the registration step
is where a file that drifted from them gets caught.
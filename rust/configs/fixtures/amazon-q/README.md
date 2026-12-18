# amazon-q — vendored evidence

The Amazon Q Developer CLI is open source, so the repository is the citation of record for
every code row — but the repository is not vendored here (it is public and pinned; see the
interpretation note in `rust/docs/software/amazon-q/`). What this directory holds is the
other half of that client's evidence: the **AWS documentation pages** the 2026-12-14 audit
read live from its host (`docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/*`). Those pages
are public and were reachable again on 2026-12-17, so they are vendored as text extracts
with their sha256, and the doc rows cite them here.

| | |
|---|---|
| Upstream | docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/ (Amazon Q Developer user guide) |
| Repository citation of record | `aws/amazon-q-developer-cli` @ `15cc8f3cd18c4272925ce1c7053268eedff1ea0a` (public; not vendored — anyone can browse it at the pinned commit) |
| License | © Amazon Web Services — documentation vendored as the evidence for the corpus's own verification rows |
| Source on this disk | *(none — the original `~/research/amazonq-cli.git` clone is not on this machine)* |
| Reference | live pages as fetched 2026-12-17 (sha256 per file) |
| Vendored on | 2026-12-17 |

## Provenance of each fixture

| fixture | upstream page | sha256 of raw HTML |
|---|---|---|
| `aws-docs-qdev-mcp.txt` | /amazonq/latest/qdeveloper-ug/qdev-mcp.html | recorded in the file header |
| `aws-docs-what-is.txt` | /amazonq/latest/qdeveloper-ug/what-is.html | recorded in the file header |
| `aws-docs-q-in-IDE-setup.txt` | /amazonq/latest/qdeveloper-ug/q-in-IDE-setup.html | recorded in the file header |
| `aws-docs-q-developer-ide-end-of-support.txt` | /amazonq/latest/qdeveloper-ug/q-developer-ide-end-of-support.html | `f6da1bbbac6f1f5560c2e071ed71328d00d5335599ec037d0d88db9c6e6d9fe2` |

Each extract is the complete text of the page's main content region; site navigation,
"Document Conventions" link lists, scripts and styles were dropped and headings were
preserved. (AWS also publishes a Markdown version of every page — the pages carry a "View a
markdown version of this page" link — so an auditor can rebuild the extract from either
form.)

## Where the port stands

The port writes Amazon Q's agent-config and MCP files (`crates/chat-cli`'s own formats), so
the *code* evidence lives in the public repository cited from the docs, not here. These
extracts back the rows whose evidence is the AWS guide rather than the source — chiefly the
MCP loading-priority statement and the IDE-plugin end-of-support date.
# Omega documentation

Start here. Three reading tracks:

| If you want to... | Read |
|---|---|
| Understand the whole system | [user/01-overview.md](user/01-overview.md) |
| Get running in five minutes | [user/02-quickstart.md](user/02-quickstart.md) |
| Know what each provider supports | [user/03-providers.md](user/03-providers.md) |
| Connect an editor/agent | [user/04-clients.md](user/04-clients.md) |
| Use the bridge / MCP server | [user/05-bridge.md](user/05-bridge.md) |
| Cut token cost with PROGRESS.md | [user/06-memory.md](user/06-memory.md) |
| Tune every setting | [user/07-configuration.md](user/07-configuration.md) |
| Install as a service / self-update | [user/08-install-update.md](user/08-install-update.md) |
| Fix a problem | [user/09-troubleshooting.md](user/09-troubleshooting.md) |
| Audit what was built vs. asked | [TRACEABILITY.md](TRACEABILITY.md) and [IMPLEMENTATION-LOG.md](IMPLEMENTATION-LOG.md) |

Design records (for maintainers): [EXPANDED-CONTEXT.md](EXPANDED-CONTEXT.md),
[CLIENT-SUPPORT-RESEARCH.md](CLIENT-SUPPORT-RESEARCH.md),
[CONTEXT-MANAGEMENT.md](CONTEXT-MANAGEMENT.md).

Release and audit records: [RELEASE-PLAYBOOK.md](RELEASE-PLAYBOOK.md) (cut, sign,
publish and verify a release), [PARITY-AUDIT.md](PARITY-AUDIT.md) (what each
desktop platform carries), [PROMPT-COVERAGE-1.md](PROMPT-COVERAGE-1.md) …
`3.md` (every recovered prompt against the code), [AUDIT-REPORTS.md](AUDIT-REPORTS.md).
The behavioural rules the project runs on are in [AGENTS.md](../../AGENTS.md), and
the Rust port's plan is [RUST-PORT-PLAN.md](../../RUST-PORT-PLAN.md).

```mermaid
flowchart LR
  subgraph Credentials
    Z[~/.zshrc<br/>NVIDIA_AGENT_N<br/>TOKENHARBOR_AGENT_N]
  end
  Z --> D[omega-auto-services]
  D -->|probe + tier + limits| P[(Provider APIs)]
  D -->|allowlists + metadata| R[Crush rc files]
  R --> W1[crushrc providers]
  R --> W2[Zed]
  R --> W3[Codex config.toml]
  R --> W4[Hermes config.yaml + .env]
  R --> W5[Antigravity mcp_config.json]
  D --> B[Bridge :8091]
  B -->|OpenAI shape| C1[OpenAI-compatible clients]
  B -->|Gemini shape| C2[Antigravity CLI]
  B -->|MCP tools| C3[MCP clients]
  D --> M[(PROGRESS.md ledger)]
  B --> M
```
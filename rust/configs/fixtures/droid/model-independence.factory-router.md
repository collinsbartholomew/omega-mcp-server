<!-- Vendored 2026-12-17 from https://docs.factory.ai/docs/model-independence/factory-router (308 -> https://docs.factory.com/model-independence/factory-router) as the page's published raw Markdown, model-independence/factory-router.md. sha256 of that Markdown: cba353058854aee5549107ffdb1d49e816772669535592c80e40a7be0ee27cce -->

# Factory Router

Automatically select the best model for each task.

Factory Router automatically chooses the best model for each Droid task. Instead of locking a session to one model, it evaluates the work in front of it and routes each task to the model with the best balance of quality, latency, and cost. It runs in the Droid CLI and Factory App, under the same Enterprise Controls as every other model.

## Why use Factory Router?

Use it when you want strong results without hand-picking a model for every workflow.

| Benefit | What Factory Router does |
| :------ | :----------------------------------------------- |
| **Best performance at lower cost** | In production, it delivers **63%** aggregate cost savings versus pricing the same workload at frontier-model rates, while holding frontier-level performance in Factory evaluations. |
| **Improved model selection** | Droid sends routine steps to faster, lower-cost models and reserves stronger models for work that needs deeper reasoning. |
| **Enterprise-ready controls** | The same org, project, and user-level model controls used across the Factory platform apply without change. |

## Availability

Factory Router is generally available in the Droid CLI and Factory App model selector, with no setup required. In some product surfaces, the same router appears as **Auto Model**; the canonical product and docs name is **Factory Router**.

## Reliability

Factory Router routes across multiple models, providers, and capacity sources, so sessions keep running when a provider degrades, hits rate limits, or constrains capacity. Factory evaluations put request reliability at 99.9%+, more than any single-provider path.

{/* sweep-allow: term-bullets */}

- **Provider failover.** If one provider path is unavailable, sessions continue through another healthy path.
- **Dedicated throughput.** Enterprise customers get reserved TPM for critical work instead of relying only on shared public capacity.
- **US-hosted open-source models.** Eligible work can route to US-hosted open-source models for cost-efficient or controlled options.

## Enterprise Controls

Admins manage Factory Router through the same governance system used for every other Factory-supported model, allowing or restricting it at the organization level like any other option.

Enterprise organizations also get pick visibility, router analytics, and candidate controls. Pick visibility stays off by default and routing uses Factory's default pool until an admin changes it, so existing sessions do not change on their own.

### Pick visibility

Admins decide whether session model labels across the Droid CLI, web app, and desktop app show which model Factory Router picked. Choose **Off for everyone** (the default), **Users choose**, or **On for everyone** in [Enterprise Controls](/enterprise/hierarchical-settings-and-org-control#pick-visibility), or override the organization setting for specific identity provider groups in [User Groups](/enterprise/user-groups#how-group-pick-visibility-resolves).

### Router analytics

Enterprise **Managers** and **Owners** can open **Analytics** → **Consumption** → **Model Router** to inspect **Router Usage Mix** and **Routing Reasons**, showing which models Factory Router served and why. Enterprise organizations also receive the `droid.router.reason` metric in [exported telemetry](/enterprise/telemetry/data-reference#exported-metrics). See [Track router usage](/agent-effectiveness/cost-and-productivity#track-router-usage).

### Candidate controls

For organizations with specific model or bring-your-own-key requirements, Enterprise admins can turn models in Factory's default pool on or off, add other models (including custom models) with guidelines, and choose where each candidate runs. Guidelines add to Factory's default model descriptions and steer routing rather than acting as hard rules. See [Router candidates](/enterprise/hierarchical-settings-and-org-control#router-candidates).

## FAQ

<FAQ>
  <FAQItem title="How does model routing work?">
    It routes per task, combining session-level and per-request decisions, and weighs prompt cache maintenance and the resulting savings heavily in its optimization. If the selected model struggles with a task or a provider degrades, it moves the session to a more capable model or another healthy provider path.
  </FAQItem>

  <FAQItem title="Can Factory Router be configured?">
    You can enable or disable it like any other model, and admins can use [Enterprise Controls](/enterprise/hierarchical-settings-and-org-control#router-candidates-and-visibility) to give it routing rules and guidance, choose which models it picks between, and decide whether members see its picks. Admins can also let it use, or require it to use, your bring-your-own-key models.
  </FAQItem>

  <FAQItem title="Are there benchmarks on its performance?">
    Yes. On Factory's enterprise engineering benchmarks it reaches 99% of Claude Opus 4.7's pass rate at 20% lower cost per session on Terminal-Bench 2, and 96% of its pass rate at 25% lower cost on [Legacy-Bench](/benchmarks/legacy-bench).
  </FAQItem>

  <FAQItem title="What are the cost benefits?">
    In production, measured as billed usage versus the same workload priced at frontier-model rates, aggregate cost is **63%** lower. The median session saves 72.5%, 84% of routed sessions save at least half, and roughly one-third save at least 80%. On benchmarks, routed runs reach 99% of Claude Opus 4.7's pass rate on Terminal-Bench 2 and 96% on [Legacy-Bench](/benchmarks/legacy-bench).
  </FAQItem>
</FAQ>

<RelatedLinks>
  <RelatedLink href='/model-independence/byok' title='Custom Models (BYOK)'>
    Connect your own API keys, open source providers, or local models.
  </RelatedLink>
  <RelatedLink href='/enterprise/hierarchical-settings-and-org-control' title='Enterprise Controls & Managed Settings'>
    Govern which models are available to your organization.
  </RelatedLink>
</RelatedLinks>

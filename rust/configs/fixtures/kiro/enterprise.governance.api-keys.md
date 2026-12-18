<!-- Vendored 2026-12-17 from https://kiro.dev/docs/enterprise/governance/api-keys as the page's published Markdown twin (.md). sha256 of that Markdown: 53c78bb58c103e3af1ae132ac3cfc4bbb31bcd4881e2aa1319e02a7f6af4fc0e -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# API keys

> Enterprise governance of API keys for Kiro

Developers can use API keys for executing automation scripts with Kiro CLI in their local machine or remote environment like CI/CD pipelines.

By default, the ability to generate API keys is turned off.

You control these restrictions through the Kiro console under **Settings** > **Kiro settings**.

**ℹ️ Info:** On a Kiro profile with Enterprise Management (new profiles in US East (N. Virginia) and Europe (Frankfurt), and existing profiles that migrated), this setting is managed by the policy and is not shown here; API key generation becomes an `apikey_create` rule in the policy. The controls Kiro creates for a new profile have no `apikey_create` rule, so API key generation stays off until a rule allows it. See [Get started with Enterprise Management](https://kiro.dev/docs/enterprise/enterprise-management/getting-started.md#step-2-review-the-default-controls-and-publish-your-first-change).

## Enabling user-provided API keys

To enable users to configure their own API keys:
1. Open the Kiro console.
1. Choose **Settings**.
1. Under **Kiro settings**, toggle **Enable users to generate API keys** to **On**.

When enabled, users can login to Kiro portal and generate API keys.

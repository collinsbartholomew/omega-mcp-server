<!-- Vendored 2026-12-17 from https://kiro.dev/docs/enterprise/governance as the page's published Markdown twin (.md). sha256 of that Markdown: c0e844b8033884d0f93fa2053c50b8912ff0ba138532b4394cae8b0b32db1e2e -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Governance

> Administrators can manage how developers using Kiro can access models and MCP tools.

As an administrator, you can control which models and MCP servers are available to your users. These governance controls are managed through the Kiro console under **Settings** > **Shared settings**.

**ℹ️ Info:** On a Kiro profile that uses [Enterprise Management](https://kiro.dev/docs/enterprise/enterprise-management.md), the console controls on this page are rules and settings in **Controls** instead. New profiles in US East (N. Virginia) and Europe (Frankfurt) start in Controls, and existing profiles there move to Controls when they [migrate](https://kiro.dev/docs/enterprise/enterprise-management/getting-started.md#migrate-an-existing-profile). The move is one-way: a migrated profile cannot return to the Settings page. See [What changes from the console settings](https://kiro.dev/docs/enterprise/enterprise-management.md#what-changes-from-the-console-settings) and the [Enterprise Management FAQ](https://kiro.dev/docs/enterprise/enterprise-management/faq.md).

## Model governance

By default, model access management is off: Claude Fable 5.2, Claude Fable 5.1, and Kimi K3 are not available, and users can access every other model supported by Kiro, including new models as Kiro adds them. On an EU profile, which is a Kiro profile in Europe (Frankfurt), Amazon Ergo, Grok 4.7, GPT 6 Luna, and GPT 6.2 Astra are also not available while model access management is off. You can restrict access by toggling on model access management and selecting an approved list of models; while it is on, new models stay unavailable until you add them to the list. You can also set a default model that is automatically applied to all clients.

For details, see [Models](model).

## MCP governance

By default, users can use any MCP server in their Kiro client. You can either disable MCP entirely or specify an allow-list of vetted MCP servers through an MCP registry. These policies can be set at the organization level or overridden per account.

For details, see [MCP tools](mcp).

## API key governance

By default, users cannot generate API keys to use with Kiro CLI. You can enable users to generate API keys.

For details, see [API keys](api-keys).

## Web tools governance

By default, users can use the `web_search` and `web_fetch` tools to search the web and fetch content from URLs. You can disable web tools for all users in your account or organization.

For details, see [Web tools](web-tools).

## Sign-in controls

By default, users can sign in with any method Kiro supports. On managed devices, you can restrict the sign-in screen to the methods your organization uses, prefill your IAM Identity Center start URL and Region, and add a link to your own help page. These controls are deployed in the `managed-settings.json` file rather than the console, and they apply to Kiro IDE 1.2 and later and Kiro CLI 2.25.0 and later.

For details, see [Sign-in controls](https://kiro.dev/docs/enterprise/governance/sign-in.md).

## Cloud sessions governance

For organizations using IAM Identity Center, Cloud Sessions are off by default. Administrators enable them from **Settings > Kiro Settings** by toggling on **Cloud Sessions** in the AWS account where the Kiro profile is configured.

This setting was previously labeled **Kiro Web (Preview)**. Organizations that already enabled it stay enabled, so they do not need to take action. For organizations setting up Kiro for the first time, Cloud Sessions stay disabled until an administrator opts in.

Every Kiro Web session now runs as a cloud session. Until Cloud Sessions are enabled, users cannot start sessions in Kiro Web. The same toggle also controls cloud sessions in [Agent Focus Mode](https://kiro.dev/docs/ide/experimental/focus-mode.md) and the Kiro CLI with `kiro-cli --cloud`.

Cloud Sessions and API-key generation are independent controls. Enabling one does not enable the other. To control API-key generation, use the separate toggle described in [API keys](https://kiro.dev/docs/enterprise/governance/api-keys.md).

Some shared administrator settings, including MCP configuration and Customer Managed Keys, do not apply to Kiro Web sessions. See [Kiro Web with AWS Identity Center](https://kiro.dev/docs/web/identity-center.md) for the enablement steps, requirements, and the full list of settings that don't carry over.

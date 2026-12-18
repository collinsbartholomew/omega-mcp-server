<!-- Vendored 2026-12-17 from https://docs.tabnine.com/main/getting-started/tabnine-cli as the page's published Markdown twin (.md). sha256 of that Markdown: 83ced1a3029a2bc9d26803c49da50f105f36b9920b9752f7bf6c952b9b338a79 -->

> For the complete documentation index, see [llms.txt](https://docs.tabnine.com/main/llms.txt). Markdown versions of documentation pages are available by appending `.md` to page URLs; this page is available as [Markdown](https://docs.tabnine.com/main/getting-started/tabnine-cli.md). Agents can also search and read this documentation through its [MCP server](https://docs.tabnine.com/main/~gitbook/mcp).

# Tabnine CLI

{% hint style="warning" %}
**Tabnine CLI is in maintenance mode.** As of 6.6, we have stopped active development. It will receive only critical updates through December 31, 2026. After that, we will fully deprecate it. We are transitioning CLI users to [Tabnine Plugin for OpenCode](https://docs.tabnine.com/main/getting-started/tabnine-plugin-for-opencode.md).
{% endhint %}

Tabnine CLI is your AI-powered coding assistant in the terminal.

{% hint style="warning" %}
**Prerequisite:** Tabnine CLI requires **Tabnine Agents** to be enabled for your team. Ask your admin to enable Agents in the Admin Console.
{% endhint %}

{% hint style="info" %}
Installed the Tabnine plugin for OpenCode? That installer reassigns the `tabnine` command to the newer, opencode-based CLI and renames this one to `tabnine-legacy`. Every command on this page then applies unchanged under `tabnine-legacy`. See [Install](https://docs.tabnine.com/main/getting-started/tabnine-plugin-for-opencode/install.md).
{% endhint %}

### 🚀 Quick Start

**New to Tabnine CLI?** Start here:

{% stepper %}
{% step %}
[Installation](https://docs.tabnine.com/main/getting-started/tabnine-cli/getting-started/installation.md) - Install Tabnine CLI
{% endstep %}

{% step %}
[Quick Start Guide](https://docs.tabnine.com/main/getting-started/tabnine-cli/getting-started/quickstart.md) - Get started in 5 minutes
{% endstep %}

{% step %}
[Overview](https://docs.tabnine.com/main/getting-started/tabnine-cli/getting-started.md#what-is-tabnine-cli) - What is Tabnine CLI?
{% endstep %}
{% endstepper %}

### Common Tasks

I want to...

* **Get started quickly** → [Quick Start Guide](https://docs.tabnine.com/main/getting-started/tabnine-cli/getting-started/quickstart.md)
* **Search large codebases** → [Remote Code Search](https://docs.tabnine.com/main/getting-started/tabnine-cli/examples/code-review#using-remote-code-search)
* **Get coding best practices** → [Coaching Guidelines](https://docs.tabnine.com/main/administering-tabnine/managing-your-team/context-engine/coaching-guidelines-v.md)
* **Review my code** → [Code Review Example](https://docs.tabnine.com/main/getting-started/tabnine-cli/examples/code-review.md)
* **Troubleshoot issues** → [FAQ](https://docs.tabnine.com/main/getting-started/tabnine-cli/troubleshooting/faq.md)

### Getting Help

{% hint style="info" %}

* In Tabnine CLI: Type `/help` for commands and keyboard shortcuts
* Common Questions: Check the [FAQ](https://docs.tabnine.com/main/getting-started/tabnine-cli/troubleshooting/faq.md)
* Having Issues: See [Common Issues](https://docs.tabnine.com/main/getting-started/tabnine-cli/troubleshooting/common-issues.md)
* Report Problems: Use the `/bug` command in Tabnine CLI
  {% endhint %}


---

# Agent Instructions
This documentation is published with GitBook. GitBook is the documentation platform designed so that both humans and AI agents can read, navigate, and reason over technical content effectively. Learn more at gitbook.com.

## Querying This Documentation
If you need additional information that is not directly available in this page, you can query the documentation by asking a question.

Perform an HTTP GET request on the following URL with the `ask` and `goal` query parameters:

```
GET https://docs.tabnine.com/main/getting-started/tabnine-cli.md?ask=<question>&goal=<user_goal>
```

`ask` is the immediate question: it should be specific, self-contained, and written in natural language.
`goal` is what the user is ultimately trying to achieve, the reason they need the answer. Sharing it helps GitBook give you a better, more relevant answer. A goal is most helpful when it describes the outcome the user wants rather than restating the question. For example, with `ask=how do I create an API token`, a goal like `automate deployments from our CI pipeline` lets GitBook tailor the answer to that use case.

The response will contain a direct answer to the question and relevant excerpts and sources from the documentation.

Use this mechanism when the answer is not explicitly present in the current page, you need clarification or additional context, or you want to retrieve related documentation sections.

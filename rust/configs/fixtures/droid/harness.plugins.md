<!-- Vendored 2026-12-17 from https://docs.factory.ai/docs/harness/plugins (308 -> https://docs.factory.com/harness/plugins) as the page's published raw Markdown, harness/plugins.md. sha256 of that Markdown: 3cd19cc009a5821a1bd2b44d8f6ccefdc1a5aa8d995d370c53b1a4d64be6c6c0 -->

# Plugins

Use and build shareable Droid packages for skills, commands, droids, output styles, hooks, and MCP servers.

Plugins package reusable Droid extensions so a team can
install the same skills, commands, droids, output styles, hooks, and MCP servers across projects. Use
standalone `.factory/` configuration for personal or project-local experiments, then
turn the pieces into a plugin when they should be shared, versioned, or governed.

For org-approved catalogs and managed marketplace sources, see [Internal Plugin Marketplaces](/enterprise/internal-plugin-marketplaces). When a plugin or marketplace won't install or load, see [Troubleshoot plugins](/harness/plugin-troubleshooting).

## What plugins contain

| Component | Location in a plugin | Loaded as | Use for |
| :-------- | :------------------- | :-------- | :------ |
| Skills | `skills/<name>/SKILL.md` | Model-invoked skill | Reusable procedures and domain knowledge. |
| Slash commands | `commands/<name>.md` or executable command files | `/name` command | User-invoked workflows. |
| Droids | `droids/<name>.md` | Task-callable subagent | Specialized agents with scoped prompts, tools, and models. |
| Output styles | `output-styles/<name>.md` | Settings picker option | Shared instructions for structuring responses. |
| Hooks | `hooks/hooks.json` or the `hooks` field of `plugin.json`, plus scripts | Lifecycle hooks | Validation, policy, formatting, logging, and context injection. |
| MCP servers | `mcp.json` | MCP tool configuration | External tools and data sources made available when the plugin is active. |

Native Droid plugin layouts use a `.factory-plugin/` directory, and Droid copies them into its cache unchanged. Claude Code plugin layouts are also supported. For a plugin without `.factory-plugin/`, Droid renames Claude Code paths at the plugin root as it copies the plugin into its cache:

| Claude Code path | Cached as | When the plugin also authors the Droid path |
| :--------------- | :-------- | :------------------------------------------ |
| `.claude-plugin/` | `.factory-plugin/` | Not applicable. A plugin with `.factory-plugin/` is never renamed. |
| `.mcp.json` | `mcp.json` | The plugin's own `mcp.json` wins, and `.mcp.json` keeps its name. |
| `agents/` | Files merge into `droids/` | On a name clash the `droids/` file wins. The `agents/` file stays under `agents/`, where Droid does not load it. |

Name clashes follow the filesystem, so `Reviewer.md` and `reviewer.md` clash only on a case-insensitive volume. Nested folders and files keep their names. If `mcp.json` declares an [Agent Plugins](https://agent-plugins.org) `$schema` and the plugin also ships `.mcp.json`, Droid loads the plugin's MCP servers from `.mcp.json`.

## Manage plugins

Use the interactive UI for browsing and one-off work:

```text
/plugins
```

| Tab | Purpose |
| :-- | :------ |
| Available | Install plugins from registered marketplaces. Plugin IDs installed in any scope do not appear here. |
| Installed | Enable or disable a plugin with Space where policy allows, and open its details or available actions. Org-scoped installs expose only their details. |
| Marketplaces | Add or update a marketplace, and toggle its auto-update. Only user-added marketplaces can be deleted here. Remove org or project entries from the settings that declare them. |

Use CLI commands for scripts and onboarding:

```bash
# Marketplace management
droid plugin marketplace add <source>
droid plugin marketplace list
droid plugin marketplace update [name]
droid plugin marketplace remove <name>

# Plugin management
droid plugin install <plugin@marketplace> --scope user
droid plugin install <plugin@marketplace> --scope project
droid plugin list --scope user
droid plugin update [plugin@marketplace] --scope project
droid plugin uninstall <plugin@marketplace> --scope project
```

There is no `droid plugin enable` or `disable` command. Enablement is stored in the `enabledPlugins` setting, and organization-managed activation cannot be changed locally. To turn a plugin off without uninstalling it, press Space on it in the **Installed** tab or set its `enabledPlugins` entry to `false`.

Plugin IDs use `pluginName@marketplaceName`. Scoped npm package names are supported because Droid splits on the first `@` after the first character, so `@scope/plugin@marketplace` is valid.

When Droid derives a marketplace name from a pinned source, it appends the pin to that name. `your-org/plugins#v1.2.0` registers as `plugins@v1.2.0`, and a plugin in it installs as `code-standards@plugins@v1.2.0`. A SHA pin uses the first 8 characters. Marketplaces declared in settings keep their `extraKnownMarketplaces` key instead. Run `droid plugin marketplace list` to read the registered name back.

## Build a plugin

A minimal native plugin looks like this:

```text
my-plugin/
├── .factory-plugin/
│   └── plugin.json
├── commands/
│   └── hello.md
├── skills/
│   └── code-review/
│       └── SKILL.md
├── droids/
│   └── reviewer.md
├── output-styles/
│   └── review-notes.md
├── hooks/
│   ├── hooks.json
│   └── check.sh
├── mcp.json
└── README.md
```

<Warning>
  Keep `commands/`, `skills/`, `droids/`, `output-styles/`, `hooks/`, and `mcp.json` at
  the plugin root. Do not put them inside `.factory-plugin/`; that directory is for plugin
  metadata.
</Warning>

### Plugin manifest

Create `.factory-plugin/plugin.json`:

```json
{
  "name": "my-plugin",
  "description": "A helpful plugin description",
  "version": "1.0.0",
  "author": {
    "name": "Your Team"
  },
  "homepage": "https://github.com/your-org/my-plugin",
  "repository": "https://github.com/your-org/my-plugin",
  "license": "MIT",
  "keywords": ["review", "security"]
}
```

| Field | Purpose |
| :---- | :------ |
| `name` | Source metadata for ecosystem compatibility. Installed identity comes from the marketplace entry. |
| `description` | Source-level summary for anyone reading the plugin. |
| `version` | Release metadata. Git-based installation still tracks the installed commit hash. |
| `author`, `homepage`, `repository`, `license`, `keywords` | Optional source metadata for attribution and compatibility. |

The only `plugin.json` field Droid reads is `hooks`, which can declare [plugin hooks](/harness/hooks#plugin-hooks). The rest is metadata. Droid identifies an installed plugin from its marketplace entry name and registered marketplace name. A `.factory-plugin/` directory identifies the native layout; `.claude-plugin/`, `agents/`, or `.mcp.json` identifies a Claude Code layout for translation. The description and category shown while browsing come from the marketplace entry.

### Commands

A Markdown command at `commands/review-pr.md` becomes `/review-pr`:

```markdown
---
description: Review the current PR for issues
---

Review the current pull request. Focus on: $ARGUMENTS
```

### Skills

A skill lives at `skills/<name>/SKILL.md`:

```markdown
---
name: code-review
description: Reviews code for correctness, safety, and maintainability. Use when reviewing code, checking PRs, or analyzing code quality.
---

Check for logic errors, security issues, missing tests, and unclear ownership. Return specific, actionable findings.
```

### Droids

A droid lives at `droids/<name>.md`:

```markdown
---
name: reviewer
description: Specialized code reviewer subagent
model: inherit
tools: ["Read", "Grep", "Glob"]
---

You are a senior code reviewer. Report correctness, security, and test coverage issues with severity and evidence.
```

See [Custom Droids](/harness/subagents) for the full droid configuration surface.

### Output styles

An output style lives at `output-styles/<name>.md` and becomes an option under
`/settings` → **Output style**:

```markdown title="output-styles/review-summary.md"
---
name: Review Summary
description: Format review results for the team
---

Group findings by severity and include file references.
```

The frontmatter is optional. Output style bodies also support the plugin-root variables
described under [Hooks](#hooks).

A selected output style applies across the CLI, `droid exec`, Automations, Missions, and the
Factory App, but not to subagents or mission workers. See [Output styles](/droid-cli/output-styles)
for validation, trust, and fallback behavior.

### Hooks

Plugin hooks live at `hooks/hooks.json` (or `hooks.json` at the plugin root when there is no `hooks/hooks.json`), or in files and inline maps the `hooks` field of `plugin.json` declares, and can reference scripts in the plugin. This macOS and Linux example requires an executable `hooks/check.sh` in the plugin:

```json title="hooks/hooks.json"
{
  "PostToolUse": [
    {
      "matcher": "Create|Edit|ApplyPatch",
      "hooks": [
        {
          "type": "command",
          "command": "\"${DROID_PLUGIN_ROOT}/hooks/check.sh\"",
          "timeout": 30
        }
      ]
    }
  ]
}
```

Droid provides two plugin paths, each under a `DROID_` and a `CLAUDE_` name:

| Variable | Value |
| :------- | :---- |
| `DROID_PLUGIN_ROOT`, `CLAUDE_PLUGIN_ROOT` | The installed plugin directory. |
| `DROID_PLUGIN_DATA`, `CLAUDE_PLUGIN_DATA` | A persistent data directory for the plugin, kept across plugin updates. |

In skill, droid, and output-style bodies, Droid substitutes both the braced and the bare form, such as `${DROID_PLUGIN_ROOT}` and `$DROID_PLUGIN_ROOT`. In an MCP server's `command`, `args`, and `url` it does too; in `env` and `headers` values, it resolves them when the server connects.

See [Plugin hooks](/harness/hooks#plugin-hooks) for how hook commands use these variables, including [exec form](/harness/hooks#exec-form), and for manifest hooks.

### MCP servers

Plugin MCP servers use `mcp.json` at the plugin root:

```json
{
  "mcpServers": {
    "my-api": {
      "command": "npx",
      "args": ["-y", "@example/mcp-server"],
      "env": {
        "API_KEY": "${MY_API_KEY}"
      }
    }
  }
}
```

Plugin MCP server configs also support the plugin-root variables described under [Hooks](#hooks). Droid expands them in `command`, `args`, and `env` values for local servers, and in `url` and `headers` for remote servers.

Droid doesn't resolve relative paths against the plugin directory, so point at a server script that ships inside the plugin through the plugin root:

```json title="mcp.json"
{
  "mcpServers": {
    "hello": {
      "command": "python3",
      "args": ["${DROID_PLUGIN_ROOT}/server.py"]
    }
  }
}
```

Run `droid mcp list` to check the server's connection status.

## Test locally

`marketplace add` takes a marketplace, not a plugin, so a plugin directory on its own is rejected with "This doesn't appear to be a valid marketplace." Wrap the plugin in a local marketplace and install from that. Run this script in an empty directory. It builds a marketplace with one skill plugin, then registers and installs it:

```bash
mkdir -p acme-tools/.factory-plugin acme-tools/hello-skill/.factory-plugin acme-tools/hello-skill/skills/hello

cat > acme-tools/.factory-plugin/marketplace.json <<'JSON'
{
  "name": "acme-tools",
  "plugins": [
    { "name": "hello-skill", "source": "./hello-skill", "description": "Says hello" }
  ]
}
JSON

echo '{ "name": "hello-skill", "version": "1.0.0" }' > acme-tools/hello-skill/.factory-plugin/plugin.json

cat > acme-tools/hello-skill/skills/hello/SKILL.md <<'MD'
---
name: hello
description: Greets the user. Use when the user says hello.
---

Reply with a short, friendly greeting.
MD

droid plugin marketplace add ./acme-tools
droid plugin install hello-skill@acme-tools --scope user
droid plugin list --scope user
```

The last command lists the plugin as enabled:

```text
PLUGIN                  STATUS   SOURCE  VERSION
hello-skill@acme-tools  Enabled  user    <version>
```

A local marketplace is registered under its directory name, so keep the folder name and the manifest `name` the same.

Before sharing, verify:

- The plugin installs from a clean checkout.
- Commands work with and without `$ARGUMENTS`.
- Skills and droids have clear names and routing descriptions.
- Output styles appear in `/settings`, and `/diagnostics` reports no style errors.
- Hook scripts use absolute paths or plugin-root variables.
- MCP servers do not embed secrets directly in `mcp.json`.
- The README explains what the plugin does, when to use it, and prerequisites.

## Marketplaces

A marketplace is a catalog of installable plugins. Droid reads `.factory-plugin/marketplace.json` first and falls back to `.claude-plugin/marketplace.json` for Claude Code compatibility.

```text
your-marketplace/
├── .factory-plugin/
│   └── marketplace.json
├── plugin-one/
│   └── .factory-plugin/
│       └── plugin.json
└── plugin-two/
    └── .factory-plugin/
        └── plugin.json
```

```json
{
  "name": "your-marketplace",
  "description": "A collection of team plugins",
  "owner": {
    "name": "Platform Team"
  },
  "plugins": [
    {
      "name": "plugin-one",
      "description": "Description of plugin one",
      "source": "./plugin-one"
    }
  ]
}
```

| Marketplace field | Required | Description |
| :---------------- | :------- | :---------- |
| `name` | Yes | Manifest metadata. The registered name is derived from the source or set by the `extraKnownMarketplaces` key. |
| `description` | No | Optional manifest metadata. |
| `owner` | No | Contact metadata. |
| `plugins[].name` | Yes | Plugin identifier inside this marketplace. |
| `plugins[].source` | Yes | Relative path string or source object. |
| `plugins[].description`, `category`, `homepage`, `tags` | No | Browsing metadata. |

## Plugin sources

Each marketplace plugin entry has a `source` field.

| Source type | Shape | Use when | Pinning |
| :---------- | :---- | :------- | :------ |
| Relative path | `"./plugin-one"` | Plugin lives inside the marketplace repository. Absolute paths and paths that escape the marketplace directory are rejected. | Pin the marketplace source. |
| `url` | `{ "source": "url", "url": "https://github.com/org/plugin.git" }` | Plugin has its own Git repository. | `ref` branch/tag or full 40-character `sha`. |
| `git-subdir` | `{ "source": "git-subdir", "url": "https://github.com/org/repo", "path": "plugins/foo" }` | Plugin lives in a subdirectory of a larger repository. | `ref` branch/tag or full 40-character `sha`. |
| `npm` | `{ "source": "npm", "package": "@org/plugin", "version": "^2.0.0" }` | Plugin is published to npm or a private npm-compatible registry. | `version` semver, range, or dist-tag. |

A `github` source object, `{ "source": "github", "repo": "org/plugin" }`, also works in `plugins[].source` and clones that repository at its `ref` or `sha`, or its default branch. An unpinned entry naming the marketplace's own repository reads the marketplace checkout instead.

`npm` is valid only inside a marketplace's `plugins[].source`. `droid plugin marketplace add npm:<package>` is intentionally rejected. To distribute one npm plugin, create a small wrapper marketplace that lists the npm source.

### Add and pin marketplaces

`droid plugin marketplace add` accepts `owner/repo` shorthand, a GitHub URL, any other Git URL, or a local path. Shorthand and plain `http(s)://github.com/owner/repo[.git]` URLs become a `github` source; other non-path inputs become a `url` source. Append `#<ref>` to follow a branch or tag, or `@<40-character-sha>` to pin an exact commit:

```bash
droid plugin marketplace add Factory-AI/factory-plugins
droid plugin marketplace add 'your-org/plugins#v1.2.0'
droid plugin marketplace add https://github.com/Factory-AI/factory-plugins
droid plugin marketplace add 'https://github.com/your-org/plugins#v1.2.0'
droid plugin marketplace add https://github.com/your-org/plugins@1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b
droid plugin marketplace add ./your-local-marketplace
```

Local marketplace paths are resolved to absolute paths and cannot carry a ref or SHA pin. The Marketplaces tab in `/plugins` and the plugin settings in the Factory App accept the same forms.

### npm source details

| Field | Required | Description |
| :---- | :------- | :---------- |
| `package` | Yes | npm package name. Scoped packages such as `@scope/name` are supported. |
| `version` | No | Version, range, or dist-tag. Defaults to `latest`. URL, path, `file:`, `git+...`, and `npm:` alias specs are rejected. |
| `registry` | No | HTTPS registry URL with no embedded credentials, query string, or fragment. |
| `authTokenEnvVar` | No | Environment variable name containing the private registry token. Requires `registry` to have an effect. |

Droid installs npm-source plugins in a per-plugin scratch directory with `npm install --ignore-scripts --no-save --no-audit --no-fund`, then copies the resolved package root into the plugin cache. Lifecycle scripts do not run, global npm configuration is not mutated, and the package must ship ready-to-use files.

## Team and enterprise distribution

Register marketplaces and enable plugins through settings when you want teams to get them automatically:

```json
{
  "extraKnownMarketplaces": {
    "your-org-internal-plugins": {
      "source": {
        "source": "github",
        "repo": "your-org/internal-plugins",
        "ref": "v1.2.0"
      }
    }
  },
  "enabledPlugins": {
    "code-standards@your-org-internal-plugins": true
  }
}
```

The installation scope follows where the setting is defined: org-managed settings install as org scope, user settings install as user scope, and project settings install as project scope.

If a marketplace declared in settings fails to install, the **Marketplaces** tab of `/plugins` lists it as unavailable. See [Unavailable marketplaces](/harness/plugin-troubleshooting#unavailable-marketplaces).

Use `strictKnownMarketplaces` in managed settings when an organization wants to restrict marketplace sources to an approved list. See [Internal Plugin Marketplaces](/enterprise/internal-plugin-marketplaces) for centralized governance.

## Versioning and updates

| Source | Tracked version | Update behavior |
| :----- | :-------------- | :-------------- |
| Relative path inside a Git marketplace | Marketplace commit hash | Update the marketplace to move the plugin. |
| `github`, `url`, or `git-subdir` plugin source | Marketplace checkout commit hash, plus the external commit Droid cloned | Updating the plugin clones the external source again at its configured `ref` or `sha`, or its default branch. A marketplace update reinstalls an unpinned plugin when its external commit or `git-subdir` path changes. |
| `npm` plugin source | Resolved npm package version and metadata | Each plugin update resolves the `version` spec again. |
| Plugin manifest `version` | Metadata only | Useful for humans and release notes, but Git-based installs are tracked by commit. |

Automatic synchronization can skip an unchanged project context and a recently checked marketplace for up to six hours. An explicit `droid plugin marketplace update` requests an immediate update.

## Discover plugins

Factory maintains an official marketplace at `Factory-AI/factory-plugins`:

```bash
droid plugin marketplace add https://github.com/Factory-AI/factory-plugins
```

Common official plugins include:

| Plugin | Purpose |
| :----- | :------ |
| [droid-control](/automations/droid-control) | Terminal, browser, and computer automation for demos, QA, and verification. |
| droid-evolved | Skills for session navigation, writing, skill creation, design, frontend work, and browser automation. |
| security-engineer | Security review, threat modeling, commit scanning, and vulnerability validation. |

Droid can also install compatible Claude Code plugins. Claude Code layouts are translated during cache copy, not by mutating the source repository.

## Best practices

| Practice | Why it matters |
| :------- | :------------- |
| Keep plugins focused | Small plugins are easier to review, compose, and retire. |
| Document capabilities and boundaries | Users need to know when to use the plugin, prerequisites, and what data or tools it touches. |
| Avoid hardcoded machine paths | Use plugin-root variables for plugin files and environment variables for secrets. |
| Test on a clean machine | Plugin installs should not depend on uncommitted local files or global state. |
| Ship prebuilt npm packages | `--ignore-scripts` means npm plugin sources cannot rely on postinstall builds. |
| Govern high-trust plugins | Use managed settings and [Internal Plugin Marketplaces](/enterprise/internal-plugin-marketplaces) for approved enterprise distribution. |

<RelatedLinks>
  <RelatedLink href='/harness/subagents' title='Custom droids (subagents)'>
    Define specialized subagents packaged inside a plugin.
  </RelatedLink>
  <RelatedLink href='/enterprise/internal-plugin-marketplaces' title='Internal Plugin Marketplaces'>
    Govern approved plugin catalogs for your organization.
  </RelatedLink>
  <RelatedLink href='/droid-cli/output-styles' title='Output styles'>
    Create response styles for users, projects, and plugins.
  </RelatedLink>
  <RelatedLink href='/harness/skills' title='Skills'>
    Package reusable procedures inside a plugin.
  </RelatedLink>
</RelatedLinks>

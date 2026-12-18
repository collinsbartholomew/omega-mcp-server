<!-- Vendored 2026-12-17 from https://kiro.dev/docs/enterprise/enterprise-management/kgl as the page's published Markdown twin (.md). sha256 of that Markdown: 0c17b4ef038247c2bbd9f581f8fde2feffc213354111bd371c503ef344a8a9dc -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Kiro Governance Language (KGL) reference

> Reference for KGL, the YAML format of a Kiro Enterprise Management policy. File layout, rule fields, capabilities, patterns, conditions, settings, a full example, and the error codes Publish returns.

KGL (Kiro Governance Language) is the YAML format of a Kiro Enterprise Management policy. This page is for administrators who edit a policy in the **YAML** view of the console's **Controls** page, with the AWS CLI, or with the API. Kiro Enterprise Management is available in US East (N. Virginia) (`us-east-1`) and Europe (Frankfurt) (`eu-central-1`). It is on for newly created profiles in those Regions. Existing profiles there with IAM Identity Center or an external identity provider can opt in when **Migrate to the new experience** appears on the Kiro **Settings** page. The console's **Capability catalog** and **Settings catalog**, in the info pane of the Controls page, list the same capabilities and settings with their descriptions and shipped defaults. Which capabilities each client enforces is listed in [Enforcement status](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#enforcement-status-by-capability). To publish a policy, follow [Get started with Enterprise Management](https://kiro.dev/docs/enterprise/enterprise-management/getting-started.md).

## Grammar at a glance

The whole language in one block. Every field, every capability, and every setting key appears once, with its value form or a comment that says what it takes. It is a map of the language, not a policy to publish; the setting values are placeholders. The sections that follow explain each part.

```yaml
version: "0.1"                 # optional; read but not checked
metadata:                      # optional; notes for you, ignored by the service
  name: "Engineering policy"

rules:                         # optional; a list. See How rules combine
  - id: rule-name              # optional; lower-case, digits, hyphens; unique
    capability: model_use      # required; a capability or group below
    effect: allow              # required; allow, deny, or ask. deny always wins
    match: ["claude-*"]        # optional; pattern list. Omit to cover everything
    exclude: ["claude-opus-5"] # optional; pattern list carved out of match
    when: 'groups in ["<group id>"]'   # optional; single-quoted. Omit for all

  # capability          match takes                       can ask   no rule
  # fs_read, fs_write   file path, **/.env                yes       ungoverned
  # shell               command, "git push *"             yes       ungoverned
  # web_search          nothing                           yes       ungoverned
  # web_fetch           domain, *.example.com             yes       ungoverned
  # mcp                 server/tool, corp-tools/*         yes       ungoverned
  # sandbox_network     host, *.example.com               no        sandbox default
  # model_use           model identifier, claude-opus-*   no        denied
  # apikey_create       nothing                           no        denied
  # messaging_channel   channel id, slack                 no        denied
  # messaging           nothing                           no        denied
  # permission_mode     Kiro Crew mode, yolo              no        yolo denied
  # cron                nothing                           no        Kiro Crew default
  # network_egress      domain, *.example.com             no        denied
  # browser_use         nothing                           no        Kiro Crew default
  # tailnet_origin      nothing                           no        Kiro Crew default
  # theme_install       nothing                           no        Kiro Crew default
  # groups: all > builtin > filesystem. A rule on a group covers every
  #         capability under it

  # when: groups in ["<group id>"]   user == "<user id>"   user != "<user id>"
  #       combine with &&  ||  !  and parentheses. IDs, not names

settings:                      # optional; a map of setting keys to values
  # !locked: the developer cannot change it. Not on credit_pool.usage_limit
  # !replace: a default the developer can change. default_model only
  default_model: !replace "claude-sonnet-4.5"  # a model_use rule must allow it
  model_governance.enabled: true               # false: model rules do not limit
  cloud_sessions.enabled: false
  device_code_sign_in.enabled: true
  web_tools.enabled: true                      # rules still decide each call
  mcp_tools.enabled: true                      # rules still decide each call
  sandbox.required: !locked "required"         # require local sandboxing
  sandbox.fs_mode: !locked "block"             # allow or block
  sandbox.network_mode: !locked "default_blocked" # default_allowed, common_dependencies, default_blocked
  mcp_registry_url: "https://example.com/registry"
  usage_dashboard: true
  prompt_logging.enabled: true                 # needs prompt_logging.destination
  prompt_logging.destination: "s3://bucket/prefix/"
  user_activity_report.enabled: true
  user_activity_report.csv_export: true
  user_activity_report.csv_destination: "s3://bucket/prefix/"
  user_activity_report.otel_export: true
  user_activity_report.otel_secret_arn: "<secret arn>"
  user_activity_report.otel_protocol: grpc     # grpc or http/protobuf
  user_activity_report.otel_temporality: Delta # Delta or Cumulative
  user_activity_report.otel_private_mode: privatelink   # privatelink or lattice
  user_activity_report.otel_endpoint_service_name: "<name>"
  user_activity_report.otel_endpoint_service_region: us-east-1
  user_activity_report.otel_resource_configuration_arn: "<arn>"
  user_activity_report.otel_collector_hostname: "<hostname>"
  realtime_event_export.enabled: true
  realtime_event_export.secret_arn: "<secret arn>"       # a different secret
  realtime_event_export.private_mode: lattice            # privatelink or lattice
  realtime_event_export.endpoint_service_name: "<name>"
  realtime_event_export.endpoint_service_region: us-east-1
  realtime_event_export.resource_configuration_arn: "<arn>"
  realtime_event_export.collector_hostname: "<hostname>"
  crew_sandbox_min_level: standard             # off, standard, cc, strict
```

Patterns: `*` matches any characters, `**` matches any folders, matching is case-sensitive, and `"git push *"` also matches bare `git push`. Model identifiers have no `anthropic.` prefix. A misspelled optional field such as `matches:` gives no error and the rule then covers everything.

## File layout

```yaml
version: "0.1"          # optional; read but not checked
metadata:               # optional; notes for you, ignored by the service
  name: "My policy"
rules:                  # optional; a list of rules
  - id: model-use-allow
    capability: model_use
    effect: allow
settings:               # optional; a map of setting keys to values
  default_model: !replace "claude-sonnet-4.5"
```

| Key | Required | What it holds |
| --- | --- | --- |
| `version` | No | A string such as `"0.1"`. Read but not checked. |
| `metadata` | No | A map of notes for you, such as `name`. The service ignores it. |
| `rules` | No | A list of rules. See [Rules](#rules). |
| `settings` | No | A map of setting keys to values. See [Settings](#settings). |

The file must be a YAML map. Unknown top-level keys are ignored without an error. A policy can hold several KGL files; the service reads them as one set.

## Rules

```yaml
rules:
  - id: my-rule                 # optional name
    capability: model_use       # required
    effect: deny                # required: allow, deny or ask
    match: ["claude-opus-*"]    # optional: what the rule covers
    exclude: ["claude-opus-5"]  # optional: carve-outs
    when: 'groups in ["<group id>"]'   # optional: who it applies to
```

| Field | Required | What it does |
| --- | --- | --- |
| `id` | No | A name for the rule: lower-case letters, digits, and hyphens. Must be unique per rule. |
| `capability` | Yes | The permission the rule decides, such as `model_use` or `shell`, or a group such as `builtin`. |
| `effect` | Yes | `allow`, `deny`, or `ask`. Some capabilities cannot ask. |
| `match` | No | A list of patterns the rule covers. Leave it out to cover everything. |
| `exclude` | No | A list of patterns carved out of `match`. |
| `when` | No | A condition on groups or users. Leave it out to apply to everyone. |

`match` and `exclude` are always lists.

### How rules combine

A capability with no rule is denied unless the table lists a client default. For an ungoverned tool, governance sends no rule for that capability. The client still applies its own permission rules and protected-path defaults. Kiro asks when those rules neither allow nor deny the action. Kiro Crew has separate defaults for its own capabilities. The table shows behavior with no rule, not the effect of an explicit `allow`.

**⚠️ Warning:** Adding any rule for an ungoverned tool (`fs_read`, `fs_write`, `shell`, `web_search`, `web_fetch`, or `mcp`) turns on default deny for everyone on the profile. This includes a `deny` rule and a rule whose `when` condition does not match the user. Uses not covered by an applicable `allow` or `ask` are denied.

| With no rule | Capabilities |
| --- | --- |
| Denied | `model_use`, `apikey_create`, and the Kiro Crew capabilities `messaging_channel`, `messaging`, `network_egress` |
| Ungoverned | `fs_read`, `fs_write`, `shell`, `web_search`, `web_fetch`, `mcp` |
| Kiro Crew default | `cron`: scheduled jobs run until a rule denies them. `permission_mode`: `yolo` is off; `normal`, `trust`, and `trust_reads` stay available unless a rule denies them. `browser_use`, `tailnet_origin`, `theme_install`: on until a rule denies them |
| Sandbox network default | `sandbox_network`: the network mode and the developer's own host rules decide |

For each user, Kiro works out the rules for these ungoverned tools in this order:

1. Check whether any rule in the policy names the capability, directly or through `all`, `builtin`, or `filesystem`. If none does, keep the client default and stop here. Otherwise, turn on default deny. This check includes rules whose `when` does not match the user.
2. Keep the rules whose `when` matches the user, along with rules that have no `when`.
3. Apply those rules to the requested use. An `allow` permits what it covers. An `ask` requires the developer's approval. Uses that no `allow` or `ask` covers are denied.
4. A matching `deny` wins over an `allow` or `ask`. Rule order has no effect.

A `when` condition limits the rule's effect, not the switch to default deny. For an ungoverned tool on a profile, you cannot deny one user and leave everyone else on the client default. Cover the other users with an `ask` or `allow` instead, according to whether you want approval prompts.

For example, a `shell` deny rule for one user, with no other shell rule, blocks shell commands for everyone on the profile. See [Choose who a rule affects](https://kiro.dev/docs/enterprise/enterprise-management/kgl-examples.md#choose-who-a-rule-affects) for the outcomes and a working policy.

Naming `sandbox_network` in any KGL rule also turns on profile-wide default deny for that capability, including when the rule's condition does not match the user. It cannot use `ask`; see [Local sandbox controls](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#sandbox) for host allow rules, organization deny rules, and mode defaults.

**⚠️ Warning:** An `allow` does not restore the client default. With neither `match` nor `exclude`, it covers every use of the capability. It permits those uses without an approval prompt unless another matching rule asks or denies.

  With the client default, the sandbox blocks reads of the protected credential files listed below. An `ask` rule does not itself open them. An `fs_read` `allow` covering those paths opens them to sandboxed commands. Without a path limit, this includes SSH keys and other credentials. To keep protected files closed, use `ask`, or give the `allow` a `match` on only the paths you need.

Clients retain these protected-path defaults when governance sends no file rule. The sandbox protects credential stores on macOS, Linux, and Windows; exact paths vary by operating system. Common examples below use macOS and Linux paths:

| Protected files | Examples |
| --- | --- |
| SSH keys | `~/.ssh/**` |
| AWS credentials | `~/.aws/credentials`, plus AWS SSO and CLI caches |
| Package and Git tokens | `~/.npmrc`, `~/.netrc`, `~/.git-credentials` |
| GPG keys | `~/.gnupg/**` |
| Cloud and container credentials | GitHub CLI, Google Cloud, Azure, Kubernetes, and Docker configuration |

These sandbox protections apply to sandboxed commands. They do not protect commands running outside the sandbox. See [Local command sandbox](https://kiro.dev/docs/sandbox.md) for setup and limits.

## Capabilities

| Capability | What it covers | `match` takes | Can ask |
| --- | --- | --- | --- |
| `fs_read` | Reading and searching files, directories, and code | File path, such as `.env` or `*/secrets/*` | Yes |
| `fs_write` | Creating, editing, moving, and deleting files | File path | Yes |
| `shell` | Running shell commands | Command, such as `rm -rf *` | Yes |
| `web_search` | Searching the web | Nothing | Yes |
| `web_fetch` | Fetching content from a web URL | Domain, such as `*.example.com` | Yes |
| `mcp` | Calling tools exposed by MCP servers | server/tool, such as `corp-tools/*` | Yes |
| `sandbox_network` | Outbound hosts reached by locally sandboxed commands and stdio MCP servers | Host pattern, such as `*.example.com` | No |
| `model_use` | Which models the agent may invoke | Model identifier, such as `claude-opus-*` | No |
| `apikey_create` | Generating API keys to run Kiro CLI in automation | Nothing | No |
| `messaging_channel` | Which messaging channels (Slack, Discord, Telegram, and others) a Kiro Crew agent may connect to and send on | Channel id, such as `slack` | No |
| `messaging` | Sending messages to people from a Kiro Crew agent | Nothing | No |
| `permission_mode` | Which tool approval modes a Kiro Crew user may select. Denying `yolo` turns auto-approve off, including a grant that is already on; `normal`, `trust`, and `trust_reads` stay available | Mode, such as `yolo` | No |
| `cron` | Whether Kiro Crew may run scheduled jobs. They run until a rule denies them. A deny stops every scheduled job, including ones created earlier (they are kept), and stops new ones from being created. To turn them back on, allow the capability; removing the deny is not enough | Nothing | No |
| `network_egress` | Hosts a Kiro Crew agent may connect to. Kiro Crew applies it to its fetch tool | Domain, such as `*.example.com` | No |
| `browser_use` | Whether a Kiro Crew agent may drive its web browser (open pages, click, type). A deny turns the browser tool off. `web_fetch`, `web_tools.enabled`, and `network_egress` do not cover it | Nothing | No |
| `tailnet_origin` | Whether a Kiro Crew dashboard may be opened from other devices on the user's Tailscale tailnet. A deny turns Tailscale access off and refuses turning it back on | Nothing | No |
| `theme_install` | Whether a Kiro Crew user may download and install third-party dashboard themes. A deny refuses new installs; built-in and already installed themes keep working | Nothing | No |

Three groups also take a rule, and a rule on a group covers every capability under it: `all` holds everything; `builtin` sits under `all` and holds the built-in tools and `sandbox_network`; `filesystem` sits under `builtin` and holds `fs_read` and `fs_write`. These are KGL groups, not the local `permissions.yaml` meta-capabilities.

A capability that takes nothing cannot have `match` or `exclude`; **Publish** returns `BINARY_CAPABILITY_SCOPED`. For which capabilities are enforced, and by which client, see [Enforcement status](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#enforcement-status-by-capability), and for rule behaviors that are under investigation, see [Known issues](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#known-issues).

## Patterns

- `*` matches any characters. `claude-*` matches every Claude model, including models that Kiro adds later.
- `"git push *"` also matches the bare command `git push`.
- File paths use globs. `**` matches any folders, so `**/secrets/**` matches every file under any `secrets` folder.
- Patterns are case-sensitive. A literal `*` cannot be matched.
- Model identifiers have no `anthropic.` prefix. `anthropic.claude-opus-*` matches nothing; write `claude-opus-*`.

## Conditions (when)

```yaml
rules:
  - capability: web_search
    effect: allow
    when: 'groups in ["12345678-90ab-cdef-1234-567890abcdef"]'
  - capability: web_search
    effect: deny
    when: 'user == "abcdef12-3456-7890-abcd-ef1234567890"'
  - capability: shell
    effect: ask
    match: ["git push *"]
    when: '!(groups in ["<group id>"]) && user != "<user id>"'
```

- Use user IDs and group IDs, not names. In **YAML** you type the ID; in the **Form** view you pick the user or group and the console writes the ID. With Okta, the Form view is the only place to get the ID. **Publish** checks each ID against your directory. To find the IDs, see [Find user and group IDs](https://kiro.dev/docs/enterprise/enterprise-management/getting-started.md#find-user-and-group-ids).
- Always put the whole value in single quotes.
- Combine conditions with `&&`, `||`, `!`, and parentheses.
- Check users outside the condition too. A rule can turn on default deny for them even when its `when` does not match. See [How rules combine](#how-rules-combine).
- A `when` condition applies to rules only. Settings and files (steering files, Skills, and Powers) take no condition. They apply to everyone under the profile, group, or user that the control is assigned to, and they combine with the other controls that apply to the user; see [What happens when a user is under more than one assigned control?](https://kiro.dev/docs/enterprise/enterprise-management/faq.md#what-happens-when-a-user-is-under-more-than-one-assigned-control). To send files to only some groups or users, see [How do I send steering files, Skills, or Powers to only some groups or users?](https://kiro.dev/docs/enterprise/enterprise-management/faq.md#how-do-i-send-steering-files-skills-or-powers-to-only-some-groups-or-users)

## Settings

```yaml
settings:
  default_model: !locked "claude-sonnet-4.5"
  prompt_logging.enabled: true
  prompt_logging.destination: "s3://my-bucket/prompts/"
```

| Tag | Meaning | Allowed on |
| --- | --- | --- |
| `!locked` | The developer cannot change the value. The **Form** view shows this as **Developer override: Not allowed**. | Most settings, but not `credit_pool.usage_limit` |
| `!replace` | A default the developer can change. The **Form** view shows this as **Developer override: Can update**. | `default_model` only |

- `default_model` must be a model that a rule in the same control allows, either a `model_use` rule or a rule on `all`. If no rule allows it, or a deny rule without a `when` condition covers it, on `model_use` or on `all`, **Publish** returns `POLICY_BOUNDARY_VIOLATION`. If a rule with a `when` condition decides whether some users get it, **Publish** succeeds with the warning `POLICY_BOUNDARY_CONDITIONAL`. This happens when only a conditional rule allows the model, or when a conditional deny covers it. Users who do not get the model cannot use the default. Its shipped default is `auto`. On `default_model`, `!locked` in the profile's control stops group and user controls from changing the default, but Kiro clients do not yet stop a developer from choosing a different model. See [Known issues](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#settings).
- `model_governance.enabled` decides whether `model_use` rules limit the models developers see. A new profile ships with it `false`; set it to `true` for the rules to take effect.
- A setting that is turned on may need another one. `prompt_logging.enabled: true` needs `prompt_logging.destination`; otherwise **Publish** returns `SETTING_REQUIREMENT_MISSING`. The console shows no error for a missing pair until you publish, so set both values.

For every setting key, its shipped default, and its values, see [Setting keys](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#setting-keys).

### How a setting combines

For the order across the profile, groups, and the user, see [What happens when a user is under more than one assigned control?](https://kiro.dev/docs/enterprise/enterprise-management/faq.md#what-happens-when-a-user-is-under-more-than-one-assigned-control)

When a setting's value comes from the user's groups, only the groups whose control sets that setting take part. If two or more of them set different values, the value from the group with the lowest group ID applies. Kiro compares the IDs as text, character by character, without regard to letter case. The control's ID, the date the group was created, and the order of assignment have no effect.

Some settings combine group values in a different way. For `credit_pool.usage_limit`, the highest limit among the user's groups applies. For `sandbox.fs_mode`, `sandbox.network_mode`, and `crew_sandbox_min_level`, the strictest value applies. See [Setting keys](https://kiro.dev/docs/enterprise/enterprise-management/reference.md#setting-keys).

## Example

```yaml
version: "0.1"
rules:
  - id: model-use-allow
    capability: model_use
    effect: allow
    match: ["claude-*"]
  - id: models-deny-opus-for-contractors
    capability: model_use
    effect: deny
    match: ["claude-opus-*"]
    when: 'groups in ["<group id>"]'
  - id: web-search-ask
    capability: web_search
    effect: ask
  - id: shell-ask
    capability: shell
    effect: ask
  - id: shell-deny-destructive
    capability: shell
    effect: deny
    match: ["rm -rf *", "sudo *"]
settings:
  default_model: !locked "claude-sonnet-4.5"
```

This policy allows Claude models, but not Opus for the group named in `when`. Kiro asks before web searches and shell commands, and refuses destructive commands. Capabilities it does not name keep Kiro's own default. For more policies, from an eight-rule floor to a complete one, see [KGL examples](https://kiro.dev/docs/enterprise/enterprise-management/kgl-examples.md).

## Common errors

**Publish** returns these codes. The API returns them in the `code` field of a diagnostic; see [EnterpriseManagementDiagnostic](https://kiro.dev/docs/enterprise/enterprise-management/api.md#enterprisemanagementdiagnostic).

| Code | Cause |
| --- | --- |
| `YAML_PARSE_ERROR` | The file is not valid YAML. |
| `UNKNOWN_CAPABILITY` / `UNKNOWN_SETTING` | A typo in a capability or setting name. |
| `DECISION_NOT_ALLOWED` | `ask` on a capability that cannot ask. |
| `BINARY_CAPABILITY_SCOPED` | `match` on a capability that takes nothing. |
| `FIELD_NOT_A_STRING_LIST` | `match: "x"` in place of `match: ["x"]`. |
| `WHEN_PARSE_ERROR` | Bad `when` syntax, or the value is not quoted. |
| `UNKNOWN_GROUP` / `UNKNOWN_USER` | A name or a wrong ID in `when`. |
| `POLICY_BOUNDARY_VIOLATION` | No rule allows `default_model`, or a deny rule without a `when` condition covers it. |
| `POLICY_BOUNDARY_CONDITIONAL` | A warning, not an error: a rule with a `when` condition decides whether some users get `default_model`. **Publish** succeeds. |
| `SETTING_REQUIREMENT_MISSING` | A setting that is on needs another value. |

A misspelled optional field, such as `matches:`, gives no error. The service ignores it, and the rule then covers everything. Check the spelling of every optional field before you publish.

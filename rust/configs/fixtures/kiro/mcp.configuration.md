<!-- Vendored 2026-12-17 from https://kiro.dev/docs/mcp/configuration as the page's published Markdown twin (.md). sha256 of that Markdown: 9251622622645485404bb043b878a440c50ad753615879f72720ef0956495314 -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Configuration

> Configure Model Context Protocol (MCP) servers across IDE, CLI, and Web including configuration file structure, server setup, and management.

This guide provides detailed information on configuring Model Context Protocol (MCP) servers with Kiro, including configuration file structure, server setup, and management across all surfaces.

## Configuration file structure

MCP configuration files use JSON format with the following structure:

```json
{
  "mcpServers": {
    "local-server-name": {
      "command": "command-to-run-server",
      "args": ["arg1", "arg2"],
      "env": {
        "ENV_VAR1": "hard-coded-variable",
        "ENV_VAR2": "${EXPANDED_VARIABLE}"
      },
      "disabled": false,
      "autoApprove": ["tool_name1", "tool_name2"],
      "disabledTools": ["tool_name3"]
    },
    "remote-server-name": {
      "url": "https://endpoint.to.connect.to",
      "headers": {
        "HEADER1": "value1",
        "HEADER2": "value2"
      },
      "disabled": false,
      "autoApprove": ["tool_name1", "tool_name2"],
      "disabledTools": ["tool_name3"]
    }
  }
}
```

### Configuration properties

#### Local server

| Property | Type | Required | Description |
|----------|------|----------|-------------|
| `command` | String | Yes | The command to run the MCP server |
| `args` | Array | No | Arguments to pass to the command |
| `env` | Object | No | Environment variables for the server process |
| `disabled` | Boolean | No | Whether the server is disabled (default: false) |
| `autoApprove` | Array | No | Tool names to auto-approve without prompting (use `"*"` to auto-approve all tools) |
| `disabledTools` | Array | No | Tool names to omit when calling the Agent |
| `requestTimeout` | Number | No | In the IDE, the longest time in milliseconds one tool call may run. See [Tool call limits](#tool-call-limits) |

#### Remote server

| Property | Type | Required | Description |
|----------|------|----------|-------------|
| `url` | String | Yes | HTTPS endpoint for the remote MCP server (or HTTP endpoint for localhost) |
| `headers` | Object | No | Headers to pass to the MCP server during connection |
| `env` | Object | No | Environment variables for the server process |
| `oauth` | Object | No | OAuth configuration for servers that require authentication (see [OAuth configuration](#oauth-configuration)). In Kiro CLI 3.9.0 or later, set `oauth.issuer` so the browser sign-in uses only that authorization server. In Kiro IDE 1.4.236 or later and Kiro CLI 3.5.0 or later, `oauth.mode` chooses between a browser sign-in and your organization's sign-in (see [Organization sign-in](#organization-sign-in)) |
| `oauthScopes` | Array | No | OAuth scopes to request. See [Scopes](#scopes) for which value Kiro uses when `oauth.oauthScopes` is also set |
| `disabled` | Boolean | No | Whether the server is disabled (default: false) |
| `autoApprove` | Array | No | Tool names to auto-approve without prompting (use `"*"` to auto-approve all tools) |
| `disabledTools` | Array | No | Tool names to omit when calling the Agent |
| `requestTimeout` | Number | No | In the IDE, the longest time in milliseconds one tool call may run. See [Tool call limits](#tool-call-limits) |

In Kiro CLI, both server types also accept `timeout`, the connection timeout in milliseconds; see the [agent configuration reference](https://kiro.dev/docs/custom-agents/configuration-reference.md#mcpservers-field). Kiro CLI V2 sessions also accept the spelling `timeoutMs`. In Kiro CLI 3.4.0 or later, V3 sessions accept `timeoutMs` too; when both are set, `timeout` wins and `timeoutMs` has no effect. To confirm the value applies, set `"timeoutMs": 1` on a slow local server in a V3 session; `/mcp` shows that it failed to start within the timeout.

### Tool call limits

In Kiro IDE 1.7.43 or later, each MCP tool call runs under two limits:

- **Total:** the longest the call may run, counted from when Kiro sends it, including time the server spends reporting progress and time you spend answering the server's questions. Set it with `requestTimeout`. Without `requestTimeout`, the total is 24 hours. A `requestTimeout` above 24 hours is lowered to 24 hours.
- **Idle:** the longest the server may go without a response or a progress update. Without `requestTimeout`, it is 5 minutes for remote servers and 30 minutes for local servers. With `requestTimeout` set, the idle limit is the same as the total. Time you spend answering the server's questions doesn't count.

| `requestTimeout` | Remote server | Local server |
| --- | --- | --- |
| Not set | Idle 5 minutes, total 24 hours | Idle 30 minutes, total 24 hours |
| `600000` | Idle and total 10 minutes | Idle and total 10 minutes |
| `0` | No limits | No limits |

When a call passes either limit, Kiro asks the server to cancel it and returns an error to the agent that names the limit. The server stays connected, and the next call runs as usual. Calls to a server that supports MCP Tasks have no idle limit; only the total applies. When the sandbox is on and a Power's tools run through it, the Power's own `requestTimeout` doesn't apply, and its calls use the limits in the **Not set** row of the table.

## Configuration locations

    IDE
    CLI
    Web

    You can configure MCP servers at two levels:

    1. **Workspace Level**: `.kiro/settings/mcp.json`
       - Applies only to the current workspace
       - Ideal for project-specific MCP servers

    2. **User Level**: `~/.kiro/settings/mcp.json`
       - Applies globally across all workspaces
       - Best for MCP servers you use frequently

    If both files exist, configurations are merged with workspace settings taking precedence.

    ### Creating configuration files

    **Using the command palette:**

    1. Open the command palette (`Cmd + Shift + P` on Mac, `Ctrl + Shift + P` on Windows/Linux)
    2. Search for "MCP" and select one of these options:
       - **Kiro: Open workspace MCP config (JSON)** - For workspace-level configuration
       - **Kiro: Open user MCP config (JSON)** - For user-level configuration

    **Using the Kiro panel:**

    1. Open the Kiro panel
    2. Select the **Open MCP Config** icon

    ### Enabling MCP support

    1. Open Settings with `Cmd + ,` (Mac) or `Ctrl + ,` (Windows/Linux)
    2. Search for "MCP"
    3. Enable the MCP support setting

    ### Applying changes

    Changes to MCP configuration apply automatically when you save the file. Save the config file (`Cmd+S`) and servers will reconnect.

    You can configure MCP servers at two levels:

    1. **Workspace Level**: `.kiro/settings/mcp.json`
       - Applies only to the current workspace
       - Ideal for project-specific MCP servers

    2. **User Level**: `~/.kiro/settings/mcp.json`
       - Applies globally across all workspaces
       - Best for MCP servers you use frequently

    ### Adding servers via command line

    ```bash
    # Add a new MCP server
    kiro-cli mcp add \
      --name "awslabs.aws-documentation-mcp-server" \
      --scope global \
      --command "uvx" \
      --args "awslabs.aws-documentation-mcp-server@latest" \
      --env "FASTMCP_LOG_LEVEL=ERROR"
    ```

    ### Adding servers to a specific agent

    ```bash
    kiro-cli mcp add --name git-server --agent rust-dev
    ```

    This grants the server to the named agent, including an agent whose `tools` list does not already include it. When `chat.enableAutoAgentUpgrade` is on, it also upgrades the agent file for V3.

    ### Viewing loaded servers

    To verify your configuration, check which MCP servers are currently loaded in an interactive chat session:

    ```bash
    /mcp
    ```

    This displays all active MCP servers, their connection status, and available tools. If a server you configured doesn't appear in the list, check the troubleshooting section below - the most common causes are JSON syntax errors and missing environment variables.

    Kiro Web loads local MCP servers from `.kiro/settings/mcp.json` in your repository. You can edit that JSON file in your repository or configure servers from the Kiro Web settings panel. See [Powers and MCP](https://kiro.dev/docs/web/sandbox/mcp.md) for complete Web-specific configuration details.

    1. Add local server definitions to `.kiro/settings/mcp.json` in your repository, or open the sandbox MCP server settings in Kiro Web ([Agent Config > Powers & MCP](https://app.kiro.dev/settings/powers) > **MCP server settings**)
    2. In the settings panel, click **Add server**
    3. Enter the server name, type, and command

    The sandbox MCP settings panel is not shown for every account type (for example, some organization-managed sign-ins hide it). Editing `.kiro/settings/mcp.json` in your repository works on every account.

    MCP servers are loaded when the sandbox starts and remain available throughout task execution.

    ### Using environment variables and secrets

    You can reference [environment variables and secrets](https://kiro.dev/docs/web/sandbox/environment-variables.md) in your MCP configuration using the `$` syntax:

    ```json
    ",
            "SECRET_KEY": "$"
          }
        }
      }
    }
    ```

    Both environment variables and secrets use the same syntax. The values are resolved when the sandbox starts.

## MCP server loading priority

When multiple configurations define the same MCP server, they are loaded based on this hierarchy (highest to lowest priority):

1. **Agent Config** - `mcpServers` field in agent JSON
2. **Workspace MCP JSON** - `.kiro/settings/mcp.json`
3. **Global MCP JSON** - `~/.kiro/settings/mcp.json`

### Example scenarios

**Complete override:**
```
Agent config:     { "fetch": { command: "fetch-v2" } }
Workspace config: { "fetch": { command: "fetch-v1" } }
Global config:    { "fetch": { command: "fetch-old" } }

Result: Only "fetch-v2" from agent config is used
```

**Additive (different names):**
```
Agent config:     { "fetch": {...} }
Workspace config: { "git": {...} }
Global config:    { "aws": {...} }

Result: All three servers are used (fetch, git, aws)
```

**Disable via override:**
```
Agent config:     { "fetch": { command: "...", disabled: true } }
Workspace config: { "fetch": { command: "..." } }

Result: No fetch server is launched
```

## Example configurations

### Local server with environment variables

```json
{
  "mcpServers": {
    "web-search": {
      "command": "npx",
      "args": [
        "-y",
        "@modelcontextprotocol/server-bravesearch"
      ],
      "env": {
        "BRAVE_API_KEY": "${BRAVE_API_KEY}"
      }
    }
  }
}
```

### Remote server with headers

```json
{
  "mcpServers": {
    "api-server": {
      "url": "https://api.example.com/mcp",
      "headers": {
        "Authorization": "Bearer ${API_TOKEN}",
        "X-Custom-Header": "value"
      }
    }
  }
}
```

### Multiple servers

```json
{
  "mcpServers": {
    "fetch": {
      "command": "uvx",
      "args": ["mcp-server-fetch"]
    },
    "git": {
      "command": "uvx",
      "args": ["mcp-server-git"],
      "env": {
        "GIT_CONFIG_GLOBAL": "/dev/null"
      }
    },
    "aws-docs": {
      "command": "npx",
      "args": ["-y", "@aws/aws-documentation-mcp-server"]
    }
  }
}
```

## Environment variables

Many MCP servers require environment variables for authentication or configuration. Use the `$` syntax to reference environment variables:

```json
{
  "mcpServers": {
    "server-name": {
      "env": {
        "API_KEY": "${YOUR_API_KEY}",
        "DEBUG": "true",
        "TIMEOUT": "30000"
      }
    }
  }
}
```

IDE
    CLI
    Web

    For security, Kiro only expands environment variables that are explicitly approved. When you add or modify an MCP server configuration that includes unapproved environment variables, Kiro displays a security warning popup listing the variables that need approval.

    To manage approved environment variables:

    1. Open Kiro settings
    2. Search for "**Mcp Approved Env Vars**"
    3. Add the environment variables you want to allow for expansion

    Make sure to set environment variables in your shell before running Kiro CLI:

    ```bash
    export YOUR_API_KEY="your-actual-key"
    ```

    Project `.env` files are not loaded automatically. Export required variables before starting Kiro CLI, then reference them in your MCP server configuration as shown above.

    Environment variables for MCP servers in Web are configured through the sandbox settings. See [Environment variables](https://kiro.dev/docs/web/sandbox/environment-variables.md) for how to set them.

## OAuth authentication

Remote MCP servers that require OAuth authentication are supported. Kiro handles the browser-based OAuth flow automatically when connecting to an OAuth-protected server.

In a V3 session, an MCP server can ask for an additional OAuth scope while handling a request. If it names a new valid scope, Kiro can reauthorize with that scope and retry the request. If the scope is invalid, or the server asks again for the same scope, the request fails.

In Kiro IDE 1.7.2 or later and in a Kiro CLI V3 session (3.10.0 or later), each server declaration keeps its own OAuth sign-in. A declaration is the server's name and the place that declares it, so another server with the same URL cannot use, replace, or delete that sign-in. After you update, where an OAuth server is declared decides whether it asks you to sign in again:

- **Stays signed in:** `~/.kiro/settings/mcp.json`, or an agent in your home folder.
- **Asks you to sign in once more:** a workspace `.kiro/settings/mcp.json`, a workspace agent, or a Power.

A workspace server no longer uses the sign-in of a home server with the same URL, so it needs its own. Renaming a server also asks you to sign in again.

**ℹ️ Info:** OAuth for MCP servers you configure yourself works in the IDE and CLI. Kiro Web and Kiro Mobile sessions don't use the `oauth` settings below; connect remote servers there with headers, or install a [Power](https://kiro.dev/docs/web/sandbox/mcp.md#power-authentication-oauth) that supports OAuth.


```json
{
  "mcpServers": {
    "remote-server-with-oauth": {
      "url": "https://api.example.com/mcp",
      "oauth": {
        "clientId": "your-client-id",
        "redirectUri": "http://127.0.0.1:8080/oauth/callback",
        "oauthScopes": ["read", "write"]
      }
    }
  }
}
```

If you encounter OAuth scope errors, use an empty array: `"oauthScopes": []`

Most servers use [Dynamic Client Registration](https://datatracker.ietf.org/doc/html/rfc7591) (DCR) and need no extra configuration - just connect, and Kiro opens the authorization page.

### OAuth configuration

For servers that don't support Dynamic Client Registration (DCR) - like Figma, Slack, or GitHub - you can provide your own OAuth credentials in the `oauth` object. This works with auth servers like **Cognito**, **Auth0**, and **Okta**.

**ℹ️ Info:** The CLI and the IDE both support confidential clients (`clientId` + `clientSecret`), which servers like Figma require. Set `clientId` in the `oauth` object, then enter the secret: in the IDE with **Set OAuth Client Secret...**, and in a Kiro CLI V3 session from `/mcp`. See [Enter a client secret in the IDE](#enter-a-client-secret-in-the-ide) and [Enter a client secret in the CLI](#enter-a-client-secret-in-the-cli). Only Kiro CLI V2 sessions read `clientSecret` from the `oauth` object.

**⚠️ Warning:** **Exact issuer matching required (RFC 8414).** When your MCP server uses a custom identity provider, Kiro validates the authorization server by comparing the URL advertised in the protected-resource metadata against the `issuer` field in the authorization-server metadata document. Every character must match exactly: scheme, host, port, path, and trailing slash. For example, `https://auth.example.com` and `https://auth.example.com/` are treated as different issuers. Kiro does not normalize either value, and a mismatch aborts discovery.

If your server fails to connect with an OAuth error, see [OAuth issuer mismatch](#oauth-issuer-mismatch) in the troubleshooting section.


```json
{
  "mcpServers": {
    "figma": {
      "url": "https://mcp.figma.com/mcp",
      "oauth": {
        "clientId": "my-figma-client-id",
        "clientSecret": "my-figma-client-secret",
        "redirectUri": "http://localhost:7778/oauth/callback",
        "oauthScopes": ["files:read"]
      }
    }
  }
}
```

To use this configuration, register an OAuth app in the Figma Developer Console. Set the redirect URI in your app settings to `http://localhost:7778/oauth/callback` - the port and path must match exactly. Figma requires a confidential client, so it needs both a client ID and a client secret. The `clientSecret` in this example is read only by Kiro CLI V2 sessions. For Kiro IDE and Kiro CLI V3 sessions, leave it out and enter the secret as described below.

#### Enter a client secret in the IDE

You can give Kiro the client secret for a remote server that has `oauth.clientId` set. The IDE stores the secret, and Kiro sends it to one authorization server only.

1. In the **MCP Servers** view of the Kiro panel, right-click the server and select **Set OAuth Client Secret...**. If sign-in already failed because the server needs a secret, you can also select **Set OAuth Client Secret...** on the server's row.
2. Read the authorization server Kiro names. Select **Enter Secret** only if you recognize it.
3. Type the secret in the password box and press `Enter`. Kiro stores it and starts the sign-in.

When a secret is already stored, **Set OAuth Client Secret...** offers **Replace client secret…** and **Remove client secret**. Removing it signs out the servers that signed in with it.

#### Enter a client secret in the CLI

In Kiro CLI 3.10.1 or later, a local V3 session can store the client secret for a remote server that has `oauth.clientId` set. Kiro sends the secret to one authorization server only. Cloud sessions cannot use a client secret.

1. Run `/mcp`. A server waiting for its secret reads **Needs the OAuth client secret** and names the authorization server the secret is sent to. When Kiro starts with such a server, a notice tells you to open `/mcp`.
2. Press `Enter` on that server's row. To add, replace, or remove a secret at any other time, press `Ctrl+T` on the row of any server that signs in with OAuth.
3. Read the authorization server the dialog names, and continue only if you recognize it. Type or paste the secret, then press `Enter`. Kiro stores it and starts the sign-in.
4. Verify. The server's row notes **client secret stored**, and the server connects once the sign-in finishes. If the row reads **Stored client secret refused**, the authorization server rejected the secret: press `Enter` on the row to replace it, or check with the server's owner that the client ID and secret match.

When a secret is stored, `Ctrl+T` offers **Replace the secret** and **Remove the secret**. Adding, replacing, or removing a secret signs the server out, so you sign in again with the new one.

If a user-level Kiro CLI V2 configuration, such as `~/.kiro/settings/mcp.json`, already sets `oauth.clientSecret` for a server that needs a secret, the dialog offers to use that value, so you do not copy it by hand. Kiro never offers a value from a workspace file. Kiro leaves the file unchanged, because `kiro-cli --v2` still reads it. Remove the value yourself once you no longer use V2.

Kiro CLI keeps the secret in `secrets.json` in your Kiro home (`~/.kiro/secrets.json` by default). The file is readable only by you and is not encrypted.

#### OAuth properties

| Property | Type | Required | Description |
|----------|------|----------|-------------|
| `oauth.clientId` | String | No | Pre-registered OAuth client ID. When set, Dynamic Client Registration is skipped entirely. In Kiro CLI 3.5.0 or later, `kiro-cli mcp add --name <server> --url <url> --oauth-client-id <id>` writes it; the flag is refused when your organization's registry manages the server's OAuth. |
| `oauth.clientSecret` | String | No | Client secret for servers that require one, read only by Kiro CLI V2 sessions. Only meaningful alongside `clientId`. Kiro IDE and Kiro CLI V3 sessions ignore it: enter the secret in the [IDE](#enter-a-client-secret-in-the-ide) or the [CLI](#enter-a-client-secret-in-the-cli) instead. |
| `oauth.issuer` | String | No | In Kiro CLI 3.9.0 or later, the issuer URL of the authorization server for this MCP server: an HTTPS URL, or HTTP on a loopback host. The browser sign-in, including the browser fallback when `oauth.mode` is `auto`, signs in only through this server, and Kiro sends a stored client secret only to it. Organization sign-in does not use it. |
| `oauth.redirectUri` | String | No | Custom loopback redirect URI for the OAuth callback. See [redirect URI formats](#redirect-uri-formats) below. |
| `oauth.clientMetadataUrl` | String | No | HTTPS URL of a hosted Client ID Metadata Document. When set, Kiro authenticates as that URL instead of registering a client. See [Client ID Metadata Documents](#client-id-metadata-documents-cimd) below. |
| `oauth.oauthScopes` | Array | No | OAuth scopes to request from the authorization server. See [Scopes](#scopes) for which value Kiro uses when top-level `oauthScopes` is also set. |
| `oauth.mode` | String | No | How Kiro IDE (1.4.236 or later) or a Kiro CLI V3 session (3.5.0 or later) gets the server's token: `browser` (default), `enterprise`, or `auto`. See [Organization sign-in](#organization-sign-in). A Kiro CLI V3 session also accepts `client-credentials`; see [Sign in as a service client](#sign-in-as-a-service-client). Kiro CLI V2 sessions ignore it. |

#### How it works

- **No `clientId` or `clientMetadataUrl` set** - Kiro attempts Dynamic Client Registration with the server. If DCR fails, it falls back to a default client configuration. In Kiro CLI 3.2.0 or later and Kiro IDE 1.4.178 or later, when the authorization server supports Client ID Metadata Documents and offers no registration endpoint, Kiro signs in with its own hosted document instead. See [Client ID Metadata Documents](#client-id-metadata-documents-cimd) below.
- **`clientId` set (without `clientSecret`)** - Kiro skips DCR and authenticates as a public OAuth client using your registered client ID.
- **`clientId` and `clientSecret` both set (Kiro CLI V2 sessions only)** - Kiro skips DCR and authenticates as a confidential client, sending the secret to the token endpoint. This is required for servers like Figma that issue tokens only to confidential clients.
- **`clientId` set and a secret entered in the IDE or the CLI** - Kiro authenticates as a confidential client with the secret you entered through **Set OAuth Client Secret...** in the IDE or `/mcp` in a Kiro CLI V3 session. See [Enter a client secret in the IDE](#enter-a-client-secret-in-the-ide) and [Enter a client secret in the CLI](#enter-a-client-secret-in-the-cli).
- **`clientMetadataUrl` set (without `clientId`)** - Kiro skips DCR and presents the metadata document URL as its client identity, when the authorization server supports it. See [Client ID Metadata Documents](#client-id-metadata-documents-cimd) below.

If you bring your own identity provider, your MCP server must serve authorization-server metadata at the RFC 8414 well-known URL and validate Bearer tokens against the provider's JWKS. For an issuer without a path such as `https://auth.example.com`, metadata lives at `https://auth.example.com/.well-known/oauth-authorization-server`. For a path-bearing issuer such as `https://auth.example.com/tenant1`, the well-known suffix is inserted before the path, giving `https://auth.example.com/.well-known/oauth-authorization-server/tenant1`.

#### Redirect URI formats

The `redirectUri` field accepts several formats. The host must be `127.0.0.1` or `localhost`, and the scheme must be `http` (the callback is served by a local loopback server).

| Format | Example | Description |
|--------|---------|-------------|
| Full URL | `http://localhost:7778/oauth/callback` | Pin the port and path to match a pre-registered app |
| Host and port | `127.0.0.1:7778` | Pin the port; path defaults to `/oauth/callback` |
| Port only | `:7778` | Pin the port on `127.0.0.1`; path defaults to `/oauth/callback` |
| Omitted | *(not set)* | OS assigns a random available port on `localhost`. The path is `/oauth/callback` |

**ℹ️ Info:** Kiro IDE 1.4.215 through 1.5.37 and Kiro CLI 3.5.0 and 3.6.0 use `/kiro-mcp/oauth/callback` instead when Kiro signs in for you. To use a provider that accepts only `/oauth/callback`, update to Kiro IDE 1.5.44 or Kiro CLI 3.6.1 or later.

Use a full URL with a custom path when your OAuth app has a pre-registered redirect URI that includes a specific callback path. Whatever you configure is the exact `redirect_uri` Kiro sends and the only endpoint its local server answers, so register the same value with your provider - including the host spelling, since `localhost` and `127.0.0.1` are not interchangeable to most authorization servers.

When you set none of `clientId`, `clientMetadataUrl`, or `redirectUri`, Kiro arranges the sign-in itself through Dynamic Client Registration or its own hosted Client ID Metadata Document. The callback uses `/oauth/callback`, and Kiro's local server answers only that path. In Kiro CLI 3.6.1 or later, a server you signed in to with Kiro CLI 3.5.0 or 3.6.0 uses an earlier stored sign-in if one exists; otherwise Kiro asks you to sign in once. In Kiro IDE 1.4.215 or later, a client that an earlier version registered through Dynamic Client Registration is registered again at the next browser sign-in it needs; token refresh keeps working in the meantime.

A `redirectUri` Kiro cannot serve is reported as a configuration error on the server rather than ignored: the port must be present and between 1 and 65535, the host must be `127.0.0.1` or `localhost`, the scheme must be `http`, and the value cannot carry a query string or fragment.

#### Client ID Metadata Documents (CIMD)

If you host a [Client ID Metadata Document](https://datatracker.ietf.org/doc/html/draft-ietf-oauth-client-id-metadata-document), set `oauth.clientMetadataUrl` to its HTTPS URL. Instead of registering a client through DCR, Kiro presents that URL as its client identity, and the authorization server fetches your document to learn the client's metadata. This works only when the authorization server advertises `client_id_metadata_document_supported`; otherwise Kiro falls back to DCR.

```json
{
  "mcpServers": {
    "enterprise-server": {
      "url": "https://mcp.example.com/mcp",
      "oauth": {
        "clientMetadataUrl": "https://apps.example.com/kiro-client.json",
        "redirectUri": "http://127.0.0.1:8080/oauth/callback"
      }
    }
  }
}
```

**⚠️ Warning:** Pair `clientMetadataUrl` with a pinned `oauth.redirectUri`. Under CIMD, the authorization server validates the callback against the `redirect_uris` listed in your hosted document, not against the request. Because Kiro assigns a random loopback port by default, an unpinned callback is rejected on every connect. Pin the port (and path) to a value your document lists - see [redirect URI formats](#redirect-uri-formats) above.

Do not set both `clientMetadataUrl` and `clientId`. When a `clientId` is present, Kiro uses it and never consults `clientMetadataUrl`.

In Kiro CLI 3.2.0 or later and Kiro IDE 1.4.178 or later, you need no `oauth` block for a server whose authorization server supports Client ID Metadata Documents and offers no registration endpoint, such as Tableau's hosted MCP. Kiro signs in with its own hosted document, `https://kiro.dev/oauth/client-metadata.json`, and the callback uses `/oauth/callback`. The document lists that path and the older `/kiro-mcp/oauth/callback` on `localhost` and `127.0.0.1`, with no port: `http://localhost/kiro-mcp/oauth/callback`, `http://127.0.0.1/kiro-mcp/oauth/callback`, `http://localhost/oauth/callback`, and `http://127.0.0.1/oauth/callback`. This works only when the authorization server accepts any port on a `localhost` callback. A server that matches ports exactly rejects the random port Kiro's callback uses. A server that offers Dynamic Client Registration keeps using it, and a configured `clientId` or `clientMetadataUrl` still takes priority.

#### Scopes

You can specify OAuth scopes in two places:

```json
{
  "mcpServers": {
    "server": {
      "url": "https://mcp.example.com",
      "oauthScopes": ["openid", "email"],
      "oauth": {
        "clientId": "my-id",
        "oauthScopes": ["read:data", "write:data"]
      }
    }
  }
}
```

Which value Kiro uses when both are set depends on the client. In Kiro CLI V2 sessions, `oauth.oauthScopes` takes priority. In Kiro CLI V3 sessions in Kiro CLI 3.4.0 or later, and in Kiro IDE 1.4.215 or later, top-level `oauthScopes` takes priority. Kiro reads `oauth.oauthScopes`, then `oauth.scopes`, only when top-level `oauthScopes` is not set. In Kiro CLI V3 before 3.4.0, Kiro ignored the nested value. To request the same scopes across clients and versions, set only one of the two. In the IDE, Kiro asks for the configured scopes even when the server names different scopes in its metadata or in its sign-in challenge. To confirm which value applied, connect the server and check the `scope` parameter in the authorization URL Kiro opens. When neither is specified, Kiro requests a default set of scopes (`openid`, `email`, `profile`, `offline_access`).

### Mid-session token refresh

When an OAuth token expires during a session and no refresh token is available, Kiro automatically triggers a new browser-based authentication flow. You don't need to restart your session - the re-authentication happens transparently and the MCP server reconnects with the new token. In the IDE, a warning indicator and **Re-authenticate** button appear in the MCP panel when a token expires.

This is particularly useful for identity providers that issue short-lived tokens without refresh tokens.

### Managing credentials (CLI)

When automatic refresh isn't sufficient - for example, if a token was revoked or you need to switch accounts - you can manage OAuth credentials manually in the CLI:

| Command | Keyboard shortcut | Description |
|---------|-------------------|-------------|
| `/mcp auth` | `^A` | Force re-authentication when a token is expired or invalid |
| `/mcp cancel-auth` | `^X` | Abort a pending auth flow stuck waiting for browser confirmation |
| `/mcp logout` | `^R` | Remove stored credentials for a server |
| None | `^T` | Add, replace, or remove the server's OAuth client secret. See [Enter a client secret in the CLI](#enter-a-client-secret-in-the-cli) |

Keyboard shortcuts are available in the MCP panel status view. See [Slash Commands](https://kiro.dev/docs/reference/slash-commands.md#mcp-auth) for full usage details.

### Organization sign-in

In Kiro IDE 1.4.236 or later and Kiro CLI 3.5.0 or later, Kiro can let eligible HTTP MCP servers share one sign-in through your organization's identity provider instead of signing in to each server separately. Kiro CLI V2 sessions ignore `identityProvider` and `oauth.mode`.

#### Before you begin

- **Administrator:** Register Kiro at the identity provider. Give users its issuer URL and client ID, and tell them whether the organization's MCP registry manages the server.
- **User:** Store the supplied provider details, mark each unmanaged server that should use them, then sign in from the MCP Servers view in Kiro IDE or from `/mcp` in Kiro CLI V3.
- **Registry-managed server:** Do not set `oauth.mode` or pass `--oauth-mode` or `--oauth-client-id`. The registry supplies its OAuth configuration.

#### Choose a sign-in mode

Each HTTP server chooses how Kiro gets its token with `oauth.mode`:

| Mode | What it does | Opens a browser |
|------|--------------|-----------------|
| `browser` (default) | Signs in to that server in a browser, as described above | Yes |
| `enterprise` | Uses only the organization sign-in. Fails until an `identityProvider` is set up | No |
| `auto` | Uses the organization sign-in when the server supports it, and a browser sign-in for that server otherwise | Only as a fallback |

Prefer `enterprise` when your administrator confirms the server accepts your organization's sign-in and you want no per-server browser prompt. Prefer `auto` when you are not sure whether the server accepts it, or you keep one configuration for servers that do and servers that do not. Prefer `browser` for a server outside your organization.

#### Set up the organization sign-in

Kiro IDE and Kiro CLI read the same user-level `~/.kiro/settings/mcp.json`, so a setup made in one works in the other.

    IDE
    CLI

1. Open the user MCP configuration. Run **Open User MCP Config (JSON)** from the Command Palette. A server that needs the organization sign-in before one is set up shows **No organization sign-in set up** in the MCP Servers view, with an **Open MCP Config** button that opens the same file.

2. Add a top-level `identityProvider` block with the issuer URL and client ID from your administrator, and set `oauth.mode` on each unmanaged server that should use it. For a registry-managed server, skip `oauth.mode`; the registry supplies its OAuth configuration.

   ```json
   ,
     "mcpServers": 
       }
     }
   }
   ```

   Save the file. Kiro reloads it without a restart (see [Hot-reload](#hot-reload)).

3. Sign in once. Open the MCP Servers view in the Kiro panel. On the **Organization sign-in** row, select **Sign in**, then finish signing in in your browser. Servers in `enterprise` or `auto` mode stay disconnected until you sign in.

4. Verify. After you sign in, the **Organization sign-in** row reads `<name> · Signed in`, with your account when the provider reports one. Each server that uses it reads `Connected · via <name>` with its tool count. If the `identityProvider` block is invalid, the row reads **Invalid setting**; hover over it for the reason, or select it to open the file.

To sign out, right-click the **Organization sign-in** row and select **Sign out of organization for MCP**. To stop using the organization sign-in, delete the `identityProvider` block from `~/.kiro/settings/mcp.json`. Servers in `enterprise` mode then fail until it is set up again.

1. Store your identity provider. The command writes a top-level `identityProvider` block to the user-level `~/.kiro/settings/mcp.json`; it never writes a workspace file, and it does not sign in or connect any server.

   ```bash
   kiro-cli mcp idp setup --issuer https://idp.example.com --client-id <client-id>
   ```

   Add `--name <name>` to change the name shown in `/mcp` (it defaults to the issuer's host), and `--authorization-endpoint <url>` and `--token-endpoint <url>` for a provider without discovery metadata. Every URL must use `https`; `http` is accepted only for a loopback URL on `localhost`, `127.0.0.1`, or `[::1]`. To replace a different existing block, add `--force`. On success the command prints `Set the organization sign-in for MCP servers in <path>`.

2. Mark each server that should use it. The complete command for a custom HTTP server names the server and its URL:

   ```bash
   kiro-cli mcp add --name <server> --url https://mcp.example.com/mcp --oauth-mode enterprise --scope global
   ```

   Use `--agent <agent>` in place of `--scope` to add the server to one agent. `--oauth-mode` requires `--url`. You can also edit the file directly, as shown in the IDE tab.

3. Sign in once. Start a V3 session, type `/mcp`, and press `Enter` on the `org sign-in` row. Kiro shows the sign-in URL and copies it to your clipboard. Servers in `enterprise` or `auto` mode stay disconnected until you sign in. See [`/mcp`](https://kiro.dev/docs/reference/slash-commands.md#mcp) for the row's states and keys.

4. Verify. Run `kiro-cli mcp idp show`; it prints the stored `issuer`, `clientId`, and any optional fields. In the V3 session, `/mcp` lists the `org sign-in` row first; after you sign in it reads `signed in`, and each server that uses it shows `via <provider>` after its tool count, for example `3 tools · via idp.example.com`.

To stop using the organization sign-in, run `kiro-cli mcp idp remove`. Servers in `enterprise` mode then fail until it is set up again.

#### `identityProvider` properties

| Property | Type | Required | Description |
|----------|------|----------|-------------|
| `issuer` | String | Yes | Your identity provider's issuer URL. Must use `https`, or `http` only for a loopback URL on `localhost`, `127.0.0.1`, or `[::1]` |
| `clientId` | String | Yes | The client ID your administrator registered for Kiro at that provider |
| `name` | String | No | Display name shown in the MCP Servers view and in `/mcp`. Defaults to the issuer's host |
| `authorizationEndpoint` | String | No | Authorization endpoint, for a provider without discovery metadata. Same URL rule as `issuer` |
| `tokenEndpoint` | String | No | Token endpoint, for a provider without discovery metadata. Same URL rule as `issuer` |

Kiro reads `identityProvider` only from the user-level `~/.kiro/settings/mcp.json`. A copy in a workspace `mcp.json` is ignored; in Kiro CLI, the `/mcp` row reports why.

#### Security and trust

- The organization sign-in sends your ID token and the provider's refresh token to the issuer and endpoints you configured, which is why every URL must use `https`. The one exception is `http` to your own machine: a loopback URL on `localhost`, `127.0.0.1`, or `[::1]`.
- A server in `enterprise` mode never opens a browser. Until an `identityProvider` is set up, it fails with `No identity provider is available for enterprise sign-in.`
- Setup grants nothing by itself. Access is your organization's and the server's decision, and Kiro does not re-check on its own. In Kiro IDE, a server your organization has not granted reads **Not granted by your organization**; after an administrator grants access, select **Check access again** on that row. In Kiro CLI, the server shows the organization's reason in `/mcp`; press `Enter` on it after an administrator grants access.
- Signing out from the **Organization sign-in** row in Kiro IDE or the `org sign-in` row in Kiro CLI makes every server that used it reconnect and ask again.
- When your organization's MCP registry manages a server, its registry entry sets the server's OAuth, and `--oauth-mode`, `--oauth-client-id`, and `--oauth-issuer` are refused for it. See [OAuth for remote registry servers](https://kiro.dev/docs/mcp/registry.md#oauth-for-remote-registry-servers).

### Sign in as a service client

In Kiro CLI 3.10.1 or later, a local V3 session can connect to an HTTP MCP server as a client, with no user and no browser, through the OAuth client credentials grant. Use it when the server's owner issued a client ID and secret for a service rather than a person. Kiro CLI V2 sessions ignore this mode.

1. Get three values from the server's owner: the client ID, the issuer URL of the server's authorization server, and the client secret.

2. Add the server with the client ID and issuer:

   ```bash
   kiro-cli mcp add --name reports --url https://mcp.example.com/mcp \
     --oauth-mode client-credentials --oauth-client-id reports-client \
     --oauth-issuer https://auth.example.com --scope global
   ```

   The command writes `oauth.mode`, `oauth.clientId`, and `oauth.issuer` to the server's entry. It never takes the client secret and never writes one to the file. It refuses, before writing anything, a client ID or issuer that is missing or blank, or an issuer that does not use `https` (or `http` on your own machine) or that carries a user name, password, query, or fragment.

3. Start a local V3 session and run `/mcp`. The server's row reads **Needs the OAuth client secret**. Press `Enter` on it, and enter the client secret as described in [Enter a client secret in the CLI](#enter-a-client-secret-in-the-cli).

4. Verify. The server connects once the secret is stored, and its row in `/mcp` shows its tool count. If the row reads **Stored client secret refused**, press `Enter` on it to replace the secret. If the connection fails without asking for a secret, check that `--oauth-issuer` matches the authorization server the MCP server names.

Kiro connects only when the MCP server names the same authorization server as `oauth.issuer`, and it sends the secret only to that server. It requests a new token when the current one is about to expire or the MCP server rejects it. Kiro does not support `private_key_jwt` client authentication.

## Hot-reload

Agent and MCP configurations hot-reload when you save changes on disk. A file watcher monitors `.kiro/agents` directories and `mcp.json` files, reconciling the running servers and agent state without restarting your session or losing conversation context.

This applies to:

- Editing an existing agent config or `mcp.json`
- Adding or removing an agent file
- Adding, removing, or editing MCP server entries

How reconciliation works:

- **Only changed servers restart** - if you add, remove, or edit a server entry, only the affected servers are stopped or started. Unchanged servers continue running.
- **Order-independent config diff** - reordering environment variables or JSON keys does not count as a change and won't trigger a restart.
- **Session-injected servers preserved** - servers added mid-session via `/mcp add` are re-merged during reconciliation.

No command is required to trigger a reload. Save the file and the change takes effect at the next idle boundary (between turns).

## Disabling servers and tools

To temporarily disable an MCP server without removing its configuration, set `disabled` to `true`:

```json
{
  "mcpServers": {
    "server-name": {
      "disabled": true
    }
  }
}
```

To keep a server active but prevent an agent from using specific tools, use `disabledTools`:

```json
{
  "mcpServers": {
    "server-name": {
      "disabledTools": ["delete_file", "execute_command"]
    }
  }
}
```

## MCP registry (enterprise)

For enterprise teams using IAM Identity Center, MCP server access can be centrally controlled through an MCP registry. See the [MCP Registry](https://kiro.dev/docs/mcp/registry.md) page for details.

## Troubleshooting configuration

1. **Validate JSON syntax**
   - Ensure your JSON is valid with no syntax errors
   - In Kiro IDE 1.5.49 or later, a syntax error names its line and column, so go to that position first. The message does not include the file's contents
   - Check for missing commas, quotes, or brackets
   - Use a JSON validator or linter

2. **Verify command paths**
   - Make sure the command specified exists in your PATH
   - Try running the command directly in your terminal

3. **Check environment variables**
   - Verify that all required environment variables are set
   - Check for typos in environment variable names

4. **OAuth issuer mismatch**
   - If an OAuth-protected server fails to connect, the authorization server URL your MCP server advertises may not exactly match the `issuer` value in the authorization-server metadata.
   - Fetch `/.well-known/oauth-protected-resource` from your MCP server. Note the URL in `authorization_servers[0]`.
   - Fetch the authorization-server metadata for that issuer URL. Per RFC 8414, for an issuer without a path (e.g. `https://auth.example.com`) the metadata endpoint is `https://auth.example.com/.well-known/oauth-authorization-server`; for a path-bearing issuer (e.g. `https://auth.example.com/tenant1`) it is `https://auth.example.com/.well-known/oauth-authorization-server/tenant1`. Compare the returned `issuer` field against `authorization_servers[0]` character-for-character: scheme, host, port, path, and trailing slash must be identical. For example, `https://auth.example.com` and `https://auth.example.com/` are treated as different issuers.
   - Correct whichever metadata source has the wrong value. Do not add client-side normalization or bypasses.

5. **Pass arguments to Kiro CLI V2 stdio servers on Windows**
   
   - In Kiro CLI V2 sessions, arguments pass unchanged when a command resolves on `PATH` to an `.exe`, `.com`, `.bat`, or `.cmd` file.
   - Other commands, and servers whose `env` sets `PATHEXT`, still launch through `cmd.exe`.
   - Directly resolved servers do not run the `cmd.exe` AutoRun hook. If AutoRun sets `PATH`, add that value to the server's `env` configuration instead.
   - An argument containing a line break causes a `.bat` or `.cmd` launch to fail instead of truncating the argument.

6. **Review configuration loading**
   - Check which configuration files are being loaded and their priority:

    ```bash
    # Check workspace config
    cat .kiro/settings/mcp.json

    # Check user config
    cat ~/.kiro/settings/mcp.json
    ```

## Security considerations

When configuring MCP servers, follow these security best practices:

- Use environment variable references (e.g., `$`) instead of hardcoding sensitive values
- Never commit configuration files with credentials to version control
- Only connect to trusted remote servers
- Review tool permissions before adding them to `autoApprove`
- Use `disabledTools` to restrict access to dangerous operations

For comprehensive security guidance, see the [MCP Security Best Practices](https://kiro.dev/docs/mcp/security.md) page.

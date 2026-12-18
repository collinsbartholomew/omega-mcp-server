<!-- Vendored 2026-12-17 from https://kiro.dev/docs/mcp as the page's published Markdown twin (.md). sha256 of that Markdown: cce173641389559ce789cd4c146a560036b8ce237d25aca907547f87c3f6c946 -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Model Context Protocol (MCP)

> Model Context Protocol (MCP) extends Kiro's capabilities by connecting to specialized servers that provide additional tools and context. This guide helps you set up, configure, and use MCP servers with Kiro.

Model Context Protocol (MCP) extends Kiro's capabilities by connecting to specialized servers that provide additional tools and context. This guide helps you set up, configure, and use MCP servers with Kiro across all surfaces.

| Capability | IDE | CLI | Web | Mobile |
|------------|:---:|:---:|:---:|:------:|
| Local (stdio) MCP servers | ✓ | ✓ | ✓ | ✓ |
| Remote (HTTP/SSE) MCP servers | ✓ | ✓ | ✓ | ✓ |
| OAuth sign-in for remote MCP servers | ✓ | ✓ | Powers only | Powers only |
| MCP config file (JSON) | ✓ | ✓ | ✓ | ✓ |
| Server-provided prompts and resources | ✓ | ✓ | ✓ | — |

In Kiro Web and in sessions you start from Kiro Mobile, remote MCP servers connect with a URL and optional headers, such as an `Authorization` header that uses a [secret](https://kiro.dev/docs/web/sandbox/environment-variables.md). The `oauth` settings in `mcp.json` aren't used. To connect a service that needs an OAuth sign-in, install its [Power](https://kiro.dev/docs/web/sandbox/mcp.md#power-authentication-oauth) and select **Authorize**. Kiro Mobile has no `#` mention menu, so it can't insert server-provided prompts or resources.

## What is MCP?

MCP is a protocol that allows Kiro to communicate with external servers to access specialized tools, prompts, and resources. For example, the AWS Documentation MCP server provides tools to search, read, and get recommendations from AWS documentation directly within Kiro.

With MCP, you can:

- Access specialized knowledge bases and documentation
- Integrate with external services and APIs
- Extend Kiro's capabilities with domain-specific tools
- Use server-provided prompt templates and resource templates via the `#` mention system in chat
- Respond to server elicitation requests when tools need additional input during execution
- Create custom tools for your specific workflows

## Setting up MCP

### Prerequisites

Before using MCP, make sure you have:

1. The latest version of Kiro installed
2. Any specific prerequisites for the MCP servers you want to use (listed in each server's documentation)

### Adding an MCP server

    IDE
    CLI
    Web

### Open the MCP configuration

Open the command palette (`Cmd + Shift + P` on Mac, `Ctrl + Shift + P` on Windows/Linux) and search for **Kiro: Open workspace MCP config (JSON)** or **Kiro: Open user MCP config (JSON)**.

        Alternatively, open the Kiro panel and select the **Open MCP Config** icon.

      
### Add your server configuration

```json
        
          }
        }
        ```

      
### Save and verify

Save the config file (`Cmd+S`). Servers reconnect automatically. Check the MCP servers tab in the Kiro panel to confirm the server is connected.

### Add a server via the command line

```bash
        kiro-cli mcp add \
          --name "fetch" \
          --scope global \
          --command "uvx" \
          --args "mcp-server-fetch"
        ```

      
### Or edit the config file directly

Edit `~/.kiro/settings/mcp.json` (global) or `.kiro/settings/mcp.json` (workspace):

        ```json
        
          }
        }
        ```

      
### Verify the server is loaded

In an interactive session, use the `/mcp` slash command to see loaded servers:

        ```bash
        /mcp
        ```

    Kiro Web loads local MCP servers from `.kiro/settings/mcp.json` in your repository. Use the same JSON structure shown in the IDE and CLI examples, configure servers from **Agent Config > Powers & MCP**, or upload your personal `~/.kiro/settings/mcp.json` to [cloud configuration](https://kiro.dev/docs/web/cloud-configuration.md). See [Powers and MCP](https://kiro.dev/docs/web/sandbox/mcp.md) for detailed Web instructions.

    
      
### Open Settings

Go to [Agent Config > Powers & MCP](https://app.kiro.dev/settings/powers).

      
### Add a server

Under **MCP server settings**, click **Add server**. Enter the server name, type (HTTP or local), and command or URL.

### Installing from an install link

Some server directories and websites offer one-click install links that use the `kiro://` URL scheme. Opening one of these links doesn't change your setup immediately: Kiro shows a confirmation dialog before anything is written to your configuration. For a local server, the dialog lists the command that will run, its arguments, its environment variables with their values, and its working directory. For a remote server, it lists the URL and the names of any headers.

In Kiro IDE 1.5.49 or later, select **Install** when the dialog shows the whole configuration. If the configuration is too long for the dialog, or carries header values, the dialog offers only **Review Full Config**. That opens a read-only editor that shows every value in full. Those values can include API keys or tokens, so review them where others cannot see your screen. To add the server from there, select **Install MCP Server** in the editor toolbar and confirm. Cancel at any point to leave your configuration unchanged.

**⚠️ Warning:** Only install MCP servers from sources you trust. See [Security best practices](https://kiro.dev/docs/mcp/security.md) for guidance on evaluating servers before installing them.

### Agent configuration

You can also define MCP servers directly in an agent's configuration file. The `mcpServers` field specifies which MCP servers the agent has access to:

```json
{
  "name": "myagent",
  "description": "My special agent",
  "mcpServers": {
    "fetch": {
      "command": "fetch3.1",
      "args": []
    }
  },
  "includeMcpJson": false
}
```

The `includeMcpJson` field determines whether to include MCP servers defined in workspace and user-level configuration files. When set to `true`, the agent has access to all MCP servers defined in user and workspace-level configurations in addition to those defined in the agent's `mcpServers` field.

## Troubleshooting

### Checking MCP logs

    IDE
    CLI

    1. Open the Kiro panel
    2. Select the Output tab
    3. Choose "Kiro - MCP Logs" from the dropdown

    Use the `/mcp` slash command to check server status. Review terminal output for connection errors when starting a session.

### Common issues and solutions

| Issue | Solution |
|-------|----------|
| Connection failures | Verify prerequisites are installed correctly |
| Permission errors | Check that tokens and API keys are valid |
| Tool not responding | Review MCP logs for specific error messages |
| Configuration not loading | Validate JSON syntax and save the config file |

### Tool validation errors

If you see "The following tools have been excluded due to validation errors", the tool fails one of these requirements:
- Tool name exceeds 64 characters (including server prefix)
- Tool name contains invalid characters (must match `^[a-zA-Z][a-zA-Z0-9_]*$`)
- Tool description is empty

Contact the MCP server maintainer to fix the tool specification.

### Large description warnings

If you see "The following tools have large descriptions which may impact agent performance", a tool description exceeds 10,000 characters. The tool still works but may slow down responses. Consider asking the server maintainer to shorten the description.

## Additional resources

- [Official MCP Documentation](https://modelcontextprotocol.io/introduction)

## Next steps

- **[Configuration](https://kiro.dev/docs/mcp/configuration.md)** - Detailed configuration options and file structure
- **[MCP server directory](https://kiro.dev/mcp)** - Browse curated MCP servers and add them to Kiro
- **[Share MCP servers](https://kiro.dev/docs/mcp/share.md)** - Create install links and an Add to Kiro badge for your server
- **[Tools](https://kiro.dev/docs/mcp/usage.md)** - Learn how to use MCP tools effectively
- **[Best practices](https://kiro.dev/docs/mcp/security.md)** - Security best practices for MCP usage

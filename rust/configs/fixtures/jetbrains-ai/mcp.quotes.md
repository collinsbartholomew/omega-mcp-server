# Model Context Protocol (MCP) — vendored excerpts (JetBrains AI Assistant help)

Upstream page: https://www.jetbrains.com/help/ai-assistant/mcp.html
Fetched 2026-12-17 from the live page; page revision date in the page footer: 14 August 2026.
sha256 of the raw upstream HTML: c09c71186daad4e667716f766aa38461dae5d63b2ce2e7b88215201f380d85d8
Kept: the page preamble, "Connect to an MCP server" and its subsections (incl. the JSON
configuration examples), the "Supported tools" catalogue heading and its "Universal tools"
subsection, plus grep windows for the individual tool names the corpus cites. Dropped:
"Use your IDE as an MCP server" (the IDE-as-server surface, not the client-side config the
corpus cites) and the per-language tool catalog subsections (debugger/database/Jupyter/
Rails/…) other than the windows below. Re-fetch the URL and diff to confirm.

Sections below are quoted verbatim from that fetch. Headings are the page's own.

---

## Model Context Protocol (MCP)

AI Assistant can interact with external tools and data sources through the Model Context Protocol (MCP) . By connecting to MCP servers, AI Assistant gains access to a range of tools that significantly extend its capabilities.
 If your organization manages AI centrally through JetBrains IDE Services or JetBrains Central, an administrator can preconfigure the MCP servers available to you and control whether you can add your own. As a result, some MCP servers might already be set up, and you might not be able to connect additional servers.
 For details, refer to the JetBrains IDE Services or JetBrains Central documentation.
 Supported transport mechanisms AI Assistant supports the following transport mechanisms for connecting to MCP servers:
 Standard input/output (STDIO) – AI Assistant launches the MCP server as a subprocess and exchanges data through standard input and output. This transport is typically used for local MCP servers.
 Streamable HTTP – AI Assistant connects to an MCP server over HTTP using the Streamable HTTP transport defined in the Model Context Protocol specification. This transport allows communication with local or remote MCP servers through a single HTTP endpoint and supports both request/response and streaming interactions.
 AI Assistant also supports the SSE transport mechanism for legacy MCP servers.
 Where to get an MCP server There are many MCP-compatible servers available, depending on your use case and setup. As a starting point, you can explore the reference servers provided in the official MCP repository , which includes examples, usage instructions, and configuration details.
 What is needed to connect to an MCP server To connect AI Assistant to an MCP server, you need a JSON configuration that defines the command and arguments for starting the server. The exact configuration depends on the specific MCP server. In most cases, the server's developers will provide a recommended configuration you can get and use.

## Connect to an MCP server

To connect to an MCP server:
 Go to Settings | Tools | AI Assistant | Model Context Protocol (MCP) .
 Alternatively, you can open the screen with the MCP settings by typing / in the chat and selecting the Add Command option.
 On the Model Context Protocol (MCP) settings page, click Add to add a new MCP server configuration.
 Alternatively, if you use Claude Desktop and already have an MCP server configuration, you can reuse it. To do this, click Import from Claude . All configured MCP servers will be added to the table. 
 In the New MCP Server dialog, select how you want to connect to the MCP server and provide a JSON configuration: 
 JSON configuration – provide a JSON snippet with the parameters required to start the MCP server. The configuration needs to follow this format:
 {
 "mcpServers": {
 "yourServerName": {
 "command": "path-or-command-to-start-server",
 "args": [
 "optional-arguments-passed-to-server"
 ]
 }
 }
 }
 Working directory – specify the path to the folder from which the server is launched. This allows you to use relative paths in arguments instead of absolute paths.
 Server level – specify whether the configured server should be available globally or only in the current project.
 JSON configuration – provide a JSON snippet with the parameters required to start the MCP server. The configuration needs to follow this format:
 {
 "mcpServers": {
 "yourServerName": {
 "url": "https://example.com/mcp"
 }
 }
 }
 Server level – specify whether the configured server should be available globally or only in the current project.
 For examples of JSON configurations, refer to JSON configuration examples .
 Click OK . The MCP server will appear in the list.
 Click Apply . This will start the configured server and establish a connection to it. You can monitor the status of your connection in the Status column.
 If you want to automatically start newly added MCP servers or servers whose configuration was changed, enable the Automatically enable new and changed MCP servers setting.
 As a result, the tools provided by the MCP server become available to AI Assistant. It can trigger them automatically when processing your request, or you can invoke them manually by typing the appropriate / command in the chat:

## Review available tools

Once the connection to the MCP server is successfully established, you can review the list of available tools by clicking the icon in the Status column.

## Change the server level

If you want to change the level at which the MCP server is available, click the buton in the Level column, and select whether the setup should be available globally or only in the current project.

## Stop the MCP server

To stop the MCP server: 
 Deselect the checkbox for the MCP server you want to stop.
 Click Apply .

## Reconnect to the MCP server

To reconnect to the MCP server:
 Select the server you want to reconnect to.
 Click the Reconnect button.

## Get MCP server logs

For debugging purposes, you might want to review the logs of the spawned MCP server. To do this:
 In the main menu, go to Help and select Show Log in Explorer on Windows or Show Log in Finder on macOS. This opens the logs directory.
 Locate the mcp folder and open it. This folder contains the logs for each configured MCP server.

## JSON configuration examples

This section provides example configurations for connecting AI Assistant to an MCP server, depending on how the server is hosted. It covers locally installed servers, NPX-based setups, Docker-based environments, and remote servers.
 Local installation If the MCP server is installed on your machine, you can connect to it by running the server executable along with any required arguments. A template for such a configuration would look like this:
 {
 "mcpServers": {
 "yourServerName": {
 "command": "command-to-run-server",
 "args": [
 "path-to-server-executable-or-script",
 "optional-arguments-for-server"
 ]
 }
 }
 }
 The command is the executable or script that launches the MCP server. This could be node , a direct path to an executable file, or another command appropriate for launching the server.
 The args list contains arguments passed to the server on startup, such as the path to the server script or configuration options.
 For example, if you use the Filesystem MCP server , your configuration may look like this:
 {
 "mcpServers": {
 "filesystem": {
 "command": "node",
 "args": [
 "/Users/JohnDoe/IdeaProjects/servers/src/filesystem/dist/index.js",
 "/Users/JohnDoe/Desktop"
 ]
 }
 }
 }
 Here, the node command runs the server script. The first argument specifies the path to the server script, and the second argument tells the server which directory it is allowed to operate in.
 Using NPX If the MCP server is not installed locally, you can use npx to download and run it on demand. A template for such a configuration would look like this:
 {
 "mcpServers": {
 "yourServerName": {
 "command": "npx",
 "args": [
 "-y",
 "npm-package-name",
 "optional-arguments-for-server"
 ]
 }
 }
 }
 The command is set to npx , which runs a package from the npm registry without installing it globally.
 The args list includes: 
 -y – to automatically confirm prompts that may appear when running the package for the first time,
 the name of the npm package that provides the MCP server,
 any additional arguments passed to the server, such as file paths or configuration options.
 For example, if you use the Filesystem MCP server , your configuration may look like this:
 {
 "mcpServers": {
 "filesystem": {
 "command": "npx",
 "args": [
 "-y",
 "@modelcontextprotocol/server-filesystem",
 "/Users/JohnDoe/Desktop"
 ]
 }
 }
 }
 Here, the npx command runs the @modelcontextprotocol/server-filesystem package. The path provided in the arguments tells the server which directory it is allowed to operate in.
 Using Docker You can run the MCP server in an isolated environment using Docker. This starts the server inside a container and mounts local folders into it so the server can access them. A template for such a configuration would look like this:
 {
 "mcpServers": {
 "yourServerName": {
 "command": "docker",
 "args": [
 "run",
 "-i",
 "--rm",
 "--mount", "type=bind,src=/local/path,dst=/container/path",
 "docker-image-name",
 "/container/path"
 ]
 }
 }
 }
 The command is set to docker , which starts the MCP server inside a container based on the specified Docker image.
 The args list includes: 
 run – to start a new container,
 -i – to keep the container interactive so the IDE can communicate with it,
 --rm – to automatically remove the container after use,
 one or more --mount options – to bind local folders ( src ) to container paths ( dst ),
 the Docker image name that provides the MCP server,
 the final argument that tells the server the directory where it is allowed to operate inside the container.
 For example, if you use the Filesystem MCP server , your configuration may look like this:
 {
 "mcpServers": {
 "filesystem": {
 "command": "docker",
 "args": [
 "run",
 "-i",
 "--rm",
 "--mount", "type=bind,src=/Users/JohnDoe/Desktop,dst=/projects/Desktop",
 "--mount", "type=bind,src=/Users/JohnDoe/Documents,dst=/projects/Documents,ro",
 "mcp/filesystem",
 "/projects"
 ]
 }
 }
 }
 Here, the docker command runs the mcp/filesystem image. The local folders /Users/JohnDoe/Desktop and /Users/JohnDoe/Documents are mounted into the container, and the /projects argument tells the server where to operate inside the container.
 Remote servers If the MCP server is hosted remotely and accessible over HTTP, you can connect to it by specifying its URL in the configuration. A template for such a configuration would look like this:
 {
 "mcpServers": {
 "yourServerName": {
 "url": "http://remote-server-address/mcp"
 }
 }
 }
 The url parameter represents the HTTP endpoint of the MCP server. This should point to the base URL that implements the Streamable HTTP transport for the server.
 AI Assistant also supports the SSE transport mechanism. In this case, the configuration needs to follow this format: 
 {
 "mcpServers": {
 "yourServerName": {
 "url": "http://remote-server-address/sse"
 }
 }
 }
 For example, to connect to a remote MCP server, your configuration may look like this:
 {
 "mcpServers": {
 "microsoftdocs": {
 "url": "https://learn.microsoft.com/api/mcp"
 }
 }
 }
 Here, AI Assistant connects to the MCP server over HTTP using the Streamable HTTP transport. The server is managed remotely, and AI Assistant communicates directly with it through the specified URL.

## Supported tools

The MCP Server exposes a set of tools that allow external clients to interact with your IDE and project – for example, to analyze code, modify files, run configurations, or execute terminal commands.
 You can view and manage the full list of available tools in Settings | AI | MCP Server | Exposed Tools . For each tool, select or clear the Enabled checkbox to control whether the tool is exposed to external clients.
 You can also select the Router-only checkbox for a tool. Router-only tools are hidden from the direct MCP tool list and remain available only through the dedicated router tool . This keeps unnecessary tool descriptions out of the tool list and saves context. Use the Enable router-only mode for setting to specify when router-only mode applies, for example, for All agents , or ACP agents only .
 When a tool is available only through the router, describe it in skills or other agent documentation so that agents know when to use it.
 Below you can find the list of tools provided by the MCP server.

## Universal tools

execute_tool Universal tool executor that dynamically invokes a specific IDE MCP tool from a command-line string.
 Parameters: 
 command (required): Command-line string with the tool name and arguments.
 projectPath : The project path. Always provide this value if known to reduce ambiguous calls. If only the current working directory is known, you can use it as the project path.

## Grep windows for the tool names the corpus cites

The page's full tool catalogue is large; these are the verbatim windows around the
first occurrence of each tool name cited by rust/docs/software/jetbrains-ai.

### `xdebug_evaluate_expression`

> …a paused result, call xdebug_get_stack / xdebug_get_frame_values / xdebug_evaluate_expression .
 Status values in the result:
 running : Program is executing…

### `xdebug_get_debugger_status`

> …2"> PAUSE before STEP_* / RESUME .
 Use a current sessionId from xdebug_get_debugger_status or xdebug_start_debugger_session . If a session stops, times out, or disappears, refresh the session list before…

### `xdebug_get_stack`

> …t__item" id="z8cks6u_927"> After RESUME , call xdebug_control_session(action=WAIT_FOR_PAUSE) .
 After a paused result, call xdebug_get_stack / xdebug_get_frame_values / xdebug_evaluate_express…

### `xdebug_get_threads`

> …id="z8cks6u_1135"> Session must be suspended.
 Behavior:
 threadId should come from xdebug_get_threads and matches the debugger thread display name (defaults to active thread).
 Includes frames even when source position is missing ( file /<co…

### `xdebug_get_value_by_path`

> …STEP_*|RESUME) .
 If more detail is needed, inspect related values via xdebug_get_frame_values / xdebug_get_value_by_path .
 Parameters: 
 sessionId : Debug…

### `xdebug_list_breakpoints`

> …/p>
 projectPath : The project path. Always provide this value if known to reduce ambiguous calls. If only the current working directory is known, you can use it as the project path. 
 xdebug_list_breakpoints Lists all breakpoints in the project or in a specific file. Use this tool to see all currently set breakpoints and their properties.
<aside class="prompt" data-type="tip" dat…

### `xdebug_set_breakpoint`

> …">suspendPolicy , hitCount ).
 Next call:
 If no suitable breakpoint exists, call xdebug_set_breakpoint .
 Then continue execution with xdebug_control_session(action=RESUME) and xdebug_control_sessio…

### `xdebug_start_debugger_session`

> …>
 Use a current sessionId from xdebug_get_debugger_status or xdebug_start_debugger_session . If a session stops, times out, or disappears, refresh the session list before the next session-scoped call.
 RESUME does NO…

### `xdebug_get_frame_values`

> …8cks6u_930">xdebug_control_session(action=WAIT_FOR_PAUSE) .
 After a paused result, call xdebug_get_stack / xdebug_get_frame_values / xdebug_evaluate_expression .
 Status values in the result:
<ul class="list _bullet" id=…

### `execute_run_configuration`

> …to reduce ambiguous calls. If only the current working directory is known, you can use it as the project path. 
 Execution tools
 execute_run_configuration Run either an existing run configuration by name or a temporary run configuration created from a code location ( filePath + <code…

### `get_run_configurations`

> …h + line , a line with a runnable method such as main , a test, or another executable entry point will almost always work. If you are unsure which line to use, get_run_configurations can help discover runnable locations in the file. The session will be started, and you can then use other debugger tools to control execution.
 Preconditions:
<ul class="list _bullet" id="z8cks6u_16…


# Configure project rules — vendored excerpts (JetBrains AI Assistant help)

Upstream page: https://www.jetbrains.com/help/ai-assistant/configure-project-rules.html
Fetched 2026-12-17 from the live page; page revision date in the page footer: 27 May 2026.
sha256 of the raw upstream HTML: 9a3ab9888fe5dfaa583009280076b0e5b7ca5b456d78c3d20da589769bf9d162
Kept: whole page. Everything else on the page (navigation, unrelated sections,
footer link lists) was dropped; re-fetch the URL above and diff to confirm.

Sections below are quoted verbatim from that fetch. Headings are the page's own.

---

## Configure project rules

Project rules let you define guidelines that AI&nbsp;Assistant follows in chat mode . For information on configuring agent behavior, refer to the Agent instructions section.
"]}">
 Project-specific rules help AI Assistant better understand your code, preferred tools, and coding conventions. By defining these rules, you can improve the relevance of AI responses and ensure that suggestions align with your project setup.
 By default, project rules are automatically added to each chat session, so AI Assistant adheres to the provided guidelines. You can customize this behavior – for example, apply rules only to specific files, invoke them manually, or let the model decide when to use them.
 To configure project rules:
 Go to Settings | Tools | AI Assistant | Rules . 
 Click New Project Rules File and provide a name for the file. This creates an .aiassistant/rules folder with the .md file in it. 
 Alternatively, you can manually create the .aiassistant/rules folder in the project root and add a .md file there.
 Switch to the created rule file in the editor and select the Rule type . The following types are available: 
 Always – applied automatically to all chat sessions. As a result, AI Assistant will always take the specified guidelines into consideration when providing responses.
 Manually – applied only when explicitly invoked in the chat using @rule: or #rule: , or added via the Add attachment action.
 By model decision – applied when the model considers the rule relevant. You must also provide an Instruction so AI Assistant can understand when the rule should be applied. For example, you can instruct AI Assistant to apply the rule only when you work with Java files.
 By file patterns – applied when a file referenced in the chat matches the specified file pattern (for example, *.kt or src/** ). The pattern must be provided in the Patterns field.
 Off – the rule is inactive and not applied.
 Add the guidelines to the Markdown file. Here is an example of what the file with guidelines may look like:
 # General Code Review Guidelines
 ## Naming
 - Use clear, descriptive names for variables, functions, and classes
 - Avoid single-letter names except for loop indices
 - Follow consistent naming conventions throughout the project
 ## Style
 - Keep line length reasonable (e.g., 100–120 characters)
 - Use consistent indentation and spacing
 - Include comments for complex logic or important decisions
 ## Structure
 - Keep functions short and focused on a single responsibility
 - Avoid deep nesting and long parameter lists
 - Group related code logically
 ## Best Practices
 - Avoid duplicate code
 - Prefer composition over inheritance
 - Handle errors and edge cases gracefully
 ## Documentation
 - Write doc comments for public functions and modules
 - Keep documentation up to date with code changes
 ## Tools
 - Follow project-specific tooling or linters
 - Use version control best practices (e.g., atomic commits, meaningful messages)
 Once configured, AI Assistant will use the rules (if applicable) when providing responses. To check whether the rules were applied, expand the list of attachments at the beginning of the AI Assistant's response:
 27 May 2026
 Model Context Protocol (MCP) Add and customize prompts


# Skills — vendored excerpts (JetBrains AI Assistant help)

Upstream page: https://www.jetbrains.com/help/ai-assistant/agent-skills.html
Fetched 2026-12-17 from the live page; page revision date in the page footer: 07 October 2026.
sha256 of the raw upstream HTML: 9e7c28c4e4ba7a3e9af8b09fbaf805182a488f1f285311f62b38387e441cbe48
Kept: preamble + "Install skills". Everything else on the page (navigation, unrelated sections,
footer link lists) was dropped; re-fetch the URL above and diff to confirm.

Sections below are quoted verbatim from that fetch. Headings are the page's own.

---

## Skills

Skills are reusable units of functionality that extend an agent’s capabilities. Each skill provides a specific ability that the agent can use to perform tasks or handle specific types of requests. By adding skills, you can enable the agent to support a wider range of scenarios without changing its core behavior.
 Currently, skills are supported by the following agents:
 Claude Agent 
 Codex

## Install skills

To use a skill, install it from the list. You can install skills at the following levels:
 IDE – installs a skill into the IDE's internal storage. This makes the skill available across all projects in the current IDE and usable by supported agents.
 The skill is installed to:
 %LOCALAPPDATA%\JetBrains\<product><version>\aia\agents\.agents\skills 
 ~/Library/Caches/JetBrains/<product><version>/aia/agents/.agents/skills 
 ~/.cache/JetBrains/<product><version>/aia/agents/.agents/skills 
 Project – installs a skill into the current project. This makes the skill available only within this project.
 The skill is installed to:
 %USERPROFILE%\<projects-directory>\<project-name>\.agents\skills 
 ~/<projects-directory>/<project-name>/.agents/skills 
 ~/<projects-directory>/<project-name>/.agents/skills 
 Codex (Project) – installs a skill into Codex's project-level configuration. This makes the skill available to Codex within the current project.
 The skill is installed to:
 %USERPROFILE%\<projects-directory>\<project-name>\.codex\skills 
 ~/<projects-directory>/<project-name>/.codex/skills 
 ~/<projects-directory>/<project-name>/.codex/skills 
 Claude Agent (Project) – installs a skill into Claude Agent's project-level configuration. This makes the skill available to Claude Agent within the current project.
 The skill is installed to:
 %USERPROFILE%\<projects-directory>\<project-name>\.claude\skills 
 ~/<projects-directory>/<project-name>/.claude/skills 
 ~/<projects-directory>/<project-name>/.claude/skills 
 Codex (Global) – installs a skill directly into Codex's global configuration on your machine. This makes the skill available to Codex outside the IDE.
 The skill is installed to:
 %USERPROFILE%\.codex\skills 
 ~/.codex/skills 
 ~/.codex/skills 
 Claude Agent (Global) – installs a skill directly into Claude Agent's global configuration on your machine. This makes the skill available to Claude Agent outside the IDE.
 The skill is installed to:
 %USERPROFILE%\.claude\skills 
 ~/.claude/skills 
 ~/.claude/skills 
 To install a skill:
 Select a skill from the list.
 Do one of the following:
 If you want to install the skill on the IDE level, either click the button that appears on hovering over the skill, or click Install in the right pane.
 If you want to install the skill at a specific level, click near the Install button, select Install for , and choose the target level.
 You can install skills to multiple levels if needed.
 After installation, the skill becomes available to the agent. To verify it, click Try in chat .
 Installed skills are marked with tags representing at which level they are installed.


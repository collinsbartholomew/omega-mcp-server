# Chat with AI — vendored excerpts (JetBrains AI Assistant help)

Upstream page: https://www.jetbrains.com/help/ai-assistant/chat-mode.html
Fetched 2026-12-17 from the live page; page revision date in the page footer: 03 August 2026.
sha256 of the raw upstream HTML: 9839af0c6c8e5ec02c2cd4cb8aff734d1cb741a81d109e22f9e637cf667c8bac
Kept: "Add context" and "Manage context size" sections only. Everything else on the page (navigation, unrelated sections,
footer link lists) was dropped; re-fetch the URL above and diff to confirm.

Sections below are quoted verbatim from that fetch. Headings are the page's own.

---

## Chat with AI

In Chat mode, you can ask questions about your code or project, generate code snippets, and work with AI responses directly in the chat.

## Add context

AI Assistant uses context from your project to generate responses. It can collect this context automatically, or you can add it manually.

## Disable codebase mode

By default, AI Assistant automatically gathers relevant context to provide a response. If you prefer to add the context manually, you can disable this behavior. To do this, click and disable the Enable Codebase Mode setting.
 After that, you can add the relevant information manually with the button or using @ references .
 When the Codebase Mode is enabled, context is not gathered from files listed in .gitignore and .aiignore . For more information, refer to Restrict usage of AI Assistant in specific files or folders .

## Add attachments manually

You can add the relevant context manually by clicking the Add attachment button. You can then select the category of attachment, and the item you want to add.
 You can also use the Search field to find elements that can be used as context for your query, as well as certain context-related actions.
 Below you can find detailed instructions on adding specific types of context to your query:
 Add files or folders to context Adding files and folders to the context gives AI Assistant access to relevant code and project structure, helping it understand dependencies and provide more accurate, context-aware answers.
 To add a file or folder to the context:
 In the chat, click Add attachment .
 Select the Files and Folders option from the menu and specify the file or folder you want to add.
 Alternatively, you can add a file or folder to the chat using the @ reference:
 To reference a file, use @file:file_name .
 To reference a folder, use @folder:folder_name .
 You can also drag and drop a file or folder directly into the chat.
 Type your question in the chat and submit the query.
 AI Assistant will use the attached file or folder to collect additional context when providing an answer.
 Files and folders may not always be included in full if their size exceeds the language model's context window . In such cases, the file or folder contents are trimmed and only partially added to the context. For more information, refer to Set a message trimming threshold .
 Add images to context AI Assistant can extract relevant information from images and use it as context when processing your requests. It can read code snippets from screenshots, analyze error messages, or interpret other visual context.
 To add an image to your request:
 Click Add attachment .
 Select the Add Image option from the menu and specify the image you want to add. If needed, you can attach multiple images.
 The attached image cannot exceed 20 MB in size.
 Alternatively, you can add an image to the chat by referencing it with @file:file_name , copying and pasting it, or dragging and dropping it into the chat.
 Type your question in the chat and submit the query.
 AI Assistant will process the image and extract relevant information needed to generate a reply.
 The extracted code snippets can then be further processed as needed.
 Add context from UI When asking questions in the chat, you can add context to your query directly from a UI element. It can be a terminal, tool window, console, etc. For example, you can attach a build log from the console to ask why your build failed.
 In the chat, click Add attachment .
 Select the Add context from UI option from the menu. 
 Select the UI element that contains data that you want to add to the context.
 When adding context this way, be mindful of the files you include, as some may be explicitly marked as restricted in the .aiignore file. Adding them as context bypasses this restriction, allowing AI Assistant to process them.
 Type your question in the chat and submit the query.
 AI Assistant will consider the added context when generating the response.
 Attach database object Available in: DataGrip and IDEs with Database Tools and SQL plugin starting from IDE version 2025.2
 You can attach a specific database object to your request in AI chat to provide the LLM with additional context. To do this:
 In the chat, type @ , then start typing or select dbObject: .
 From the list of database objects that appears, select the one you want to attach.
 If you want to attach a whole schema, you can also click Add Attachment in the chat, then select the Database Schema option and specify the schema. In DataGrip, click Attach Schema and select one from the list.
 You can see which object was attached to your message and navigate to it by clicking the corresponding attachment in the chat.
 Type your question in the chat and submit the query.
 By default, AI Assistant does not have access to the database objects, so when you add one to your request, it will ask for confirmation. If you do not want to be prompted for confirmation every time, you can enable the Always allow attaching database objects to AI Assistant chat checkbox in the Attach Schemas to AI Assistant Chat dialog.
 Alternatively, enable the Allow attaching database schemas to AI Assistant chat setting in Settings | Tools | AI Assistant .
 Mention database context Available in: DataGrip and IDEs with Database Tools and SQL plugin starting from IDE version 2026.1
 AI Assistant can manage settings for the file created from a code snippet automatically. For this, provide any context relating to the SQL dialect, a data source, or a schema in the chat. Also, if you ask AI Assistant about a file that already has a data source attached, it attaches that data source to the newly created file.
 Attach selection as context Sometimes, it is necessary to explain a specific part of the code, a runtime warning, terminal output, or other results shown in various tool windows while working with your code. AI Assistant allows you to select this content and add it to the chat as context for your request.
 To get an explanation:
 Select the content you want explained. This can be a code snippet from the editor, a runtime error, terminal output, or other console messages shown in a corresponding tool window.
 The selection is automatically added to the chat as context.
 In the chat, ask AI Assistant to explain the selection.

## Use @mentions

You can use @mentions to add specific items, such as files or symbols, to your request as context.
 Some @mentions represent categories that group related items. If you know the name of the item you want to reference, type @ followed by its name and select it from the list instead of browsing categories.
 Available categories @thisFile refers to the currently open file.
 @selection refers to a piece of code that is currently selected in the editor.
 @projectStructure refers to the structure of the project displayed in the Project tool window.
 @problems refers to the issues detected in the currently open file.
 @localChanges refers to the uncommitted changes.
 @file: invokes a popup with selection of files from the current project. You can select the necessary file or image from the popup or write the name of the file (for example, @file:Foo.md or @file:img.png ).
 @folder: refers to a folder in the current project. The selected folder, along with all its contents, is added as context to the prompt.
 @rule: adds a project rule into prompt. You can either select a rule from the invoked popup or write the rule name manually.
 @dbObject: refers to a database object such as a schema or table. For example, you can attach a database schema to your request to improve the quality of generated SQL queries.
 @commit: adds a commit reference into prompt. You can either select a commit from the invoked popup or write the commit hash manually.
 @symbol: adds a symbol into prompt (for example, @symbol:FieldName ).
 @jupyter: for PyCharm and DataDrip, adds a Jupyter variable into prompt (for example, @jupyter:df ).

## Review attachments

You can review any attachment by clicking it. The item will be opened in a separate window.
 If the request was already sent, you can find the attachments that were added to it by clicking the button.
 The attachments provided by AI Assistant in the answer are always shown but can be hidden if needed by clicking .

## Manage context size

Each language model has a context window – the maximum amount of context it can process at once. If this limit is exceeded, the model may produce incomplete responses or discard earlier parts of the conversation.
 To ensure your requests stay within the model's capacity, you can configure a message trimming threshold. If this threshold is exceeded, AI Assistant starts prioritizing smaller files and extracting key content from larger ones to optimize the amount of context sent to the model.

## Set a message trimming threshold

Go to Settings | AI Assistant .
 Alternatively, hover over the trimmed attachment, marked with the icon, and click Adjust threshold .
 In the Message Trimming Threshold section, select a value for the Trim message if it exceeds % of a model context window setting. 
 Click OK to save changes.
 As a result, when your message exceeds the specified threshold, AI Assistant trims the attachments to ensure the model can process the request. The trimmed content is marked with the icon.
 Trimming is also applied to the responses returned by the LLM. For example, your request may trigger the use of an external tool that returns multiple attachments as context. If the combined size of these attachments exceeds the defined trimming threshold, their contents will be trimmed.


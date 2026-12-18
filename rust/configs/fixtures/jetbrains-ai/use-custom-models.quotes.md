# Use third-party and local models — vendored excerpts (JetBrains AI Assistant help)

Upstream page: https://www.jetbrains.com/help/ai-assistant/use-custom-models.html
Fetched 2026-12-17 from the live page; page revision date in the page footer: 07 December 2026.
sha256 of the raw upstream HTML: 122804735659b4503f0de0cf094c4e90315576fc3aa3a7b57f98acae5e0a7b98
Kept: whole page (all content sections; site navigation dropped). Everything else on the page (navigation, unrelated sections,
footer link lists) was dropped; re-fetch the URL above and diff to confirm.

Sections below are quoted verbatim from that fetch. Headings are the page's own.

---

## Use third-party and local models

In addition to the models provided by JetBrains AI, AI Assistant can use models from third-party AI providers and models that run locally on your machine:
 Third-party AI providers – cloud models that you access with your own API key. Supported providers are Anthropic , Google (Gemini API or Vertex AI), OpenAI , and any endpoint that is compatible with the OpenAI API (for example, LiteLLM ).
 Local models – models that run on your machine through Ollama or LM Studio .
 After you connect your own models, you can use them in the following ways:
 AI Chat – select your models in the model selector.
 AI Assistant features – use your models for features such as code generation.
 Agents – select your models in the model selector of compatible agents.
 If your organization manages AI centrally through JetBrains IDE Services or JetBrains Central, an administrator can set the AI provider for you and control whether you can connect your own models. In this case, the choice of providers might be limited, or this option might be unavailable.
 For details, refer to the JetBrains IDE Services or JetBrains Central documentation.

## Connect a third-party AI provider

To use models from a third-party provider, enter your API key for that provider in the AI Assistant settings. Some providers require additional parameters.
 Navigate to Settings | Tools | AI Assistant | Providers & API keys .
 In the Third-party AI providers section, select the Provider .
 Configure the connection. The required parameters depend on the provider:
 Enter the API Key and click Test Connection .
 Select the authentication Method :
 API key – use an API key for Vertex AI in express mode . 
 ADC (Application Default Credentials) – use the Google Cloud credentials already configured in your environment, for example, by your local Google Cloud setup or a service account. Also specify the Project ID and Location .
 To learn more about Application Default Credentials, refer to the official Google Cloud documentation.
 Click Test Connection .
 In the URL field, specify the address of the provider's API endpoint.
 Enter your API Key .
 If the model can call tools from MCP servers , enable Tool calling .
 Click Test Connection .
 Models from OpenAI-compatible endpoints are not assigned to AI Assistant features automatically. After you connect the endpoint, assign the models to features.
 Click Apply to save changes.
 To check the result, open AI Chat and click the model selector. The provider's models appear in a separate section. They also appear in the model selector of compatible agents.
 Models from Anthropic, Google, and OpenAI are assigned to AI Assistant features automatically. For details, refer to Choose models for AI Assistant features .

## Connect local models

Ollama and LM Studio run models on your machine. After you connect AI Assistant to one of them, you can use its models in AI Chat and other AI Assistant features.
 Before you start, install Ollama or LM Studio, make sure it is running, and download at least one model.
 Navigate to Settings | Tools | AI Assistant | Providers & API keys .
 In the Third-party AI providers section, select Ollama or LM Studio as the Provider .
 In the URL field, specify the address of the local server and click Test Connection .
 In the Models Assignment section, select the local models to use for AI Assistant features. Without this step, local models are available only in AI Chat. For details, refer to Assign models manually .
 Click Apply to save changes.
 Agents cannot use local models.
 AI Assistant cannot call tools from configured MCP servers when you use local models.
 The default model context window for local models is 64 000 tokens. You can change it in the Models Assignment section.

## Choose models for AI&nbsp;Assistant features

By default, AI Assistant features use cloud-based models provided through the JetBrains AI service , so all features are available. When you connect your own models, the way they are assigned to features depends on where the models come from:
 Model source
 How models are assigned to features
 Anthropic, Google, OpenAI
 Automatically. Each feature uses a model from its predefined list . If none of the provider's models is on the list, the feature is unavailable. For details, refer to How automatic assignment works .
 OpenAI-compatible endpoints and local models
 Manually. Until you assign models , these models are available only in AI Chat.
 To keep all features available, use your own models together with a JetBrains AI subscription. In this case, AI Assistant uses JetBrains AI models for the features that your models do not support.
 AI completion features, such as inline code completion and next edit suggestions, do not use the models assigned in this section. To use a different model for them, refer to Use a custom model for AI completion .

## Assign models manually

To assign models from an OpenAI-compatible endpoint or local models to AI Assistant features:
 Navigate to Settings | Tools | AI Assistant | Providers & API keys .
 In the Models Assignment section, configure the following settings:
 Core features – the model for in-editor code generation, commit message generation, and other core features. It is also the default model in AI Chat.
 Instant helpers – the model for lightweight features, such as chat context collection, chat title generation, and name suggestions.
 Context window – the size of the model context window for local models, in tokens. A larger window lets the model process more context in a single request. A smaller window uses less memory and can improve performance. The default value is 64 000 tokens.
 Click Apply to save changes.
 AI Assistant now uses the assigned models when you trigger the corresponding features.
 If attachments exceed a certain share of the model context window, AI Assistant trims them so that the request fits the model's capacity. This also applies to local models. To configure this behavior, refer to Set a message trimming threshold .

## How automatic assignment works

Each AI Assistant feature has a list of assigned models . Some features also have a list of fallback models . When you trigger a feature, AI Assistant selects a model as follows:
 If one of your available models is on the feature's list of assigned models, AI Assistant uses it.
 Otherwise, if the feature has fallback models, AI Assistant looks for one of your available models on the fallback list.
 If neither list contains an available model, the feature is unavailable.
 Yes
 No
 No
 Yes
 Yes
 No
 You trigger a feature
 Is an available model on the assigned list?
 Does the feature have fallback models?
 Is an available model on the fallback list?
 Feature works
 Feature is unavailable

## List of assigned and fallback models

This section lists AI Assistant features and the models they require, helping you assess compatibility with models from third-party providers.
 Code completion and Next edit suggestions do not use the models configured in the Third-party AI providers section. These features use JetBrains models unless you configure a different AI completion provider .

## Core features

Feature
 Application area
 Used model(s)
 In-editor code generation 
 Editor
 Anthropic models: Claude 4.5 Sonnet
 Google models: Gemini 2.5 Pro
 OpenAI models: GPT-4o
 Generate documentation 
 Editor
 Google models: Gemini 2.5 Pro
 OpenAI models: GPT-4o
 Generate tests 
 Editor
 Google models: Gemini 2.5 Pro
 OpenAI models: GPT-4o
 Fix with AI (only in RustRover)
 Editor
 Anthropic models: Claude 3.7 Sonnet
 Resolve Git conflicts with AI 
 VCS
 Google models: Gemini 2.5 Pro
 OpenAI models: GPT-4o

## Instant helpers

Feature
 Application area
 Used model(s)
 Apply a suggestion to the current file 
 AI Chat
 Google models: Gemini 2.0 Flash, Gemini 2.5 Flash
 OpenAI models: GPT-4o, GPT-4o mini
 File name generation
 AI Chat
 Google models: Gemini 2.5 Flash
 OpenAI models: GPT-4o mini
 Chat context collection
 AI Chat
 Google models: Gemini 2.0 Flash, Gemini 2.5 Flash
 OpenAI models: GPT-4o mini
 Chat title generation
 AI Chat
 Google models: Gemini 2.5 Flash
 OpenAI models: GPT-4o mini
 Name suggestions 
 Editor
 Google models: Gemini 2.5 Flash
 OpenAI models: GPT-4o mini

## Completion model

Feature
 Where the feature is invoked
 Used model(s)
 Code completion 
 Editor, AI Chat, Commit message
 JetBrains models: Mellum
 Code completion (for AI Enterprise, if opted to use a different AI provider)
 Editor, AI Chat, Commit message
 Anthropic models: Claude 4.5 Haiku, Claude 3.5 Haiku, Claude 4.5 Sonnet, Claude 3.5 Sonnet
 Google models: Gemini 2.5 Flash, Gemini 2.0 Flash
 OpenAI models: GPT-5 mini, GPT-4o, GPT-4o mini

## Fallback models

For features that support fallback, this list is compared with the models available to you. If no matching model is found, the feature is unavailable.
 The following models are defined as fallback models:
 Anthropic models: Claude 4.5 Sonnet, Claude 4 Sonnet, Claude 3.7 Sonnet, Claude 3.5 Sonnet, Claude 4.5 Haiku, Claude 3.5 Haiku
 Google models: Gemini 2.5 Pro, Gemini 2.5 Flash, Gemini 2.0 Flash
 OpenAI models: GPT-4o, GPT-4o mini

## Use a custom model for AI completion

AI completion features, such as inline code completion and next edit suggestions , use JetBrains models by default. You can replace them with a model served through an OpenAI-compatible endpoint.
 You configure this provider separately. It does not reuse or change the third-party AI provider that you use for AI Chat and other features.
 The model needs to be built for code completion. General-purpose chat models are usually not suitable. The available features depend on the type of model:
 Model type
 Available features
 Code completion model
 Inline code completion
 Next edit prediction model
 Inline code completion, next edit suggestions
 A code completion model supports Fill-in-the-Middle (FIM), so it can take into account the code after the caret. A next edit prediction model supports FIM and also predicts edits to existing code, not only insertions.
 To configure a model for AI completion:
 Navigate to Settings | Tools | AI Assistant | Providers & API keys .
 In the AI Completion section, select OpenAI Compatible as the Provider . To return to the default models, select JetBrains .
 Specify the provider parameters:
 API key – the API key for the endpoint.
 Base URL – the URL of the endpoint. Click Test Connection to check that AI Assistant can reach the endpoint with this API key.
 Model – the model to use for AI completion. The endpoint specified in Base URL needs to serve this model. Test Connection does not check this. AI Assistant shows whether it recognizes the model and supports it for AI completion.
 Model context – the size of the model context window , in tokens.
 Max output tokens – the maximum number of tokens the model can return in a single completion.
 Prompt schema – the template that formats completion requests in the structure that the model expects. If AI Assistant recognizes the model, it selects the matching schema automatically.
 If your model is not recognized, select the schema yourself: a (fim) schema for your code completion model's family (for example, (fim) DeepSeek ), or an edit prediction schema (such as Zeta or Sweep ) for a next edit prediction model.
 Click Apply to save changes.

## Enable JetBrains AI alongside custom models

Some features may be unavailable with models from third-party AI providers. To ensure that all features are available and work as expected, you can activate a JetBrains AI service subscription.
 To enable your JetBrains AI subscription:
 Navigate to Settings | Tools | AI Assistant | Providers & API keys .
 In the JetBrains AI section, click Activate JetBrains AI . 
 Click Log in to JetBrains Account , enter your credentials, and wait for the login process to complete.
 After you log in to a JetBrains Account that has an active JetBrains AI subscription, you can start using AI Assistant with full functionality.
 07 December 2026
 Django-specific AI features Model Context Protocol (MCP)


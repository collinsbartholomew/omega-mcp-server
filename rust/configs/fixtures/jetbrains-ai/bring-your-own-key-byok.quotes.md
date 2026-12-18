# Bring your own key (BYOK) — vendored excerpts (JetBrains AI Assistant help)

Upstream page: https://www.jetbrains.com/help/ai-assistant/bring-your-own-key-byok.html
Fetched 2026-12-17 from the live page; page revision date in the page footer: 04 August 2026.
sha256 of the raw upstream HTML: fb9eaf17427cc9d93759a131b00c3983e35a45fd5711c1789e142312aa0a8886
Kept: whole page. Everything else on the page (navigation, unrelated sections,
footer link lists) was dropped; re-fetch the URL above and diff to confirm.

Sections below are quoted verbatim from that fetch. Headings are the page's own.

---

## Bring your own key (BYOK)

The instructions provided on this page apply when no authentication method is configured in AI&nbsp;Assistant.
"," If authentication is already configured, clear it in Settings | Tools | AI Assistant | Providers &amp; API keys : revoke agent authorization, log out of JetBrains AI, or set Provider to None if you use BYOK .
"]}">
 AI Assistant supports the Bring Your Own Key (BYOK) approach, which allows you to use models from a supported AI provider by providing your own API key.
 This setup allows you to use AI Assistant features if they are supported by the provider models, work in AI Chat , and use integrated agents with the provider's models without a JetBrains AI subscription.
 You can enter your API key after installing the AI Assistant plugin:
 Open the AI Chat tool window.
 Click OpenAI-compatible, LM Studio, Ollama .
 In the Provider field, select the AI provider that you want to use.
 Configure the provider settings. Depending on the selected provider, the configuration may differ:
 Enter your Key and click Continue .
 Select the authentication method. There are two possible options:
 Express – authenticate using a Vertex AI express mode API key. 
 ADC (Application Default Credentials) – a Google Cloud authentication mechanism that uses credentials configured in your environment (for example, from your local Google Cloud setup or a service account) to authorize requests.
 This method requires specifying the Project ID and Location parameters.
 To learn more about Application Default Credentials, refer to the official Google Cloud documentation.
 Click Continue .
 Specify the Base URL of the provider's API endpoint.
 Enter your Key .
 Specify the Model you want to use.
 Click Continue .
 Specify the Base URL of the provider's local instance.
 Specify the Model you want to use.
 Click Continue .
 After completing these steps, you can start using AI Assistant with the selected AI provider. To verify that the selected provider is active, click the JetBrains AI widget in the window header toolbar.
 If you want to configure another provider, set up local models, or activate a JetBrains AI subscription, you can do so in Settings | Tools | AI Assistant | Providers & API keys . For more information, refer to Use third-party and local models .
 04 August 2026
 Activate agents JetBrains AI plans and usage


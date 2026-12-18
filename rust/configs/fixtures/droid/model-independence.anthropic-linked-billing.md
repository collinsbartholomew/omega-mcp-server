<!-- Vendored 2026-12-17 from https://docs.factory.ai/docs/model-independence/anthropic-linked-billing (308 -> https://docs.factory.com/model-independence/anthropic-linked-billing) as the page's published raw Markdown, model-independence/anthropic-linked-billing.md. sha256 of that Markdown: 1321b44aba00110160ba2f5a5a7f0143ac4398554221a3fa4a300c4e5d4e40f5 -->

# Link Anthropic billing

Connect an eligible Claude Console organization to pay Anthropic directly for supported Droid requests.

Link your Factory organization to an eligible Claude Console organization to pay Anthropic directly for supported requests, including background calls. The connection applies organization-wide; no API key or custom model setup is required.

<Warning>
  Linked requests use Factory's Anthropic data-retention configuration, not your Console organization's retention settings. Linking billing does not import or enable your Console organization's zero data retention (ZDR) policy.
</Warning>

## Before you connect

You need:

- A Factory-hosted root organization with linked billing enabled and the Factory **Owner** role.
- A directly billed **Anthropic API Platform (Claude Console)** organization, with an **Owner**, **Admin**, or **Billing** role.

Claude Pro, Max, Team, and Enterprise subscriptions, credit-only accounts, and promotional accounts are not eligible.

Factory **Owners** can connect, restart setup, or disconnect linked billing. **Managers** can view and refresh the connection status but can't change it.

If linked billing is unavailable for your organization, contact [support@factory.com](mailto:support@factory.com).

## Connect Anthropic billing

<Steps>
  <Step title="Open linked billing">
    In the Factory web or desktop app, select your organization. Open **Settings > BYOK > Add linked billing** and select **Connect Anthropic billing** for **Claude Console**.
  </Step>
  <Step title="Authorize">
    Continue in your browser, choose the eligible Console organization, and approve the connection. Desktop opens your system browser. Use the same browser and Factory user throughout.
  </Step>
  <Step title="Confirm">
    Select **Open BYOK settings** and check for **Connected**. Use **Refresh connection status** if needed. This confirms a saved connection, not active billing. Verify provider billing separately in Claude Console.
  </Step>
</Steps>

## Billing behavior

- While linked billing is active, supported Anthropic requests go directly to Anthropic. They do not fail over to Vertex, Bedrock, or Factory billing if a request fails or usage limits are reached.
- Non-Anthropic models keep their existing billing. Model permissions are unchanged.
- Factory's BYOK service-credit pricing and organization usage limits still apply.
- Connection changes take time to propagate. Requests already admitted keep their original payer.

## Disconnect linked billing

As a Factory **Owner**, open **Settings > BYOK**, select **Disconnect** for Claude Console, and confirm. This removes the saved connection and pending authorization; new requests return to ordinary Factory billing after propagation.

Disconnecting in Factory is sufficient to stop using linked billing in Factory; no action in Claude Console is required for that.

To also revoke the Anthropic-side authorization, open [Linked platforms in Claude Console](https://platform.claude.com/linked-platforms), select the payer organization, and unlink the matching Factory application. This additional step is required before moving the connection to a different Factory organization. Coordinate with anyone using the connection before unlinking, since their requests may be interrupted.

## Troubleshooting

<Troubleshooting>
  <TroubleshootingItem title="Setup did not finish">
    Denied or cancelled authorization leaves your existing billing unchanged. Refresh the connection status before retrying. For a pending or expired attempt, select **Start again** when available and close the old authorization tab.
  </TroubleshootingItem>
  <TroubleshootingItem title="Anthropic requests fail after connecting">
    Check Claude Console billing and usage, then refresh the connection status. **Status unavailable** means Factory could not retrieve the connection status; it does not itself restore Factory billing. Ask a Factory **Owner** to fix the connection or disconnect it. Contact [support@factory.com](mailto:support@factory.com) if you cannot recover.
  </TroubleshootingItem>
  <TroubleshootingItem title="Anthropic reports user_profile_already_linked">
    The Console payer organization is already linked to another Factory account or profile. Coordinate with that connection's owner, then open [Linked platforms in Claude Console](https://platform.claude.com/linked-platforms), select the payer organization, and unlink the matching Factory application. This may interrupt its requests.

    Start a fresh connection from the intended Factory organization. Do not delete profiles or reset organization data.
  </TroubleshootingItem>
</Troubleshooting>

<RelatedLinks>
  <RelatedLink href="/model-independence/byok" title="Custom Models (BYOK)">
    Configure your own API keys and model endpoints.
  </RelatedLink>
  <RelatedLink href="/enterprise/hierarchical-settings-and-org-control" title="Organization model controls">
    Manage model access and organization policy.
  </RelatedLink>
</RelatedLinks>

// EXCERPT of packages/chatbox-core/src/domain/settings/settings-schema.ts from
// github.com/ChatboxAI/chatbox (GPL-3.0).
//
// Providers are a record keyed by provider id; each entry carries the host, the
// key and the model list with its metadata. The file itself is config.json in
// the Electron userData directory (src/main/store-node.ts).

export const ProviderSettingsSchema = z.object({
  apiKey: z.string().optional().catch(undefined),
  apiHost: z.string().optional().catch(undefined),
  apiPath: z.string().optional().catch(undefined),
  models: z.array(ProviderModelInfoSchema).optional().catch(undefined),
  modelGroups: z.array(ProviderModelGroupSchema).optional().catch(undefined),
  excludedModels: z.array(z.string()).optional().catch(undefined),
})

export const SettingsSchema = GlobalSessionSettingsSchema.extend({
  providers: z.record(z.string(), ProviderSettingsSchema).optional().catch(undefined),
  // ...
})

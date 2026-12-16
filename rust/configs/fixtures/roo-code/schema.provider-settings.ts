// EXCERPT of packages/types/src/provider-settings.ts from
// github.com/RooCodeInc/Roo-Code.
//
// providerSettingsSchema is the flat merge of every per-provider schema; the
// discriminated union below it is what a stored entry is validated against, so
// an entry whose apiProvider is unknown is refused.

export const providerSettingsSchemaDiscriminated = z.discriminatedUnion("apiProvider", [
	anthropicSchema.merge(z.object({ apiProvider: z.literal("anthropic") })),
	openAiNativeSchema.merge(z.object({ apiProvider: z.literal("openai-native") })),
	openAiSchema.merge(z.object({ apiProvider: z.literal("openai") })),
	// ... the other provider schemas are omitted from this excerpt.
])

export const providerSettingsSchema = z.object({
	apiProvider: providerNamesWithRetiredSchema.optional(),
	...openAiNativeSchema.shape,
})

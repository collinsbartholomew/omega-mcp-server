package autosvc

import (
	"testing"

	"omega/internal/bridge"
	"omega/internal/settings"
)

func TestBareModelID(t *testing.T) {
	for _, tc := range []struct{ model, account, want string }{
		{"nvidia/stepfun-ai/step-5-preview", "nvidia2", "stepfun-ai/step-5-preview"},
		{"nvidia/thinkingmachines/inkling-2-small", "nvidia1", "thinkingmachines/inkling-2-small"},
		{"hms/deepseek-v4.1-flash-free", "hms3", "deepseek-v4.1-flash-free"},
		{"stepfun-ai/step-5-preview", "", "stepfun-ai/step-5-preview"},
	} {
		if got := bareModelID(tc.model, tc.account); got != tc.want {
			t.Errorf("bareModelID(%q,%q) = %q, want %q", tc.model, tc.account, got, tc.want)
		}
	}
}

func TestAgentStateMatchesByFamily(t *testing.T) {
	catalog := []bridge.CatalogEntry{
		{ID: "nvidia/stepfun-ai/step-5-preview", Family: "nvidia", Model: "stepfun-ai/step-5-preview"},
		{ID: "nvidia/thinkingmachines/inkling-2-small", Family: "nvidia", Model: "thinkingmachines/inkling-2-small"},
		{ID: "hms/deepseek-v4.1-flash-free", Family: "hms", Model: "deepseek-v4.1-flash-free"},
	}
	for _, tc := range []struct {
		agent settings.PersistentAgent
		want  string
	}{
		{settings.PersistentAgent{Name: "a", Account: "nvidia1", Model: "nvidia/thinkingmachines/inkling-2-small"}, "ready"},
		{settings.PersistentAgent{Name: "b", Account: "nvidia3", Model: "nvidia/stepfun-ai/step-5-preview"}, "ready"},
		{settings.PersistentAgent{Name: "c", Account: "hms1", Model: "hms/deepseek-v4.1-flash-free"}, "ready"},
		{settings.PersistentAgent{Name: "d", Account: "hms1", Model: "nvidia/stepfun-ai/step-5-preview"}, "model not in the served catalog"},
		{settings.PersistentAgent{Name: "e", Account: "", Model: "thinkingmachines/inkling-2-small"}, "ready"},
	} {
		if got := agentState(catalog, tc.agent); got != tc.want {
			t.Errorf("agentState(%+v) = %q, want %q", tc.agent, got, tc.want)
		}
	}
}

func TestAgentFamilyStripsDigits(t *testing.T) {
	for account, want := range map[string]string{"nvidia1": "nvidia", "hms6": "hms", "tokenharbor": "", "coarena2": "coarena"} {
		if got := agentFamily(account); got != want {
			t.Errorf("agentFamily(%q) = %q, want %q", account, got, want)
		}
	}
}

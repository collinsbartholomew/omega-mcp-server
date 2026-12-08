package autosvc

import "testing"

func TestAPIURLJoin(t *testing.T) {
	cases := []struct{ base, path, want string }{
		{"https://integrate.api.nvidia.com/v1", "/chat/completions", "https://integrate.api.nvidia.com/v1/chat/completions"},
		{"https://integrate.api.nvidia.com/v1", "/models", "https://integrate.api.nvidia.com/v1/models"},
		{"https://coarena.ai/api", "/chat/completions", "https://coarena.ai/api/v1/chat/completions"},
		{"https://coarena.ai/api", "/models", "https://coarena.ai/api/v1/models"},
		{"https://tokenharbor.ai/v1", "/v1/systemone", "https://tokenharbor.ai/v1/systemone"},
		{"https://100milionseek.top/v1", "/v1/systemone", "https://100milionseek.top/v1/systemone"},
	}
	for _, tc := range cases {
		if got := apiURL(tc.base, tc.path); got != tc.want {
			t.Errorf("apiURL(%q,%q) = %q, want %q", tc.base, tc.path, got, tc.want)
		}
	}
}

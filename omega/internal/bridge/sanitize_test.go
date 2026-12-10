package bridge

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestToolCallArgumentsBecomeAnObjectString(t *testing.T) {
	for _, tc := range []struct {
		name string
		body string
		want string
	}{
		{
			name: "an object is re-quoted",
			body: `{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":{"city":"Oslo"}}}]}]}`,
			want: `"arguments":"{\"city\":\"Oslo\"}"`,
		},
		{
			name: "null becomes an empty object",
			body: `{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":null}}]}]}`,
			want: `"arguments":"{}"`,
		},
		{
			name: "an empty string becomes an empty object",
			body: `{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":""}}]}]}`,
			want: `"arguments":"{}"`,
		},
		{
			name: "a non-object string becomes an empty object",
			body: `{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":"[1,2]"}}]}]}`,
			want: `"arguments":"{}"`,
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got := sanitizeToolCallArguments([]byte(tc.body))
			if !strings.Contains(string(got), tc.want) {
				t.Errorf("body does not contain %s:\n%s", tc.want, got)
			}
			// The result is still valid JSON and still carries everything else.
			var payload map[string]any
			if err := json.Unmarshal(got, &payload); err != nil {
				t.Fatalf("the sanitized body does not parse: %v", err)
			}
			if payload["model"] != "m" {
				t.Errorf("the model field did not survive: %v", payload["model"])
			}
		})
	}
}

func TestToolCallArgumentsLeaveACorrectBodyAlone(t *testing.T) {
	body := []byte(`{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":"{\"city\":\"Oslo\"}"}}]},{"role":"user","content":"hi"},"Temperature":0,"max_tokens":9007199254740993}]}`)
	got := sanitizeToolCallArguments(body)
	if string(got) != string(body) {
		t.Errorf("a correct body was rewritten:\n got %s\nwant %s", got, body)
	}
}

func TestTheFieldOrderSurvivesTheSanitize(t *testing.T) {
	// The re-encode preserves the caller's field order, so a diff of the
	// forwarded body shows exactly the arguments change and nothing else.
	body := []byte(`{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":null}}]}],"stream":false,"temperature":0}`)
	got := string(sanitizeToolCallArguments(body))
	want := `{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":"{}"}}]}],"stream":false,"temperature":0}`
	if got != want {
		t.Errorf("sanitize changed more than the arguments:\n got %s\nwant %s", got, want)
	}
}

func TestABodyWithoutToolCallsIsUntouched(t *testing.T) {
	body := []byte(`{"model":"m","messages":[{"role":"user","content":"hi"}]}`)
	if got := sanitizeToolCallArguments(body); string(got) != string(body) {
		t.Errorf("a body without tool calls was rewritten: %s", got)
	}
	// So is a body that is not JSON at all.
	broken := []byte(`{"model": malformed`)
	if got := sanitizeToolCallArguments(broken); string(got) != string(broken) {
		t.Errorf("a broken body was rewritten: %s", got)
	}
}

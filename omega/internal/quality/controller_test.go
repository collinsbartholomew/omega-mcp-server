package quality

import (
	"testing"
)

func TestDefaultImageRules(t *testing.T) {
	rules := DefaultImageRules()
	if len(rules) == 0 {
		t.Error("expected at least one image rule")
	}
	for _, r := range rules {
		if r.Category != "image" {
			t.Errorf("expected category image, got %s", r.Category)
		}
	}
}

func TestControllerRun(t *testing.T) {
	c := NewController()
	c.AddRule(Rule{
		ID:    "test_rule",
		Check: func(interface{}) (bool, string) { return true, "ok" },
	})

	results := c.Run("any", nil)
	if len(results) != 1 {
		t.Errorf("expected 1 result, got %d", len(results))
	}
	if !results[0].Passed {
		t.Error("expected rule to pass")
	}
}

func TestControllerAllPassed(t *testing.T) {
	c := NewController()
	c.AddRule(Rule{ID: "pass", Check: func(interface{}) (bool, string) { return true, "ok" }})
	c.AddRule(Rule{ID: "fail", Check: func(interface{}) (bool, string) { return false, "bad" }})

	results := c.Run("any", nil)
	if c.AllPassed(results) {
		t.Error("expected AllPassed to return false when one rule fails")
	}

	// All pass case
	c2 := NewController()
	c2.AddRule(Rule{ID: "pass1", Check: func(interface{}) (bool, string) { return true, "ok" }})
	results2 := c2.Run("any", nil)
	if !c2.AllPassed(results2) {
		t.Error("expected AllPassed to return true when all rules pass")
	}
}

func TestValidateAsset(t *testing.T) {
	passed, issues := ValidateAsset("image", nil)
	if !passed {
		t.Errorf("expected image validation to pass, got issues: %v", issues)
	}

	passed, issues = ValidateAsset("unknown", nil)
	if !passed {
		t.Errorf("expected unknown type to pass (no rules), got issues: %v", issues)
	}
}

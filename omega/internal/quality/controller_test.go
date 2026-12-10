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
	// An image with real metadata passes: the rules now run against the probe
	// result instead of returning "no rules" for everything.
	probe := MediaSpec{Width: 1920, Height: 1080, DurationSec: 10, FPS: 30, HasAudio: true}
	passed, issues := ValidateAsset("image", probe)
	if !passed {
		t.Errorf("expected image validation to pass, got issues: %v", issues)
	}

	// An image with no metadata fails loudly. Silently passing an export the
	// controller cannot inspect is how broken media reaches a client.
	if passed, issues := ValidateAsset("image", nil); passed {
		t.Error("an image with no metadata passed validation; the controller must fail loudly")
	} else if len(issues) == 0 {
		t.Error("the failure carried no issue")
	}

	// An unknown type has no rule that can judge it, so it fails too.
	if passed, issues := ValidateAsset("unknown", nil); passed {
		t.Error("an unknown asset type passed validation")
	} else if len(issues) == 0 {
		t.Error("the unknown-type failure carried no issue")
	}
}

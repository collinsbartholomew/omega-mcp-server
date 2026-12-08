package omega

import "testing"

func TestApplyMemoryLimit(t *testing.T) {
	if got := ApplyMemoryLimit(""); got != 512 {
		t.Errorf("empty = %d, want the 512 default", got)
	}
	if got := ApplyMemoryLimit("nonsense"); got != 512 {
		t.Errorf("nonsense = %d, want the 512 default", got)
	}
	if got := ApplyMemoryLimit("256"); got != 256 {
		t.Errorf("256 = %d", got)
	}
	if got := ApplyMemoryLimit("0"); got != 512 {
		t.Errorf("zero must fall back to the default, got %d", got)
	}
	if got := ApplyMemoryLimit("-5"); got != 512 {
		t.Errorf("negative must fall back to the default, got %d", got)
	}
}

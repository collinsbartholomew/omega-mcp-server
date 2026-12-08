package registry

import (
	"testing"
)

func TestRegistryRegisterAndGet(t *testing.T) {
	reg := NewRegistry()
	model := &ModelEntry{
		ID:       "test.model",
		Provider: "test",
		Category: CategoryImage,
	}
	reg.Register(model)

	got, ok := reg.Get("test.model")
	if !ok {
		t.Fatal("model not found after registration")
	}
	if got.ID != "test.model" {
		t.Errorf("expected ID test.model, got %s", got.ID)
	}

	_, ok = reg.Get("nonexistent")
	if ok {
		t.Error("expected not found for nonexistent model")
	}
}

func TestRegistryListByCategory(t *testing.T) {
	reg := NewRegistry()
	reg.Register(&ModelEntry{ID: "img1", Category: CategoryImage})
	reg.Register(&ModelEntry{ID: "vid1", Category: CategoryVideo})
	reg.Register(&ModelEntry{ID: "img2", Category: CategoryImage})

	images := reg.ListByCategory(CategoryImage)
	if len(images) != 2 {
		t.Errorf("expected 2 image models, got %d", len(images))
	}

	videos := reg.ListByCategory(CategoryVideo)
	if len(videos) != 1 {
		t.Errorf("expected 1 video model, got %d", len(videos))
	}
}

func TestRegistryListHealthy(t *testing.T) {
	reg := NewRegistry()
	reg.Register(&ModelEntry{ID: "healthy1", Health: HealthInfo{IsHealthy: true}})
	reg.Register(&ModelEntry{ID: "unhealthy1", Health: HealthInfo{IsHealthy: false}})

	healthy := reg.ListHealthy()
	if len(healthy) != 1 {
		t.Errorf("expected 1 healthy model, got %d", len(healthy))
	}
}

func TestRegistryListApproved(t *testing.T) {
	reg := NewRegistry()
	reg.Register(&ModelEntry{ID: "approved1", Production: ProductionInfo{Approved: true}})
	reg.Register(&ModelEntry{ID: "unapproved1", Production: ProductionInfo{Approved: false}})

	approved := reg.ListApproved()
	if len(approved) != 1 {
		t.Errorf("expected 1 approved model, got %d", len(approved))
	}
}

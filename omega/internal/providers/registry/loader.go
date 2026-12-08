package registry

import (
	"os"

	"gopkg.in/yaml.v3"
)

type YAMLRegistry struct {
	Models []*ModelEntry `yaml:"models"`
}

func (r *Registry) LoadFromFile(path string) error {
	data, err := os.ReadFile(path)
	if err != nil {
		return err
	}

	var yamlReg YAMLRegistry
	if err := yaml.Unmarshal(data, &yamlReg); err != nil {
		return err
	}

	for _, m := range yamlReg.Models {
		r.Register(m)
	}
	return nil
}

var GlobalRegistry = NewRegistry()

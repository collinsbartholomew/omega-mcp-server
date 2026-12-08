package main

import (
	"os"

	"omega/internal/autosvc"
	"omega/internal/omega"
)

func main() {
	omega.ApplyMemoryLimit(os.Getenv("OMEGA_MEMORY_LIMIT_MIB"))
	os.Exit(autosvc.Main(os.Args))
}

package reporoot

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
)

// Find locates the repository root by walking upward from startDir (or the
// current working directory when startDir is empty) until a directory holding
// both go.mod and Cargo.toml is found.
func Find(startDir string) (string, error) {
	dir := startDir
	if dir == "" {
		wd, err := os.Getwd()
		if err != nil {
			return "", fmt.Errorf("determine working directory: %w", err)
		}
		dir = wd
	}
	absDir, err := filepath.Abs(dir)
	if err != nil {
		return "", fmt.Errorf("resolve path %q: %w", dir, err)
	}
	if resolved, evalErr := filepath.EvalSymlinks(absDir); evalErr == nil {
		absDir = resolved
	}

	cur := absDir
	for {
		if isFile(filepath.Join(cur, "go.mod")) && isFile(filepath.Join(cur, "Cargo.toml")) {
			return cur, nil
		}
		parent := filepath.Dir(cur)
		if parent == cur {
			return "", errors.New("repository root (go.mod and Cargo.toml) not found")
		}
		cur = parent
	}
}

func isFile(path string) bool {
	info, err := os.Stat(path)
	return err == nil && !info.IsDir()
}

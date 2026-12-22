package reporoot_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/pollenjp/ask-reason/internal/reporoot"
)

func TestFind(t *testing.T) {
	t.Parallel()

	t.Run("finds root from nested subdirectory", func(t *testing.T) {
		t.Parallel()
		tmp := t.TempDir()
		if err := os.WriteFile(filepath.Join(tmp, "go.mod"), []byte("module example.com/test\n"), 0o600); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(tmp, "Cargo.toml"), []byte("[workspace]\n"), 0o600); err != nil {
			t.Fatal(err)
		}
		sub := filepath.Join(tmp, "a", "b", "c")
		if err := os.MkdirAll(sub, 0o750); err != nil {
			t.Fatal(err)
		}

		got, err := reporoot.Find(sub)
		if err != nil {
			t.Fatalf("Find(%q) unexpected error: %v", sub, err)
		}
		want, err := filepath.EvalSymlinks(tmp)
		if err != nil {
			want = tmp
		}
		if got != want {
			t.Fatalf("Find(%q) = %q, want %q", sub, got, want)
		}
	})

	t.Run("fails when root markers do not exist", func(t *testing.T) {
		t.Parallel()
		tmp := t.TempDir()
		if _, err := reporoot.Find(tmp); err == nil {
			t.Fatal("expected error when go.mod and Cargo.toml are absent, got nil")
		}
	})
}

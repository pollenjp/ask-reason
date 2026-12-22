package main

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestRunCLI(t *testing.T) {
	t.Parallel()

	dir := t.TempDir()
	if err := os.MkdirAll(filepath.Join(dir, "crates", "ask-reason-win"), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "Cargo.toml"), []byte("[workspace.package]\nversion = \"0.5.0\"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "crates", "ask-reason-win", "Cargo.toml"), []byte("[workspace.package]\nversion = \"0.5.0\"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "CHANGELOG.md"), []byte("# Changelog\n\n## 0.5.0 — 2027-01-01\n\n- Added Go release tools.\n"), 0o600); err != nil {
		t.Fatal(err)
	}

	t.Run("success with --root and tag", func(t *testing.T) {
		t.Parallel()
		var out, errBuf bytes.Buffer
		rc := run([]string{"--root", dir, "v0.5.0-rc.1"}, &out, &errBuf)
		if rc != 0 || errBuf.Len() != 0 {
			t.Fatalf("rc=%d stderr=%q", rc, errBuf.String())
		}
		if !strings.Contains(out.String(), "- Added Go release tools.") {
			t.Fatalf("unexpected stdout:\n%s", out.String())
		}
	})

	t.Run("error writes only to stderr and exits 1", func(t *testing.T) {
		t.Parallel()
		var out, errBuf bytes.Buffer
		rc := run([]string{"--root=" + dir, "v9.9.9"}, &out, &errBuf)
		if rc != 1 {
			t.Fatalf("rc=%d, want 1", rc)
		}
		if out.Len() != 0 {
			t.Fatalf("expected empty stdout on failure, got %q", out.String())
		}
		if !strings.HasPrefix(errBuf.String(), "release-notes: the tag v9.9.9 is neither v0.5.0 nor v0.5.0-<pre-release>") {
			t.Fatalf("unexpected stderr: %q", errBuf.String())
		}
	})

	t.Run("too many positional arguments", func(t *testing.T) {
		t.Parallel()
		var out, errBuf bytes.Buffer
		rc := run([]string{"--root", dir, "v0.5.0", "extra"}, &out, &errBuf)
		if rc != 1 || out.Len() != 0 || !strings.Contains(errBuf.String(), "usage:") {
			t.Fatalf("rc=%d out=%q err=%q", rc, out.String(), errBuf.String())
		}
	})

	t.Run("missing --root value", func(t *testing.T) {
		t.Parallel()
		var out, errBuf bytes.Buffer
		rc := run([]string{"--root"}, &out, &errBuf)
		if rc != 1 || out.Len() != 0 {
			t.Fatalf("rc=%d out=%q err=%q", rc, out.String(), errBuf.String())
		}
	})
}

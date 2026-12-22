package main

import (
	"bytes"
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/pollenjp/ask-reason/internal/windowsdist"
)

func TestRunCLI(t *testing.T) {
	t.Parallel()

	root := t.TempDir()
	if err := os.MkdirAll(filepath.Join(root, "skill"), 0o750); err != nil {
		t.Fatal(err)
	}
	for _, rel := range windowsdist.TopFiles {
		if err := os.WriteFile(filepath.Join(root, filepath.FromSlash(rel)), []byte(rel), 0o600); err != nil {
			t.Fatal(err)
		}
	}

	fakeDir := t.TempDir()
	fakeSrc := filepath.Join(fakeDir, "main.go")
	if err := os.WriteFile(fakeSrc, []byte(`package main
import "fmt"
func main() { fmt.Println("ask-reason 1.0.0") }
`), 0o600); err != nil {
		t.Fatal(err)
	}
	fakeExe := filepath.Join(fakeDir, "ask-reason")
	if runtime.GOOS == "windows" {
		fakeExe += ".exe"
	}
	cmd := exec.Command("go", "build", "-o", fakeExe, fakeSrc)
	cmd.Env = append(os.Environ(), "CGO_ENABLED=0")
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("build fake exe: %v\n%s", err, out)
	}

	t.Run("success", func(t *testing.T) {
		t.Parallel()
		outDir := filepath.Join(t.TempDir(), "dist")
		var stdout, stderr bytes.Buffer
		rc := run(context.Background(), []string{"--root", root, "--exe", fakeExe, "--out", outDir}, &stdout, &stderr)
		if rc != 0 || stderr.Len() != 0 {
			t.Fatalf("rc=%d stderr=%q", rc, stderr.String())
		}
		if !strings.Contains(stdout.String(), "ask-reason-windows.zip SHA-256:") {
			t.Fatalf("unexpected stdout:\n%s", stdout.String())
		}
	})

	t.Run("missing required flags", func(t *testing.T) {
		t.Parallel()
		var stdout, stderr bytes.Buffer
		rc := run(context.Background(), []string{"--root", root}, &stdout, &stderr)
		if rc != 1 || stdout.Len() != 0 || !strings.Contains(stderr.String(), "--exe is required") {
			t.Fatalf("rc=%d stdout=%q stderr=%q", rc, stdout.String(), stderr.String())
		}
	})

	t.Run("unknown flag", func(t *testing.T) {
		t.Parallel()
		var stdout, stderr bytes.Buffer
		rc := run(context.Background(), []string{"--unknown-flag"}, &stdout, &stderr)
		if rc != 1 || stdout.Len() != 0 || !strings.Contains(stderr.String(), "usage:") {
			t.Fatalf("rc=%d stdout=%q stderr=%q", rc, stdout.String(), stderr.String())
		}
	})

	t.Run("unexpected positional argument", func(t *testing.T) {
		t.Parallel()
		var stdout, stderr bytes.Buffer
		rc := run(context.Background(), []string{"--root", root, "--exe", fakeExe, "--out", t.TempDir(), "extra"}, &stdout, &stderr)
		if rc != 1 || stdout.Len() != 0 || !strings.Contains(stderr.String(), "unexpected positional arguments") {
			t.Fatalf("rc=%d stdout=%q stderr=%q", rc, stdout.String(), stderr.String())
		}
	})
}

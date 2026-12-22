package windowsdist_test

import (
	"archive/zip"
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/xml"
	"errors"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"testing"

	"github.com/pollenjp/ask-reason/internal/reporoot"
	"github.com/pollenjp/ask-reason/internal/windowsdist"
)

func buildFakeAskReasonExe(t *testing.T, output string, exitCode int, requireStagedName bool) string {
	t.Helper()
	dir := t.TempDir()
	srcPath := filepath.Join(dir, "fake_main.go")

	checkNameSnippet := ""
	if requireStagedName {
		checkNameSnippet = `
	if filepath.Base(os.Args[0]) != "ask-reason.exe" {
		_, _ = os.Stderr.WriteString("expected argv[0] base ask-reason.exe, got " + filepath.Base(os.Args[0]) + "\n")
		os.Exit(99)
	}
`
	}

	src := `package main

import (
	"os"
	"path/filepath"
)

var _ = filepath.Base

func main() {
` + checkNameSnippet + `
	if len(os.Args) != 2 || os.Args[1] != "--version" {
		os.Exit(2)
	}
	_, _ = os.Stdout.WriteString(` + quoteGoString(output) + `)
	os.Exit(` + itoa(exitCode) + `)
}
`
	if err := os.WriteFile(srcPath, []byte(src), 0o600); err != nil {
		t.Fatal(err)
	}

	// Name the input binary differently from ask-reason.exe to verify that
	// Build stages it as ask-reason.exe before running --version.
	binName := "built-binary"
	if runtime.GOOS == "windows" {
		binName += ".exe"
	}
	binPath := filepath.Join(dir, binName)
	cmd := exec.Command("go", "build", "-o", binPath, srcPath)
	cmd.Env = append(os.Environ(), "CGO_ENABLED=0")
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("go build fake exe: %v\n%s", err, out)
	}
	return binPath
}

func quoteGoString(s string) string {
	var b strings.Builder
	b.WriteByte('"')
	for i := 0; i < len(s); i++ {
		switch s[i] {
		case '\\':
			b.WriteString(`\\`)
		case '"':
			b.WriteString(`\"`)
		case '\n':
			b.WriteString(`\n`)
		case '\r':
			b.WriteString(`\r`)
		case '\t':
			b.WriteString(`\t`)
		default:
			b.WriteByte(s[i])
		}
	}
	b.WriteByte('"')
	return b.String()
}

func itoa(n int) string {
	if n == 0 {
		return "0"
	}
	neg := n < 0
	if neg {
		n = -n
	}
	var digits [20]byte
	i := len(digits)
	for n > 0 {
		i--
		digits[i] = byte('0' + n%10)
		n /= 10
	}
	if neg {
		i--
		digits[i] = '-'
	}
	return string(digits[i:])
}

func makeFixtureRoot(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	if err := os.MkdirAll(filepath.Join(root, "skill"), 0o750); err != nil {
		t.Fatal(err)
	}
	for _, rel := range windowsdist.TopFiles {
		full := filepath.Join(root, filepath.FromSlash(rel))
		if err := os.WriteFile(full, []byte("contents of "+rel+"\n"), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	return root
}

func TestBuildSuccessZipSHA256AndSummary(t *testing.T) {
	t.Parallel()

	root := makeFixtureRoot(t)
	// Simulate Windows CRLF stdout from `ask-reason.exe --version` and require staged filename `ask-reason.exe`.
	exePath := buildFakeAskReasonExe(t, "ask-reason 0.4.1\r\n", 0, true)
	outDir := filepath.Join(t.TempDir(), "dist")
	summaryFile := filepath.Join(t.TempDir(), "step-summary.md")

	// Pre-populate stale staging folder and old zip to confirm clean replacement.
	staleStage := filepath.Join(outDir, windowsdist.DistName)
	if err := os.MkdirAll(staleStage, 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(staleStage, "stale.txt"), []byte("stale"), 0o600); err != nil {
		t.Fatal(err)
	}

	res, err := windowsdist.Build(context.Background(), windowsdist.Options{
		Root:            root,
		Exe:             exePath,
		Out:             outDir,
		StepSummaryPath: summaryFile,
	})
	if err != nil {
		t.Fatalf("Build failed: %v", err)
	}

	if res.Version != "ask-reason 0.4.1" {
		t.Fatalf("Version = %q, want %q", res.Version, "ask-reason 0.4.1")
	}

	// Stage directory must be removed so dist/ only holds release artifacts.
	if _, statErr := os.Stat(staleStage); !os.IsNotExist(statErr) {
		t.Fatalf("stage directory %s still exists after Build", staleStage)
	}

	// Verify zip entries: exact names, '/' separators, Deflate method, exact file contents.
	wantEntries := []string{
		"ask-reason-windows/CHANGELOG.md",
		"ask-reason-windows/LICENSE-APACHE",
		"ask-reason-windows/LICENSE-MIT",
		"ask-reason-windows/README.ja.md",
		"ask-reason-windows/README.md",
		"ask-reason-windows/SKILL.md",
		"ask-reason-windows/ask-reason.exe",
	}
	if !slices.Equal(res.Entries, wantEntries) {
		t.Fatalf("Entries = %v, want %v", res.Entries, wantEntries)
	}

	zr, err := zip.OpenReader(res.ZipPath)
	if err != nil {
		t.Fatal(err)
	}
	defer func() {
		_ = zr.Close()
	}()

	gotContents := make(map[string][]byte, len(zr.File))
	for _, f := range zr.File {
		if strings.Contains(f.Name, `\`) {
			t.Errorf("zip entry %q uses backslash separator", f.Name)
		}
		if f.Method != zip.Deflate {
			t.Errorf("zip entry %q method = %d, want Deflate (%d)", f.Name, f.Method, zip.Deflate)
		}
		rc, openErr := f.Open()
		if openErr != nil {
			t.Fatal(openErr)
		}
		data, readErr := io.ReadAll(rc)
		_ = rc.Close()
		if readErr != nil {
			t.Fatal(readErr)
		}
		gotContents[f.Name] = data
	}

	exeBytes, err := os.ReadFile(exePath)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(gotContents["ask-reason-windows/ask-reason.exe"], exeBytes) {
		t.Fatal("ask-reason.exe bytes inside zip do not match input executable")
	}
	for _, rel := range windowsdist.TopFiles {
		entry := "ask-reason-windows/" + filepath.Base(rel)
		want := []byte("contents of " + rel + "\n")
		if !bytes.Equal(gotContents[entry], want) {
			t.Errorf("entry %s content = %q, want %q", entry, gotContents[entry], want)
		}
	}

	// Verify .sha256 format: lowercase 64-char hex, two spaces, filename, single LF, no CR, no BOM.
	zipBytes, err := os.ReadFile(res.ZipPath)
	if err != nil {
		t.Fatal(err)
	}
	sum := sha256.Sum256(zipBytes)
	wantHash := hex.EncodeToString(sum[:])
	if res.SHA256 != wantHash {
		t.Fatalf("res.SHA256 = %q, want %q", res.SHA256, wantHash)
	}

	shaBytes, err := os.ReadFile(res.SHA256Path)
	if err != nil {
		t.Fatal(err)
	}
	wantSHAContent := wantHash + "  ask-reason-windows.zip\n"
	if string(shaBytes) != wantSHAContent {
		t.Fatalf(".sha256 content = %q, want %q", string(shaBytes), wantSHAContent)
	}
	if bytes.Contains(shaBytes, []byte("\r")) {
		t.Fatal(".sha256 file must use LF line ending, found CR")
	}
	if bytes.HasPrefix(shaBytes, []byte{0xEF, 0xBB, 0xBF}) {
		t.Fatal(".sha256 file must not start with UTF-8 BOM")
	}

	// Verify summary and GITHUB_STEP_SUMMARY file.
	if !strings.HasPrefix(res.Summary, "ask-reason-windows.zip SHA-256: "+wantHash+" (ask-reason 0.4.1)\n\nEntries:\n\n") {
		t.Fatalf("unexpected summary:\n%s", res.Summary)
	}
	stepSummaryBytes, err := os.ReadFile(summaryFile)
	if err != nil {
		t.Fatal(err)
	}
	if string(stepSummaryBytes) != res.Summary {
		t.Fatalf("GITHUB_STEP_SUMMARY = %q, want %q", string(stepSummaryBytes), res.Summary)
	}
}

func TestEntriesMatchWiXInstallerWxs(t *testing.T) {
	t.Parallel()

	repoRoot, err := reporoot.Find("")
	if err != nil {
		t.Fatal(err)
	}
	wxsData, err := os.ReadFile(filepath.Join(repoRoot, "installer", "windows", "ask-reason.wxs"))
	if err != nil {
		t.Fatal(err)
	}

	var inWxs []string
	dec := xml.NewDecoder(bytes.NewReader(wxsData))
	for {
		tok, tokErr := dec.Token()
		if errors.Is(tokErr, io.EOF) {
			break
		}
		if tokErr != nil {
			t.Fatal(tokErr)
		}
		se, ok := tok.(xml.StartElement)
		if !ok || se.Name.Local != "File" {
			continue
		}
		for _, attr := range se.Attr {
			if attr.Name.Local == "Source" {
				const prefix = `$(var.StageDir)\`
				if !strings.HasPrefix(attr.Value, prefix) {
					t.Fatalf("unexpected File Source %q in ask-reason.wxs", attr.Value)
				}
				name := strings.TrimPrefix(attr.Value, prefix)
				inWxs = append(inWxs, windowsdist.DistName+"/"+name)
			}
		}
	}
	slices.Sort(inWxs)

	want := windowsdist.ExpectedEntries()
	if !slices.Equal(inWxs, want) {
		t.Fatalf("installer/windows/ask-reason.wxs files %v differ from windows-dist ExpectedEntries %v", inWxs, want)
	}
}

func TestBuildVersionAndInputErrors(t *testing.T) {
	t.Parallel()

	root := makeFixtureRoot(t)

	t.Run("non-zero exit from --version", func(t *testing.T) {
		t.Parallel()
		exe := buildFakeAskReasonExe(t, "boom\n", 3, false)
		_, err := windowsdist.Build(context.Background(), windowsdist.Options{
			Root: root,
			Exe:  exe,
			Out:  filepath.Join(t.TempDir(), "dist"),
		})
		want := "ask-reason.exe --version: exit 3, 'boom'"
		if err == nil || err.Error() != want {
			t.Fatalf("err = %v, want %q", err, want)
		}
	})

	for _, badOut := range []string{
		"",
		"ask-reason v0.4.1\n",
		"ask-reason 0.4\n",
		"ask-reason 0.4.1-rc.1\n",
		"ask-reason 0.4.1\nextra line\n",
		"other-tool 0.4.1\n",
	} {
		t.Run("malformed version output "+badOut, func(t *testing.T) {
			t.Parallel()
			exe := buildFakeAskReasonExe(t, badOut, 0, false)
			outDir := filepath.Join(t.TempDir(), "dist")
			_, err := windowsdist.Build(context.Background(), windowsdist.Options{
				Root: root,
				Exe:  exe,
				Out:  outDir,
			})
			if err == nil || !strings.HasPrefix(err.Error(), "ask-reason.exe --version: exit 0, ") {
				t.Fatalf("badOut=%q: err = %v, want version error", badOut, err)
			}
			// Staging directory must still be cleaned up on failure.
			if _, statErr := os.Stat(filepath.Join(outDir, windowsdist.DistName)); !os.IsNotExist(statErr) {
				t.Fatalf("stage directory was not cleaned up on failure")
			}
		})
	}

	t.Run("missing exe file", func(t *testing.T) {
		t.Parallel()
		_, err := windowsdist.Build(context.Background(), windowsdist.Options{
			Root: root,
			Exe:  filepath.Join(t.TempDir(), "missing.exe"),
			Out:  filepath.Join(t.TempDir(), "dist"),
		})
		if err == nil {
			t.Fatal("expected error for missing exe")
		}
	})

	t.Run("missing top-level source file", func(t *testing.T) {
		t.Parallel()
		incompleteRoot := makeFixtureRoot(t)
		if err := os.Remove(filepath.Join(incompleteRoot, "README.ja.md")); err != nil {
			t.Fatal(err)
		}
		exe := buildFakeAskReasonExe(t, "ask-reason 0.4.1\n", 0, false)
		_, err := windowsdist.Build(context.Background(), windowsdist.Options{
			Root: incompleteRoot,
			Exe:  exe,
			Out:  filepath.Join(t.TempDir(), "dist"),
		})
		if err == nil || !strings.Contains(err.Error(), "README.ja.md") {
			t.Fatalf("err = %v, expected missing README.ja.md error", err)
		}
	})

	t.Run("VerifyZipEntries rejects unexpected zip contents", func(t *testing.T) {
		t.Parallel()
		badZip := filepath.Join(t.TempDir(), "bad.zip")
		f, err := os.Create(badZip)
		if err != nil {
			t.Fatal(err)
		}
		zw := zip.NewWriter(f)
		w, err := zw.Create("ask-reason-windows/unexpected.txt")
		if err != nil {
			t.Fatal(err)
		}
		_, _ = w.Write([]byte("unexpected"))
		if err = zw.Close(); err != nil {
			t.Fatal(err)
		}
		if err = f.Close(); err != nil {
			t.Fatal(err)
		}

		_, err = windowsdist.VerifyZipEntries(badZip)
		if err == nil || !strings.Contains(err.Error(), "unexpected entries in ask-reason-windows.zip") {
			t.Fatalf("err = %v, want unexpected entries error", err)
		}
	})
}

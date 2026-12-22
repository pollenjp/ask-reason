// Adapted from op-reason (.github/scripts/windows-dist.ps1).

package windowsdist

import (
	"archive/zip"
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

const (
	// DistName is the archive base name and top-level directory inside the zip.
	DistName = "ask-reason-windows"
	// ExeName is the executable file name inside the staged folder.
	ExeName = "ask-reason.exe"
)

// TopFiles lists the repository-relative files packaged alongside ask-reason.exe.
var TopFiles = []string{
	"skill/SKILL.md",
	"README.md",
	"README.ja.md",
	"CHANGELOG.md",
	"LICENSE-MIT",
	"LICENSE-APACHE",
}

var versionOutputRe = regexp.MustCompile(`\Aask-reason [0-9]+\.[0-9]+\.[0-9]+\z`)

// Options configures Build.
type Options struct {
	Root            string
	Exe             string
	Out             string
	StepSummaryPath string
}

// Result holds the artifacts and metadata produced by Build.
type Result struct {
	ZipPath    string
	SHA256Path string
	SHA256     string
	Version    string
	Entries    []string
	Summary    string
}

// Build stages ask-reason.exe and the top-level documentation/license files,
// verifies `ask-reason.exe --version`, creates ask-reason-windows.zip, verifies
// its entries, writes ask-reason-windows.zip.sha256 with LF ending, and
// optionally appends the summary to GITHUB_STEP_SUMMARY.
func Build(ctx context.Context, opts Options) (Result, error) {
	if opts.Root == "" {
		return Result{}, errors.New("root directory is required")
	}
	if opts.Exe == "" {
		return Result{}, errors.New("--exe is required")
	}
	if opts.Out == "" {
		return Result{}, errors.New("--out is required")
	}

	if err := requireRegularFile(opts.Exe); err != nil {
		return Result{}, fmt.Errorf("exe %s: %w", opts.Exe, err)
	}
	for _, rel := range TopFiles {
		src := filepath.Join(opts.Root, filepath.FromSlash(rel))
		if err := requireRegularFile(src); err != nil {
			return Result{}, fmt.Errorf("source file %s: %w", rel, err)
		}
	}

	if err := os.MkdirAll(opts.Out, 0o750); err != nil {
		return Result{}, fmt.Errorf("create output directory %s: %w", opts.Out, err)
	}
	outDir, err := filepath.Abs(opts.Out)
	if err != nil {
		return Result{}, fmt.Errorf("resolve output directory %s: %w", opts.Out, err)
	}

	stage := filepath.Join(outDir, DistName)
	if err = os.RemoveAll(stage); err != nil {
		return Result{}, fmt.Errorf("clean stage directory %s: %w", stage, err)
	}
	if err = os.MkdirAll(stage, 0o750); err != nil {
		return Result{}, fmt.Errorf("create stage directory %s: %w", stage, err)
	}
	defer func() {
		_ = os.RemoveAll(stage)
	}()

	stagedExe := filepath.Join(stage, ExeName)
	if err = copyFile(opts.Exe, stagedExe, 0o755); err != nil {
		return Result{}, fmt.Errorf("stage %s: %w", ExeName, err)
	}
	for _, rel := range TopFiles {
		src := filepath.Join(opts.Root, filepath.FromSlash(rel))
		dst := filepath.Join(stage, filepath.Base(rel))
		if err = copyFile(src, dst, 0o644); err != nil {
			return Result{}, fmt.Errorf("stage %s: %w", rel, err)
		}
	}

	version, err := checkExeVersion(ctx, stagedExe)
	if err != nil {
		return Result{}, err
	}

	zipPath := filepath.Join(outDir, DistName+".zip")
	if err = os.RemoveAll(zipPath); err != nil {
		return Result{}, fmt.Errorf("remove old zip %s: %w", zipPath, err)
	}
	if err = createZipFromStage(stage, zipPath); err != nil {
		return Result{}, err
	}
	if err = os.RemoveAll(stage); err != nil {
		return Result{}, fmt.Errorf("remove stage directory %s: %w", stage, err)
	}

	have, err := VerifyZipEntries(zipPath)
	if err != nil {
		return Result{}, err
	}

	hash, err := fileSHA256(zipPath)
	if err != nil {
		return Result{}, err
	}

	sha256Path := zipPath + ".sha256"
	shaLine := fmt.Sprintf("%s  %s.zip\n", hash, DistName)
	if err := os.WriteFile(sha256Path, []byte(shaLine), 0o644); err != nil {
		return Result{}, fmt.Errorf("write %s: %w", sha256Path, err)
	}

	summary := formatSummary(hash, version, have)
	if opts.StepSummaryPath != "" {
		if err := appendStepSummary(opts.StepSummaryPath, summary); err != nil {
			return Result{}, err
		}
	}

	return Result{
		ZipPath:    zipPath,
		SHA256Path: sha256Path,
		SHA256:     hash,
		Version:    version,
		Entries:    have,
		Summary:    summary,
	}, nil
}

// ExpectedEntries returns the sorted list of zip entry names that
// ask-reason-windows.zip must contain.
func ExpectedEntries() []string {
	want := make([]string, 0, 1+len(TopFiles))
	want = append(want, DistName+"/"+ExeName)
	for _, rel := range TopFiles {
		want = append(want, DistName+"/"+filepath.Base(rel))
	}
	slices.Sort(want)
	return want
}

// VerifyZipEntries opens zipPath and verifies that its entry names match
// ExpectedEntries() and nothing else.
func VerifyZipEntries(zipPath string) ([]string, error) {
	zr, err := zip.OpenReader(zipPath)
	if err != nil {
		return nil, fmt.Errorf("open zip %s: %w", zipPath, err)
	}
	defer func() {
		_ = zr.Close()
	}()

	have := make([]string, 0, len(zr.File))
	for _, f := range zr.File {
		have = append(have, f.Name)
	}
	slices.Sort(have)

	want := ExpectedEntries()
	if !slices.Equal(want, have) {
		return nil, fmt.Errorf("unexpected entries in %s.zip: %s", DistName, strings.Join(have, ", "))
	}
	return have, nil
}

func checkExeVersion(ctx context.Context, exePath string) (string, error) {
	cmd := exec.CommandContext(ctx, exePath, "--version")
	cmd.Stdin = nil
	var stdout bytes.Buffer
	cmd.Stdout = &stdout

	err := cmd.Run()
	printed := strings.ReplaceAll(stdout.String(), "\r\n", "\n")
	printed = strings.TrimSuffix(printed, "\n")

	if err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			return "", fmt.Errorf("%s --version: exit %d, '%s'", ExeName, exitErr.ExitCode(), printed)
		}
		return "", fmt.Errorf("run %s --version: %w", ExeName, err)
	}

	if !versionOutputRe.MatchString(printed) {
		return "", fmt.Errorf("%s --version: exit 0, '%s'", ExeName, printed)
	}
	return printed, nil
}

func createZipFromStage(stageDir, zipPath string) (retErr error) {
	entries, err := os.ReadDir(stageDir)
	if err != nil {
		return fmt.Errorf("read stage directory %s: %w", stageDir, err)
	}

	names := make([]string, 0, len(entries))
	for _, entry := range entries {
		if entry.IsDir() {
			return fmt.Errorf("unexpected directory %s in stage", entry.Name())
		}
		names = append(names, entry.Name())
	}
	slices.Sort(names)

	zf, err := os.Create(zipPath)
	if err != nil {
		return fmt.Errorf("create zip %s: %w", zipPath, err)
	}
	defer func() {
		if closeErr := zf.Close(); closeErr != nil && retErr == nil {
			retErr = fmt.Errorf("close zip file %s: %w", zipPath, closeErr)
		}
	}()

	zw := zip.NewWriter(zf)
	defer func() {
		if closeErr := zw.Close(); closeErr != nil && retErr == nil {
			retErr = fmt.Errorf("finalize zip %s: %w", zipPath, closeErr)
		}
	}()

	for _, name := range names {
		fullPath := filepath.Join(stageDir, name)
		if err := addFileToZip(zw, fullPath, DistName+"/"+name); err != nil {
			return err
		}
	}
	return nil
}

func addFileToZip(zw *zip.Writer, srcPath, entryName string) error {
	info, err := os.Stat(srcPath)
	if err != nil {
		return fmt.Errorf("stat %s: %w", srcPath, err)
	}
	hdr, err := zip.FileInfoHeader(info)
	if err != nil {
		return fmt.Errorf("zip header for %s: %w", srcPath, err)
	}
	// Always use '/' inside zip archives regardless of host OS.
	hdr.Name = entryName
	hdr.Method = zip.Deflate

	w, err := zw.CreateHeader(hdr)
	if err != nil {
		return fmt.Errorf("create zip entry %s: %w", entryName, err)
	}

	f, err := os.Open(srcPath)
	if err != nil {
		return fmt.Errorf("open %s: %w", srcPath, err)
	}
	defer func() {
		_ = f.Close()
	}()

	if _, err := io.Copy(w, f); err != nil {
		return fmt.Errorf("write zip entry %s: %w", entryName, err)
	}
	return nil
}

func requireRegularFile(path string) error {
	info, err := os.Stat(path)
	if err != nil {
		return err
	}
	if !info.Mode().IsRegular() {
		return errors.New("not a regular file")
	}
	return nil
}

func copyFile(src, dst string, mode os.FileMode) (retErr error) {
	info, err := os.Stat(src)
	if err != nil {
		return err
	}
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer func() {
		_ = in.Close()
	}()

	out, err := os.OpenFile(dst, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, mode)
	if err != nil {
		return err
	}
	closed := false
	defer func() {
		if !closed {
			_ = out.Close()
		}
	}()

	if _, err := io.Copy(out, in); err != nil {
		return err
	}
	closed = true
	if err := out.Close(); err != nil {
		return err
	}
	return os.Chtimes(dst, info.ModTime(), info.ModTime())
}

func fileSHA256(path string) (string, error) {
	f, err := os.Open(path)
	if err != nil {
		return "", fmt.Errorf("open %s for sha256: %w", path, err)
	}
	defer func() {
		_ = f.Close()
	}()

	h := sha256.New()
	if _, err := io.Copy(h, f); err != nil {
		return "", fmt.Errorf("hash %s: %w", path, err)
	}
	return hex.EncodeToString(h.Sum(nil)), nil
}

func formatSummary(hash, version string, entries []string) string {
	lines := make([]string, 0, 4+len(entries))
	lines = append(lines,
		fmt.Sprintf("%s.zip SHA-256: %s (%s)", DistName, hash, version),
		"",
		"Entries:",
		"",
	)
	for _, entry := range entries {
		lines = append(lines, fmt.Sprintf("- `%s`", entry))
	}
	return strings.Join(lines, "\n") + "\n"
}

func appendStepSummary(path, summary string) (retErr error) {
	f, err := os.OpenFile(path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o644)
	if err != nil {
		return fmt.Errorf("open GITHUB_STEP_SUMMARY %s: %w", path, err)
	}
	defer func() {
		if closeErr := f.Close(); closeErr != nil && retErr == nil {
			retErr = fmt.Errorf("close GITHUB_STEP_SUMMARY %s: %w", path, closeErr)
		}
	}()

	if _, err := io.WriteString(f, summary); err != nil {
		return fmt.Errorf("write GITHUB_STEP_SUMMARY %s: %w", path, err)
	}
	return nil
}

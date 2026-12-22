// Adapted from op-reason (.github/scripts/windows-dist.ps1).

package main

import (
	"context"
	"flag"
	"fmt"
	"io"
	"os"

	"github.com/pollenjp/ask-reason/internal/reporoot"
	"github.com/pollenjp/ask-reason/internal/windowsdist"
)

func main() {
	os.Exit(run(context.Background(), os.Args[1:], os.Stdout, os.Stderr))
}

func run(ctx context.Context, args []string, stdout, stderr io.Writer) int {
	var exePath string
	var outDir string
	var rootDir string

	fs := flag.NewFlagSet("windows-dist", flag.ContinueOnError)
	fs.SetOutput(io.Discard)
	fs.StringVar(&exePath, "exe", "", "path to built ask-reason.exe")
	fs.StringVar(&outDir, "out", "", "output directory for ask-reason-windows.zip and .sha256")
	fs.StringVar(&rootDir, "root", "", "repository root directory (auto-detected when empty)")

	if err := fs.Parse(args); err != nil {
		_, _ = fmt.Fprintf(stderr, "windows-dist: %v\nusage: windows-dist --exe <path> --out <dir> [--root <dir>]\n", err)
		return 1
	}
	if fs.NArg() > 0 {
		_, _ = fmt.Fprintf(stderr, "windows-dist: unexpected positional arguments: %v\nusage: windows-dist --exe <path> --out <dir> [--root <dir>]\n", fs.Args())
		return 1
	}

	if rootDir == "" {
		found, err := reporoot.Find("")
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "windows-dist: %v\n", err)
			return 1
		}
		rootDir = found
	}

	res, err := windowsdist.Build(ctx, windowsdist.Options{
		Root:            rootDir,
		Exe:             exePath,
		Out:             outDir,
		StepSummaryPath: os.Getenv("GITHUB_STEP_SUMMARY"),
	})
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "windows-dist: %v\n", err)
		return 1
	}

	_, _ = io.WriteString(stdout, res.Summary)
	return 0
}

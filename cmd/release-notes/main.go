// Adapted from op-reason (.github/scripts/release-notes.sh).

package main

import (
	"fmt"
	"io"
	"os"
	"strings"

	"github.com/pollenjp/ask-reason/internal/releasenotes"
	"github.com/pollenjp/ask-reason/internal/reporoot"
)

func main() {
	os.Exit(run(os.Args[1:], os.Stdout, os.Stderr))
}

func run(args []string, stdout, stderr io.Writer) int {
	rootDir := ""
	var positional []string

	for i := 0; i < len(args); i++ {
		arg := args[i]
		switch {
		case arg == "--":
			positional = append(positional, args[i+1:]...)
			i = len(args)
		case arg == "--root":
			if i+1 >= len(args) {
				_, _ = fmt.Fprintln(stderr, "release-notes: --root requires a directory argument")
				return 1
			}
			i++
			rootDir = args[i]
		case strings.HasPrefix(arg, "--root="):
			rootDir = strings.TrimPrefix(arg, "--root=")
		default:
			positional = append(positional, arg)
		}
	}

	if len(positional) > 1 {
		_, _ = fmt.Fprintln(stderr, "release-notes: usage: release-notes [--root <dir>] [<tag>]")
		return 1
	}

	if rootDir == "" {
		found, err := reporoot.Find("")
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "release-notes: %v\n", err)
			return 1
		}
		rootDir = found
	}

	hasTag := len(positional) == 1
	tag := ""
	if hasTag {
		tag = positional[0]
	}

	notes, err := releasenotes.Generate(rootDir, hasTag, tag)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "release-notes: %v\n", err)
		return 1
	}

	_, _ = io.WriteString(stdout, notes)
	return 0
}

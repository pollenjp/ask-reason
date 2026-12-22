// Adapted from op-reason (.github/scripts/release-notes.sh).

package releasenotes

import (
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
)

// ValidationError reports a release-notes validation failure whose message is
// formatted directly for user-facing CLI output.
type ValidationError struct {
	Msg string
}

func (e *ValidationError) Error() string {
	return e.Msg
}

var versionLineRe = regexp.MustCompile(`^version *= *"([^"]*)"`)

const assetsBlock = "## Assets\n\n" +
	"See the [README](https://github.com/pollenjp/ask-reason#readme) for installation. `ask-reason-<arch>-linux` is the\n" +
	"executable for Linux and WSL. `ask-reason-windows.msi` installs `ask-reason.exe` for the current user, without\n" +
	"administrator rights, and adds it to the user's `PATH`; `ask-reason-windows.zip` holds the same files: `ask-reason.exe`\n" +
	"with the guide for agents, the READMEs, the changelog and the licenses. Neither is signed. On a WSL machine, install\n" +
	"the Linux executable in WSL and one of the two on Windows. Each asset has a `.sha256` file."

// Generate validates workspace versions, the optional release tag, and the
// CHANGELOG.md section for the version, then returns the formatted release
// notes with wrapped paragraph and list lines joined.
func Generate(root string, hasTag bool, tag string) (string, error) {
	version, err := cargoWorkspaceVersion(filepath.Join(root, "Cargo.toml"))
	if err != nil {
		return "", err
	}
	if version == "" {
		return "", &ValidationError{Msg: "Cargo.toml has no version in its [workspace.package] table"}
	}

	winVersion, err := cargoWorkspaceVersion(filepath.Join(root, "crates", "ask-reason-win", "Cargo.toml"))
	if err != nil {
		return "", err
	}
	if winVersion != version {
		return "", &ValidationError{
			Msg: fmt.Sprintf("crates/ask-reason-win/Cargo.toml has version '%s', Cargo.toml has %s", winVersion, version),
		}
	}

	if hasTag && !validTag(tag, version) {
		return "", &ValidationError{
			Msg: fmt.Sprintf(
				"the tag %s is neither v%s nor v%s-<pre-release> (%s is the version in Cargo.toml)",
				tag, version, version, version,
			),
		}
	}

	section, err := changelogSection(filepath.Join(root, "CHANGELOG.md"), version)
	if err != nil {
		return "", err
	}
	if section == "" {
		return "", &ValidationError{
			Msg: fmt.Sprintf("CHANGELOG.md has no section \"## %s — <date>\", or it is empty", version),
		}
	}

	raw := fmt.Sprintf("## Changes\n\n%s\n\n%s\n", section, assetsBlock)
	return Unwrap(raw), nil
}

func validTag(tag, version string) bool {
	exact := "v" + version
	if tag == exact {
		return true
	}
	prefix := exact + "-"
	return strings.HasPrefix(tag, prefix) && len(tag) > len(prefix)
}

func cargoWorkspaceVersion(path string) (string, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return "", err
	}
	table := ""
	for _, line := range splitLines(string(data)) {
		if strings.HasPrefix(line, "[") {
			table = line
			continue
		}
		if table == "[workspace.package]" {
			if m := versionLineRe.FindStringSubmatch(line); m != nil {
				return m[1], nil
			}
		}
	}
	return "", nil
}

func changelogSection(path, version string) (string, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return "", err
	}

	var collected []string
	found := false
	first := -1
	last := -1

	for _, line := range splitLines(string(data)) {
		if strings.HasPrefix(line, "## ") {
			if found {
				break
			}
			fields := splitSpaceTab(line)
			found = len(fields) >= 2 && fields[1] == version
			continue
		}
		if found {
			idx := len(collected)
			collected = append(collected, line)
			if strings.TrimLeft(line, " \t") != "" {
				if first < 0 {
					first = idx
				}
				last = idx
			}
		}
	}

	if first < 0 {
		return "", nil
	}
	return strings.Join(collected[first:last+1], "\n"), nil
}

// Unwrap joins wrapped lines of paragraphs and list items while keeping lines
// that start a block (list items, headings, quotes, table rows, HTML) and
// fenced code blocks intact. Output always uses LF line endings.
func Unwrap(input string) string {
	var out []string
	buf := ""
	fence := false

	flush := func() {
		if buf != "" {
			out = append(out, buf)
			buf = ""
		}
	}

	for _, line := range splitLines(input) {
		trimmed := strings.TrimLeft(line, " \t")
		if strings.HasPrefix(trimmed, "```") {
			flush()
			fence = !fence
			out = append(out, line)
			continue
		}
		if fence {
			out = append(out, line)
			continue
		}
		if trimmed == "" {
			flush()
			out = append(out, "")
			continue
		}
		if startsBlock(trimmed) {
			flush()
			buf = line
			if strings.HasPrefix(trimmed, "#") {
				flush()
			}
			continue
		}
		if buf != "" {
			buf += " " + trimmed
		} else {
			buf = line
		}
	}
	flush()

	if len(out) == 0 {
		return ""
	}
	return strings.Join(out, "\n") + "\n"
}

func startsBlock(trimmed string) bool {
	if strings.HasPrefix(trimmed, "- ") || strings.HasPrefix(trimmed, "* ") || strings.HasPrefix(trimmed, "+ ") {
		return true
	}
	if strings.HasPrefix(trimmed, "#") ||
		strings.HasPrefix(trimmed, ">") ||
		strings.HasPrefix(trimmed, "|") ||
		strings.HasPrefix(trimmed, "<") {
		return true
	}
	i := 0
	for i < len(trimmed) && trimmed[i] >= '0' && trimmed[i] <= '9' {
		i++
	}
	if i > 0 && i+1 < len(trimmed) && (trimmed[i] == '.' || trimmed[i] == ')') && trimmed[i+1] == ' ' {
		return true
	}
	return false
}

func splitLines(s string) []string {
	s = strings.ReplaceAll(s, "\r\n", "\n")
	s = strings.TrimSuffix(s, "\n")
	if s == "" {
		return nil
	}
	return strings.Split(s, "\n")
}

func splitSpaceTab(s string) []string {
	return strings.FieldsFunc(s, func(r rune) bool {
		return r == ' ' || r == '\t'
	})
}

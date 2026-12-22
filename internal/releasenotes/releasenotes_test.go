// Adapted from op-reason (tests/release-notes.test.sh).

package releasenotes_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/pollenjp/ask-reason/internal/releasenotes"
	"github.com/pollenjp/ask-reason/internal/reporoot"
)

const sampleChangelog = `# Changelog

## Unreleased

- next

## 1.2.3 — 2027-01-01


- **One.** A first item, wrapped
  over two lines.
- Two
  - nested, wrapped
    too
- Three
1. Ordered item
   wrapped onto second line.
2) Paren ordered
   wrapped too.

A paragraph, wrapped
over lines.

### Below

> a quote
> of two lines

| a | b |
| --- | --- |

<details>
<summary>HTML stays separate</summary>
</details>

` + "```text\ncode stays\n  as it is\n\n- inside fence stays untouched\n```" + `


## 1.2.2 — 2026-12-01

- old
`

func writeFixtureRepo(t *testing.T, version, winVersion, changelog string) string {
	t.Helper()
	dir := t.TempDir()
	if err := os.MkdirAll(filepath.Join(dir, "crates", "ask-reason-win"), 0o750); err != nil {
		t.Fatal(err)
	}

	cargoToml := `[workspace]
members = ["a"]

[package]
version = "9.9.9"

[workspace.package]
version = "` + version + `"
edition = "2024"

[workspace.dependencies]
serde = { version = "1.0" }
`
	if err := os.WriteFile(filepath.Join(dir, "Cargo.toml"), []byte(cargoToml), 0o600); err != nil {
		t.Fatal(err)
	}

	winCargoToml := "[workspace.package]\nversion = \"" + winVersion + "\"\n"
	if err := os.WriteFile(filepath.Join(dir, "crates", "ask-reason-win", "Cargo.toml"), []byte(winCargoToml), 0o600); err != nil {
		t.Fatal(err)
	}

	if err := os.WriteFile(filepath.Join(dir, "CHANGELOG.md"), []byte(changelog), 0o600); err != nil {
		t.Fatal(err)
	}
	return dir
}

func TestGenerateFormattingAndBlocks(t *testing.T) {
	t.Parallel()

	dir := writeFixtureRepo(t, "1.2.3", "1.2.3", sampleChangelog)
	got, err := releasenotes.Generate(dir, false, "")
	if err != nil {
		t.Fatalf("Generate unexpected error: %v", err)
	}

	wantChanges := "## Changes\n\n" +
		"- **One.** A first item, wrapped over two lines.\n" +
		"- Two\n" +
		"  - nested, wrapped too\n" +
		"- Three\n" +
		"1. Ordered item wrapped onto second line.\n" +
		"2) Paren ordered wrapped too.\n\n" +
		"A paragraph, wrapped over lines.\n\n" +
		"### Below\n\n" +
		"> a quote\n" +
		"> of two lines\n\n" +
		"| a | b |\n" +
		"| --- | --- |\n\n" +
		"<details>\n" +
		"<summary>HTML stays separate</summary>\n" +
		"</details>\n\n" +
		"```text\n" +
		"code stays\n" +
		"  as it is\n\n" +
		"- inside fence stays untouched\n" +
		"```\n\n" +
		"## Assets\n\n"

	if !strings.HasPrefix(got, wantChanges) {
		t.Fatalf("unexpected Changes section:\ngot:\n%s\nwant prefix:\n%s", got, wantChanges)
	}

	assets := strings.TrimPrefix(got, wantChanges)
	if strings.Count(assets, "\n") != 1 || !strings.HasSuffix(assets, "\n") {
		t.Fatalf("expected Assets paragraph to be unwrapped onto one LF-terminated line, got %q", assets)
	}
	for _, snippet := range []string{
		"`ask-reason-<arch>-linux` is the executable for Linux and WSL.",
		"`ask-reason-windows.msi`",
		"`ask-reason-windows.zip`",
		"`.sha256` file.",
	} {
		if !strings.Contains(assets, snippet) {
			t.Errorf("Assets paragraph missing %q: %s", snippet, assets)
		}
	}

	for _, excluded := range []string{"- next", "- old", "Unreleased", "1.2.2", "9.9.9"} {
		if strings.Contains(got, excluded) {
			t.Errorf("output unexpectedly contains %q:\n%s", excluded, got)
		}
	}
	if strings.Contains(got, "\r") {
		t.Errorf("output contains CR byte")
	}
}

func TestGenerateCRLFInputs(t *testing.T) {
	t.Parallel()

	crlfChangelog := strings.ReplaceAll(sampleChangelog, "\n", "\r\n")
	dir := writeFixtureRepo(t, "1.2.3", "1.2.3", crlfChangelog)
	for _, rel := range []string{"Cargo.toml", filepath.Join("crates", "ask-reason-win", "Cargo.toml")} {
		p := filepath.Join(dir, rel)
		b, err := os.ReadFile(p)
		if err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte(strings.ReplaceAll(string(b), "\n", "\r\n")), 0o600); err != nil {
			t.Fatal(err)
		}
	}

	gotCRLF, err := releasenotes.Generate(dir, true, "v1.2.3")
	if err != nil {
		t.Fatalf("Generate on CRLF files failed: %v", err)
	}

	lfDir := writeFixtureRepo(t, "1.2.3", "1.2.3", sampleChangelog)
	gotLF, err := releasenotes.Generate(lfDir, true, "v1.2.3")
	if err != nil {
		t.Fatal(err)
	}

	if gotCRLF != gotLF {
		t.Fatalf("CRLF output differed from LF output:\ngot:\n%q\nwant:\n%q", gotCRLF, gotLF)
	}
}

func TestGenerateTags(t *testing.T) {
	t.Parallel()

	dir := writeFixtureRepo(t, "1.2.3", "1.2.3", sampleChangelog)

	for _, valid := range []string{"v1.2.3", "v1.2.3-rc.1", "v1.2.3-beta"} {
		if _, err := releasenotes.Generate(dir, true, valid); err != nil {
			t.Errorf("tag %q unexpectedly failed: %v", valid, err)
		}
	}

	for _, invalid := range []string{"", "v1.2.4", "v1.2.30", "v1.2", "1.2.3", "v1.2.3-", "x", "-v1.2.3"} {
		_, err := releasenotes.Generate(dir, true, invalid)
		if err == nil {
			t.Errorf("tag %q unexpectedly succeeded", invalid)
			continue
		}
		want := "the tag " + invalid + " is neither v1.2.3 nor v1.2.3-<pre-release> (1.2.3 is the version in Cargo.toml)"
		if err.Error() != want {
			t.Errorf("tag %q error = %q, want %q", invalid, err.Error(), want)
		}
	}
}

func TestGenerateErrorsAndEdgeCases(t *testing.T) {
	t.Parallel()

	t.Run("mismatched ask-reason-win version", func(t *testing.T) {
		t.Parallel()
		dir := writeFixtureRepo(t, "1.2.3", "1.2.4", sampleChangelog)
		_, err := releasenotes.Generate(dir, false, "")
		want := "crates/ask-reason-win/Cargo.toml has version '1.2.4', Cargo.toml has 1.2.3"
		if err == nil || err.Error() != want {
			t.Fatalf("got err=%v, want %q", err, want)
		}
	})

	t.Run("missing workspace.package version in root Cargo.toml", func(t *testing.T) {
		t.Parallel()
		dir := writeFixtureRepo(t, "1.2.3", "1.2.3", sampleChangelog)
		noWsPkg := "[workspace]\nmembers = [\"a\"]\n\n[package]\nversion = \"1.2.3\"\n"
		if err := os.WriteFile(filepath.Join(dir, "Cargo.toml"), []byte(noWsPkg), 0o600); err != nil {
			t.Fatal(err)
		}
		_, err := releasenotes.Generate(dir, false, "")
		want := "Cargo.toml has no version in its [workspace.package] table"
		if err == nil || err.Error() != want {
			t.Fatalf("got err=%v, want %q", err, want)
		}
	})

	t.Run("missing section in CHANGELOG.md", func(t *testing.T) {
		t.Parallel()
		dir := writeFixtureRepo(t, "2.0.0", "2.0.0", sampleChangelog)
		_, err := releasenotes.Generate(dir, false, "")
		want := `CHANGELOG.md has no section "## 2.0.0 — <date>", or it is empty`
		if err == nil || err.Error() != want {
			t.Fatalf("got err=%v, want %q", err, want)
		}
	})

	t.Run("empty section in CHANGELOG.md", func(t *testing.T) {
		t.Parallel()
		emptySection := "# Changelog\n\n## 1.2.3 — 2027-01-01\n\n   \t  \n\n## 1.2.2 — 2026-12-01\n\n- old\n"
		dir := writeFixtureRepo(t, "1.2.3", "1.2.3", emptySection)
		_, err := releasenotes.Generate(dir, false, "")
		want := `CHANGELOG.md has no section "## 1.2.3 — <date>", or it is empty`
		if err == nil || err.Error() != want {
			t.Fatalf("got err=%v, want %q", err, want)
		}
	})

	t.Run("last section without date in heading", func(t *testing.T) {
		t.Parallel()
		lastSection := "# Changelog\n\n## 1.2.3\n\nThe first\nrelease.\n"
		dir := writeFixtureRepo(t, "1.2.3", "1.2.3", lastSection)
		got, err := releasenotes.Generate(dir, true, "v1.2.3")
		if err != nil {
			t.Fatalf("unexpected error: %v", err)
		}
		if !strings.HasPrefix(got, "## Changes\n\nThe first release.\n\n## Assets\n\n") {
			t.Fatalf("unexpected output:\n%s", got)
		}
	})

	t.Run("live repository passes", func(t *testing.T) {
		t.Parallel()
		root, err := reporoot.Find("")
		if err != nil {
			t.Fatal(err)
		}
		got, err := releasenotes.Generate(root, false, "")
		if err != nil {
			t.Fatalf("live repository Generate failed: %v", err)
		}
		if !strings.HasPrefix(got, "## Changes\n\n") || !strings.Contains(got, "\n\n## Assets\n\n") {
			t.Fatalf("unexpected live repository output:\n%s", got)
		}
	})
}

//! What the command line says: the usage, the hook's reasons for a denial, and the errors, in English or Japanese.

use crate::lang::Lang;
use crate::shell::Dialect;

/// The start of every line ask-reason writes for the agent or on stderr.
pub const PREFIX: &str = "ask-reason: ";

pub fn usage(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Usage:
  ask-reason run [options] [--] <command> [arguments…]
      Shows the window while the command runs (with --wait, only after Continue).
  ask-reason show [options] [--command <text>]
      Shows the window and prints its id (with --wait, waits for Continue or Stop).
  ask-reason close --id <id>
      Closes the window of that id.
  ask-reason hook claude|codex|agy
      The hook of a coding agent, before and after each shell command (input on stdin).
  ask-reason rules
      Lists the rules in effect and the errors of the rules file.
  ask-reason log [--since <n>(s|m|h|d)] [--all] [--json]
      Lists the calls of the last day (or of the period).
  ask-reason sound [get|set <value>|list|test [value]]
      Shows, sets, lists or tests the notification sound played when a window opens.
  ask-reason color [get|set|reset|list|preview]
      Shows, sets, resets, lists or previews the window color palette.
  ask-reason settings [get|set <key> <value>]
      Opens the settings window (Windows/WSL), or shows/updates settings from the command line.
  ask-reason --skill | --version | --help

Options of run and show:
  --reason <text>     why (default: $ASK_REASON)
  --rule <name>       take what is asked, the kind, waiting and the display from this rule
  --ask <text>        what will be asked (instead of the rule's)
  --kind <kind>       uac, login, approval, device or other
  --wait              wait for Continue or Stop (exit code 3 for Stop or no answer)
  --timeout <s>       seconds to answer (default 60)
  --toast             a toast for a few seconds instead of a window
Options of show only:
  --command <text>    the command to show
  --id <id>           the window's id (default: a new one)
  --agent <name>      claude, codex, agy or person (default: found among the parent processes)
  --pid <pid>         the process whose end closes the window (default: the parent process)
  --session <id>      the agent's session
  --cwd <dir>         the directory to show (default: the current one)
  --test-window       open in test mode (collapsed initially, [TEST] badge, test palette)

Environment: ASK_REASON (the reason), ASK_REASON_LANG (en or ja), ASK_REASON_RULES (the rules file),
ASK_REASON_SOUND (the notification sound), ASK_REASON_WIN_NOTIFY (on or off),
ASK_REASON_TEST_WINDOW (1 for test mode), ASK_REASON_EXE (WSL: the path of ask-reason.exe).
"
        }
        Lang::Ja => {
            "使い方:
  ask-reason run [オプション] [--] <コマンド> [引数…]
      コマンドが動く間、ウィンドウを出します (--wait なら「続ける」の後に動かします)。
  ask-reason show [オプション] [--command <文>]
      ウィンドウを出し、その id を出します (--wait なら「続ける」「やめる」を待ちます)。
  ask-reason close --id <id>
      その id のウィンドウを閉じます。
  ask-reason hook claude|codex|agy
      コーディングエージェントがシェルのコマンドを打つ前と後の hook です (呼び出しを stdin から読みます)。
  ask-reason rules
      効いている規則と、規則のファイルの誤りを出します。
  ask-reason log [--since <数>(s|m|h|d)] [--all] [--json]
      直近 1 日 (か、その期間) の呼び出しを出します。
  ask-reason sound [get|set <値>|list|test [値]]
      ウィンドウが開くときの通知音を表示・設定・一覧・試聴します。
  ask-reason color [get|set|reset|list|preview]
      ウィンドウのカラー設定を表示・設定・リセット・一覧・プレビューします。
  ask-reason settings [get|set <項目> <値>]
      設定画面を開きます (Windows/WSL)、または設定を CLI で表示・変更します。
  ask-reason --skill | --version | --help

run と show のオプション:
  --reason <文>       理由 (既定: $ASK_REASON)
  --rule <名前>       求めること・種類・待つか・出し方をこの規則から取る
  --ask <文>          求めること (規則の文の代わり)
  --kind <種類>       uac・login・approval・device・other
  --wait              「続ける」「やめる」を待つ (「やめる」・答えなしは終了コード 3)
  --timeout <秒>      答えを待つ秒 (既定 60)
  --toast             ウィンドウの代わりに数秒のトーストを出す
show だけのオプション:
  --command <文>      見せるコマンド
  --id <id>           ウィンドウの id (既定: 新しく作る)
  --agent <名前>      claude・codex・agy・person (既定: 親の process から探す)
  --pid <pid>         終わったらウィンドウを閉じる process (既定: 親の process)
  --session <id>      エージェントの会話の id
  --cwd <dir>         見せるディレクトリ (既定: 今のディレクトリ)
  --test-window       テストモードで開く (初期折りたたみ・[TEST] バッジ・テスト専用色)

環境変数: ASK_REASON (理由)・ASK_REASON_LANG (en か ja)・ASK_REASON_RULES (規則のファイル)・
ASK_REASON_SOUND (通知音)・ASK_REASON_WIN_NOTIFY (on か off)・ASK_REASON_TEST_WINDOW (1 でテストモード)・
ASK_REASON_EXE (WSL: ask-reason.exe のパス)。
"
        }
    }
}

pub fn hook_usage(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Usage: ask-reason hook claude|codex|agy\n  The hook of Claude Code, Codex CLI or Antigravity CLI before and after each shell command: it reads the\n  call on stdin. See the README (Hooks).\n"
        }
        Lang::Ja => {
            "使い方: ask-reason hook claude|codex|agy\n  Claude Code・Codex CLI・Antigravity CLI がシェルのコマンドを打つ前と後の hook です。呼び出しを stdin から\n  読みます。README の「hook」を見てください。\n"
        }
    }
}

pub fn sound_usage(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Usage:
  ask-reason sound [get]          Show the current notification sound setting
  ask-reason sound set <value>    Set the notification sound (default, off, a preset name, or an absolute .wav path)
  ask-reason sound list           List the built-in sound presets
  ask-reason sound test [value]   Play the notification sound (or the given value)
"
        }
        Lang::Ja => {
            "使い方:
  ask-reason sound [get]          今の通知音の設定を出します
  ask-reason sound set <値>       通知音を設定します (default・off・プリセット名・.wav の絶対パス)
  ask-reason sound list           内蔵の通知音プリセットを一覧します
  ask-reason sound test [値]      通知音 (または指定した値) を試聴します
"
        }
    }
}

/// Why notification sound commands are unavailable: on Linux without WSL.
pub fn sound_unsupported(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "ask-reason plays notification sounds on Windows and from WSL only",
        Lang::Ja => "ask-reason が通知音を鳴らせるのは Windows と WSL だけです",
    }
}

pub fn color_usage(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Usage:
  ask-reason color [get [--mode normal|test] [--theme dark|light]]
      Show the current color presets and resolved role colors
  ask-reason color set <normal|test> preset <default|amber|blue|teal|purple|slate|test>
      Set the palette preset for normal or test mode
  ask-reason color set <normal|test> <dark|light> <role> <#RRGGBB|default>
      Override one color role (or restore it to the preset default)
  ask-reason color reset [normal|test]
      Reset color settings to defaults (both modes or one mode)
  ask-reason color list
      List available presets and the 11 configurable color roles
  ask-reason color preview [--test]
      Open a preview window with the current normal or test color settings
"
        }
        Lang::Ja => {
            "使い方:
  ask-reason color [get [--mode normal|test] [--theme dark|light]]
      今のカラー設定 (プリセットと各ロールの実効色) を出します
  ask-reason color set <normal|test> preset <default|amber|blue|teal|purple|slate|test>
      通常時またはテスト時のプリセットを設定します
  ask-reason color set <normal|test> <dark|light> <role> <#RRGGBB|default>
      ロールごとの色を上書きします (default でプリセット既定へ戻します)
  ask-reason color reset [normal|test]
      カラー設定を既定に戻します (省略時は両方)
  ask-reason color list
      利用可能なプリセットと 11 ロールを一覧します
  ask-reason color preview [--test]
      今のカラー設定でプレビューウィンドウを開きます (--test でテスト時)
"
        }
    }
}

/// Why color settings commands are unavailable: on Linux without WSL.
pub fn color_unsupported(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "ask-reason configures window colors on Windows and from WSL only",
        Lang::Ja => "ask-reason がウィンドウのカラーを設定できるのは Windows と WSL だけです",
    }
}

pub fn settings_usage(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Usage:
  ask-reason settings                           Open the Windows settings window
  ask-reason settings get                       Show current settings (language, sound, Windows notification, colors, Start menu)
  ask-reason settings set lang <auto|en|ja>     Set the display language (auto follows ASK_REASON_LANG, else English)
  ask-reason settings set win-notify <on|off|default>
                                                Enable or disable silent Windows (WinRT Toast) notifications
  ask-reason settings set start-menu <on|off>   Add or remove the Start menu shortcut for ask-reason settings
"
        }
        Lang::Ja => {
            "使い方:
  ask-reason settings                           Windows の設定画面を開きます
  ask-reason settings get                       現在の設定 (言語・通知音・Windows 通知・配色・スタートメニュー) を出します
  ask-reason settings set lang <auto|en|ja>     表示言語を設定します (auto は ASK_REASON_LANG に従い、無ければ英語)
  ask-reason settings set win-notify <on|off|default>
                                                Windows 通知 (サイレント WinRT Toast) を ON / OFF します
  ask-reason settings set start-menu <on|off>   スタートメニューの ask-reason 設定ショートカットを登録・削除します
"
        }
    }
}

/// Why settings commands are unavailable: on Linux without WSL.
pub fn settings_unsupported(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "ask-reason settings are available on Windows and from WSL only",
        Lang::Ja => "ask-reason の設定画面と設定操作は Windows と WSL だけで使えます",
    }
}

/// The example of a reason in the agent's shell.
fn example(lang: Lang, dialect: Dialect, seen: &str) -> String {
    let why = match lang {
        Lang::En => "sign in to GitHub so that I can push the fix",
        Lang::Ja => "修正を push するために GitHub にサインインする",
    };
    match dialect {
        Dialect::Sh => format!("ASK_REASON='{why}' {seen} …"),
        Dialect::Ps => format!("$env:ASK_REASON = '{why}'; {seen} …"),
    }
}

/// The denial of a command that needs a reason and gives none.
pub fn no_reason(lang: Lang, dialect: Dialect, rule: &str, ask: &str, seen: &str) -> String {
    let ex = example(lang, dialect, seen);
    match lang {
        Lang::En => format!(
            "{PREFIX}this command will ask the user for something ({seen}; rule {rule}: {ask}) but gives no reason. \
             ask-reason shows the reason in a window before the user is asked. Run it again with the reason in \
             ASK_REASON: one sentence on what for and what the command does. For example:\n{ex}\nMore: ask-reason --skill"
        ),
        Lang::Ja => format!(
            "{PREFIX}このコマンドはユーザーに求めます ({seen}。規則 {rule}: {ask}) が、理由がありません。\
             ask-reason は、ユーザーが求められる前に理由をウィンドウに出します。ASK_REASON に理由を入れて打ち直して\
             ください。何のために・何をするかを 1 文で書きます。例:\n{ex}\n詳しくは ask-reason --skill"
        ),
    }
}

/// The denial after the user chose Stop: pressed it, or closed the window.
pub fn stopped(lang: Lang, rule: &str) -> String {
    match lang {
        Lang::En => format!(
            "{PREFIX}the user chose Stop in ask-reason's window for this command (rule {rule}): they pressed Stop or \
             closed the window, so the command did not run. Do not run it again, not even in another form; ask the \
             user what to do."
        ),
        Lang::Ja => format!(
            "{PREFIX}ユーザーが ask-reason のウィンドウでこのコマンドに「やめる」を選びました (規則 {rule})。\
             「やめる」を押したか、ウィンドウを閉じました。コマンドは動いていません。形を変えても打ち直さず、\
             どうするかをユーザーに聞いてください。"
        ),
    }
}

/// The denial when nobody answered in time: not Stop.
pub fn timed_out(lang: Lang, rule: &str, seconds: u64) -> String {
    match lang {
        Lang::En => format!(
            "{PREFIX}nobody answered ask-reason's window for this command within {seconds} seconds (rule {rule}): \
             the time ran out, and the user did not choose Stop. The command did not run. Do not run it again by \
             yourself; tell the user that the time ran out and ask whether to try again."
        ),
        Lang::Ja => format!(
            "{PREFIX}{seconds} 秒のうちに ask-reason のウィンドウへの答えが無く、時間が切れました (規則 {rule})。\
             「やめる」は選ばれていません。コマンドは動いていません。自分では打ち直さず、時間が切れたことを伝えて、\
             もう一度試すかをユーザーに聞いてください。"
        ),
    }
}

/// The denial when the window that waits could not be shown.
pub fn no_window(lang: Lang, rule: &str, why: &str) -> String {
    match lang {
        Lang::En => format!(
            "{PREFIX}this command needs the user's answer in ask-reason's window (rule {rule}), but the window could \
             not be shown: {why}. Do not run it again; tell the user."
        ),
        Lang::Ja => format!(
            "{PREFIX}このコマンドは ask-reason のウィンドウでユーザーの答えを要します (規則 {rule}) が、ウィンドウを\
             出せませんでした: {why}。打ち直さず、ユーザーに伝えてください。"
        ),
    }
}

/// The denial of a command that the hook cannot read, and that names a program of a rule that waits.
pub fn unreadable(lang: Lang, rule: &str, program: &str) -> String {
    match lang {
        Lang::En => format!(
            "{PREFIX}this command could not be read (an unbalanced quote or bracket, or a form ask-reason does not know), \
             and it may run {program}, which needs the user's answer in ask-reason's window (rule {rule}). Write it more \
             simply (quotes and brackets closed, one command per line) and run it again."
        ),
        Lang::Ja => format!(
            "{PREFIX}このコマンドを読めませんでした (閉じていない引用符や括弧か、ask-reason の知らない形)。{program} を動かす\
             かもしれず、それは ask-reason のウィンドウでユーザーの答えを要します (規則 {rule})。引用符と括弧を閉じ、1 行に\
             1 つのコマンドにして、打ち直してください。"
        ),
    }
}

/// Why no window opened: on Linux without WSL.
pub fn unsupported(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "ask-reason shows windows on Windows and from WSL only",
        Lang::Ja => "ask-reason がウィンドウを出せるのは Windows と WSL だけです",
    }
}

/// Why no window opened: `ask-reason.exe` was not found from WSL.
pub fn exe_missing(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "ask-reason.exe was not found (put it in the Windows PATH, or set ASK_REASON_EXE to its path)"
        }
        Lang::Ja => {
            "ask-reason.exe が見つかりません (Windows の PATH に置くか、ASK_REASON_EXE にそのパスを入れてください)"
        }
    }
}

/// The warning of a rules file with errors (the hook goes on with what it could read).
pub fn rules_errors(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!(
            "{PREFIX}the rules file has {n} error(s); the rules it could read apply. See ask-reason rules"
        ),
        Lang::Ja => format!(
            "{PREFIX}規則のファイルに誤りが {n} 個あります。読めた規則で続けます。ask-reason rules を見てください"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denials_say_what_and_how() {
        let m = no_reason(
            Lang::En,
            Dialect::Sh,
            "gh-auth-login",
            "A sign-in",
            "gh auth login",
        );
        assert!(m.starts_with("ask-reason: "), "{m}");
        assert!(
            m.contains("ASK_REASON='") && m.contains("' gh auth login …"),
            "{m}"
        );
        assert!(m.contains("ask-reason --skill"), "{m}");
        let m = no_reason(Lang::Ja, Dialect::Ps, "gsudo", "管理者", "gsudo net");
        assert!(
            m.contains("$env:ASK_REASON = '") && m.contains("'; gsudo net …"),
            "{m}"
        );
        assert!(stopped(Lang::En, "gsudo").contains("Do not run it again"));
        assert!(timed_out(Lang::Ja, "gsudo", 60).contains("60 秒"));
        assert!(no_window(Lang::En, "gsudo", "x").contains("could not be shown: x"));
    }

    #[test]
    fn stop_and_the_time_running_out_read_apart() {
        let stop = stopped(Lang::En, "gsudo");
        let late = timed_out(Lang::En, "gsudo", 60);
        assert!(stop.contains("pressed Stop or closed the window"), "{stop}");
        assert!(!stop.contains("time"), "{stop}");
        assert!(
            late.contains("the time ran out") && late.contains("did not choose Stop"),
            "{late}"
        );
        assert!(!late.contains("pressed"), "{late}");
        let stop = stopped(Lang::Ja, "gsudo");
        let late = timed_out(Lang::Ja, "gsudo", 60);
        assert!(
            stop.contains("「やめる」を押したか、ウィンドウを閉じました"),
            "{stop}"
        );
        assert!(!stop.contains("時間"), "{stop}");
        assert!(
            late.contains("時間が切れました") && late.contains("「やめる」は選ばれていません"),
            "{late}"
        );
        for m in [stopped(Lang::En, "gsudo"), timed_out(Lang::En, "gsudo", 60)] {
            assert!(
                m.contains("did not run") && m.contains("(rule gsudo)"),
                "{m}"
            );
        }
    }
}

# <img src="docs/images/icon.svg" alt="" width="56" height="56" align="absmiddle"> ask-reason

English: [README.md](README.md)

ask-reason は、AI のコーディングエージェントが打つコマンドがあなたに何かを求める**前に**、それが**なぜ**なのかを見せる
道具です。求めるものは、管理者の権限 (UAC の確認の画面)、ブラウザでのサインイン、ほか規則に書いたものです。画面の右上に
ウィンドウが開き、理由を大きな字で、何を求めるかとその画面がふつう出る所、誰が・どこで求めるか、コマンドを出します。
こうした呼び出しは全部、記録に残ります。

Claude Code・Codex CLI・Antigravity CLI の hook で動き、どのコマンドも包めます (`ask-reason run -- <コマンド…>`)。
ウィンドウは Windows に出ます。WSL で動くエージェントのウィンドウも同じです。

## なぜ

UAC の確認の画面も、サインインのページを開くブラウザも、承認のダイアログも、どのエージェントが・どの repo で・何のために
求めたかを言いません。エージェントをいくつも並べて動かすと、誰の画面かを知らないまま承認することになります。
ask-reason は、エージェントの理由と呼び出しの事実を先に見せ、決まりを 1 つにします:
**ask-reason のウィンドウが出ていない確認の画面は拒否する**。

## ウィンドウに出るもの

上から順に:

- **ヘッダー帯**: 求めることの種類を示すアイコン・**`ask-reason` バッジ** (テストモード時は **`TEST` バッジ** も並ぶ)・
  見出し・時刻・右端の開閉トグル (`▾` / `▸`)。ヘッダー帯をクリックすると、横幅を変えずに小さなカード
  (アイコン・バッジ・理由の 1 行要約・待つ窓では下端の 4 px 残り時間バー) へアコーディオン折りたたみでき、もう一度クリックで
  再展開できます。誤操作を防ぐため、折りたたみ中はボタンを隠します。
- **理由**。いちばん大きな字です。見出しに出どころを書きます: コマンドと一緒に渡した理由か、tool の呼び出しの説明
  (「理由 (Bash の説明から)」) か、Antigravity の要約か。理由が無ければ「理由なし」です。
- **求めること**。規則の文 (例「管理者の権限 (UAC) を求めます。画面が暗くなり、確認の画面が出ます。」) と、その画面が
  ふつう出る所を、画面の小さな絵と一緒に出します。
- **呼び手**。エージェント (Claude Code・Codex・Antigravity・人) とその process id、会話の id、hc の端末
  (`HC_TERMINAL_ID` があれば)。
- **場所**。repo と branch、ディレクトリ、WSL のディストリビューション。
- **コマンド**。等幅の枠に出します。長いコマンドは切り、全体の字数を添えます。中の秘密 (`--password`・`--token`・
  `name=value` の値) は伏せます。
- **赤い行**: 「このウィンドウが出ていない確認の画面は拒否してください」

待つ規則 (既定では管理者の権限) のウィンドウは、**続ける**・**やめる**と、答えを待つ残り秒 (既定 60 秒。答えが無ければ
コマンドは動きません) を出します。コマンドは「続ける」の後にだけ動きます。答えはクリックだけです。ウィンドウは
フォーカスを取らず、既定のボタンも持たず、出てから 400 ms のクリックを受けません。ほかで打ったキーや、ほかへの
つもりのクリックでは答えになりません。

待たないウィンドウは閉じるボタンだけを持ちます。コマンドが終わったとき・エージェントの process が終わったとき・10 分
たったとき・あなたが閉じたときに消えます。並べて動かしたエージェントのウィンドウは重なりません。前のウィンドウの下に並び、
画面の高さが足りなければその左の列に並びます。

何も描かれない字や、字の向きを変える字 (U+202E など) は、その番号 (`<U+202E>`) で出します。理由やコマンドが別のものに
読めないようにするためです。色は Windows のアプリのモード (暗い・明るい) に合わせ、既定では温かみのあるアンバー / ゴールド系
(`amber`。青基調の `op-reason` と見分けやすい) を使い、`ask-reason settings` や `ask-reason color` で細かく変えられます。言語は
既定で英語で、`ask-reason settings` または `ASK_REASON_LANG=ja` で日本語に切り替えられます。

規則によっては、ウィンドウの代わりに**トースト** (画面の左上に 4 秒出る小さなカード) を出します。

ウィンドウが開くときは通知音が鳴り (既定は `crystal-ask`。`ask-reason settings` や `ask-reason sound` で変えられ、`off` で
消せます)、あわせてサイレントの Windows 通知 (WinRT Toast) も出ます。Windows 通知はウィンドウを閉じると画面と通知センターから
自動で消え、待機ウィンドウがタイムアウトで見逃された場合だけ履歴として残ります (テストモード時は常に抑制されます)。トーストでは
通知音も Windows 通知も出しません。

## しくみ

```
エージェント ──(シェルのコマンドの前)──> ask-reason hook <agent>
                                     │ 規則: このコマンドはあなたに何かを求めるか
                                     │ 理由: コマンドの ASK_REASON、無ければ呼び出しの説明
                                     ├─ 規則に当たらない ─────────────> 何もしない (コマンドは進む)
                                     ├─ 理由が無く、規則が理由を求める ─> 断る (理由の書き方を返す)
                                     └─ ウィンドウを開く (規則が言えば「続ける」を待つ)
コマンドが動く ──> 確認の画面 (UAC・ブラウザ…) が、ask-reason のウィンドウの下に出る
エージェント ──(コマンドの後)──> ask-reason hook <agent> ──> ウィンドウを閉じ、記録に終わりを書く
```

- hook はコマンドを**許可せず**、書き換えもしません。エージェント自身の許可の規則とモードはそのまま効きます。hook がする
  のは、ウィンドウを出す・規則が言えば待つ・断る、だけです。
- **Windows** では `ask-reason.exe` が全部を行います。ウィンドウはそれぞれ別の process なので、hook が返った後も残り、
  コマンドが終わると閉じます。
- **WSL** では、Linux の実行ファイル `ask-reason` が規則に当て、hook に答え、記録を書きます。ウィンドウは Windows の
  `ask-reason.exe` (`PATH` から、または `ASK_REASON_EXE` のパス) で開きます。
- **WSL でない Linux** ではウィンドウを出さず、記録だけを残します (答える人がいないので、待つ規則はコマンドを止めます)。

## 入れ方

### release から

[releases](https://github.com/pollenjp/ask-reason/releases) から落とします:

- `ask-reason-windows.msi`: Windows のインストーラー。`ask-reason.exe` を管理者権限なしで自分のユーザーに入れ、`PATH` に
  足します ([Windows で](#windows-で))。
- `ask-reason-windows.zip`: 同じファイルを自分で置くためのもの: `ask-reason.exe` と、エージェント向けの手引き
  (`SKILL.md`)、README、変更履歴、ライセンス。
- `ask-reason-x86_64-linux` か `ask-reason-aarch64-linux`: Linux と WSL の実行ファイル (static)。`ask-reason` という名前で
  `PATH` に置きます。

WSL のマシンには両方を入れます: WSL に Linux の実行ファイルを、Windows に `ask-reason.exe` を。WSL は自分の `PATH` に
足す Windows の `PATH` から `ask-reason.exe` を探します (その `PATH` を変えたときは `wsl --shutdown` の後から)。
見つからないときは `ASK_REASON_EXE` にそのパス (例 `/mnt/c/Users/me/AppData/Local/Programs/ask-reason/ask-reason.exe`)
を入れます。

どの成果物にも `.sha256` を添えています。動かす前に確かめてください:

```sh
sha256sum -c ask-reason-x86_64-linux.sha256
```

```powershell
(Get-FileHash ask-reason-windows.zip -Algorithm SHA256).Hash   # ask-reason-windows.zip.sha256 の最初の語と比べる
```

### Windows で

`ask-reason.exe` とインストーラーは署名していません: 起動の前に SmartScreen が警告することがあり、スマート アプリ
コントロールがオンだと、起動そのものを止めることがあります (新しい版のたびに)。

#### インストーラーで入れる

PowerShell で、インストーラーと `.sha256` を落とし、確かめてから実行します:

```powershell
$base = 'https://github.com/pollenjp/ask-reason/releases/latest/download'
$msi = "$env:TEMP\ask-reason-windows.msi"
Invoke-WebRequest "$base/ask-reason-windows.msi" -OutFile $msi -UseBasicParsing
Invoke-WebRequest "$base/ask-reason-windows.msi.sha256" -OutFile "$msi.sha256" -UseBasicParsing
$want = (Get-Content "$msi.sha256").Split(' ')[0]
if ((Get-FileHash $msi -Algorithm SHA256).Hash -ne $want) { throw 'SHA-256 が合いません' }
Start-Process msiexec.exe -ArgumentList "/i `"$msi`"" -Wait
```

管理者権限は求めません: 自分のユーザーにだけ、`%LOCALAPPDATA%\Programs\ask-reason` (別のフォルダーも選べます) に
入れます。Custom Setup の画面に feature が 3 つあります:

- **ask-reason** (`Core`、必須): `ask-reason.exe`、`SKILL.md`、README、変更履歴、ライセンス。
  `ask-reason-windows.zip` と同じファイルです。
- **Add to user PATH** (`PathExe`、既定でオン): フォルダーをユーザーの `PATH` に足します。後から起こした端末と
  エージェントが `ask-reason` を呼べ、WSL は `wsl --shutdown` の後に `ask-reason.exe` を見つけます。
- **Start Menu shortcut** (`StartMenuShortcut`、既定でオン): スタートメニューに **ask-reason** のショートカット
  (`ask-reason.exe settings` で設定画面を開く) を登録します。

画面を出さずに (`/qn`) スクリプトから入れるときは、`msiexec` を待ちます (待たないと、終わる前に戻ります):

```powershell
$p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList "/i `"$msi`" /qn"
$p.ExitCode   # 0: 入った
```

`/qn` の後ろに足せるもの:

- `ADDLOCAL=Core`: `PATH` にもスタートメニューにも足さない (`ADDLOCAL=Core,PathExe` のように組み合わせて選べます)。
- `INSTALLFOLDER="<フォルダー>"`: 別のフォルダーに入れる。
- `/l*v "<ファイル>"`: 記録を書く (落ちたわけが分かる)。

その後:

- **新しい版**: そのインストーラーを同じように実行します。入っている版を、同じフォルダー・同じ feature のまま置き換えます。
- **古い版**は、新しい版が入っている間は入りません: `msiexec` は 1603 で終わり、記録に
  "A newer version of ask-reason is installed" と出ます。戻すときは先にアンインストールします。
- **同じ版をもう一度**入れても、入れ直しにはなりません: Windows Installer は入っている版を変更のために開きます (画面では
  Change・Repair・Remove)。変更によっては入れたときの MSI のファイルが要り、そのファイルが消えていると 1603 で
  落ちます。同じ版を入れ直すときは、先にアンインストールします。
- **feature を変える** (`PATH` やスタートメニューのショートカット) ときは、**設定 → アプリ → インストールされているアプリ →
  ask-reason → 変更** から。MSI のファイルは要りません。アンインストールして、別の feature で入れ直してもかまいません。
- **アンインストール** (**インストールされているアプリ → ask-reason → アンインストール**、または上のコマンドの `/i` を
  `/x` にして、入っている版の MSI で) で、入れたファイル・`PATH` の行・スタートメニューのショートカットが外れます。規則
  (`%LOCALAPPDATA%\ask-reason\rules.json`)・設定 (`%LOCALAPPDATA%\ask-reason\settings.json`)・記録は残ります。先にエージェントの設定から hook を外してください:
  `"onFailure": "block"` のとき、`ask-reason` が無いと Claude Code はシェルのコマンドを全部止めます。
- インストーラーと zip は、同じフォルダーで混ぜずにどちらかにします。zip からインストーラーへ移るときは、zip のために
  `PATH` に足したフォルダーを外します。

#### zip で入れる

`ask-reason-windows.zip` を展開し、`ask-reason.exe` を `PATH` のフォルダーに置きます (ほかのファイルは要りません)。

### Nix で (Linux と WSL)

```sh
nix profile install github:pollenjp/ask-reason
```

## hook

hook は、シェルのコマンドの前**と**後に登録します。後の hook がウィンドウを閉じます。後の hook が無いと、ウィンドウは
エージェントが終わるか 10 分たつと閉じます。

> **hook の timeout は、答えを待つ時間 (60 秒) より長くしてください** (下の例は 90 秒)。timeout で hook を止めた
> エージェントや、hook が落ちたエージェントは、hook が無かったかのようにコマンドを進めます。Claude Code (v2.1.295 から) は
> `"onFailure": "block"` で、落ちた・時間切れの hook でコマンドを止められます (そのときは ask-reason が無いと、どのシェルの
> コマンドも止まります)。

Claude Code は `~/.claude/settings.json` に、exec の形で書きます (シェルがコマンドを読みません)。失敗したコマンドの後、
Claude Code は `PostToolUse` の代わりに `PostToolUseFailure` を呼びます:

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [
          { "type": "command", "command": "ask-reason", "args": ["hook", "claude"], "timeout": 90, "onFailure": "block" }
        ]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [{ "type": "command", "command": "ask-reason", "args": ["hook", "claude"], "timeout": 30 }]
      }
    ],
    "PostToolUseFailure": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [{ "type": "command", "command": "ask-reason", "args": ["hook", "claude"], "timeout": 30 }]
      }
    ]
  }
}
```

Windows ではコマンドは `ask-reason.exe` です (`PATH` に無ければフルパス)。

Codex CLI は `~/.codex/hooks.json` (`%USERPROFILE%\.codex\hooks.json`) に書きます。Codex は `/hooks` で信頼した後に
動かします:

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "ask-reason hook codex", "timeout": 90 }] }
    ],
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "ask-reason hook codex", "timeout": 30 }] }
    ]
  }
}
```

Antigravity CLI (`agy`) は `~/.gemini/config/hooks.json` (か、信頼した workspace の `.agents/hooks.json`) に書きます。
いちばん上の key が hook の名前です:

```json
{
  "ask-reason": {
    "PreToolUse": [
      { "matcher": "run_command", "hooks": [{ "type": "command", "command": "ask-reason hook agy", "timeout": 90 }] }
    ],
    "PostToolUse": [
      { "matcher": "run_command", "hooks": [{ "type": "command", "command": "ask-reason hook agy", "timeout": 30 }] }
    ]
  }
}
```

Codex と agy はコマンドを文字列で読みます。Windows で `ask-reason.exe` が `PATH` に無いときは、そのシェルが読む形で
フルパスを書きます:

- Codex は PowerShell で読みます: `"commandWindows": "& 'C:\\path\\to\\ask-reason.exe' hook codex"`
- agy は `cmd /c` で読みます: `"command": "\"C:\\path\\to\\ask-reason.exe\" hook agy"`

hook が呼び出しにすること:

| | Claude Code | Codex CLI | Antigravity CLI |
| --- | --- | --- | --- |
| 見る呼び出し | Bash と PowerShell の tool | シェルの tool (`Bash`) | `run_command` |
| 読むシェル | Bash (PowerShell の tool は PowerShell) | Bash (Windows では PowerShell) | Bash (Windows では PowerShell) |
| コマンドに理由が無いときの理由 | 呼び出しの `description` | 無し (`ASK_REASON` を書く) | 呼び出しの `toolSummary` |
| コマンドを進めるとき | 何も出さない | 何も出さない | `{"decision":"allow"}` (何も許可しない) |
| 断るとき | `permissionDecision: "deny"` と、どうするか | 同じ | `{"decision":"deny"}` と、どうするか |

- hook はどの許可のモードでも同じに動きます (Claude Code では `default`・`acceptEdits`・`plan`・`auto`・`dontAsk`・
  `bypassPermissions`)。前もって許したコマンドにもウィンドウを出し、待つ規則なら「続ける」を待ちます。
- 「続ける」を選んだ後、同じコマンドの前に `OPREASON_` の変数を置いただけの呼び出しは聞き直しません。1 つ目の
  ウィンドウを引き継ぎ、打ち直したコマンドが終わると閉じます。op-reason の hook はコマンドの前に
  `export OPREASON_SSH_REASON='…' …; ` (PowerShell では `$env:OPREASON_SSH_REASON = '…'; …`) を置き、Claude Code の
  auto のモードは hook が書き換えた呼び出しを動かさないので、エージェントが打ち直します。引き継ぐのは「続ける」1 回に
  1 度だけで、同じ会話の、120 秒のうちです。ほかに違いがある呼び出しと、「やめる」・時間切れの後の打ち直しは、
  今までどおり聞きます。
- hook が見るのは、コマンドの字から読めるコマンドです。`env`・`sudo`・`gsudo`・`timeout`・`nix develop --command`・
  `mise exec`・`npx`・`bash -c '…'`・`bash <script>`・`eval`・`cmd /c …`・`pwsh -Command '…'`・
  `powershell`/`pwsh -File <script>`・`pwsh <script>`・`Start-Process`・`Invoke-Expression` の奥も見ます。引用符の
  中の語・here document・コメントはコマンドでなく、script のファイルの中で動くものは見えません (script の名前と引数だけを
  見ます)。読めないコマンド (閉じていない引用符・知らない形) は、語のどれかが待つ規則のプログラムの名前なら断り、
  そうでなければ通します。
- 終了コード 2 (エージェントが「止める」と読む) は使いません。

## 理由の書き方

Bash では、コマンドの直前に:

```sh
ASK_REASON='修正を origin に push するために GitHub にサインインする' gh auth login --web
```

PowerShell では、コマンドの前の文として:

```powershell
$env:ASK_REASON = 'ビルドを止めている印刷スプーラーを再起動する'; gsudo Restart-Service Spooler
```

同じコマンドラインの前の方の `export ASK_REASON='…'` も数えます。コマンドに理由が無ければ、Claude Code の呼び出しの説明か、
Antigravity の呼び出しの要約が理由になります。規則は既定で理由を求めます。理由が無ければ hook はコマンドを断り、理由の
書き方をエージェントに返します。`ask-reason --skill` は、同じことを書いたエージェント向けの手引きを出します。

## 規則

既定の規則 (`ask-reason rules` が、効いている規則を出します):

| 名前 | 当てるもの | 求めるもの | 待つ |
| --- | --- | --- | --- |
| `gsudo` | `gsudo` | 管理者の権限 (UAC) | はい |
| `windows-sudo` | Windows の `sudo`、WSL からの `sudo.exe` (Linux の `sudo` は含めない) | 管理者の権限 (UAC) | はい |
| `runas` | `runas` | 別のユーザーのパスワード | はい |
| `start-process-runas` | PowerShell の `Start-Process` (`start`・`saps`) と `RunAs` | 管理者の権限 (UAC) | はい |
| `gh-auth-login` | `gh auth login` | ブラウザでの GitHub へのサインイン | いいえ |
| `gh-auth-refresh` | `gh auth refresh` | GitHub CLI の権限の追加 | いいえ |
| `az-login` | `az login` | ブラウザでの Azure へのサインイン | いいえ |
| `gcloud-auth-login` | `gcloud auth login` | ブラウザでの Google Cloud へのサインイン | いいえ |
| `gcloud-adc-login` | `gcloud auth application-default login` | Google Cloud のプログラム用の認証情報 | いいえ |
| `aws-sso-login` | `aws sso login` | AWS IAM Identity Center へのサインイン | いいえ |

自分の規則は JSON のファイルに書きます: Windows は `%LOCALAPPDATA%\ask-reason\rules.json`、Linux と WSL は
`${XDG_CONFIG_HOME:-~/.config}/ask-reason/rules.json`、または `ASK_REASON_RULES` のパス。ask-reason は呼び出しのたびに
読み、書きません。

```json
{
  "rules": [
    {
      "name": "terraform-apply",
      "match": { "program": "terraform", "args": ["apply"] },
      "ask": { "en": "Changes to the cloud resources of this repository.", "ja": "この repo のクラウドの資源を変えます。" },
      "kind": "approval",
      "wait": true
    },
    {
      "name": "gh-auth-login",
      "match": { "program": "gh", "args": ["auth", "login"] },
      "display": "toast",
      "require-reason": false
    }
  ],
  "disable": ["gh-auth-refresh"]
}
```

| 欄 | 既定 | 意味 |
| --- | --- | --- |
| `name` | (要る) | 規則の名前。既定の規則と同じ名前なら置き換える |
| `match` | (要る) | object か、object の list (どれかに当たればよい)。中身は次の欄 |
| `match.program` | (要る) | ファイル名 (または `@playwright/cli` のようなスコープ付き npm パッケージ名) かその list。大文字小文字を問わず、`.exe` を外して比べる (`gh` は `gh.exe` に当たる)。`.exe` を付けた名前はそのファイルだけに当たる |
| `match.args` | `[]` | プログラムの後に続く語 (大文字小文字を問わない)。その前のオプションとその値は飛ばす (`aws --profile dev sso login`) |
| `match.contains` | `[]` | 引数のどこかにそれぞれある語 (`-Verb:RunAs` は `-Verb` と `RunAs` として数える) |
| `match.shell` | どちらも | `bash` か `powershell`: コマンドを読むシェル |
| `match.platform` | どこでも | `windows`・`wsl`・`linux` |
| `ask` | `kind` から | 求めること: 文か `{"en": …, "ja": …}` |
| `where` | `kind` から | その画面がふつう出る所 |
| `kind` | `other` | `uac`・`login`・`approval`・`device`・`other`: ウィンドウの印と絵 |
| `wait` | `false` | 「続ける」を待つ (「やめる」・答えなしなら hook はコマンドを断る) |
| `require-reason` | `true` | 理由の無いコマンドを断る |
| `display` | `window` | `window` か `toast` (トーストは待てない) |
| `sound` | (なし) | この規則の通知音: `default`・`off`・内蔵プリセット名・Windows の `.wav` 絶対パス (`ASK_REASON_SOUND` と `settings.json` より優先) |
| `disable` | `[]` | 外す既定の規則の名前 |

誤りのあるファイル: 誤りのある規則は使いません (JSON でなければ全部)。hook は stderr に注意を出し、`ask-reason rules` は
誤りを出して終了コード 2 で終わります。

そのまま `rules.json` としてコピーして使える見本を [`examples/rules/`](examples/rules/) に置いています:

- [`examples/rules/playwright-cli.json`](examples/rules/playwright-cli.json): `playwright-cli attach --extension` が
  Playwright Extension のタブ接続許可を求める前にウィンドウを出して「続ける」を待つ規則 (`playwright-cli`・
  `.cmd` / `.sh` / `.ps1` のラッパースクリプト・`npx @playwright/cli` に対応。独自ラッパーを使う場合は `program` の
  一覧を合わせて書き換えて使います)。
- [`examples/rules/disable-defaults.json`](examples/rules/disable-defaults.json): 選んだ既定の規則を `"disable"` で外す例。

## 設定画面と Windows 通知

Windows (および WSL からの `ask-reason.exe` 経由) では、Win32 ネイティブの設定画面を使えます (`ask-reason` に常駐プロセスは
無いため、システムトレイアイコンは置きません)。開き方は 3 つあります:

- **スタートメニュー**: **ask-reason** のショートカットをクリック (MSI で既定登録、設定画面からも ON/OFF 可能)。
- **コマンドライン (Windows / WSL)**: `ask-reason settings` を実行 (WSL からは `ask-reason.exe settings` へ委譲)。
- **ダブルクリック**: エクスプローラー等から `ask-reason.exe` を直接ダブルクリック (ターミナルから引数なしで実行した場合は従来どおりヘルプを出します)。

すでに設定画面が開いているときは新しく開かず既存ウィンドウを前面に出します。Windows の Dark / Light テーマとモニターごとの
DPI スケーリングに追従します。

設定画面で管理できる項目 (`%LOCALAPPDATA%\ask-reason\settings.json` に保存):

- **言語** (`auto` / `en` / `ja`): ウィンドウと設定画面の表示言語。優先順位: `ASK_REASON_LANG` > `settings.json` の `"lang"` > 英語。
- **通知音**: `default`・内蔵 8 音・`off`・任意の `.wav` ファイル選択ダイアログと **試聴** ボタン。
- **Windows 通知 (WinRT Toast)**: 既定 ON。カスタム通知音と二重鳴動しないよう常にサイレント (`<audio silent="true"/>`) で出し、
  ウィンドウのユーザー操作や終了と同時に画面・通知センターから自動消去します。待機ウィンドウがタイムアウト (見逃し) で閉じた場合だけ
  通知センターに履歴を残します。**テストモード (`ASK_REASON_TEST_WINDOW=1` / `show --test-window`) では常に抑制されます。**
  優先順位: テストモード (常に OFF) > 環境変数 `ASK_REASON_WIN_NOTIFY` > `settings.json` の `"win_notify"` > ON。
- **ウィンドウ配色**: `normal` / `test` モードと `dark` / `light` テーマの切替、プリセット選択、11 ロールそれぞれのカラーピッカー /
  `#RRGGBB` 編集、無音の **プレビュー** ウィンドウ起動、リセット。
- **スタートメニューとフォルダ**: スタートメニューショートカット (`ask-reason.lnk`) の登録 ON/OFF と、設定・ルール・ログのフォルダ
  (`%LOCALAPPDATA%\ask-reason`) をエクスプローラーで開くボタン。

CLI からも確認・変更できます (Windows・WSL 共通):

```sh
ask-reason settings                       # 設定画面を開く
ask-reason settings get                   # 言語・通知音・Windows 通知・配色・スタートメニューの現在値を出す
ask-reason settings set lang ja           # auto | en | ja
ask-reason settings set win-notify off    # on | off | default
ask-reason settings set start-menu on     # on | off
```

## 通知音

ウィンドウが開くとき (待つ窓・待たない窓のどちらも)、`ask-reason.exe` は Win32 の `PlaySoundW` で通知音を非同期再生します。トースト (`display: "toast"`) では鳴りません。

`ask-reason.exe` には op-reason と共通の 8 種の内蔵プリセットを埋め込んでいます:

- `crystal-ask` (既定)・`crystal-op`
- `marimba-ask`・`marimba-op`
- `synth-ask`・`synth-op`
- `minimal-ask`・`minimal-op`

このほか `off` (無音)・`default` (既定の `crystal-ask` に戻す)・任意の Windows の `.wav` 絶対パス (例 `C:\Users\me\sounds\alert.wav`) を選べます。カスタムの `.wav` ファイルが欠けているか壊れていても、ウィンドウ表示時は OS の既定ビープ音を鳴らさずに静かにフォールバックします。

```sh
ask-reason sound                              # 今の設定値と実効値を出す
ask-reason sound list                         # 内蔵の 8 プリセットを一覧する
ask-reason sound set marimba-ask              # 内蔵プリセットを選ぶ
ask-reason sound set 'C:\Users\me\alert.wav'  # 任意の WAV ファイルを使う
ask-reason sound set off                      # 通知音を消す
ask-reason sound set default                  # 既定 (crystal-ask) に戻す
ask-reason sound test                         # 今の実効設定を試聴する
ask-reason sound test synth-ask               # プリセットや WAV ファイルを試聴する
```

設定は Windows の `%LOCALAPPDATA%\ask-reason\settings.json` に保存します。Windows からも WSL からもこの 1 ファイルが共通で効きます。WSL から `ask-reason sound` の `get`・`set`・`test` を打つと `ask-reason.exe` へ引き継ぎ、設定の読み書きと試聴がそのまま動きます。

優先順位 (上が優先):

1. 当たった規則の `rules.json` の `"sound"` 欄
2. 環境変数 `ASK_REASON_SOUND`
3. `%LOCALAPPDATA%\ask-reason\settings.json`
4. 既定 (`crystal-ask`)

## ウィンドウのカラー設定とテストモード

通常時のウィンドウは既定でアンバー / ゴールド系の **`amber`** プリセットを使います (Dark / Light は Windows のアプリモードに
追従し、Windows 11 ではタイトルバーの色も `header_bg` に合わせます)。テストモード時は既定でマゼンタ / パープル系の
**`test`** プリセットを使います。

op-reason と共通の 6 種の内蔵プリセットと `default` を選べます:

- `default` (通常時は `amber`、テスト時は `test`)
- `amber`・`blue`・`teal`・`purple`・`slate`・`test`

さらに `normal` / `test` × `dark` / `light` ごとに 11 ロール (`#RRGGBB` 形式、小文字に正規化して保存) を個別に上書きできます:
`background`・`header_bg`・`surface`・`border`・`accent`・`text`・`secondary`・`code_bg`・`band_bg`・`caution`・`critical`。
`accent` や `caution` 上の文字色は相対輝度から白・黒のコントラストが高い方を自動選択します。

```sh
ask-reason color                                         # 今のプリセットと各ロールの実効色を出す
ask-reason color get --mode normal --theme dark          # モードや外観を絞って出す
ask-reason color list                                    # プリセットと 11 ロールを一覧する
ask-reason color set normal preset teal                  # 通常時のプリセットを変える
ask-reason color set normal dark header_bg '#2e2214'     # ロールを 1 つ上書きする
ask-reason color set normal dark header_bg default       # そのロールをプリセット既定へ戻す
ask-reason color reset                                   # 通常時・テスト時とも既定へ戻す
ask-reason color reset test                              # テスト時だけ既定へ戻す
ask-reason color preview                                 # 通常時のプレビューウィンドウを開く (15 秒または閉じるまで)
ask-reason color preview --test                          # テスト時のプレビューウィンドウを開く (初期折りたたみ)
```

設定は通知音と同じ `%LOCALAPPDATA%\ask-reason\settings.json` に保存します。WSL から `ask-reason color` (`list` 以外) を打つと
`ask-reason.exe` へ引き継ぎます:

```json
{
  "v": 1,
  "sound": "crystal-ask",
  "colors": {
    "normal": {
      "preset": "default",
      "dark": { "header_bg": "#302517" },
      "light": { "accent": "#a84b06" }
    },
    "test": {
      "preset": "default"
    }
  }
}
```

### テストモード (`ASK_REASON_TEST_WINDOW=1`)

自動テストや動作確認で画面占有を抑えたいときは `ASK_REASON_TEST_WINDOW=1` (または `ask-reason show --test-window`) を使います:

- ウィンドウは**折りたたまれた状態** (高さ約 64〜70 DIP の小さなカード) で開きます。ヘッダー帯をクリックすれば展開・再折りたたみできます。
- キャプションの先頭に `[TEST] ask-reason — ` が付き、**`TEST`** バッジ・破線枠・`colors.test` パレットで通常時と一目で区別できます。
- テストモード時は Windows 通知 (WinRT Toast) も自動で抑制されるため、自動テストで通知センターが溢れません。テスト実行時は
  `ASK_REASON_SOUND=off` を併用すると通知音も無音にできます。WSL からも `ASK_REASON_TEST_WINDOW` と `ASK_REASON_WIN_NOTIFY` は
  自動で引き継がれます。

## `run`・`show`・`close`

```sh
ask-reason run --reason '開発用の証明書を入れ直す' -- gsudo certutil -addstore Root dev.crt
```

`run` はコマンドが動く間ウィンドウを出し、コマンドの終了コードで終わります。コマンドが当たる規則 (か `--rule <名前>`) を
使い、`--wait` なら「続ける」を待ってからコマンドを動かします。理由は `--reason`、無ければ環境の `ASK_REASON` です。

ほかの道具は、自分でウィンドウを出して閉じられます:

```sh
id=$(ask-reason show --reason 'deploy のためにサインインする' --rule az-login --command 'az login')
az login
ask-reason close --id "$id"
```

`show --wait` は答えを待ち、id の次の行に答え (`continue`・`stop`・`timeout`、ウィンドウを出せなければ `no-window`) を
出します。オプション:

| オプション | 意味 |
| --- | --- |
| `--reason <文>` | 理由 (既定: `ASK_REASON`) |
| `--rule <名前>` | 求めること・種類・待つか・出し方をこの規則から取る |
| `--ask <文>`・`--kind <種類>` | 求めること (規則の代わり) |
| `--wait`・`--timeout <秒>` | 「続ける」「やめる」を、この秒だけ待つ (既定 60) |
| `--toast` | ウィンドウの代わりにトーストを出す |
| `--command <文>` (show) | 見せるコマンド |
| `--id <id>` (show) | ウィンドウの id (既定: 新しく作る) |
| `--agent <名前>`・`--pid <pid>`・`--session <id>`・`--cwd <dir>` (show) | 誰が・どこで求めるか。その process が終わるとウィンドウは閉じる |
| `--test-window` (show) | テストモードで開く (初期折りたたみ・`[TEST]` バッジ・`colors.test` パレット) |

## 記録

Windows は `%LOCALAPPDATA%\ask-reason\log.jsonl`、Linux と WSL は `${XDG_STATE_HOME:-~/.local/state}/ask-reason/log.jsonl`
です (1 MiB で `log.1.jsonl` に回します)。1 つの呼び出しは、`start` (ウィンドウが開いた・hook が断った・ウィンドウを
出せなかった・`retry`: 打ち直す元の呼び出しのウィンドウを引き継いだ。元の id は `why` に)、「続ける」の後の `answer`、
`end` (コマンドが終わった・やめた・答えが無かった) を持ち、時刻・エージェント・その process と会話・ディレクトリ・
repo・branch・規則・理由とその出どころ・秘密を伏せたコマンドを書きます。

```sh
ask-reason log              # 直近 1 日
ask-reason log --since 2h   # 30m・2h・1d …
ask-reason log --all --json # 残っている全部を、1 呼び出し 1 行の JSON で
```

## 終了コード

| コード | 意味 |
| --- | --- |
| コマンドのもの | `run`: コマンドが動いた |
| 0 | `show`・`close`・`sound`・`color`・`settings`・`hook` が済んだ (hook は断るときも 0 で、答えの JSON で断る) |
| 1 | ウィンドウを開けなかった。`sound`・`color`・`settings` の保存・実行に失敗した。引数の誤った `hook` (2 は使わない) |
| 2 | 引数の誤り・規則のファイル (`rules`) や設定ファイル (`sound`・`color`・`settings`) の誤り |
| 3 | `run --wait`・`show --wait` で「やめる」・時間切れ |
| 126 | `run`: コマンドは見つかったが起動できない |
| 127 | コマンドか、(WSL からの) `ask-reason.exe` が見つからない |

## 環境変数

| 変数 | 意味 |
| --- | --- |
| `ASK_REASON` | `run` と `show` の理由。コマンドの前に書けば hook が読む理由 |
| `ASK_REASON_LANG` | `en` か `ja` (`settings.json` の `"lang"` より優先。既定: 英語) |
| `ASK_REASON_RULES` | 規則のファイルのパス |
| `ASK_REASON_SOUND` | 通知音 (`default`・`off`・プリセット名・Windows の `.wav` 絶対パス) |
| `ASK_REASON_WIN_NOTIFY` | サイレント Windows 通知 (`on` か `off`。`settings.json` の `"win_notify"` より優先。テストモード時は常に抑制) |
| `ASK_REASON_TEST_WINDOW` | `1` にするとテストモードで開く (初期折りたたみ・`[TEST]` バッジ・`colors.test` パレット・Windows 通知を抑制) |
| `ASK_REASON_EXE` | WSL: `ask-reason.exe` のパス (既定: `PATH` から探す) |

## 止められないもの

- 同じアカウントのプログラムは、ウィンドウ・トースト・記録を偽れ、「続ける」も押せます。ask-reason が見せるのは事実で、
  証明ではありません。
- **ask-reason のウィンドウが出ていない確認の画面が合図です。** 拒否してください。hook が見ていないコマンド (script の中・
  動いている会話に打ったもの) や、エージェントでないプログラムが後ろにいるかもしれません。
- hook が見るのはコマンドの字だけです。script の中で動くものは見えません。
- timeout で hook を止めたエージェントや、hook が落ちたエージェントは、コマンドを進めます。hook の timeout は答えを待つ
  時間より長くしてください (Claude Code では `"onFailure": "block"` も)。
- WSL でない Linux ではウィンドウを出さず、記録だけです。

## 開発

```sh
nix develop path:./nix                  # Rust ツールチェーン
cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# ask-reason.exe は別の Cargo workspace: crates/ask-reason-win で、Windows で cargo test --workspace
# (Linux では持ち運べる部分だけ)
mise install --locked                   # Go のリリース補助ツール (go tool release-notes・go tool windows-dist) と静的解析
CGO_ENABLED=0 mise exec -- go test ./...
```

repo の作りと決まりは [AGENTS.md](AGENTS.md) にあります。

## ライセンス

MIT OR Apache-2.0 のどちらかを選べます ([LICENSE-MIT](LICENSE-MIT)・[LICENSE-APACHE](LICENSE-APACHE))。

//! `ask-reason log`: merges each call's `start`, `answer` and `end` records and prints them as a table or as JSON
//! lines, oldest first.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Value, json};

use crate::lang::Lang;
use crate::request::Agent;
use crate::text::clip;
use crate::time::local_parts;
use crate::view::agent_name;

/// The period when `--since` is not given.
pub const DEFAULT_SINCE: i64 = 24 * 3600;

/// One call, from its records.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub start: Value,
    pub answer: Option<Value>,
    pub end: Option<Value>,
}

impl Call {
    pub fn epoch(&self) -> i64 {
        self.start["epoch"].as_i64().unwrap_or(0)
    }

    /// What became of the call: `closed`, `continued`, `retry` (a retry of a continued command, which took over that
    /// window), `stopped`, `timeout`, `denied`, `no-window`, or `open` (no end yet: the command runs, or the call was cut
    /// off).
    pub fn result(&self) -> String {
        let end = self.end.as_ref().and_then(|e| e["result"].as_str());
        let continued = self
            .answer
            .as_ref()
            .is_some_and(|a| a["result"] == "continued");
        match end {
            Some("closed") if continued => "continued".to_owned(),
            Some("closed") if self.start["result"] == "retry" => "retry".to_owned(),
            Some(r) => r.to_owned(),
            None => match self.start["result"].as_str() {
                Some("denied") => "denied".to_owned(),
                Some("no-window") if self.start["wait"] == true => "no-window".to_owned(),
                Some("no-window") => "no-window".to_owned(),
                _ => "open".to_owned(),
            },
        }
    }

    pub fn seconds(&self) -> Option<i64> {
        self.end.as_ref().and_then(|e| e["seconds"].as_i64())
    }

    /// The call as one JSON object.
    pub fn to_json(&self) -> Value {
        let s = &self.start;
        json!({
            "id": s["id"],
            "time": s["time"],
            "trigger": s["trigger"],
            "agent": s["agent"],
            "pid": s["pid"],
            "session": s["session"],
            "terminal": s["terminal"],
            "cwd": s["cwd"],
            "repo": s["repo"],
            "branch": s["branch"],
            "distro": s["distro"],
            "rule": s["rule"],
            "kind": s["kind"],
            "wait": s["wait"],
            "reason": s["reason"],
            "reason_source": s["reason_source"],
            "command": s["command"],
            "result": self.result(),
            "why": s["why"],
            "seconds": self.seconds(),
            "exit": self.end.as_ref().map(|e| e["exit"].clone()).unwrap_or(Value::Null),
        })
    }
}

/// The calls of the records in `texts` (the older file first), in the order they started.
pub fn calls(texts: &[String]) -> Vec<Call> {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, Call> = HashMap::new();
    let mut early: HashMap<String, (Option<Value>, Option<Value>)> = HashMap::new();
    for text in texts {
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(id) = v["id"].as_str().map(str::to_owned) else {
                continue;
            };
            match v["event"].as_str() {
                Some("start") => {
                    let (answer, end) = early.remove(&id).unwrap_or_default();
                    if !by_id.contains_key(&id) {
                        order.push(id.clone());
                    }
                    by_id.insert(
                        id,
                        Call {
                            start: v,
                            answer,
                            end,
                        },
                    );
                }
                Some("answer") => match by_id.get_mut(&id) {
                    Some(c) => c.answer = Some(v),
                    None => early.entry(id).or_default().0 = Some(v),
                },
                Some("end") => match by_id.get_mut(&id) {
                    Some(c) => c.end = Some(v),
                    None => early.entry(id).or_default().1 = Some(v),
                },
                _ => {}
            }
        }
    }
    let mut out: Vec<Call> = order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect();
    out.sort_by_key(Call::epoch);
    out
}

/// `30s`, `30m`, `2h`, `1d` as seconds.
pub fn parse_since(s: &str) -> Option<i64> {
    let (n, unit) = s.split_at(s.len().checked_sub(1)?);
    let n: i64 = n.parse().ok().filter(|n| *n > 0)?;
    let k = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86400,
        _ => return None,
    };
    n.checked_mul(k)
}

fn usage(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Usage: ask-reason log [--since <n>(s|m|h|d)] [--all] [--json]
  Lists the calls that ask-reason showed (or denied), oldest first.
  --since 30m / 2h / 1d   the period (default 1d)
  --all                   every record left
  --json                  one JSON object per call
"
        }
        Lang::Ja => {
            "使い方: ask-reason log [--since <数>(s|m|h|d)] [--all] [--json]
  ask-reason が出した (か断った) 呼び出しを、古い順に出します。
  --since 30m / 2h / 1d   出す期間 (既定 1d)
  --all                   残っている記録を全部出す
  --json                  1 呼び出し 1 行の JSON で出す
"
        }
    }
}

fn result_label(result: &str, lang: Lang) -> &str {
    match (result, lang) {
        ("closed", Lang::En) => "closed",
        ("closed", Lang::Ja) => "閉じた",
        ("continued", Lang::En) => "continued",
        ("continued", Lang::Ja) => "続けた",
        ("retry", Lang::En) => "retry (not asked)",
        ("retry", Lang::Ja) => "打ち直し (聞き直さず)",
        ("stopped", Lang::En) => "stopped",
        ("stopped", Lang::Ja) => "やめた",
        ("timeout", Lang::En) => "timed out",
        ("timeout", Lang::Ja) => "時間切れ",
        ("denied", Lang::En) => "denied (no reason)",
        ("denied", Lang::Ja) => "断った (理由なし)",
        ("no-window", Lang::En) => "no window",
        ("no-window", Lang::Ja) => "ウィンドウなし",
        ("open", Lang::En) => "running or cut off",
        ("open", Lang::Ja) => "実行中か中断",
        (other, _) => other,
    }
}

fn caller(start: &Value, lang: Lang) -> String {
    let agent = match start["agent"].as_str() {
        Some("claude") => Agent::Claude,
        Some("codex") => Agent::Codex,
        Some("agy") => Agent::Agy,
        _ => Agent::Person,
    };
    let name = agent_name(agent, lang);
    match start["pid"].as_u64() {
        Some(pid) => format!("{name} ({pid})"),
        None => name.to_owned(),
    }
}

/// Pads or cuts `s` to `w` characters.
fn cell(s: &str, w: usize) -> String {
    let s = clip(s, w, "…");
    let n = s.chars().count();
    format!("{s}{}", " ".repeat(w.saturating_sub(n)))
}

/// Runs `ask-reason log`: `args` after `log`, the records in `state_dir`, `now` the time. Returns the exit code.
pub fn run(
    args: &[String],
    state_dir: Option<&Path>,
    now: i64,
    lang: Lang,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> i32 {
    let mut since = Some(DEFAULT_SINCE);
    let mut as_json = false;
    let mut k = 0;
    while k < args.len() {
        match args[k].as_str() {
            "--all" => since = None,
            "--json" => as_json = true,
            "--since" => match args.get(k + 1).and_then(|s| parse_since(s)) {
                Some(s) => {
                    since = Some(s);
                    k += 1;
                }
                None => {
                    let _ = err.write_all(usage(lang).as_bytes());
                    return 2;
                }
            },
            "-h" | "--help" => {
                let _ = out.write_all(usage(lang).as_bytes());
                return 0;
            }
            _ => {
                let _ = err.write_all(usage(lang).as_bytes());
                return 2;
            }
        }
        k += 1;
    }
    let mut texts = Vec::new();
    if let Some(dir) = state_dir {
        for name in ["log.1.jsonl", "log.jsonl"] {
            if let Ok(t) = std::fs::read_to_string(dir.join(name)) {
                texts.push(t);
            }
        }
    }
    let all = calls(&texts);
    let shown: Vec<&Call> = all
        .iter()
        .filter(|c| since.is_none_or(|s| c.epoch() >= now - s))
        .collect();
    if as_json {
        for c in shown {
            let _ = writeln!(out, "{}", crate::log::line(&c.to_json()));
        }
        return 0;
    }
    if shown.is_empty() {
        let _ = writeln!(
            out,
            "{}",
            match lang {
                Lang::En => "No records",
                Lang::Ja => "記録がありません",
            }
        );
        return 0;
    }
    let header = match lang {
        Lang::En => [
            "Time", "Result", "Secs", "Caller", "Rule", "Reason", "Command",
        ],
        Lang::Ja => ["時刻", "結果", "秒", "呼び手", "規則", "理由", "コマンド"],
    };
    let widths = [8, 18, 5, 22, 20, 36];
    let mut head = String::new();
    for (h, w) in header.iter().zip(widths) {
        head.push_str(&cell(h, w));
        head.push(' ');
    }
    head.push_str(header[6]);
    let _ = writeln!(out, "{head}");
    let mut day = String::new();
    for c in shown {
        let (date, time, _) = local_parts(c.epoch());
        if date != day {
            let _ = writeln!(out, "-- {date}");
            day = date;
        }
        let s = &c.start;
        let reason = match s["reason"].as_str() {
            Some(r) => crate::invisible::line(r),
            None => match lang {
                Lang::En => "(no reason)".to_owned(),
                Lang::Ja => "(理由なし)".to_owned(),
            },
        };
        let command = crate::invisible::line(s["command"].as_str().unwrap_or(""));
        let cells = [
            time,
            result_label(&c.result(), lang).to_owned(),
            c.seconds().map(|s| s.to_string()).unwrap_or_default(),
            caller(s, lang),
            crate::invisible::line(s["rule"].as_str().unwrap_or("-")),
            reason,
        ];
        let mut row = String::new();
        for (v, w) in cells.iter().zip(widths) {
            row.push_str(&cell(v, w));
            row.push(' ');
        }
        row.push_str(&clip(&command, 120, "…"));
        let _ = writeln!(out, "{}", row.trim_end());
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(event: &str, id: &str, epoch: i64, extra: Value) -> String {
        let mut v = json!({"v": 1, "event": event, "id": id, "epoch": epoch});
        if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            for (k, x) in e {
                o.insert(k.clone(), x.clone());
            }
        }
        v.to_string()
    }

    fn sample() -> String {
        [
            rec(
                "start",
                "a",
                1000,
                json!({"result": "shown", "agent": "claude", "pid": 9, "rule": "gh-auth-login", "reason": "sign in", "command": "gh auth login", "wait": false}),
            ),
            rec("end", "a", 1012, json!({"result": "closed", "seconds": 12})),
            rec(
                "start",
                "b",
                2000,
                json!({"result": "shown", "agent": "codex", "rule": "gsudo", "reason": null, "command": "gsudo x", "wait": true}),
            ),
            rec("answer", "b", 2003, json!({"result": "continued", "seconds": 3})),
            rec("end", "b", 2030, json!({"result": "closed", "seconds": 30})),
            rec(
                "start",
                "c",
                3000,
                json!({"result": "denied", "agent": "agy", "rule": "az-login", "command": "az login", "wait": false}),
            ),
            rec(
                "start",
                "d",
                4000,
                json!({"result": "shown", "agent": "person", "rule": null, "reason": "r", "command": "x", "wait": true}),
            ),
            rec("end", "d", 4060, json!({"result": "timeout", "seconds": 60})),
            rec(
                "start",
                "e",
                5000,
                json!({"result": "shown", "agent": "claude", "command": "x", "wait": false}),
            ),
            "not json".to_owned(),
        ]
        .join("\n")
    }

    #[test]
    fn records_merge_into_calls() {
        let calls = calls(&[sample()]);
        let results: Vec<String> = calls.iter().map(Call::result).collect();
        assert_eq!(
            results,
            vec!["closed", "continued", "denied", "timeout", "open"]
        );
        assert_eq!(calls[0].seconds(), Some(12));
        assert_eq!(calls[4].seconds(), None);
        let j = calls[1].to_json();
        assert_eq!(j["result"], "continued");
        assert_eq!(j["rule"], "gsudo");
    }

    #[test]
    fn an_end_before_its_start_across_the_files() {
        let older = rec("start", "x", 10, json!({"result": "shown"}));
        let newer = rec("end", "x", 20, json!({"result": "closed", "seconds": 10}));
        let calls = calls(&[newer.clone(), older]);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].result(), "closed");
    }

    #[test]
    fn since() {
        assert_eq!(parse_since("30m"), Some(1800));
        assert_eq!(parse_since("2h"), Some(7200));
        assert_eq!(parse_since("1d"), Some(86400));
        assert_eq!(parse_since("45s"), Some(45));
        for bad in ["", "m", "0m", "-1h", "1w", "1.5h", "h1"] {
            assert_eq!(parse_since(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_table_and_json() {
        let dir =
            std::env::temp_dir().join(format!("ask-reason-logview-{}", crate::log::random_u64()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("log.jsonl"), sample()).unwrap();
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(
            run(
                &["--all".into()],
                Some(&dir),
                9999,
                Lang::En,
                &mut out,
                &mut err
            ),
            0
        );
        let table = String::from_utf8(out).unwrap();
        assert!(table.starts_with("Time "), "{table}");
        assert!(table.contains("denied (no reason)"), "{table}");
        assert!(table.contains("(no reason)"), "{table}");
        assert!(table.contains("Claude Code (9)"), "{table}");
        let mut out = Vec::new();
        assert_eq!(
            run(
                &["--since".into(), "1h".into(), "--json".into()],
                Some(&dir),
                5100,
                Lang::En,
                &mut out,
                &mut err
            ),
            0
        );
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 4, "those within an hour of 5100");
        let mut out = Vec::new();
        assert_eq!(
            run(
                &["--since".into(), "10m".into()],
                Some(&dir),
                5100,
                Lang::Ja,
                &mut out,
                &mut err
            ),
            0
        );
        let ja = String::from_utf8(out).unwrap();
        assert!(
            ja.contains("実行中か中断") && !ja.contains("閉じた"),
            "{ja}"
        );
        assert_eq!(
            run(
                &["--since".into(), "x".into()],
                Some(&dir),
                0,
                Lang::En,
                &mut Vec::new(),
                &mut Vec::new()
            ),
            2
        );
        let mut out = Vec::new();
        assert_eq!(run(&[], None, 0, Lang::En, &mut out, &mut Vec::new()), 0);
        assert_eq!(String::from_utf8(out).unwrap(), "No records\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

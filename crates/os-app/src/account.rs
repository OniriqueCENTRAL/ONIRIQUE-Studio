// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The ONIRIQUE account: the builds published on onirique.store are free and ask for one. At start the licence kept in
//! `<user folder>/Account` is checked (`tools/updater`'s `account`, which also renews it on the server); without one, a
//! box asks to sign in, in the browser. It holds without a connection until its lease ends. A build from source has no
//! account and asks for nothing. Also the sending of an export to ONIRIQUE CLOUD, which goes through the account.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use serde_json::Value;

use crate::app::App;
use crate::dialog::{spans, Answer, Body, Kind, Msg, Then};

const TITLE: &str = "ONIRIQUE account";
const CLOUD: &str = "ONIRIQUE CLOUD";
/// Another website, for testing.
const SITE: &str = "OPENSTUDIO_SITE";

/// Whether the program may be used.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Gate {
    /// Nobody asked yet (a build from source: never), or the licence is being read.
    #[default]
    Open,
    Signed(String),
    /// To sign in; what went wrong, if something did.
    Ask(String),
    /// The page is open in the browser: its code and address.
    Waiting(String, String),
}

#[derive(Default)]
pub struct Account {
    pub gate: Gate,
    rx: Option<Receiver<Value>>,
    /// The export on its way to CLOUD: its answers, its name, how far it is (0 to 1).
    sending: Option<(Receiver<Value>, String, f32)>,
}

/// `tools/updater`'s account command `args`, its answers as they come; one that ends without an answer ends in "error".
fn helper(args: &[&str], more: &[(&str, OsString)]) -> Result<Receiver<Value>, String> {
    let mut all: Vec<OsString> = args.iter().map(OsString::from).collect();
    let dir = os_paths::user_file("Account").ok_or("ONIRIQUE Studio has no user folder.")?;
    all.extend(["--dir".into(), dir.into_os_string()]);
    if let Some(site) = std::env::var_os(SITE).filter(|s| !s.is_empty()) {
        all.extend(["--site".into(), site]);
    }
    for (k, v) in more {
        all.extend([(*k).into(), v.clone()]);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let mut answered = false;
    crate::update::run(all, "account", move |line| {
        let v = match line {
            Ok(l) => match serde_json::from_str::<Value>(l) {
                Ok(v) => v,
                Err(_) => return true,
            },
            Err(_) if answered => return false,
            Err(why) => serde_json::json!({ "status": "error", "message": format!("The account could not be checked ({why}).") }),
        };
        answered |= !matches!(status(&v), "progress" | "code");
        tx.send(v).is_ok()
    })?;
    Ok(rx)
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn status(v: &Value) -> &str {
    text(v, "status")
}

/// The answers there are; the receiver goes once its helper has ended.
fn drain(rx: &mut Option<Receiver<Value>>) -> Vec<Value> {
    let mut out = Vec::new();
    while let Some(r) = rx {
        match r.try_recv() {
            Ok(v) => out.push(v),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => *rx = None,
        }
    }
    out
}

impl App {
    /// At start: the licence is read, and renewed.
    pub fn account_startup(&mut self) {
        if crate::update::enabled() {
            self.account_run(&["licence"]);
        }
    }

    fn account_run(&mut self, args: &[&str]) {
        match helper(args, &[]) {
            Ok(rx) => self.account.rx = Some(rx),
            Err(e) => self.account.gate = Gate::Ask(e),
        }
    }

    pub fn account_tick(&mut self) {
        for v in drain(&mut self.account.rx) {
            let old = self.account.gate.clone();
            self.account.gate = match status(&v) {
                "licensed" => Gate::Signed(text(&v, "name").into()),
                "code" => {
                    crate::help_links::open(text(&v, "url"));
                    Gate::Waiting(text(&v, "code").into(), text(&v, "url").into())
                }
                "unlicensed" | "error" => Gate::Ask(text(&v, "message").into()),
                _ => continue,
            };
            if old != self.account.gate {
                self.state.dialogs.retain(|d| !matches!(&d.body, Body::Msg(m) if m.then == Then::Account));
                if let (Gate::Signed(name), Gate::Waiting(..)) = (&self.account.gate, &old) {
                    self.state.message = Some(format!("Connected as {name}"));
                }
                self.invalidate();
            }
        }
        self.account_ask();
        self.cloud_tick();
    }

    /// The box that stands before the program until the account is known; back at once whatever closed it.
    fn account_ask(&mut self) {
        if self.state.dialogs.iter().any(|d| matches!(&d.body, Body::Msg(m) if m.then == Then::Account)) {
            return;
        }
        let m = match &self.account.gate {
            Gate::Ask(why) => {
                let mut t = spans(&["ONIRIQUE Studio is free. It asks for an ONIRIQUE account, free too: your browser opens, you allow this computer, and the program opens."]);
                if !why.is_empty() {
                    t.push((format!("\n\n{why}"), true));
                }
                Msg::new(Kind::Info, TITLE, t, &[Answer::Yes, Answer::Cancel], Then::Account).labelled(&["Connect", "Quit"])
            }
            Gate::Waiting(code, _) => {
                let t = spans(&["Allow this computer on the page that opened in your browser. Its code is ", code, "."]);
                Msg::new(Kind::Info, TITLE, t, &[Answer::Yes, Answer::Cancel], Then::Account).labelled(&["Open the page again", "Quit"])
            }
            _ => return,
        };
        self.show_msg(m);
    }

    pub fn account_answer(&mut self, a: Answer) {
        match (&self.account.gate, a) {
            (Gate::Ask(_), Answer::Yes) => {
                self.account.gate = Gate::Waiting("...".into(), String::new());
                self.account_run(&["link"]);
            }
            (Gate::Waiting(_, url), Answer::Yes) => {
                if !url.is_empty() {
                    crate::help_links::open(url);
                }
            }
            (Gate::Ask(_) | Gate::Waiting(..), _) => self.ask_discard("closing", crate::dialog::Next::Close),
            // HELP ▸ ONIRIQUE account: this computer signs out.
            (Gate::Signed(_), Answer::Yes) => self.account_run(&["logout"]),
            _ => {}
        }
        self.invalidate();
    }

    /// HELP ▸ ONIRIQUE account.
    pub fn account_menu(&mut self) {
        match &self.account.gate {
            Gate::Signed(name) => {
                let t = spans(&["This computer is connected to the ONIRIQUE account ", name, "."]);
                self.show_msg(Msg::new(Kind::Info, TITLE, t, &[Answer::Yes, Answer::Cancel], Then::Account).labelled(&["Disconnect", "Close"]));
            }
            _ => self.tell(Kind::Info, TITLE, spans(&["This copy of ONIRIQUE Studio was built from its source code: it asks for no account."])),
        }
    }

    /// Sends the exported file `file` to CLOUD under `title`.
    pub fn cloud_send(&mut self, file: PathBuf, title: String) -> String {
        if !matches!(self.account.gate, Gate::Signed(_)) {
            return format!("{CLOUD}: this needs the version of ONIRIQUE Studio from onirique.store, connected to an account");
        }
        let bpm = format!("{:.0}", self.state.tempo());
        match helper(&["upload"], &[("--file", file.into_os_string()), ("--title", title.clone().into()), ("--bpm", bpm.into())]) {
            Ok(rx) => {
                self.account.sending = Some((rx, title, 0.0));
                format!("{CLOUD}: sending...")
            }
            Err(e) => format!("{CLOUD}: {e}"),
        }
    }

    /// The sending's panel: what it says and how far it is.
    pub fn cloud_panel(&self) -> Option<(&'static str, String, f32)> {
        let (_, title, p) = self.account.sending.as_ref()?;
        Some((CLOUD, format!("Sending {title}   {:.0} %", p * 100.0), *p))
    }

    fn cloud_tick(&mut self) {
        let Some((rx, title, at)) = self.account.sending.take() else { return };
        let (mut rx, mut at) = (Some(rx), at);
        for v in drain(&mut rx) {
            let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            match status(&v) {
                "progress" => at = (n("done") / n("total").max(1.0)) as f32,
                "sent" => {
                    let link = text(&v, "url").to_string();
                    let shared = v.get("shared").and_then(Value::as_bool) == Some(true);
                    let version = format!("{:.0}", n("version"));
                    let mut t = spans(&["", &title, " is in ONIRIQUE CLOUD, version ", &version, "."]);
                    t.push((if shared { format!("\n\nIts listening link: {link}") } else { "\n\nListening links come with the CLOUD subscription.".into() }, false));
                    let labels: &[&'static str] = if shared { &["Copy the link", "Open", "Close"] } else { &["Open CLOUD", "Close"] };
                    let answers: &[Answer] = if shared { &[Answer::Yes, Answer::No, Answer::Cancel] } else { &[Answer::No, Answer::Cancel] };
                    self.show_msg(Msg::new(Kind::Info, CLOUD, t, answers, Then::Cloud(link)).labelled(labels));
                    return;
                }
                "error" => {
                    self.tell(Kind::Error, CLOUD, spans(&[text(&v, "message")]));
                    return;
                }
                _ => {}
            }
        }
        if let Some(rx) = rx {
            self.account.sending = Some((rx, title, at));
            self.damage_rect(crate::loading_ui::panel_rect(self.state.screen).outset(4.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(app: &App) -> Option<Vec<&'static str>> {
        match &app.state.dialogs.last()?.body {
            Body::Msg(m) if m.then == Then::Account => Some(m.labels.clone()),
            _ => None,
        }
    }

    /// The box stands until the account is known, whatever closes it; a licence taken back brings it again.
    #[test]
    fn the_account_is_asked_for_until_it_is_known() {
        let mut app = App::new(None);
        app.account_startup();
        app.account_tick();
        assert!(app.state.dialogs.is_empty() && app.account.gate == Gate::Open, "a build from source asks for nothing");
        let (tx, rx) = std::sync::mpsc::channel();
        app.account.rx = Some(rx);
        let say = |app: &mut App, v: Value| {
            tx.send(v).unwrap();
            app.account_tick();
        };
        say(&mut app, serde_json::json!({ "status": "unlicensed", "message": "" }));
        assert_eq!(asked(&app), Some(vec!["Connect", "Quit"]));
        app.state.dialogs.clear();
        app.account_tick();
        assert!(asked(&app).is_some(), "it is back");
        say(&mut app, serde_json::json!({ "status": "code", "code": "ABCD-EFGH", "url": "http://x" }));
        assert_eq!((app.state.dialogs.len(), asked(&app)), (1, Some(vec!["Open the page again", "Quit"])));
        assert!(app.top_message().unwrap().1.contains("ABCD-EFGH"));
        say(&mut app, serde_json::json!({ "status": "licensed", "name": "Anne", "until": 1 }));
        assert!(app.state.dialogs.is_empty() && app.account.gate == Gate::Signed("Anne".into()));
        say(&mut app, serde_json::json!({ "status": "licensed", "name": "Anne", "until": 2 }));
        app.account_menu();
        app.dialog_click(crate::dialog::DHit::Button(1));
        assert!(app.state.dialogs.is_empty() && !app.want_exit, "Close only closes the box");
        say(&mut app, serde_json::json!({ "status": "unlicensed", "message": "This computer was disconnected." }));
        assert!(app.top_message().unwrap().1.contains("disconnected"));
        app.dialog_click(crate::dialog::DHit::Button(1));
        assert!(app.want_exit, "Quit");
    }

    /// A sent export says its version and gives its link; an error says why.
    #[test]
    fn a_sending_ends_in_a_link_or_a_reason() {
        let mut app = App::new(None);
        assert!(app.cloud_send("x.wav".into(), "Song".into()).contains("onirique.store"));
        for (last, says) in [
            (serde_json::json!({ "status": "sent", "url": "http://x/ecoute?t=1", "version": 2, "shared": true }), "http://x/ecoute?t=1"),
            (serde_json::json!({ "status": "sent", "url": "http://x/cloud", "version": 1, "shared": false }), "subscription"),
            (serde_json::json!({ "status": "error", "message": "The space is full" }), "full"),
        ] {
            let (tx, rx) = std::sync::mpsc::channel();
            app.account.sending = Some((rx, "Song".into(), 0.0));
            tx.send(serde_json::json!({ "status": "progress", "done": 5, "total": 10 })).unwrap();
            app.account_tick();
            assert_eq!(app.cloud_panel().unwrap().2, 0.5);
            tx.send(last).unwrap();
            app.account_tick();
            assert!(app.cloud_panel().is_none() && app.top_message().unwrap().1.contains(says));
            app.state.dialogs.clear();
        }
    }
}

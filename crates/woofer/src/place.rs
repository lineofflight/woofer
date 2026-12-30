//! Where the agent speaking is, for the card that names it and the click
//! that shows it: a block of Rex's, a pane of Herdr's, or the app that
//! hosts it.
//!
//! The label an agent gives itself is looked for first, and its process
//! only then, among those its terminals run. An agent on another machine
//! comes through an `ssh` here (`say::agents::is_carrier`), which runs in
//! some terminal, but not the agent's: with no label found, it is nowhere.
//!
//! What woofer runs gets its grants, so Rex's and Herdr's commands are run
//! only where they are their developers' own (`listen::focus::signed`),
//! each until a deadline, when it is killed. None starts a server that is
//! not running. The daemon looks, as a signature takes about 100 ms to
//! check and it remembers those it has.

use anyhow::{bail, ensure};
use listen::focus::{Running, herdr, run, signed};
use listen::terminal::{Trusted, command, rex_command};
use say::agents::{self, Pid, Procs};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The longest each app on this machine is asked where an agent is.
const LOCAL: Duration = Duration::from_millis(500);
/// The longest Rex on another machine is.
const REMOTE: Duration = Duration::from_millis(1500);
/// The longest an app has to show the agent.
const FOCUS: Duration = Duration::from_millis(1500);
/// The least macOS has to bring an app to the front, however long the app
/// took before.
const FRONT: Duration = Duration::from_millis(500);

const REX: &str = "com.superlogical.rex";
const HERDR: &str = "dev.herdr.app";
/// What makes Rex's terminals, among its blocks.
const TERMINAL: &str = "com.superlogical.terminal";

/// Who to look for: an agent as `now` names its speaker, or as much of
/// one as a command was given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakerTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<Pid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl From<say::speech::Speaker> for SpeakerTarget {
    fn from(speaker: say::speech::Speaker) -> Self {
        Self {
            pid: Some(speaker.pid),
            name: Some(speaker.name),
            project: speaker.project,
            folder: speaker.folder,
            label: speaker.label,
        }
    }
}

/// Whose window an agent is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaceKind {
    Rex,
    Herdr,
    /// Another app, known no closer than that.
    App,
    None,
}

/// Where an agent is, as `woofer speaker --json` prints it: what to call
/// it, and whether `woofer focus` can show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub label: String,
    pub kind: PlaceKind,
    pub focusable: bool,
}

/// What an agent is called until its place is known, or without one: its
/// project, else its folder, else its own name, as `Claude Code`.
pub fn fallback_label(target: &SpeakerTarget) -> String {
    project(target).unwrap_or_else(|| {
        let name = target.name.as_deref().unwrap_or_default();
        let words: Vec<String> = name
            .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
            .filter_map(|word| {
                let mut chars = word.chars();
                let first = chars.next()?;
                Some(first.to_uppercase().chain(chars).collect())
            })
            .collect();
        if words.is_empty() {
            "Agent".into()
        } else {
            words.join(" ")
        }
    })
}

/// The name of the folder of `target`'s project, else of where it works.
fn project(target: &SpeakerTarget) -> Option<String> {
    [&target.project, &target.folder]
        .into_iter()
        .flatten()
        .find_map(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
}

/// Looks for agents, and shows them: with what it needs of the system,
/// which a test fakes.
pub struct Places {
    /// Where Rex's command may be: the first that is there and Rex's.
    rex: Vec<PathBuf>,
    /// Herdr's app, which is also its command.
    herdr: PathBuf,
    /// Where Herdr's core may be.
    hc: Vec<PathBuf>,
    open: PathBuf,
    rex_trusted: Trusted,
    herdr_trusted: Trusted,
    procs: Box<dyn Fn() -> Procs + Send + Sync>,
    app: Box<dyn Fn(Pid) -> Option<String> + Send + Sync>,
    local: Duration,
    remote: Duration,
    focus: Duration,
    front: Duration,
}

/// Where an agent was found, and what it is called there.
struct Found {
    label: String,
    spot: Spot,
}

/// What it takes to show an agent.
enum Spot {
    Rex {
        rex: Rex,
        session: String,
        block: String,
    },
    Herdr {
        pane: String,
    },
    App(String),
    Nowhere,
}

impl Spot {
    fn kind(&self) -> PlaceKind {
        match self {
            Spot::Rex { .. } => PlaceKind::Rex,
            Spot::Herdr { .. } => PlaceKind::Herdr,
            Spot::App(_) => PlaceKind::App,
            Spot::Nowhere => PlaceKind::None,
        }
    }
}

impl Places {
    /// The apps on this machine.
    pub fn live() -> Places {
        let home = common::paths::home();
        let app = rex_command(Path::new("/Applications/Rex.app/Contents/MacOS/Rex"));
        let server = home.join(
            "Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/\
             Rex Server.app/Contents/MacOS/rex",
        );
        Places {
            rex: app.into_iter().chain([server]).collect(),
            herdr: "/Applications/Herdr.app/Contents/MacOS/Herdr".into(),
            hc: herdr::core(&home),
            open: "/usr/bin/open".into(),
            rex_trusted: signed::rex,
            herdr_trusted: signed::herdr,
            procs: Box::new(agents::os::processes),
            app: Box::new(agents::os::app),
            local: LOCAL,
            remote: REMOTE,
            focus: FOCUS,
            front: FRONT,
        }
    }

    /// With neither Rex nor Herdr, each process hosted by the `app` it is
    /// said to be, and every app brought to the front.
    #[cfg(test)]
    pub(crate) fn fake(app: impl Fn(Pid) -> Option<String> + Send + Sync + 'static) -> Places {
        Places {
            open: "/usr/bin/true".into(),
            rex_trusted: |_| false,
            herdr_trusted: |_| false,
            procs: Box::new(Procs::new),
            app: Box::new(app),
            ..Places::live()
        }
    }

    /// Checks the apps' signatures on a thread of its own, so the first
    /// agent to speak is not kept waiting for them.
    pub fn warm(self: &Arc<Self>) {
        let places = self.clone();
        std::thread::spawn(move || {
            places.rex();
            (places.herdr_trusted)(&places.herdr);
            places.hc();
        });
    }

    /// Where `target` is. Blocks, for as long as each app may take.
    pub fn resolve(&self, target: &SpeakerTarget) -> Place {
        let found = self.find(target);
        let kind = found.spot.kind();
        Place {
            label: found.label,
            kind,
            focusable: kind != PlaceKind::None,
        }
    }

    /// Brings `target`'s place to the front. Blocks, as `resolve` does,
    /// and while it is shown.
    pub fn focus(&self, target: &SpeakerTarget) -> anyhow::Result<()> {
        self.show(&self.find(target))
    }

    fn show(&self, Found { label, spot }: &Found) -> anyhow::Result<()> {
        let until = Instant::now() + self.focus;
        tracing::info!("showing an agent in {:?}", spot.kind());
        let app = match spot {
            Spot::Rex {
                rex,
                session,
                block,
            } => {
                rex.show(session, block, until)?;
                REX
            }
            Spot::Herdr { pane } => {
                let pane = json!({ "pane": pane }).to_string();
                let shown = own(&self.herdr, self.herdr_trusted)
                    .and_then(|mut herdr| start(herdr.args(["do", "pane.focus", &pane])))
                    .and_then(|shown| shown.succeeded(until));
                ensure!(shown.is_some(), "Herdr could not show the agent");
                HERDR
            }
            Spot::App(id) => id,
            Spot::Nowhere => bail!("no window to show for {label}"),
        };
        let until = until.max(Instant::now() + self.front);
        let opened = start(command(&self.open).args(["-b", app]));
        let opened = opened.and_then(|opened| opened.succeeded(until));
        ensure!(opened.is_some(), "can't bring {app} to the front");
        Ok(())
    }

    fn find(&self, target: &SpeakerTarget) -> Found {
        let procs = (self.procs)();
        let carrier = target
            .pid
            .is_some_and(|pid| agents::is_carrier(&procs, pid));
        let labelled = target.label.as_deref();
        labelled
            .and_then(|label| self.labelled(label, carrier, target))
            .or_else(|| match target.pid {
                Some(pid) if !carrier => self.running(pid, &procs, target),
                _ => None,
            })
            .unwrap_or_else(|| Found {
                label: fallback_label(target),
                spot: Spot::Nowhere,
            })
    }

    /// The terminal `label` names: `block:…` is Rex's, and `host/block:…`
    /// one of Rex's on another machine; any other is Herdr's.
    fn labelled(&self, label: &str, carrier: bool, target: &SpeakerTarget) -> Option<Found> {
        let (host, block) = match label.find("block:") {
            Some(0) => (None, label),
            Some(at) if label[..at].ends_with('/') => (Some(&label[..at - 1]), &label[at..]),
            _ => return self.labelled_in_herdr(label, carrier, target),
        };
        if host.is_some_and(|host| !is_host(host)) {
            return None;
        }
        let rex = Rex {
            program: self.rex()?,
            trusted: self.rex_trusted,
            host: host.map(Into::into),
        };
        let budget = if host.is_some() {
            self.remote
        } else {
            self.local
        };
        let blocks = rex.blocks(Instant::now() + budget);
        let found = blocks.into_iter().find(|b| b.id == block)?;
        Some(found.found(rex, target))
    }

    /// The pane that shows the terminal `label`, else the only one whose
    /// address ends with it, as `rig/t3` does with `t3`. What a `carrier`
    /// brings is on another machine, so none on this one is it.
    fn labelled_in_herdr(
        &self,
        label: &str,
        carrier: bool,
        target: &SpeakerTarget,
    ) -> Option<Found> {
        let mut panes = self.panes(Instant::now() + self.local);
        panes.retain(|pane| !carrier || pane.elsewhere());
        let ends = format!("/{label}");
        let exact = panes.iter().position(|pane| pane.address == label);
        let mut ending = (0..panes.len()).filter(|&i| panes[i].address.ends_with(&ends));
        let at = exact.or_else(|| ending.next().filter(|_| ending.next().is_none()))?;
        Some(panes.swap_remove(at).found(target))
    }

    /// Where `pid`, on this machine, runs: the terminal of Rex's or of
    /// Herdr's that runs it, or a process it is under; else the app that
    /// hosts it.
    fn running(&self, pid: Pid, procs: &Procs, target: &SpeakerTarget) -> Option<Found> {
        let above = agents::ancestors(procs, pid);
        let runs = |process: &Value| {
            let pid = process["pid"].as_i64().and_then(|pid| pid.try_into().ok());
            pid.is_some_and(|pid| above.contains(&pid))
        };
        if !above.is_empty() {
            let found = self
                .running_in_rex(runs, target)
                .or_else(|| self.running_in_herdr(runs, target));
            if found.is_some() {
                return found;
            }
        }
        let hosts = agents::resolve(procs, &self.app, pid).hosts;
        hosts.into_iter().next().map(|id| Found {
            label: fallback_label(target),
            spot: Spot::App(id),
        })
    }

    fn running_in_rex(
        &self,
        runs: impl Fn(&Value) -> bool,
        target: &SpeakerTarget,
    ) -> Option<Found> {
        let rex = Rex {
            program: self.rex()?,
            trusted: self.rex_trusted,
            host: None,
        };
        let until = Instant::now() + self.local;
        let mut blocks = rex.blocks(until);
        blocks.retain(|block| block.terminal);
        let processes = blocks.iter().map(|block| {
            let args = json!({"session_id": block.session, "block_id": block.id});
            rex.call(&format!("{TERMINAL}.process"), args)
        });
        let at = answers(processes, until)
            .iter()
            .position(|told| runs(&told["child"]) || runs(&told["foreground"]))?;
        Some(blocks.swap_remove(at).found(rex, target))
    }

    fn running_in_herdr(
        &self,
        runs: impl Fn(&Value) -> bool,
        target: &SpeakerTarget,
    ) -> Option<Found> {
        let hc = self.hc()?;
        let until = Instant::now() + self.local;
        let mut panes = self.panes(until);
        panes.retain(|pane| !pane.elsewhere());
        let terminals = panes
            .iter()
            .map(|pane| start(own(hc, self.herdr_trusted)?.args(["get", &pane.address, "--json"])));
        let at = answers(terminals, until)
            .iter()
            .position(|told| runs(told) || runs(&told["foreground"]))?;
        Some(panes.swap_remove(at).found(target))
    }

    /// The panes of Herdr's window that show a terminal.
    fn panes(&self, until: Instant) -> Vec<Pane> {
        let ls = own(&self.herdr, self.herdr_trusted);
        let ls = answer(ls.and_then(|mut herdr| start(herdr.arg("ls"))), until);
        let mut panes = Vec::new();
        for space in list(&ls["spaces"]) {
            for tab in list(&space["tabs"]) {
                let label = joined([text(&space["name"]), text(&tab["name"])]);
                for terminal in list(&tab["terminals"]) {
                    panes.push(Pane {
                        address: text(&terminal["terminal"]).into(),
                        id: text(&terminal["pane"]).into(),
                        label: label.clone(),
                    });
                }
            }
        }
        panes
    }

    /// Rex's command, if it is there and its own.
    fn rex(&self) -> Option<PathBuf> {
        self.rex.iter().find(|rex| (self.rex_trusted)(rex)).cloned()
    }

    fn hc(&self) -> Option<&Path> {
        let hc = self.hc.iter().find(|hc| (self.herdr_trusted)(hc));
        hc.map(PathBuf::as_path)
    }
}

/// Rex's command, for the server on this machine, or on `host`.
struct Rex {
    program: PathBuf,
    trusted: Trusted,
    host: Option<String>,
}

impl Rex {
    /// Starts it with `args`, for the server that runs: none is started.
    fn told(&self, args: &[&str]) -> Option<Running> {
        let mut rex = own(&self.program, self.trusted)?;
        rex.arg("--autostart=false");
        if let Some(host) = &self.host {
            rex.args(["-S", host]);
        }
        start(rex.args(args))
    }

    fn call(&self, method: &str, args: Value) -> Option<Running> {
        self.told(&["api", "call", method, &args.to_string()])
    }

    /// Every block in a window, asked of each session at once.
    fn blocks(&self, until: Instant) -> Vec<Block> {
        let sessions = answer(self.call("session.list", json!({})), until);
        let views = list(&sessions["sessions"])
            .iter()
            .map(|s| self.call("session.view", json!({"session_id": s["session_id"]})));
        let mut blocks = Vec::new();
        for view in answers(views, until) {
            for window in list(&view["windows"]) {
                for layer in list(&window["layers"]) {
                    blocks.extend(list(&layer["blocks"]).iter().map(|block| Block {
                        id: text(&block["block_id"]).into(),
                        terminal: block["creator_name"] == TERMINAL,
                        session: text(&view["session_id"]).into(),
                        session_label: text(&view["label"]).into(),
                        window_label: text(&window["label"]).into(),
                    }));
                }
            }
        }
        blocks
    }

    /// Focuses `block`, and has the app show its `session` where it can:
    /// it refuses while its Remote Control is off, as it is by default.
    fn show(&self, session: &str, block: &str, until: Instant) -> anyhow::Result<()> {
        let args = json!({"session_id": session, "block_id": block});
        let focused = self.call("session.focus_block", args);
        let focused = focused.and_then(|focused| focused.succeeded(until));
        ensure!(focused.is_some(), "Rex could not show the agent");
        let clients = answer(self.call("client.list", json!({"kinds": ["app"]})), until);
        if let Some(client) = self.client(&clients) {
            let session = format!("session_id={session}");
            if let Some(shown) = self.told(&["-C", client, "do", "session.select", &session]) {
                shown.finish(until);
            }
        }
        Ok(())
    }

    /// The app on this machine, among the `clients` of the server: for
    /// another machine's nothing says which that is, unless one Mac alone
    /// is connected.
    fn client<'a>(&self, clients: &'a Value) -> Option<&'a str> {
        let mut apps = list(&clients["clients"]).iter().filter(|client| {
            client["info"]["kind"] == "app"
                && client["connection_state"] != "lost"
                && match self.host {
                    None => client["principal"]["transport"] == "unix",
                    Some(_) => client["info"]["platform"] == "macos",
                }
        });
        let app = apps.next()?;
        if self.host.is_some() && apps.next().is_some() {
            return None;
        }
        app["client_id"].as_str()
    }
}

/// A block of Rex's, and the session and window it is in.
struct Block {
    id: String,
    terminal: bool,
    session: String,
    session_label: String,
    window_label: String,
}

impl Block {
    /// Called by its session and its tab, or, where Rex named the tab, by
    /// the agent's project, unless the session is called that too.
    fn found(self, rex: Rex, target: &SpeakerTarget) -> Found {
        let project = project(target).filter(|project| *project != self.session_label);
        let tab = if unnamed(&self.window_label) {
            project.as_deref().unwrap_or_default()
        } else {
            &self.window_label
        };
        Found {
            label: called(joined([&self.session_label, tab]), target),
            spot: Spot::Rex {
                rex,
                session: self.session,
                block: self.id,
            },
        }
    }
}

/// A pane of Herdr's, and the terminal it shows: `t7`, or `machine/t7` on
/// another machine.
struct Pane {
    address: String,
    id: String,
    /// Its space and its tab.
    label: String,
}

impl Pane {
    fn elsewhere(&self) -> bool {
        self.address.contains('/')
    }

    fn found(self, target: &SpeakerTarget) -> Found {
        Found {
            label: called(self.label, target),
            spot: Spot::Herdr { pane: self.id },
        }
    }
}

/// `label`, or `target`'s fallback for a place with no names.
fn called(label: String, target: &SpeakerTarget) -> String {
    if label.is_empty() {
        fallback_label(target)
    } else {
        label
    }
}

/// `names` as one label, without those that are empty.
fn joined(names: [&str; 2]) -> String {
    let names: Vec<&str> = names
        .into_iter()
        .filter(|name| !name.trim().is_empty())
        .collect();
    names.join(" / ")
}

/// Whether a tab's `label` is none its user gave it: empty, or Rex's own,
/// as `Window d813a9c5`.
fn unnamed(label: &str) -> bool {
    label.trim().is_empty()
        || label
            .strip_prefix("Window ")
            .is_some_and(|id| id.len() == 8 && id.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Whether `host`, from an agent's label, may be the label of a host of
/// Rex's: not an address, which Rex would connect to, nor an option. A
/// request's header names it, so it is held to ASCII letters, digits, `-`
/// and `_`, a letter first, as an address may be one number.
fn is_host(host: &str) -> bool {
    host.starts_with(|c: char| c.is_ascii_alphabetic())
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `program`, to be run at once: checked now to be its developer's, as it
/// may have been swapped for another since it was found.
fn own(program: &Path, trusted: Trusted) -> Option<Command> {
    trusted(program).then(|| command(program))
}

fn start(command: &mut Command) -> Option<Running> {
    run(command.stdin(Stdio::null()))
}

/// The JSON `running` prints by `until`, else null.
fn answer(running: Option<Running>, until: Instant) -> Value {
    running
        .and_then(|running| running.finish(until))
        .and_then(|told| serde_json::from_str(&told).ok())
        .unwrap_or_default()
}

/// The `answer` of each of `running`, all started before any is waited for.
fn answers(running: impl Iterator<Item = Option<Running>>, until: Instant) -> Vec<Value> {
    let started: Vec<Option<Running>> = running.collect();
    started.into_iter().map(|one| answer(one, until)).collect()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use say::agents::Proc;
    use std::os::unix::fs::PermissionsExt;

    const S1: &str = "session:1";
    const LONG: Duration = Duration::from_secs(30);

    fn proc(ppid: Pid, name: &str) -> Proc {
        Proc {
            ppid,
            name: name.into(),
            started: Some(1),
        }
    }

    /// claude (13) in a shell of Rex's (10), whose server no app is above;
    /// ssh (23) in another of its shells; pi (33) in one of Herdr's core's
    /// (30); codex (43) in Ghostty (40); and an orphan (50).
    fn procs() -> Procs {
        Procs::from([
            (9, proc(1, "rex")),
            (10, proc(9, "login")),
            (11, proc(10, "zsh")),
            (13, proc(11, "claude")),
            (20, proc(9, "login")),
            (23, proc(20, "ssh")),
            (30, proc(1, "herdr-core")),
            (31, proc(30, "zsh")),
            (33, proc(31, "pi")),
            (40, proc(1, "ghostty")),
            (41, proc(40, "zsh")),
            (43, proc(41, "codex")),
            (50, proc(1, "claude")),
        ])
    }

    /// Two sessions: one with a tab named by its user and one Rex named,
    /// and one of a tab Rex named alone, called as its project is.
    const SESSIONS: &str = r#"{"sessions": [{"session_id": "session:1", "label": "work"},
        {"session_id": "session:2", "label": "woofer"}]}"#;
    const VIEW_1: &str = r#"{"session_id": "session:1", "label": "work", "windows": [
        {"window_id": "window:1", "label": "orchestrator", "layers": [{"kind": "tiled", "blocks": [
            {"block_id": "block:a", "creator_name": "com.superlogical.terminal"},
            {"block_id": "block:fs", "creator_name": "com.superlogical.fs"}]}]},
        {"window_id": "window:2", "label": "Window d813a9c5", "layers": [{"kind": "floating", "blocks": [
            {"block_id": "block:b", "creator_name": "com.superlogical.terminal"}]}]}]}"#;
    const VIEW_2: &str = r#"{"session_id": "session:2", "label": "woofer", "windows": [
        {"window_id": "window:3", "label": "Window 0123abcd", "layers": [{"kind": "tiled", "blocks": [
            {"block_id": "block:c", "creator_name": "com.superlogical.terminal"}]}]}]}"#;
    const MAC: &str = r#"{"client_id": "client:mac", "info": {"kind": "app", "platform": "macos"},
        "principal": {"transport": "unix"}, "connection_state": "connected"}"#;
    const LOST: &str = r#"{"client_id": "client:lost", "info": {"kind": "app", "platform": "macos"},
        "principal": {"transport": "unix"}, "connection_state": "lost"}"#;
    const PHONE: &str = r#"{"client_id": "client:phone", "info": {"kind": "app", "platform": "ios"},
        "principal": {"transport": "tailscale"}, "connection_state": "connected"}"#;
    const FAR: &str = r#"{"client_id": "client:far", "info": {"kind": "app", "platform": "macos"},
        "principal": {"transport": "tailscale"}, "connection_state": "connected"}"#;

    const LS: &str = r#"{"spaces": [
        {"id": "sp1", "name": "agents", "machine": null, "tabs": [
            {"id": "tb1", "name": "pi", "terminals": [{"terminal": "t3", "pane": "p3"}]},
            {"id": "tb2", "name": "", "terminals": [{"terminal": "t4", "pane": "p4"}]}]},
        {"id": "sp2", "name": "api", "machine": "rig", "tabs": [
            {"id": "tb3", "name": "claude", "terminals": [
                {"terminal": "rig/t3", "pane": "p5"}, {"terminal": "rig/t9", "pane": "p6"}]}]}]}"#;

    /// Scripts that stand in for the apps' commands, each keeping what it
    /// was run as in `calls`, with what it was told of a terminal.
    struct Desk(tempfile::TempDir);

    impl Desk {
        /// Rex and Herdr as above, and `open`.
        fn new() -> Desk {
            let desk = Desk(tempfile::tempdir().unwrap());
            desk.rex(&[MAC], "exit 0");
            desk.script(
                "Herdr",
                &format!("case \"$*\" in ls) {};; esac", desk.answer("ls", LS)),
            );
            desk.script(
                "hc",
                &format!(
                    "case \"$*\" in 'get t3 '*) {};; *) {};; esac",
                    desk.answer("t3", r#"{"pid": 31, "foreground": {"pid": 33}}"#),
                    desk.answer("other", r#"{"pid": 900, "foreground": null}"#),
                ),
            );
            desk.script("open", "exit 0");
            desk
        }

        /// A Rex with these `clients`, whose app does `select` when told
        /// to show a session.
        fn rex(&self, clients: &[&str], select: &str) {
            let clients = format!(r#"{{"clients": [{}]}}"#, clients.join(","));
            let process = |child: Pid, front: Pid| {
                format!(r#"{{"child": {{"pid": {child}}}, "foreground": {{"pid": {front}}}}}"#)
            };
            self.script(
                "rex",
                &format!(
                    "case \"$*\" in\n\
                     *session.list*) {};;\n*session.view*session:1*) {};;\n\
                     *session.view*session:2*) {};;\n*terminal.process*block:a*) {};;\n\
                     *terminal.process*block:b*) {};;\n*terminal.process*) {};;\n\
                     *client.list*) {};;\n*session.select*) {select};;\nesac",
                    self.answer("sessions", SESSIONS),
                    self.answer("view-1", VIEW_1),
                    self.answer("view-2", VIEW_2),
                    self.answer("a", &process(10, 13)),
                    self.answer("b", &process(20, 23)),
                    self.answer("c", &process(800, 801)),
                    self.answer("clients", &clients),
                ),
            );
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }

        /// What prints `text`.
        fn answer(&self, name: &str, text: &str) -> String {
            let path = self.path(&format!("{name}.json"));
            std::fs::write(&path, text).unwrap();
            format!("cat '{}'", path.display())
        }

        fn script(&self, name: &str, body: &str) {
            let path = self.path(name);
            let calls = self.path("calls");
            let script = format!(
                "#!/bin/sh\n[ \"$1\" = prime ] && exit 0\n\
                 echo \"{name} $*\" >> '{0}'\nenv | grep -E '^(REX_(BLOCK|CLIENT|SERVER|SESSION)|HC_TERMINAL_ID)=' >> '{0}'\n{body}\n",
                calls.display()
            );
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            // macOS checks a script just written as it first runs, for
            // about 400 ms.
            let primed = Command::new(&path).arg("prime").status().unwrap();
            assert!(primed.success());
        }

        /// The commands run so far, with their arguments.
        fn calls(&self) -> Vec<String> {
            let calls = std::fs::read_to_string(self.path("calls")).unwrap_or_default();
            calls.lines().map(str::to_string).collect()
        }

        fn called(&self, what: &str) -> bool {
            self.calls().iter().any(|call| call.contains(what))
        }

        fn places(&self) -> Places {
            Places {
                rex: vec![self.path("none"), self.path("rex")],
                herdr: self.path("Herdr"),
                hc: vec![self.path("none"), self.path("hc")],
                open: self.path("open"),
                rex_trusted: Path::exists,
                herdr_trusted: Path::exists,
                procs: Box::new(procs),
                app: Box::new(|pid| (pid == 40).then(|| "com.mitchellh.ghostty".into())),
                local: LONG,
                remote: LONG,
                focus: LONG,
                front: LONG,
            }
        }
    }

    fn speaker(pid: Pid, label: Option<&str>) -> SpeakerTarget {
        SpeakerTarget {
            pid: Some(pid),
            name: Some("claude-code".into()),
            project: Some("~/code/woofer".into()),
            folder: None,
            label: label.map(Into::into),
        }
    }

    fn place(label: &str, kind: PlaceKind) -> Place {
        Place {
            label: label.into(),
            kind,
            focusable: kind != PlaceKind::None,
        }
    }

    #[test]
    fn fallback_label_prefers_project_then_folder_then_titled_name() {
        let target = |name: Option<&str>, project: Option<&str>, folder: Option<&str>| {
            fallback_label(&SpeakerTarget {
                name: name.map(Into::into),
                project: project.map(Into::into),
                folder: folder.map(Into::into),
                ..SpeakerTarget::default()
            })
        };
        let claude = Some("claude-code");
        assert_eq!(target(claude, Some("/a/b/woofer"), Some("/c")), "woofer");
        assert_eq!(target(claude, Some("~/code/woofer/"), None), "woofer");
        assert_eq!(target(claude, None, Some("/a/api")), "api");
        assert_eq!(target(claude, Some("/"), Some("/a/api")), "api");
        assert_eq!(target(claude, None, None), "Claude Code");
        assert_eq!(target(Some("élan_vital x"), None, None), "Élan Vital X");
        assert_eq!(target(Some("--"), None, None), "Agent");
        assert_eq!(target(None, None, None), "Agent");
    }

    #[test]
    fn a_place_is_one_line_of_json() {
        let line = |place| serde_json::to_string(&place).unwrap();
        assert_eq!(
            line(place("woofer / main", PlaceKind::Rex)),
            r#"{"label":"woofer / main","kind":"rex","focusable":true}"#
        );
        assert_eq!(
            line(place("a\nb", PlaceKind::None)),
            r#"{"label":"a\nb","kind":"none","focusable":false}"#
        );
        let kinds = [PlaceKind::Herdr, PlaceKind::App].map(|k| serde_json::to_string(&k).unwrap());
        assert_eq!(kinds, [r#""herdr""#, r#""app""#]);
    }

    #[test]
    fn rex_local_pid_matches_ancestor_and_formats_label() {
        let desk = Desk::new();
        // A process under the terminal's own, and neither of the 2 named.
        let mut places = desk.places();
        places.procs = Box::new(|| {
            let mut procs = procs();
            procs.extend([(14, proc(13, "node")), (24, proc(20, "claude"))]);
            procs.extend([(800, proc(9, "zsh"))]);
            procs
        });
        let at = |pid| places.resolve(&speaker(pid, None));
        assert_eq!(at(14), place("work / orchestrator", PlaceKind::Rex));
        assert_eq!(at(24), place("work / woofer", PlaceKind::Rex));
        // Its session is called as its project is.
        assert_eq!(at(800), place("woofer", PlaceKind::Rex));
        let unplaced = SpeakerTarget {
            project: None,
            ..speaker(24, None)
        };
        assert_eq!(places.resolve(&unplaced), place("work", PlaceKind::Rex));
        assert!(!desk.called("block:fs"), "not a terminal");
    }

    #[test]
    fn a_window_rex_named_is_told_from_one_its_user_did() {
        for label in ["Window d813a9c5", "Window 0123ABCD", "", " "] {
            assert!(unnamed(label), "{label:?}");
        }
        for label in [
            "main",
            "Window",
            "Window d813a9c",
            "Window d813a9c5f",
            "Window backdoor",
        ] {
            assert!(!unnamed(label), "{label:?}");
        }
    }

    #[test]
    fn rex_block_label_focuses_block_selects_local_app_and_activates_rex() {
        let desk = Desk::new();
        desk.rex(&[LOST, PHONE, MAC], "exit 0");
        let target = speaker(50, Some("block:a"));
        assert_eq!(
            desk.places().resolve(&target),
            place("work / orchestrator", PlaceKind::Rex)
        );
        assert!(!desk.called("process"), "found by its label alone");
        desk.places().focus(&target).unwrap();
        let calls = desk.calls();
        let last: Vec<&str> = calls
            .iter()
            .rev()
            .take(4)
            .rev()
            .map(String::as_str)
            .collect();
        assert_eq!(
            last,
            [
                r#"rex --autostart=false api call session.focus_block {"block_id":"block:a","session_id":"session:1"}"#,
                r#"rex --autostart=false api call client.list {"kinds":["app"]}"#,
                "rex --autostart=false -C client:mac do session.select session_id=session:1",
                "open -b com.superlogical.rex",
            ]
        );
        for call in &calls {
            assert!(
                call.starts_with("open ") || call.starts_with("rex --autostart=false "),
                "a server may be started, or a terminal's variables told: {call}"
            );
        }
        // Remote Control off: the app refuses, and Rex still comes forward.
        desk.rex(&[MAC], "exit 1");
        std::fs::remove_file(desk.path("calls")).unwrap();
        desk.places().focus(&target).unwrap();
        assert!(desk.called("open -b com.superlogical.rex"));
    }

    /// Set where woofer was started from a terminal of theirs, these would
    /// have a command act for that terminal.
    #[test]
    fn a_command_is_told_nothing_of_the_terminal_woofer_runs_in() {
        let command = listen::terminal::command(Path::new("rex"));
        let removed: Vec<_> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_str().unwrap())
            .collect();
        for name in [
            "HC_TERMINAL_ID",
            "REX_BLOCK",
            "REX_CLIENT",
            "REX_SERVER",
            "REX_SESSION",
        ] {
            assert!(removed.contains(&name), "{name}");
        }
    }

    #[test]
    fn a_block_that_is_gone_is_not_focused() {
        let desk = Desk::new();
        let places = desk.places();
        desk.script(
            "rex",
            &format!(
                "case \"$*\" in *focus_block*) exit 1;; *session.list*) {};; *session:1*) {};; esac",
                desk.answer("sessions", SESSIONS),
                desk.answer("view-1", VIEW_1)
            ),
        );
        let e = places.focus(&speaker(50, Some("block:a"))).unwrap_err();
        assert_eq!(e.to_string(), "Rex could not show the agent");
        assert!(!desk.called("open"), "{:?}", desk.calls());
    }

    #[test]
    fn rex_remote_host_label_uses_server_flag_and_unambiguous_macos_client() {
        let desk = Desk::new();
        desk.rex(&[LOST, PHONE, FAR], "exit 0");
        let target = speaker(23, Some("devbox/block:a"));
        assert_eq!(
            desk.places().resolve(&target),
            place("work / orchestrator", PlaceKind::Rex)
        );
        desk.places().focus(&target).unwrap();
        for call in desk.calls() {
            assert!(
                call.starts_with("rex --autostart=false -S devbox ") || call.starts_with("open"),
                "{call}"
            );
        }
        let select = "-S devbox -C client:far do session.select session_id=session:1";
        assert!(desk.called(select), "{:?}", desk.calls());
        assert!(desk.called("open -b com.superlogical.rex"));

        // Nothing says which of two Macs is the one woofer runs on.
        desk.rex(&[MAC, FAR], "exit 0");
        std::fs::remove_file(desk.path("calls")).unwrap();
        desk.places().focus(&target).unwrap();
        assert!(!desk.called("session.select"), "{:?}", desk.calls());
        assert!(desk.called("session.focus_block"));
        assert!(desk.called("open -b com.superlogical.rex"));
    }

    /// The label is what a request's header says, so its host is only ever
    /// a host's label, never an address or an option.
    #[test]
    fn a_label_never_names_an_address_or_an_option() {
        let desk = Desk::new();
        for label in [
            "ssh://evil/block:a",
            "evil:22/block:a",
            "a/b/block:a",
            "evil.com/block:a",
            "10.0.0.5/block:a",
            "167772165/block:a",
            "0x0a000005/block:a",
            "évil/block:a",
            "user@evil/block:a",
            "a b/block:a",
            "-C/block:a",
            "/block:a",
        ] {
            assert_eq!(
                desk.places().resolve(&speaker(23, Some(label))),
                place("woofer", PlaceKind::None),
                "{label}"
            );
        }
        assert_eq!(desk.calls(), [""; 0]);
    }

    #[test]
    fn herdr_label_and_local_pid_resolve_and_focus() {
        let desk = Desk::new();
        let places = desk.places();
        let at = |pid, label| places.resolve(&speaker(pid, label));
        assert_eq!(
            at(50, Some("rig/t3")),
            place("api / claude", PlaceKind::Herdr)
        );
        assert_eq!(at(50, Some("t9")), place("api / claude", PlaceKind::Herdr));
        assert_eq!(at(50, Some("t3")), place("agents / pi", PlaceKind::Herdr));
        assert_eq!(at(50, Some("t4")), place("agents", PlaceKind::Herdr));
        assert!(!desk.called("hc "), "found by their labels alone");
        assert_eq!(at(33, None), place("agents / pi", PlaceKind::Herdr));
        assert!(!desk.called("hc get rig/"), "asked over SSH");

        places.focus(&speaker(33, None)).unwrap();
        let calls = desk.calls();
        assert_eq!(
            calls[calls.len() - 2..],
            [
                r#"Herdr do pane.focus {"pane":"p3"}"#,
                "open -b dev.herdr.app"
            ]
        );
    }

    /// A label two machines have says neither.
    #[test]
    fn a_label_on_two_machines_is_neither() {
        let desk = Desk::new();
        let ls = LS.replace("rig/t9", "vps/t3");
        desk.script("Herdr", &desk.answer("ls", &ls));
        assert_eq!(
            desk.places().resolve(&speaker(23, Some("t3"))),
            place("woofer", PlaceKind::None)
        );
    }

    /// An agent on another machine comes through an ssh that runs in a
    /// pane here, which is never its place.
    #[test]
    fn two_phase_ssh_carrier_is_never_misattributed_to_rex_or_host_app() {
        let desk = Desk::new();
        let mut places = desk.places();
        // Rex, were its server an app, would be above the ssh.
        places.app = Box::new(|pid| (pid == 9).then(|| "com.superlogical.rex".into()));
        let at = |label| places.resolve(&speaker(23, label));
        assert_eq!(at(Some("rig/t3")), place("api / claude", PlaceKind::Herdr));
        // Its terminal t3, not the one of that name here.
        assert_eq!(at(Some("t3")), place("api / claude", PlaceKind::Herdr));
        for label in [Some("rig/t7"), Some("t4"), Some("block:gone"), None] {
            assert_eq!(at(label), place("woofer", PlaceKind::None), "{label:?}");
        }
        let e = places.focus(&speaker(23, Some("rig/t7"))).unwrap_err();
        assert_eq!(e.to_string(), "no window to show for woofer");
        assert!(!desk.called("open"));
        assert!(!desk.called("process"));
    }

    #[test]
    fn generic_app_fallback_resolves_bundle_id_and_activates() {
        let desk = Desk::new();
        let places = desk.places();
        let codex = speaker(43, None);
        assert_eq!(places.resolve(&codex), place("woofer", PlaceKind::App));
        places.focus(&codex).unwrap();
        assert!(desk.called("open -b com.mitchellh.ghostty"));
        // One with no app above it, and one that is gone.
        for pid in [50, 4_242] {
            let place_of = places.resolve(&speaker(pid, None));
            assert_eq!(place_of, place("woofer", PlaceKind::None), "{pid}");
        }
        let no_one = places.resolve(&SpeakerTarget::default());
        assert_eq!(no_one, place("Agent", PlaceKind::None));
        desk.script("open", "exit 1");
        assert_eq!(
            places.focus(&codex).unwrap_err().to_string(),
            "can't bring com.mitchellh.ghostty to the front"
        );
    }

    /// What woofer runs has its grants.
    #[test]
    fn untrusted_binaries_are_never_executed() {
        let desk = Desk::new();
        let mut places = desk.places();
        places.rex_trusted = |_| false;
        places.herdr_trusted = |_| false;
        for target in [
            speaker(13, None),
            speaker(33, None),
            speaker(50, Some("block:a")),
            speaker(50, Some("devbox/block:a")),
            speaker(50, Some("rig/t3")),
        ] {
            assert_eq!(places.resolve(&target), place("woofer", PlaceKind::None));
            assert!(places.focus(&target).is_err());
        }
        assert_eq!(desk.calls(), [""; 0]);
        // The core is checked apart from the app.
        places.herdr_trusted = |path| path.ends_with("Herdr");
        assert_eq!(
            places.resolve(&speaker(33, None)),
            place("woofer", PlaceKind::None)
        );
        assert!(!desk.called("hc "));
    }

    /// A command swapped for another since it was found is not run: it is
    /// checked each time, not only as an agent is looked for.
    #[test]
    fn a_command_swapped_meanwhile_is_not_executed() {
        let desk = Desk::new();
        let mut places = desk.places();
        places.rex_trusted = |path| path.exists() && !path.with_extension("swapped").exists();
        places.herdr_trusted = places.rex_trusted;
        for (pid, label, name) in [(50, Some("block:a"), "rex"), (50, Some("t3"), "Herdr")] {
            let found = places.find(&speaker(pid, label));
            assert_ne!(found.spot.kind(), PlaceKind::None, "{name}");
            let before = desk.calls().len();
            std::fs::write(desk.path(&format!("{name}.swapped")), "").unwrap();
            assert!(places.show(&found).is_err(), "{name}");
            assert_eq!(desk.calls().len(), before, "{:?}", desk.calls());
        }
    }

    #[test]
    fn hung_cli_respects_budget_and_falls_back() {
        let desk = Desk::new();
        let pid = desk.path("pid");
        desk.script(
            "rex",
            &format!("echo $$ > '{}'\nexec sleep 60", pid.display()),
        );
        desk.script("Herdr", "exec sleep 60");
        let mut places = desk.places();
        places.local = Duration::from_secs(1);
        let started = Instant::now();
        assert_eq!(
            places.resolve(&speaker(43, None)),
            place("woofer", PlaceKind::App)
        );
        // Each app's second, and room for a busy machine.
        let took = started.elapsed();
        assert!(took < Duration::from_secs(10), "{took:?}");
        assert!(desk.called("Herdr ls"));
        let hung = std::fs::read_to_string(pid).unwrap();
        let alive = Command::new("/bin/kill")
            .args(["-0", hung.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!alive.success(), "left running");
    }

    /// An app that never says it showed the session holds up neither the
    /// window nor the answer.
    #[test]
    fn a_hung_select_still_brings_rex_to_the_front() {
        let desk = Desk::new();
        desk.rex(&[MAC], "exec sleep 60");
        let mut places = desk.places();
        places.focus = Duration::from_secs(2);
        let started = Instant::now();
        places.focus(&speaker(50, Some("block:a"))).unwrap();
        assert!(started.elapsed() < LONG, "{:?}", started.elapsed());
        assert!(desk.called("open -b com.superlogical.rex"));
        assert!(desk.called(&format!("session_id={S1}")));
    }
}

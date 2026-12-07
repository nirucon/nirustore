//! The NIRUX fleet: the machines on this Tailscale network, as
//! `nirux fleet --json` reports them (online, locked, suite version, health,
//! what plays). NIRUSTORE only reads it: asking takes a few seconds (every
//! host is probed over SSH), so it runs on a worker thread and only when the
//! Fleet view is opened.
use crate::sys::Sys;
use serde_json::Value;
use std::time::Duration;

/// `nirux fleet` probes every host with a 5 s connect timeout, in parallel.
pub const LIMIT: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Online,
    Offline,
    NoAccess,
    NoNirux,
    Unknown,
}

impl State {
    fn parse(s: &str) -> State {
        match s {
            "online" => State::Online,
            "offline" => State::Offline,
            "no-access" => State::NoAccess,
            "no-nirux" => State::NoNirux,
            _ => State::Unknown,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            State::Online => "online",
            State::Offline => "offline",
            State::NoAccess => "no access",
            State::NoNirux => "no NIRUX",
            State::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    pub summary: String,
    pub disk_percent: Option<u64>,
    pub failed_units: Option<u64>,
    pub stale_sessions: Option<u64>,
    pub lock: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    pub name: String,
    pub local: bool,
    pub state: State,
    pub version: Option<String>,
    pub behind: Option<bool>,
    pub relogin: Vec<String>,
    pub session: Option<bool>,
    pub locked: Option<bool>,
    pub distro: Option<String>,
    pub uptime: Option<u64>,
    pub updated_ago: Option<u64>,
    pub extras: Option<u64>,
    pub last_version: Option<String>,
    pub last_seen_ago: Option<u64>,
    pub health: Option<Health>,
    pub playing: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fleet {
    pub latest: Option<String>,
    pub note: Option<String>,
    pub hosts: Vec<Host>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
fn n(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(Value::as_u64)
}
fn b(v: &Value, k: &str) -> Option<bool> {
    v.get(k).and_then(Value::as_bool)
}

/// Read the JSON of `nirux fleet --json` (schema 1). Every field may be
/// missing or null; unknown fields are ignored.
pub fn parse(text: &str) -> Result<Fleet, String> {
    let v: Value = serde_json::from_str(text.trim())
        .map_err(|_| "nirux fleet --json gave no JSON (an older NIRUX?)".to_string())?;
    let hosts = v
        .get("hosts")
        .and_then(Value::as_array)
        .ok_or("nirux fleet --json has no host list")?;
    let mut out = Fleet {
        latest: s(&v, "latest"),
        note: s(&v, "note"),
        hosts: Vec::new(),
    };
    for h in hosts {
        let Some(name) = s(h, "host") else { continue };
        let health = h.get("health").filter(|x| x.is_object()).map(|x| Health {
            summary: s(x, "summary").unwrap_or_else(|| "ok".into()),
            disk_percent: n(x, "disk_percent"),
            failed_units: n(x, "failed_units"),
            stale_sessions: n(x, "stale_sessions"),
            lock: s(x, "lock"),
        });
        let relogin = h
            .get("relogin_programs")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        out.hosts.push(Host {
            name,
            local: b(h, "local").unwrap_or(false),
            state: State::parse(&s(h, "state").unwrap_or_default()),
            version: s(h, "version"),
            behind: b(h, "behind"),
            relogin,
            session: b(h, "session"),
            locked: b(h, "locked"),
            distro: s(h, "distro"),
            uptime: n(h, "uptime_seconds"),
            updated_ago: n(h, "updated_seconds_ago"),
            extras: n(h, "extras"),
            last_version: s(h, "last_version"),
            last_seen_ago: n(h, "last_seen_seconds_ago"),
            health,
            playing: s(h, "playing"),
        });
    }
    Ok(out)
}

/// Ask `nirux fleet --json`. The error says what to do.
pub fn fetch(sys: &dyn Sys) -> Result<Fleet, String> {
    if !sys.has("nirux") {
        return Err("NIRUX is not installed here: the fleet comes from nirux fleet.".into());
    }
    let Some(o) = sys.run(&["nirux", "fleet", "--json"], LIMIT) else {
        return Err("nirux fleet did not answer in time.".into());
    };
    if !o.ok {
        let why = o
            .stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim()
            .trim_start_matches("nirux: ")
            .to_string();
        if why.contains("unknown") {
            return Err(format!(
                "This NIRUX has no nirux fleet --json ({why}). Update NIRUX."
            ));
        }
        return Err(if why.is_empty() {
            "nirux fleet --json failed.".into()
        } else {
            format!("nirux fleet --json failed: {why}")
        });
    }
    parse(&o.stdout)
}

/// A short age: 45s, 12m, 3h5m, 2d4h.
pub fn age(secs: u64) -> String {
    if secs >= 86_400 {
        format!("{}d{}h", secs / 86_400, secs % 86_400 / 3600)
    } else if secs >= 3600 {
        format!("{}h{}m", secs / 3600, secs % 3600 / 60)
    } else if secs >= 60 {
        format!("{}m", secs / 60)
    } else {
        format!("{secs}s")
    }
}

impl Fleet {
    pub fn online(&self) -> usize {
        self.hosts
            .iter()
            .filter(|h| h.state == State::Online)
            .count()
    }
    pub fn behind(&self) -> usize {
        self.hosts
            .iter()
            .filter(|h| h.state == State::Online && h.behind == Some(true))
            .count()
    }
}

impl Host {
    /// The version line: "0.12.430", "0.12.428 -> 0.12.430", "(0.12.428)".
    pub fn version_line(&self, latest: Option<&str>) -> String {
        match (self.state, &self.version, &self.last_version) {
            (State::Online, Some(v), _) => match (self.behind, latest) {
                (Some(true), Some(l)) => format!("{v} -> {l}"),
                _ => v.clone(),
            },
            (State::Online, None, _) => "?".into(),
            (_, _, Some(l)) => format!("({l})"),
            _ => "-".into(),
        }
    }
    /// "ok", or the problems.
    pub fn health_line(&self) -> String {
        match (&self.health, self.state) {
            (Some(h), _) => h.summary.clone(),
            (None, State::Offline) => match self.last_seen_ago {
                Some(s) => format!("seen {} ago", age(s)),
                None => String::new(),
            },
            (None, State::NoAccess) => "run nirux fleet setup".into(),
            _ => String::new(),
        }
    }
    pub fn healthy(&self) -> bool {
        self.health.as_ref().is_none_or(|h| h.summary == "ok")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{FakeSys, Output};

    const JSON: &str = r#"{"schema":1,"source":"tailscale","note":null,"latest":"0.12.430","hosts":[
 {"host":"othala","local":true,"state":"online","version":"0.12.430","behind":false,"relogin":false,"relogin_programs":[],"session":true,"locked":false,"distro":"arch","uptime_seconds":5400,"updated_seconds_ago":300,"extras":4,"last_version":null,"last_seen_seconds_ago":null,
  "health":{"summary":"ok","disk_percent":41,"disk_free_kib":50000000,"failed_units":0,"stale_sessions":0,"lock":"ok"},
  "lan":"3c:7c:3f:aa:bb:cc","session_seconds":5300,"session_ok_seconds_ago":5290,"playing":"Wardruna - Helvegen","future":{"x":1}},
 {"host":"niruxwork","local":false,"state":"online","version":"0.12.428","behind":true,"relogin_programs":["niruwm"],"locked":true,
  "health":{"summary":"disk 93%, 1 failed unit","disk_percent":93,"failed_units":1}},
 {"host":"void","local":false,"state":"offline","version":null,"last_version":"0.12.428","last_seen_seconds_ago":7200},
 {"host":"x","state":"no-access"},{"host":"y","state":"no-nirux"},{"state":"online"}]}"#;

    #[test]
    fn reads_every_state_and_the_new_fields() {
        let f = parse(JSON).unwrap();
        assert_eq!(f.latest.as_deref(), Some("0.12.430"));
        assert_eq!(f.hosts.len(), 5, "a host without a name is skipped");
        let o = &f.hosts[0];
        assert!(o.local && o.state == State::Online && o.locked == Some(false));
        assert_eq!(o.playing.as_deref(), Some("Wardruna - Helvegen"));
        assert_eq!(o.health_line(), "ok");
        assert_eq!(o.version_line(f.latest.as_deref()), "0.12.430");
        let w = &f.hosts[1];
        assert_eq!(w.version_line(f.latest.as_deref()), "0.12.428 -> 0.12.430");
        assert_eq!(w.relogin, vec!["niruwm".to_string()]);
        assert!(!w.healthy());
        let v = &f.hosts[2];
        assert_eq!(v.state, State::Offline);
        assert_eq!(v.version_line(None), "(0.12.428)");
        assert_eq!(v.health_line(), "seen 2h0m ago");
        assert_eq!(f.hosts[3].state, State::NoAccess);
        assert_eq!(f.hosts[4].state, State::NoNirux);
        assert_eq!((f.online(), f.behind()), (2, 1));
    }

    #[test]
    fn the_old_schema_without_new_fields_reads() {
        let f = parse(r#"{"schema":1,"latest":null,"hosts":[{"host":"a","state":"online","version":"0.12.300","behind":null}]}"#).unwrap();
        assert_eq!(f.hosts[0].playing, None);
        assert_eq!(f.hosts[0].version_line(None), "0.12.300");
        assert!(f.hosts[0].healthy());
    }

    #[test]
    fn says_what_went_wrong() {
        assert!(parse("Usage: nirux fleet").is_err());
        assert!(parse("{}").is_err());
        assert!(fetch(&FakeSys::new())
            .unwrap_err()
            .contains("not installed"));
        let s = FakeSys::new().cmd(
            "nirux fleet --json",
            Output::failed("nirux: unknown fleet command: --json (status, update)\n"),
        );
        let e = fetch(&s).unwrap_err();
        assert!(e.contains("Update NIRUX"), "{e}");
        let s = FakeSys::new().cmd("nirux fleet --json", Output::ok(JSON));
        assert_eq!(fetch(&s).unwrap().hosts.len(), 5);
    }

    #[test]
    fn ages_are_short() {
        assert_eq!(age(5), "5s");
        assert_eq!(age(600), "10m");
        assert_eq!(age(3700), "1h1m");
        assert_eq!(age(90_000), "1d1h");
    }
}

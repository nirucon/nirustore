//! Drawing the window: the NIRUX retro look of NIRUSETTINGS (whose panel,
//! header and colour code this is adapted from): a pixel-font name with a
//! phosphor shadow and a CRT rule, framed panels with accent corners, the
//! live theme colours and faint scanlines over everything.
use crate::app::{Colors, Row, StoreApp, Tone, View};
use crate::gui::canvas::{Canvas, Rect};
use crate::gui::pixfont;
use crate::gui::shell::Frame;
use crate::gui::text::{Size, Text};
use crate::gui::theme::{blend, luminance, Palette};
use nirustore::console::Phase;
use nirustore::fleet;
use nirustore::history;
use nirustore::model::{self, Item, Source, Tag};
use nirustore::plan::{self, Action};
use nirustore::version::human_size;

/// `c`, moved toward `toward` until it stands out from `bg`.
fn contrast(c: u32, bg: u32, toward: u32, min: f32) -> u32 {
    let mut out = c;
    let mut t = 0.0;
    while (luminance(out) - luminance(bg)).abs() < min && t < 0.8 {
        t += 0.1;
        out = blend(c, toward, t);
    }
    out
}

pub fn colors(p: &Palette) -> Colors {
    let panel = if p.light {
        blend(p.background, 0xffffff, 0.35)
    } else {
        blend(p.background, 0x000000, 0.22)
    };
    let field = if p.light {
        blend(p.background, 0x000000, 0.05)
    } else {
        blend(p.background, 0x000000, 0.42)
    };
    let accent = contrast(p.accent, panel, p.foreground, 0.28);
    let on_accent = if (luminance(accent) - luminance(p.background)).abs() > 0.3 {
        p.background
    } else if luminance(accent) > 0.5 {
        0x000000
    } else {
        0xffffff
    };
    Colors {
        bg: p.background,
        panel,
        field,
        fg: p.foreground,
        muted: p.muted,
        dim: blend(p.muted, panel, 0.45),
        line: blend(panel, p.foreground, 0.12),
        border: blend(p.border, p.accent, 0.35),
        accent,
        on_accent,
        sel: blend(panel, accent, 0.16),
        ok: contrast(p.success, panel, p.foreground, 0.2),
        warn: contrast(p.warning, panel, p.foreground, 0.2),
        err: contrast(p.error, panel, p.foreground, 0.2),
        light: p.light,
    }
}

/// 150 pixels a tab, narrower when `n` tabs do not fit in `avail`.
pub fn tab_width(n: usize, avail: i32) -> i32 {
    (avail / n.max(1) as i32).clamp(90, 150)
}

struct P<'a> {
    cv: &'a mut Canvas,
    text: &'a mut Text,
    body: Size,
    small: Size,
}

impl P<'_> {
    fn t(&mut self, x: i32, y: i32, s: &str, c: u32) -> i32 {
        self.text.draw(self.cv, x, y, s, self.body, c)
    }
    fn ts(&mut self, x: i32, y: i32, s: &str, c: u32) -> i32 {
        self.text.draw(self.cv, x, y, s, self.small, c)
    }
    fn fit(&mut self, x: i32, y: i32, s: &str, max: i32, c: u32) -> i32 {
        let t = self.text.ellipsize(s, self.body, max.max(0));
        self.t(x, y, &t, c)
    }
    fn fit_s(&mut self, x: i32, y: i32, s: &str, max: i32, c: u32) -> i32 {
        let t = self.text.ellipsize(s, self.small, max.max(0));
        self.ts(x, y, &t, c)
    }
    fn w(&mut self, s: &str) -> i32 {
        self.text.width(s, self.body)
    }
    fn ws(&mut self, s: &str) -> i32 {
        self.text.width(s, self.small)
    }
    /// The pixel font when it has every character, else the small font.
    fn px(&mut self, x: i32, y: i32, s: &str, c: u32) -> i32 {
        if pixfont::covers(s) {
            pixfont::draw(self.cv, x, y, s, 1, c)
        } else {
            let dy = (8 - self.small.height) / 2;
            self.ts(x, y + dy, s, c)
        }
    }
    fn px_w(&mut self, s: &str) -> i32 {
        if pixfont::covers(s) {
            pixfont::width(s, 1)
        } else {
            self.ws(s)
        }
    }
    /// The pixel font cut to `max` pixels.
    fn px_fit(&mut self, x: i32, y: i32, s: &str, max: i32, c: u32) -> i32 {
        if self.px_w(s) <= max {
            return self.px(x, y, s, c);
        }
        let n = (max / 8 - 1).max(0) as usize;
        let cut: String = s.chars().take(n).collect::<String>() + ".";
        self.px(x, y, &cut, c)
    }
    /// A small boxed label (a tag) ending at `right`; returns its left.
    fn badge(&mut self, right: i32, y: i32, s: &str, c: u32, bg: u32) -> i32 {
        let w = self.px_w(s) + 8;
        let r = Rect::new(right - w, y, w, 13);
        self.cv.fill(r, bg);
        self.cv.frame(r, c, 1);
        self.px(r.x + 4, r.y + 3, s, c);
        r.x
    }
    /// A framed panel with accent corner brackets and a title row.
    fn panel(&mut self, r: Rect, c: &Colors, title: &str, summary: &str) {
        self.cv.fill(r, c.panel);
        self.cv.frame(r, c.border, 1);
        let k = 7;
        for (x, y, dx, dy) in [
            (r.x, r.y, 1, 1),
            (r.right() - 1, r.y, -1, 1),
            (r.x, r.bottom() - 1, 1, -1),
            (r.right() - 1, r.bottom() - 1, -1, -1),
        ] {
            let hx = if dx > 0 { x } else { x - k + 1 };
            let vy = if dy > 0 { y } else { y - k + 1 };
            self.cv.fill(Rect::new(hx, y, k, 1), c.accent);
            self.cv.fill(Rect::new(x, vy, 1, k), c.accent);
        }
        let ty = r.y + 8;
        let mut x = r.x + 10;
        x += self.px_fit(x, ty, title, r.w - 20, c.accent) + 8;
        let sw = if summary.is_empty() {
            0
        } else {
            self.px_w(summary)
        };
        let sx = r.right() - 10 - sw;
        let mut lx = x;
        while lx < sx - 8 {
            self.cv.fill(Rect::new(lx, ty + 6, 1, 1), c.line);
            lx += 3;
        }
        if sw > 0 && sx > x {
            self.px(sx, ty, summary, c.muted);
        }
    }
    /// A section heading inside a panel: pixel text and a dotted rule.
    fn heading(&mut self, x: i32, y: i32, w: i32, s: &str, c: &Colors) {
        let tw = self.px(x, y, s, blend(c.accent, c.muted, 0.35));
        let mut lx = x + tw + 8;
        while lx < x + w {
            self.cv.fill(Rect::new(lx, y + 4, 2, 1), c.line);
            lx += 4;
        }
    }
}

const SPIN: [&str; 4] = ["|", "/", "-", "\\"];

pub fn paint(app: &mut StoreApp, f: &mut Frame) {
    let c = app.c;
    let l = app.l;
    let mut p = P {
        cv: f.cv,
        text: f.text,
        body: app.body,
        small: app.small,
    };
    p.cv.fill(Rect::new(0, 0, l.w, l.h), c.bg);
    header(app, &mut p);
    tabs(app, &mut p);
    if app.view == View::Run {
        run_view(app, &mut p);
    } else {
        list(app, &mut p);
        if l.detail.w > 0 {
            detail(app, &mut p);
        }
    }
    footer(app, &mut p);
    if app.confirm.is_some() {
        confirm(app, &mut p);
    }
    let k = if c.light { 10 } else { 22 };
    p.cv.scanlines(Rect::new(0, 0, l.w, l.h), k);
}

fn header(app: &StoreApp, p: &mut P) {
    let c = app.c;
    let l = app.l;
    if !p.cv.sees(&l.header) {
        return;
    }
    let (x, y) = (18, 12);
    pixfont::draw(
        p.cv,
        x + 1,
        y + 1,
        "NIRUSTORE",
        2,
        blend(c.bg, c.accent, 0.35),
    );
    let w = pixfont::draw(p.cv, x, y, "NIRUSTORE", 2, c.accent);
    let tag = format!("NIRUX UPDATES AND EXTRAS {}", env!("CARGO_PKG_VERSION"));
    if x + w + 16 + pixfont::width(&tag, 1) < l.search.x - 12 {
        pixfont::draw(p.cv, x + w + 14, y + 6, &tag, 1, c.muted);
    }
    // The search field.
    let s = l.search;
    let active = app.search_focus && app.view != View::Run;
    p.cv.fill(s, c.field);
    p.cv.frame(s, if active { c.accent } else { c.border }, 1);
    let ty = s.y + (s.h - app.body.height) / 2;
    pixfont::draw(p.cv, s.x + 8, s.y + (s.h - 8) / 2, "/", 1, c.accent);
    let hint = match app.view {
        View::Store => "SEARCH EXTRAS AND PACKAGES",
        View::Updates => "FILTER UPDATES",
        View::Installed => "FILTER INSTALLED",
        View::Fleet => "FILTER HOSTS",
        _ => "",
    };
    let cursor_w = (app.body.px * 0.55) as i32;
    if app.query.is_empty() && !active {
        p.px(s.x + 22, s.y + (s.h - 8) / 2, hint, c.dim);
    } else {
        let tw = if app.query.is_empty() {
            p.px(s.x + 22 + cursor_w + 6, s.y + (s.h - 8) / 2, hint, c.dim);
            -1
        } else {
            p.fit(s.x + 22, ty, &app.query, s.w - 40, c.fg)
        };
        if active && app.blink {
            p.cv.fill(
                Rect::new(
                    s.x + 23 + tw.max(0),
                    ty + 1,
                    (app.body.px * 0.55) as i32,
                    app.body.height - 2,
                ),
                c.accent,
            );
        }
    }
    let ry = l.header.bottom() - 3;
    let mid = l.w / 2;
    let mut xx = 0;
    while xx < l.w {
        let d = ((xx + 4 - mid).abs() as f32 / mid.max(1) as f32).min(1.0);
        let a = (200.0 * (1.0 - d * d)) as u32 + 20;
        p.cv.tint(Rect::new(xx, ry, 8, 1), c.accent, a);
        p.cv.tint(Rect::new(xx, ry + 1, 8, 1), c.accent, a / 4);
        xx += 8;
    }
}

fn tabs(app: &StoreApp, p: &mut P) {
    let c = app.c;
    let r = app.l.tabs;
    if !p.cv.sees(&r) {
        return;
    }
    let n_up = app.snap.updates().len();
    let n_inst = app.snap.installed().len();
    let views = app.tab_views();
    let n = views.len();
    let tw = tab_width(n, r.w);
    for (i, v) in views.iter().enumerate() {
        let t = Rect::new(r.x + i as i32 * tw, r.y, tw - 6, r.h);
        let on = app.view == *v;
        let count = match v {
            View::Updates if n_up > 0 => format!(" {n_up}"),
            View::Installed if n_inst > 0 => format!(" {n_inst}"),
            View::Run => match &app.job {
                Some(j) if j.running() => format!(" {}", SPIN[app.spin % 4]),
                _ => String::new(),
            },
            View::Fleet if app.fleet_loading => format!(" {}", SPIN[app.spin % 4]),
            _ => String::new(),
        };
        let label = format!("{} {}{}", v.index() + 1, v.label(), count);
        if on {
            p.cv.fill(t, c.accent);
        } else {
            p.cv.fill(t, c.panel);
            p.cv.frame(t, c.border, 1);
            if app.hover_tab == Some(v.index()) {
                p.cv.tint(t, c.accent, 30);
            }
        }
        let fg = if on { c.on_accent } else { c.muted };
        let lw = pixfont::width(&label, 1);
        pixfont::draw(
            p.cv,
            t.x + (t.w - lw) / 2,
            t.y + (t.h - 8) / 2,
            &label,
            1,
            fg,
        );
        if *v == View::Updates && n_up > 0 && !on {
            p.cv.fill(Rect::new(t.x, t.y, 3, t.h), c.accent);
        }
    }
    // Right: the system, and the state of the checks.
    let mut right = r.right() - 4;
    let status = if app.busy() {
        let n = app.checking.len() + usize::from(app.net_checking);
        format!("CHECKING {n} {}", SPIN[app.spin % 4])
    } else {
        match app.checked_at {
            Some(t) => format!("CHECKED {}", history::short(t).to_uppercase()),
            None => "NOT CHECKED".into(),
        }
    };
    let sw = pixfont::width(&status, 1);
    let x0 = r.x + n as i32 * tw + 8;
    if right - sw > x0 {
        pixfont::draw(
            p.cv,
            right - sw,
            r.y + (r.h - 8) / 2,
            &status,
            1,
            if app.busy() { c.accent } else { c.dim },
        );
        right -= sw + 16;
    }
    let os = app.snap.os_name.to_uppercase();
    let os = format!("{os} · {}", app.snap.distro.manager().to_uppercase());
    let ow = p.px_w(&os);
    if right - ow > x0 {
        p.px(right - ow, r.y + (r.h - 8) / 2, &os, c.dim);
    }
}

fn state_of(app: &StoreApp, it: &Item) -> (String, u8) {
    // 0 muted, 1 accent (update), 2 ok (installed), 3 warn.
    if it.has(&Tag::NeedsNirux) {
        return ("needs NIRUX".into(), 3);
    }
    match (&it.installed, app.view) {
        (_, View::Updates) => (it.version_line(), if it.actionable() { 1 } else { 0 }),
        (Some(i), _) => match app.update_for(it) {
            Some(u) => (u.version_line(), 1),
            None if it.source == Source::Extra && it.candidate.as_ref().is_some_and(|c| c != i) => {
                (
                    format!("{i} (pin {})", it.candidate.clone().unwrap_or_default()),
                    3,
                )
            }
            None => (format!("{i} installed"), 2),
        },
        (None, _) => match &it.candidate {
            Some(c) => (format!("{c} available"), 0),
            None => ("available".into(), 0),
        },
    }
}

fn list(app: &mut StoreApp, p: &mut P) {
    let c = app.c;
    let l = app.l;
    let r = l.list;
    if !p.cv.sees(&r) {
        return;
    }
    let title = format!("[{}] {}", app.view.index() + 1, app.view.label());
    let summary = match app.view {
        View::Updates => {
            if app.marks.is_empty() {
                String::new()
            } else {
                format!("{} MARKED", app.marks.len())
            }
        }
        View::Store if !app.query.is_empty() => {
            let n = app
                .rows
                .iter()
                .filter(|r| matches!(r, Row::Item(_)))
                .count();
            format!("{n} FOUND")
        }
        View::Fleet if app.fleet_loading => format!("ASKING THE FLEET {}", SPIN[app.spin % 4]),
        View::Fleet => match app.fleet_at {
            Some(t) => format!("ASKED {}", history::short(t).to_uppercase()),
            None => String::new(),
        },
        _ => String::new(),
    };
    p.panel(r, &c, &title, &summary);
    if app.view == View::Updates {
        hero(app, p);
    }
    let rows = l.rows;
    let top = app.top();
    let end = (top + l.visible).min(app.rows.len());
    for i in top..end {
        let y = rows.y + (i - top) as i32 * l.row_h;
        let rr = Rect::new(rows.x + 2, y, rows.w - 8, l.row_h - 1);
        if !p.cv.sees(&rr) {
            continue;
        }
        let row = app.rows[i].clone();
        let selected = i == app.sel() && row.selectable();
        if selected {
            p.cv.fill(rr, c.sel);
            p.cv.fill(Rect::new(rr.x, rr.y, 3, rr.h), c.accent);
        } else if app.hover == Some(i) {
            p.cv.tint(rr, c.accent, 22);
        }
        let ty = rr.y + (rr.h - app.body.height) / 2;
        match row {
            Row::Head(label, note) => {
                let gy = rr.y + (rr.h - 8) / 2;
                let shut = app.collapsed.contains(&label) && app.query.is_empty();
                let mark = if shut { "+" } else { "-" };
                pixfont::draw(p.cv, rr.x + 8, gy, mark, 1, c.dim);
                let w = p.px(
                    rr.x + 20,
                    gy,
                    &label,
                    blend(c.accent, c.muted, if selected { 0.0 } else { 0.35 }),
                );
                let nw = p.px_w(&note);
                let mut lx = rr.x + 28 + w;
                while lx < rr.right() - nw - 16 {
                    p.cv.fill(Rect::new(lx, gy + 4, 2, 1), c.line);
                    lx += 4;
                }
                p.px(rr.right() - 8 - nw, gy, &note, c.muted);
            }
            Row::Note(n) => {
                p.fit_s(
                    rr.x + 10,
                    rr.y + (rr.h - app.small.height) / 2,
                    &n,
                    rr.w - 20,
                    c.muted,
                );
            }
            Row::Rollback(prev) => {
                pixfont::draw(p.cv, rr.x + 10, rr.y + (rr.h - 8) / 2, ">", 1, c.accent);
                p.fit(
                    rr.x + 26,
                    ty,
                    &format!("Roll back to NIRUX {prev} (nirux rollback)"),
                    rr.w - 40,
                    if selected { c.fg } else { c.accent },
                );
            }
            Row::Hist(k) => {
                let Some(e) = app.history.get(k).cloned() else {
                    continue;
                };
                let (tag, col) = if e.ok() { ("OK", c.ok) } else { ("NO", c.err) };
                let tb = Rect::new(rr.x + 8, rr.y + (rr.h - 13) / 2, 22, 13);
                p.cv.fill(tb, col);
                pixfont::draw(p.cv, tb.x + 3, tb.y + 3, tag, 1, c.panel);
                let when = history::short(e.at);
                let ww = p.t(rr.x + 40, ty, &when, c.muted);
                let x = rr.x + 40 + ww.max(90) + 12;
                let tw = p.fit(x, ty, &e.title, 260, c.fg);
                let x2 = x + tw.max(200) + 12;
                p.fit_s(
                    x2,
                    rr.y + (rr.h - app.small.height) / 2,
                    &e.summary,
                    rr.right() - x2 - 8,
                    c.muted,
                );
            }
            Row::Report(k) => {
                let rep = app.snap.nirux().reports;
                let Some((_, line)) = rep.get(k) else {
                    continue;
                };
                let ok = line.ends_with("OK");
                let tb = Rect::new(rr.x + 8, rr.y + (rr.h - 13) / 2, 22, 13);
                p.cv.fill(tb, if ok { c.ok } else { c.warn });
                pixfont::draw(
                    p.cv,
                    tb.x + 3,
                    tb.y + 3,
                    if ok { "OK" } else { "!!" },
                    1,
                    c.panel,
                );
                let text = line.trim_start_matches("NIRUX nightly update: ");
                p.fit(rr.x + 40, ty, text, rr.w - 50, c.fg);
            }
            Row::Item(k) => {
                let Some(it) = app.items.get(k).cloned() else {
                    continue;
                };
                item_row(app, p, rr, ty, &it, selected);
            }
            Row::Host(k) => {
                let Some(Ok(f)) = &app.fleet else { continue };
                let Some(h) = f.hosts.get(k).cloned() else {
                    continue;
                };
                let latest = f.latest.clone();
                host_row(app, p, rr, ty, &h, latest.as_deref(), selected);
            }
        }
    }
    let n = app.rows.len();
    if n > l.visible {
        let track = Rect::new(r.right() - 5, rows.y, 2, rows.h);
        p.cv.fill(track, c.line);
        let h = (rows.h as usize * l.visible / n).max(12) as i32;
        let y = rows.y + ((rows.h - h) as usize * top / (n - l.visible).max(1)) as i32;
        p.cv.fill(Rect::new(track.x, y, 2, h), c.accent);
    }
}

/// One machine: state, name, version (behind marked), health, what plays,
/// and LOCKED at the right.
fn host_row(
    app: &StoreApp,
    p: &mut P,
    rr: Rect,
    ty: i32,
    h: &fleet::Host,
    latest: Option<&str>,
    selected: bool,
) {
    let c = app.c;
    let (tag, col) = match h.state {
        fleet::State::Online => ("ON", c.ok),
        fleet::State::Offline => ("--", c.dim),
        fleet::State::NoAccess => ("NA", c.warn),
        fleet::State::NoNirux | fleet::State::Unknown => ("??", c.dim),
    };
    let tb = Rect::new(rr.x + 8, rr.y + (rr.h - 13) / 2, 22, 13);
    p.cv.fill(tb, col);
    pixfont::draw(p.cv, tb.x + 3, tb.y + 3, tag, 1, c.panel);
    let online = h.state == fleet::State::Online;
    let name = if h.local {
        format!("{} (this)", h.name)
    } else {
        h.name.clone()
    };
    let x = rr.x + 40;
    p.fit(
        x,
        ty,
        &name,
        150,
        if online || selected { c.fg } else { c.muted },
    );
    // LOCKED (and RELOGIN) at the right; the columns stop before them.
    let mut right = rr.right() - 8;
    let by = rr.y + (rr.h - 13) / 2;
    if online && h.locked == Some(true) {
        right = p.badge(right, by, "LOCKED", c.muted, c.panel) - 6;
    }
    if online && !h.relogin.is_empty() {
        right = p.badge(right, by, "RELOGIN", c.warn, c.panel) - 6;
    }
    let vx = x + 160;
    let behind = online && h.behind == Some(true);
    let vw = p.fit(
        vx,
        ty,
        &h.version_line(latest),
        (right - vx - 8).min(170),
        if behind {
            c.accent
        } else if online {
            c.fg
        } else {
            c.muted
        },
    );
    let hx = vx + vw.max(130) + 14;
    let health = h.health_line();
    let sy = rr.y + (rr.h - app.small.height) / 2;
    let hw = if right - hx > 40 && !health.is_empty() {
        p.fit_s(
            hx,
            sy,
            &health,
            (right - hx - 8).min(170),
            match h.state {
                fleet::State::Online if h.healthy() => c.ok,
                fleet::State::Online | fleet::State::NoAccess => c.warn,
                _ => c.muted,
            },
        )
    } else {
        0
    };
    if let Some(song) = &h.playing {
        let px = hx + hw.max(if health.is_empty() { 0 } else { 60 }) + 14;
        if right - px > 60 {
            let w = pixfont::draw(p.cv, px, rr.y + (rr.h - 8) / 2, ">", 1, c.accent);
            p.fit_s(px + w + 6, sy, song, right - px - w - 14, c.muted);
        }
    }
}

fn item_row(app: &StoreApp, p: &mut P, rr: Rect, ty: i32, it: &Item, selected: bool) {
    let c = app.c;
    let marked = app.marks.contains(&it.id());
    let mx = rr.x + 8;
    let my = rr.y + (rr.h - 8) / 2;
    if app.view == View::Updates {
        let b = Rect::new(mx, my, 9, 9);
        p.cv.frame(b, if marked { c.accent } else { c.dim }, 1);
        if marked {
            p.cv.fill(b.inset(2), c.accent);
        }
    } else {
        let (_, st) = state_of(app, it);
        let (g, col) = match st {
            1 => ("^", c.accent),
            2 => ("*", c.ok),
            3 => ("!", c.warn),
            _ => (".", c.dim),
        };
        pixfont::draw(p.cv, mx, my, g, 1, col);
    }
    let name_x = rr.x + 24;
    let name_w = (rr.w * 30 / 100).clamp(120, 260);
    let pixel = matches!(it.source, Source::Extra | Source::Nirux) && pixfont::covers(&it.title);
    if pixel {
        p.px_fit(
            name_x,
            my,
            &it.title.to_uppercase(),
            name_w - 8,
            if selected {
                c.fg
            } else {
                blend(c.fg, c.accent, 0.25)
            },
        );
    } else {
        p.fit(name_x, ty, &it.title, name_w - 8, c.fg);
    }
    // Right: the state, the size, the tags.
    let (state, st) = state_of(app, it);
    let col = match st {
        1 => c.accent,
        2 => c.ok,
        3 => c.warn,
        _ => c.muted,
    };
    let mut right = rr.right() - 8;
    let max_state = (rr.w / 4).max(120);
    // A long Debian version: the new one alone (the details show both).
    let state = if p.w(&state) > max_state && state.contains(" -> ") {
        match app
            .update_for(it)
            .and_then(|u| u.candidate)
            .or_else(|| it.candidate.clone())
        {
            Some(cn) => format!("-> {cn}"),
            None => state,
        }
    } else {
        state
    };
    let sw = p.w(&state).min(max_state);
    p.fit(right - sw, ty, &state, max_state, col);
    right -= sw + 10;
    if app.view == View::Updates {
        if let Some(sz) = it.size.filter(|s| *s > 0) {
            let s = human_size(sz);
            let w = p.ws(&s);
            p.ts(right - w, rr.y + (rr.h - app.small.height) / 2, &s, c.dim);
            right -= w + 10;
        }
    }
    for t in it.tags.iter().rev() {
        let (fg, bg) = match t {
            Tag::Kernel | Tag::Security => (c.warn, c.panel),
            Tag::WithNirux(_) => (c.accent, c.panel),
            _ => (c.muted, c.panel),
        };
        let label = t.label();
        if right - p.px_w(&label) - 8 < name_x + name_w + 60 {
            break;
        }
        right = p.badge(right, rr.y + (rr.h - 13) / 2, &label, fg, bg) - 6;
    }
    if !it.status.is_empty() && app.view == View::Store {
        let s = it.status.to_uppercase();
        if right - p.px_w(&s) - 8 > name_x + name_w + 60 {
            right = p.badge(right, rr.y + (rr.h - 13) / 2, &s, c.muted, c.panel) - 6;
        }
    }
    let sx = name_x + name_w;
    if right - sx > 30 {
        p.fit(
            sx,
            ty,
            &it.summary,
            right - sx - 4,
            if selected { c.fg } else { c.muted },
        );
    }
}

/// The summary block of the Updates view and its big button.
fn hero(app: &StoreApp, p: &mut P) {
    let c = app.c;
    let h = app.l.hero;
    if h.h <= 0 || !p.cv.sees(&h) {
        return;
    }
    let ups = app.snap.updates();
    let s = model::summarise(&ups);
    p.cv.fill(h, blend(c.panel, c.bg, 0.5));
    p.cv.fill(Rect::new(h.x, h.bottom() - 1, h.w, 1), c.line);
    let b = app.l.update_all;
    let x = h.x + 12;
    let text_w = b.x - x - 12;
    // The big number in the pixel font.
    let (big, col) = if s.total == 0 {
        ("UP TO DATE".to_string(), c.ok)
    } else {
        (model::plural(s.total, "UPDATE", "UPDATES"), c.accent)
    };
    let big = if pixfont::width(&big, 2) > text_w {
        if s.total == 0 {
            "CURRENT".into()
        } else {
            format!("{}", s.total)
        }
    } else {
        big
    };
    pixfont::draw(p.cv, x + 1, h.y + 11, &big, 2, blend(c.bg, col, 0.35));
    pixfont::draw(p.cv, x, h.y + 10, &big, 2, col);
    let mut y = h.y + 32;
    let line = model::headline(&s, &ups);
    let line = line
        .split_once(": ")
        .map(|x| x.1.to_string())
        .unwrap_or(line);
    p.fit(x, y, &line, text_w, c.fg);
    y += app.body.height + 3;
    // One warning line: a restart, a security update, the phased note.
    let reboot = app.snap.reboot();
    let (warn, wc) = if s.kernel {
        (
            "A new kernel: restart afterwards to use it".to_string(),
            c.warn,
        )
    } else if let Some(r) = reboot {
        (r, c.warn)
    } else if s.security > 0 {
        (
            format!(
                "{} from the security pocket",
                model::plural(s.security, "update is", "updates are")
            ),
            c.warn,
        )
    } else if let Some(n) = app.snap.notes().first() {
        (n.clone(), c.muted)
    } else {
        (String::new(), c.muted)
    };
    p.fit_s(x, y, &warn, text_w, wc);
    y += app.small.height + 3;
    // The nightly update.
    let n = app.snap.nirux();
    let nightly = match &n.autoupdate {
        Some(a) if a.enabled => format!(
            "Nightly update on ({}). Last: {}",
            a.window,
            a.last
                .as_deref()
                .map(|l| l.trim_start_matches("NIRUX nightly update: ").to_string())
                .unwrap_or_else(|| "never".into())
        ),
        Some(_) => "Nightly update is off (nirux autoupdate enable)".into(),
        None if n.present => "Nightly update: not installed yet (nirux update installs it)".into(),
        None => match app.snap.part(model::Part::System).and_then(|d| d.lists_age) {
            Some(a) if a > 86_400 => format!(
                "Package lists are {} days old: the update refreshes them",
                a / 86_400
            ),
            _ => String::new(),
        },
    };
    p.fit_s(x, y, &nightly, text_w, c.dim);
    // The button.
    let on = s.actionable > 0 || n.present;
    p.cv.fill(b, if on { c.accent } else { c.line });
    p.cv.frame(b, blend(c.accent, c.fg, 0.3), 1);
    let label = "UPDATE ALL";
    let lw = pixfont::width(label, 1);
    pixfont::draw(
        p.cv,
        b.x + (b.w - lw) / 2,
        b.y + b.h / 2 - 10,
        label,
        1,
        if on { c.on_accent } else { c.muted },
    );
    let sub = if s.actionable > 0 {
        format!("{} READY - PRESS U", s.actionable)
    } else {
        "PRESS U".into()
    };
    let sw = pixfont::width(&sub, 1);
    pixfont::draw(
        p.cv,
        b.x + (b.w - sw) / 2,
        b.y + b.h / 2 + 3,
        &sub,
        1,
        if on { c.on_accent } else { c.muted },
    );
}

/// The details of one machine, a line each.
fn host_detail(h: &fleet::Host, latest: Option<&str>) -> String {
    let mut l = vec![h.name.to_uppercase(), String::new()];
    let mut state = h.state.label().to_string();
    if h.local {
        state.push_str(" (this computer)");
    }
    l.push(format!("State: {state}"));
    if h.state == fleet::State::Online {
        let v = h.version.clone().unwrap_or_else(|| "?".into());
        l.push(match (h.behind, latest) {
            (Some(true), Some(n)) => format!("NIRUX {v}, behind: {n} is out"),
            (Some(false), _) => format!("NIRUX {v}, current"),
            _ => format!("NIRUX {v}"),
        });
        l.push(match (h.session, h.locked) {
            (Some(true), Some(true)) => "Session running, locked".into(),
            (Some(true), _) => "Session running".into(),
            _ => "No session".into(),
        });
        if !h.relogin.is_empty() {
            l.push(format!(
                "Running an older generation: {} (log in again or niructl restart-wm)",
                h.relogin.join(", ")
            ));
        }
        if let Some(d) = &h.distro {
            l.push(format!("System: {d}"));
        }
        if let Some(u) = h.uptime {
            l.push(format!("Up {}", fleet::age(u)));
        }
        if let Some(u) = h.updated_ago {
            l.push(format!("Updated {} ago", fleet::age(u)));
        }
        if let Some(e) = h.extras {
            l.push(format!("Extras selected: {e}"));
        }
        if let Some(hh) = &h.health {
            l.push(String::new());
            l.push(format!("Health: {}", hh.summary));
            if let Some(d) = hh.disk_percent {
                l.push(format!("Disk {d}% used"));
            }
            if let Some(n) = hh.failed_units.filter(|n| *n > 0) {
                l.push(format!("Failed units: {n}"));
            }
            if let Some(n) = hh.stale_sessions.filter(|n| *n > 0) {
                l.push(format!("Stale sessions: {n}"));
            }
        }
        if let Some(s) = &h.playing {
            l.push(String::new());
            l.push(format!("Playing: {s}"));
        }
    } else {
        if let Some(v) = &h.last_version {
            l.push(format!("Last seen with NIRUX {v}"));
        }
        if let Some(s) = h.last_seen_ago {
            l.push(format!("Seen {} ago", fleet::age(s)));
        }
        if h.state == fleet::State::NoAccess {
            l.push("No SSH key login from this computer: run nirux fleet setup.".into());
        }
    }
    l.join("\n")
}

fn wrap_lines(p: &mut P, s: &str, w: i32, small: bool) -> Vec<String> {
    let size = if small { p.small } else { p.body };
    p.text.wrap(s, size, w)
}

fn detail(app: &mut StoreApp, p: &mut P) {
    let c = app.c;
    let r = app.l.detail;
    if !p.cv.sees(&r) {
        return;
    }
    p.panel(r, &c, "DETAILS", "");
    let x = r.x + 12;
    let w = r.w - 24;
    let mut y = r.y + 28;
    let bottom = r.bottom() - 8;
    let row = app.rows.get(app.sel()).cloned();
    let it = match row {
        Some(Row::Item(k)) => app.items.get(k).cloned(),
        _ => None,
    };
    let lh = app.small.height + 3;
    let Some(it) = it else {
        // A group, the rollback, a history entry.
        let text = match row {
            Some(Row::Head(label, _)) if app.view == View::Fleet => format!(
                "{label}\n\nThe NIRUX computers of this Tailscale network, as nirux fleet sees them (it asks every host over SSH). F5 asks again. To update them: nirux fleet update."
            ),
            Some(Row::Head(label, _)) => {
                if app.view == View::Updates {
                    format!("{label}\n\nReturn updates every item of this group that can be installed now. Space and Left/Right fold it.")
                } else {
                    format!("{label}\n\nLeft and Right fold the group.")
                }
            }
            Some(Row::Rollback(prev)) => format!(
                "Roll back to {prev}\n\nnirux rollback switches the programs back to the previous generation (and back again if run twice). It does not touch system packages or your settings. Log out and in afterwards."
            ),
            Some(Row::Hist(k)) => app
                .history
                .get(k)
                .map(|e| {
                    format!(
                        "{}\n{}\n\n{}\n\n{}\n\nReturn opens the log.",
                        e.title,
                        history::stamp(e.at),
                        e.summary,
                        e.commands.iter().map(|c| format!("$ {c}")).collect::<Vec<_>>().join("\n")
                    )
                })
                .unwrap_or_default(),
            Some(Row::Report(_)) => "A report of NIRUX's nightly update (/var/lib/nirux/autoupdate). Return opens it.".into(),
            Some(Row::Host(k)) => match &app.fleet {
                Some(Ok(f)) => f
                    .hosts
                    .get(k)
                    .map(|h| host_detail(h, f.latest.as_deref()))
                    .unwrap_or_default(),
                _ => String::new(),
            },
            _ => "Select something to see what it is and what would run.".into(),
        };
        for line in wrap_lines(p, &text, w, true) {
            if y + lh > bottom {
                break;
            }
            p.ts(x, y, &line, c.muted);
            y += lh;
        }
        return;
    };
    // Name.
    let title = it.title.to_uppercase();
    if pixfont::covers(&title) && pixfont::width(&title, 2) <= w {
        pixfont::draw(p.cv, x + 1, y + 1, &title, 2, blend(c.bg, c.accent, 0.35));
        pixfont::draw(p.cv, x, y, &title, 2, c.accent);
        y += 22;
    } else {
        p.fit(x, y, &it.title, w, c.accent);
        y += app.body.height + 4;
    }
    if it.title != it.name {
        p.fit_s(x, y, &it.name, w, c.dim);
        y += lh;
    }
    for line in wrap_lines(p, &it.summary, w, false).into_iter().take(4) {
        p.t(x, y, &line, c.fg);
        y += app.body.height + 2;
    }
    y += 6;
    let upd = app.update_for(&it);
    let mut kv: Vec<(&str, String)> = vec![(
        "From",
        match it.source {
            Source::System => format!(
                "{} ({})",
                app.snap.distro.manager(),
                if it.origin.is_empty() {
                    "repository".into()
                } else {
                    it.origin.clone()
                }
            ),
            Source::Flatpak => format!(
                "Flatpak ({})",
                if it.origin.is_empty() {
                    "flathub"
                } else {
                    &it.origin
                }
            ),
            Source::Extra => "NIRUX extra (nirux extras)".into(),
            Source::Nirux => "NIRUX".into(),
        },
    )];
    if let Some(i) = &it.installed {
        kv.push(("Installed", i.clone()));
    }
    if let Some(u) = upd.as_ref().and_then(|u| u.candidate.clone()) {
        kv.push(("New", u));
    } else if it.installed.is_none() {
        if let Some(cn) = &it.candidate {
            kv.push(("Version", cn.clone()));
        }
    } else if it.source == Source::Extra {
        if let Some(cn) = &it.candidate {
            kv.push(("Pinned", cn.clone()));
        }
    }
    if let Some(sz) = it.size.filter(|s| *s > 0) {
        kv.push((
            if app.view == View::Updates {
                "Download"
            } else {
                "Size"
            },
            human_size(sz),
        ));
    }
    if !it.status.is_empty() {
        kv.push(("Status", it.status.clone()));
    }
    let tags: Vec<String> = it.tags.iter().map(|t| t.label()).collect();
    if !tags.is_empty() {
        kv.push(("Tags", tags.join(", ")));
    }
    let kw = 86;
    for (k, v) in kv {
        if y + lh > bottom {
            break;
        }
        p.ts(x, y, k, c.muted);
        p.fit_s(x + kw, y, &v, w - kw, c.fg);
        y += lh;
    }
    let tagnotes: Vec<String> = it
        .tags
        .iter()
        .filter_map(|t| match t {
            Tag::Phased => Some("Ubuntu rolls this update out in phases; apt installs it when this computer's turn comes.".to_string()),
            Tag::Held => Some("apt keeps it back because its dependencies change; a full upgrade installs it.".into()),
            Tag::Ignored => Some("IgnorePkg in pacman.conf: pacman skips it.".into()),
            Tag::WithNirux(v) => Some(format!("This version is pinned by NIRUX {v}: it comes after the NIRUX update.")),
            Tag::NotSelected => Some("Installed but not selected: nirux extras update skips it. Updating it here selects it.".into()),
            Tag::NeedsNirux => Some("Extras are installed by NIRUX, which is not on this computer.".into()),
            Tag::Kernel => Some("A kernel: restart afterwards to use it.".into()),
            Tag::Security => None,
        })
        .collect();
    for n in tagnotes {
        for line in wrap_lines(p, &n, w, true) {
            if y + lh > bottom {
                break;
            }
            p.ts(x, y, &line, c.warn);
            y += lh;
        }
    }
    let details: Vec<String> = upd
        .as_ref()
        .map(|u| u.details.clone())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| it.details.clone());
    if !details.is_empty() && y + 30 < bottom {
        y += 6;
        p.heading(
            x,
            y,
            w,
            if upd.is_some() { "CHANGES" } else { "CONTAINS" },
            &c,
        );
        y += 14;
        let longest = details.iter().map(|d| p.ws(d)).max().unwrap_or(0);
        let cols = if w > 380 && longest < w / 2 - 12 {
            2
        } else {
            1
        };
        let cw = w / cols;
        let max_rows = ((bottom - y - 90) / lh).max(2) as usize;
        for (i, d) in details.iter().enumerate().take(max_rows * cols as usize) {
            let cx = x + (i as i32 % cols) * cw;
            let cy = y + (i as i32 / cols) * lh;
            p.fit_s(cx, cy, d, cw - 8, c.fg);
        }
        let used = details.len().min(max_rows * cols as usize) as i32;
        y += ((used + cols - 1) / cols) * lh;
    }
    // What Enter would run.
    let action = if app.view == View::Updates {
        upd.clone().map(|u| Action::Update(vec![u]))
    } else if it.installed.is_none() {
        Some(Action::Install(it.clone()))
    } else {
        upd.clone().map(|u| Action::Update(vec![u]))
    };
    if let Some(a) = action {
        let pl = plan::plan(&a, &app.ctx());
        if y + 40 < bottom {
            y += 6;
            p.heading(x, y, w, "RETURN RUNS", &c);
            y += 14;
            match &pl.refused {
                Some(why) => {
                    p.fit_s(x, y, why, w, c.warn);
                    y += lh;
                }
                None => {
                    for s in &pl.steps {
                        if y + lh > bottom {
                            break;
                        }
                        p.fit_s(
                            x,
                            y,
                            &format!("$ {}", plan::command_line(&s.argv)),
                            w,
                            c.accent,
                        );
                        y += lh;
                    }
                }
            }
        }
    }
    // Release notes, on demand.
    if y + 30 < bottom {
        y += 6;
        p.heading(x, y, w, "NOTES", &c);
        y += 14;
        let id = it.id();
        let text = match app.notes.get(&id) {
            Some(t) => t.clone(),
            None if app.notes_loading.contains(&id) => format!("Fetching {}", SPIN[app.spin % 4]),
            None => {
                if app.view == View::Store && app.search_focus {
                    "Ctrl+N shows the release notes".into()
                } else {
                    "c shows the release notes or changelog".into()
                }
            }
        };
        let lines = wrap_lines(p, &text, w, true);
        let room = ((bottom - y) / lh).max(0) as usize;
        let start = app
            .detail_scroll
            .min(lines.len().saturating_sub(room.max(1)));
        for line in lines.iter().skip(start).take(room) {
            p.ts(
                x,
                y,
                line,
                if app.notes.contains_key(&id) {
                    c.fg
                } else {
                    c.dim
                },
            );
            y += lh;
        }
    }
}

fn run_view(app: &mut StoreApp, p: &mut P) {
    let c = app.c;
    let l = app.l;
    let r = Rect::new(
        l.list.x,
        l.list.y,
        if l.detail.w > 0 {
            l.detail.right() - l.list.x
        } else {
            l.list.w
        },
        l.list.h,
    );
    if !p.cv.sees(&r) {
        return;
    }
    let spin = app.spin;
    let Some(js) = app.job.as_ref() else { return };
    let running = js.running();
    let elapsed = match js.ended {
        Some((_, _, d)) => d,
        None => js.started.elapsed(),
    };
    let state = if js.replay {
        "FROM THE HISTORY".to_string()
    } else if running {
        format!(
            "{} · {}",
            js.console.phase.label(),
            history::duration(elapsed.as_secs()).to_uppercase()
        )
    } else {
        match js.ended {
            Some((Some(0), _, _)) => "DONE".into(),
            _ if js.external => "CLOSED".into(),
            _ => "STOPPED".into(),
        }
    };
    p.panel(
        r,
        &c,
        &format!("[5] RUN: {}", js.plan.title.to_uppercase()),
        &state,
    );
    let x = r.x + 12;
    let w = r.w - 24;
    let mut y = r.y + 28;
    // The steps.
    if !app.zoom_log {
        let cur = js.console.step.as_ref().map(|s| s.0).unwrap_or(0);
        for (i, s) in js.plan.steps.iter().enumerate() {
            let n = i + 1;
            let (g, col) = if js.console.failed_step == Some(n) {
                ("X", c.err)
            } else if n < cur
                || (n == cur && js.console.done)
                || (!running && js.ended.is_some_and(|e| e.0 == Some(0)) && !js.replay)
            {
                ("*", c.ok)
            } else if n == cur && running {
                (SPIN[spin % 4], c.accent)
            } else {
                (".", c.dim)
            };
            pixfont::draw(p.cv, x, y + (app.body.height - 8) / 2, g, 1, col);
            let tw = p.fit(
                x + 16,
                y,
                &s.label,
                w / 2,
                if n == cur { c.fg } else { c.muted },
            );
            p.fit_s(
                x + 16 + tw + 12,
                y + 2,
                &format!("$ {}", plan::command_line(&s.argv)),
                w - tw - 40,
                c.dim,
            );
            y += app.body.height + 4;
        }
        // The progress bar.
        if running {
            y += 2;
            let bar = Rect::new(x, y, w, 10);
            p.cv.fill(bar, c.field);
            p.cv.frame(bar, c.border, 1);
            match js.console.percent {
                Some(pc) => {
                    let fw = (bar.w - 4) * pc as i32 / 100;
                    p.cv.fill(Rect::new(bar.x + 2, bar.y + 2, fw, 6), c.accent);
                }
                None => {
                    // A moving block: something happens, length unknown.
                    let bw = bar.w / 6;
                    let span = (bar.w - 4 - bw).max(1);
                    let pos = ((spin * 9) as i32) % (span * 2);
                    let px = if pos > span { 2 * span - pos } else { pos };
                    p.cv.fill(Rect::new(bar.x + 2 + px, bar.y + 2, bw, 6), c.accent);
                }
            }
            y += 16;
        }
        if let Some(res) = &js.result {
            let ok = js.ended.is_some_and(|e| e.0 == Some(0)) || js.external || js.replay;
            for line in wrap_lines(p, res, w, false).into_iter().take(3) {
                p.t(x, y, &line, if ok { c.ok } else { c.err });
                y += app.body.height + 2;
            }
            for h in &js.hints {
                p.fit_s(x, y, h, w, c.warn);
                y += app.small.height + 3;
            }
        }
        y += 4;
    }
    // The log.
    let input_h = if running && (js.prompt.is_some() || !js.input.is_empty()) {
        app.body.height + 14
    } else {
        0
    };
    let log = Rect::new(x - 4, y, w + 8, r.bottom() - 8 - y - input_h);
    p.cv.fill(log, c.field);
    p.cv.frame(log, c.line, 1);
    let lh = app.small.height + 2;
    let room = ((log.h - 8) / lh).max(1) as usize;
    let lines = &js.console.lines;
    let cur = js.console.current();
    let total = lines.len() + usize::from(!cur.is_empty());
    let end = total.saturating_sub(js.scroll.min(total));
    let start = end.saturating_sub(room);
    let mut ly = log.y + 4;
    for i in start..end {
        let s: &str = if i < lines.len() { &lines[i] } else { &cur };
        let col = if s.starts_with("$ ") {
            c.accent
        } else if s.starts_with("E:")
            || s.starts_with("error")
            || s.starts_with("nirux: ")
            || s.contains("ERROR")
        {
            c.err
        } else if s.starts_with("W:") || s.starts_with("warning") {
            c.warn
        } else {
            c.fg
        };
        p.fit_s(log.x + 6, ly, s, log.w - 12, col);
        ly += lh;
    }
    if js.scroll > 0 {
        let s = format!("{} LINES BELOW · PGDN", js.scroll.min(total));
        let sw = pixfont::width(&s, 1);
        pixfont::draw(
            p.cv,
            log.right() - sw - 8,
            log.bottom() - 12,
            &s,
            1,
            c.accent,
        );
    }
    // The answer line.
    if input_h > 0 {
        let ir = Rect::new(x - 4, r.bottom() - 6 - input_h + 4, w + 8, input_h - 4);
        let secret = js.prompt.as_ref().is_some_and(|p| p.1);
        p.cv.fill(ir, c.field);
        p.cv.frame(ir, c.accent, 1);
        let label = if secret { "PASSWORD" } else { "ANSWER" };
        let lw = pixfont::draw(p.cv, ir.x + 8, ir.y + (ir.h - 8) / 2, label, 1, c.accent);
        let shown = if secret {
            "•".repeat(js.input.chars().count())
        } else {
            js.input.clone()
        };
        let ty = ir.y + (ir.h - app.body.height) / 2;
        let tw = p.fit(ir.x + lw + 20, ty, &shown, ir.w - lw - 200, c.fg);
        p.cv.fill(
            Rect::new(
                ir.x + lw + 21 + tw,
                ty + 1,
                (app.body.px * 0.55) as i32,
                app.body.height - 2,
            ),
            c.accent,
        );
        let hint = if secret {
            "RETURN SENDS IT TO SUDO"
        } else {
            "RETURN SENDS"
        };
        let hw = pixfont::width(hint, 1);
        pixfont::draw(
            p.cv,
            ir.right() - hw - 8,
            ir.y + (ir.h - 8) / 2,
            hint,
            1,
            c.muted,
        );
    }
}

fn footer(app: &StoreApp, p: &mut P) {
    let c = app.c;
    let r = app.l.foot;
    if !p.cv.sees(&r) {
        return;
    }
    p.cv.fill(Rect::new(r.x, r.y, r.w, 1), c.border);
    let mut y = r.y + 6;
    p.fit(r.x + 4, y, app.help_line(), r.w - 8, c.fg);
    y += app.body.height + 2;
    let info = match app.selected_item() {
        Some(it) if app.view != View::Run => {
            let mut s = format!("{} · {}", it.source.label(), it.name);
            if let Some(v) = it.installed.as_ref() {
                s.push_str(&format!(" · installed {v}"));
            }
            s
        }
        _ => {
            let parts: Vec<String> = app
                .snap
                .parts
                .iter()
                .map(|(p, d)| {
                    format!(
                        "{} {}",
                        p.label().to_lowercase(),
                        if d.ok { "ok" } else { "no answer" }
                    )
                })
                .collect();
            format!("{} · {}", app.theme_name, parts.join(" · "))
        }
    };
    p.fit_s(r.x + 4, y, &info, r.w - 8, c.muted);
    y += app.small.height + 6;
    let (status, tone) = &app.status;
    let (tag, col) = match tone {
        Tone::Ok => ("OK", c.ok),
        Tone::Warn => ("!!", c.warn),
        Tone::Err => ("NO", c.err),
        Tone::Info => (">>", c.accent),
    };
    let tb = Rect::new(r.x + 2, y - 2, 22, app.body.height + 2);
    p.cv.fill(tb, col);
    pixfont::draw(p.cv, tb.x + 3, tb.y + (tb.h - 8) / 2, tag, 1, c.bg);
    p.fit(
        tb.right() + 8,
        y,
        status,
        r.right() - tb.right() - 12,
        if *tone == Tone::Info { c.fg } else { col },
    );
}

fn confirm(app: &StoreApp, p: &mut P) {
    let c = app.c;
    let Some(cf) = &app.confirm else { return };
    let r = app.confirm_rect();
    p.cv.tint(Rect::new(0, 0, app.l.w, app.l.h), 0x000000, 70);
    p.cv.tint(Rect::new(r.x + 6, r.y + 6, r.w, r.h), 0x000000, 90);
    p.panel(
        r,
        &c,
        &cf.plan.title.to_uppercase(),
        if cf.plan.root { "NEEDS SUDO" } else { "" },
    );
    p.cv.frame(r, c.accent, 1);
    let x = r.x + 16;
    let w = r.w - 32;
    let mut y = r.y + 30;
    let lh = app.small.height + 3;
    p.heading(x, y, w, "IT RUNS", &c);
    y += 14;
    for (i, s) in cf.plan.steps.iter().enumerate() {
        p.fit(x, y, &format!("{}. {}", i + 1, s.label), w, c.fg);
        y += app.body.height + 1;
        p.fit_s(
            x + 16,
            y,
            &format!("$ {}", plan::command_line(&s.argv)),
            w - 16,
            c.accent,
        );
        y += lh + 2;
    }
    if !cf.plan.notes.is_empty() {
        y += 4;
        p.heading(x, y, w, "GOOD TO KNOW", &c);
        y += 14;
        for n in &cf.plan.notes {
            for line in wrap_lines(p, n, w - 12, true) {
                if y + lh > r.bottom() - 70 {
                    break;
                }
                p.ts(x + 4, y, &line, c.muted);
                y += lh;
            }
        }
    }
    if matches!(cf.action, Action::UpdateAll(_)) && app.ctx().nirux {
        let s = "R: AND RESTART AFTERWARDS   S: AND SHUT DOWN";
        pixfont::draw(p.cv, x, r.bottom() - 58, s, 1, c.muted);
    }
    let b = app.confirm_buttons();
    for (i, (label, primary)) in [
        ("RETURN: RUN", true),
        ("T: IN A TERMINAL", false),
        ("ESC: CANCEL", false),
    ]
    .iter()
    .enumerate()
    {
        let br = b[i];
        if *primary {
            p.cv.fill(br, c.accent);
        } else {
            p.cv.fill(br, c.panel);
            p.cv.frame(br, c.border, 1);
        }
        let lw = pixfont::width(label, 1);
        pixfont::draw(
            p.cv,
            br.x + (br.w - lw) / 2,
            br.y + (br.h - 8) / 2,
            label,
            1,
            if *primary { c.on_accent } else { c.fg },
        );
    }
    let _ = Phase::Starting;
}

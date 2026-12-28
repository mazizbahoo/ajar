//! Reads how much of a plan is used while something shows it: the icon in the notification area, or its card.

use super::command;
use super::gauge::Gauge;
use super::state::brand_icon;
use crate::dialog::{Dialog, Role, Tone};
use crate::flyout::{self, Item, Row};
use crate::Core;
use ajar_core::ai::installed::{Account, Phase};
use ajar_core::ai::plan_usage::{self, *};
use ajar_core::ai::{Installed, Selection, Source};
use ajar_core::calc::date::Calendar;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::settings_search::{Entry as Found, Target};
use ajar_core::tr;
use ajar_core::widgets::Widget;
use serde_json::{json, Value};
use std::time::Duration;
use uuid::Uuid;

/// Which limit the icon was last told to follow. No setting: it is the state of a menu, as a window's place is.
const PIN: &str = "aiUsageMenuBarPin";
const EVERY: Duration = Duration::from_secs(180);

#[derive(Default)]
pub struct Usage {
    pub(crate) monitor: Monitor,
    is_running: bool,
    /// Moves with every reading of all, so the wait begun before it ends in nothing.
    polls: u64,
    /// Whose limits are looked at, and for which ChatGPT account.
    tracked: Option<(Vec<Provider>, Option<Account>)>,
    /// What the icon shows; none while it is off.
    gauge: Option<Gauge>,
    /// What Codex said last, for its page in the settings.
    codex: Option<PlanUsage>,
}

fn provider_of(kind: Installed) -> Option<Provider> {
    match kind {
        Installed::Claude => Some(Provider::Claude),
        Installed::Codex => Some(Provider::ChatGpt),
        _ => None,
    }
}
fn kind_of(p: Provider) -> Installed {
    if p == Provider::Claude {
        Installed::Claude
    } else {
        Installed::Codex
    }
}

/// One limit, for a card that shows several.
pub(crate) struct Shown {
    pub provider: Provider,
    pub window: Window,
    /// Why it may be out of date.
    pub status: Option<String>,
}

impl Core {
    // ---- Whose

    pub(crate) fn usage_providers(&self) -> Vec<Provider> {
        let has_plan = |p: &Provider| {
            let status = self.ai.status(kind_of(*p));
            status.is_ready() && (*p == Provider::Claude || status.account.is_some_and(|a| !a.uses_api_key()))
        };
        Provider::ALL.into_iter().filter(has_plan).collect()
    }
    fn is_checking_providers(&self) -> bool {
        Provider::ALL.iter().any(|p| self.ai.status(kind_of(*p)).phase == Phase::Checking)
    }
    fn shows_usage_icon(&self) -> bool {
        self.defaults.bool(Key::AiEnabled) && self.defaults.bool(Key::AiUsageMenuBar)
    }

    // ---- When

    /// Starts and stops with whatever shows it, and tells the icon.
    pub(crate) fn sync_usage(&mut self) {
        let has_icon = self.shows_usage_icon();
        let has_card =
            self.defaults.bool(Key::AiEnabled) && self.widget_layout().visible().iter().any(|s| s.kind == Widget::AiUsage);
        if has_icon || has_card {
            self.track_providers();
            let is_seen = has_icon || self.sees_widget(&Widget::AiUsage);
            if is_seen && !self.usage.is_running {
                self.usage.is_running = true;
                self.refresh_usage(false);
            } else if !is_seen && self.usage.is_running {
                self.usage.is_running = false;
                self.usage.polls += 1;
                self.usage.monitor.pause();
            }
            if is_seen {
                self.look_at_commands();
            }
        } else if self.usage.tracked.is_some() {
            self.usage.tracked = None;
            self.usage.is_running = false;
            self.usage.polls += 1;
            self.usage.monitor.clear();
        }
        if !has_icon && self.flyout_is(flyout::Kind::Usage) {
            self.close_flyout();
        }
        let gauge = has_icon.then(|| self.usage_gauge());
        if gauge != self.usage.gauge {
            self.cx.host.show_usage_tray(gauge.clone());
            self.usage.gauge = gauge;
        }
    }
    /// Nobody may have opened a chat yet, which is when they are looked at otherwise.
    fn look_at_commands(&mut self) {
        for kind in Provider::ALL.map(kind_of) {
            if self.ai.routes.installed.contains(&kind) && self.ai.status(kind).phase == Phase::Idle {
                self.check_installed(kind);
            }
        }
    }
    fn track_providers(&mut self) {
        let account = self.ai.status(Installed::Codex).account;
        let now = (self.usage_providers(), account);
        if self.usage.tracked.as_ref() == Some(&now) {
            return;
        }
        let before = self.usage.tracked.replace(now.clone()).unwrap_or_default();
        if before.1 != now.1 {
            self.usage.monitor.forget(Provider::ChatGpt);
        }
        for p in before.0.iter().filter(|p| !now.0.contains(p)) {
            self.usage.monitor.forget(*p);
        }
        self.refresh_usage(false);
    }
    pub(crate) fn refresh_usage(&mut self, force: bool) {
        if !self.usage.is_running {
            return;
        }
        for p in self.usage_providers() {
            self.read_usage(p, force);
        }
        self.usage.polls += 1;
        let turn = self.usage.polls;
        self.later(EVERY, move |c| {
            if c.usage.polls == turn {
                c.refresh_usage(true);
            }
        });
    }
    fn read_usage(&mut self, p: Provider, force: bool) {
        if !self.usage.is_running || !self.usage_providers().contains(&p) {
            return;
        }
        let now = self.now();
        if let Some(begun) = self.usage.monitor.read(p, force, now) {
            self.ask_usage(p, begun);
        }
    }
    fn ask_usage(&mut self, p: Provider, begun: Begun) {
        let kind = kind_of(p);
        let (launch, folder, program) = (self.launch_of(kind), self.ai.workspace(), self.ai.status(kind).executable);
        let codex = self.ai.codex(&self.cx);
        self.background(
            move |platform| match p {
                Provider::Claude => {
                    program.map_or(Reading::Unavailable, |program| command::claude_usage(program.as_ref(), &launch, &folder))
                }
                // A process of its own, so what a chat uses is never held up.
                Provider::ChatGpt => {
                    let answer = codex.apart(platform, &launch, |ask| ask("account/rateLimits/read", json!({})));
                    answer.ok().and_then(|a| plan_usage::codex(&a)).map_or(Reading::Failed, Reading::Usage)
                }
            },
            move |c, reading| {
                let now = c.now();
                let known = if let Reading::Usage(usage) = &reading { Some(usage.clone()) } else { None };
                let done = c.usage.monitor.finish(p, begun, reading, now);
                c.usage_came(p, done, known);
            },
        );
    }
    fn usage_came(&mut self, p: Provider, done: Finished, new: Option<PlanUsage>) {
        match (done, new) {
            (Finished::Again(begun), _) => self.ask_usage(p, begun),
            (Finished::Published { before }, Some(new)) => {
                if !self.shows_usage_icon() || !self.defaults.bool(Key::AiUsageAlerts) {
                    return;
                }
                if let Some(alert) = alert(p, before.as_ref(), &new) {
                    let tone = match alert.kind {
                        AlertKind::Reached(Level::Critical) => "danger",
                        AlertKind::Reached(_) => "neutral",
                        AlertKind::Reset => "success",
                    };
                    self.hud(tone, &alert.message);
                }
            }
            _ => {}
        }
    }
    /// Claude tells no limits during a chat, so they are read again after it. Codex' own process has them at hand.
    pub(crate) fn usage_after_reply(&mut self, model: Option<&Selection>) {
        match model.map(|m| &m.source) {
            Some(Source::Installed(Installed::Claude)) => self.read_usage(Provider::Claude, false),
            Some(Source::Installed(Installed::Codex)) => self.ask_codex_at_hand(),
            _ => {}
        }
    }
    pub(crate) fn ask_codex_at_hand(&mut self) {
        let begun = self.usage.monitor.begin();
        let codex = self.ai.codex(&self.cx);
        self.background(
            move |_| codex.limits().and_then(|a| plan_usage::codex(&a)),
            move |c, usage| {
                c.usage.codex = usage.clone();
                let is_wanted = c.usage.is_running && c.usage_providers().contains(&Provider::ChatGpt);
                if let Some(usage) = usage.filter(|_| is_wanted) {
                    let now = c.now();
                    let done = c.usage.monitor.apply(Provider::ChatGpt, usage.clone(), begun, now);
                    c.usage_came(Provider::ChatGpt, done, Some(usage));
                }
            },
        );
    }
    /// A command was looked at or let go of.
    pub(crate) fn command_checked(&mut self, kind: Installed) {
        if kind == Installed::Codex {
            self.usage.codex = None;
            if self.ai.status(kind).is_ready() {
                self.ask_codex_at_hand();
            }
        }
    }
    pub(crate) fn known_limits(&self, kind: Installed) -> &[Window] {
        let usage = self.usage.codex.as_ref().filter(|_| provider_of(kind) == Some(Provider::ChatGpt));
        usage.map_or(&[], |u| &u.windows)
    }

    // ---- In the notification area

    fn pin(&self) -> Pin {
        Pin::from_raw(self.defaults.raw(PIN).and_then(Value::as_str))
    }
    fn usage_gauge(&self) -> Gauge {
        let all = self.usage.monitor.usage();
        let Some((p, w)) = self.pin().target(&all) else {
            return Gauge { provider: None, fraction: 0.0, level: Level::Normal, tip: tr!("AI Usage") };
        };
        let tip = tr!("%@ %@: %@ used", p.title(), w.title, self.used_text(w));
        Gauge { provider: Some(p), fraction: w.fraction(), level: w.level(), tip }
    }
    fn used_text(&self, w: &Window) -> String {
        percent_text(w.used, self.calc.region.percent)
    }
    pub(crate) fn usage_rows(&self) -> Vec<Row> {
        let mut rows = vec![];
        for (i, (p, entry)) in self.usage.monitor.entries.iter().enumerate() {
            if i > 0 {
                rows.push(Row::Separator);
            }
            rows.push(Row::Card(self.usage_section(*p, entry)));
            if let Some(credit) = entry.usage.as_ref().and_then(|u| u.reset_credit.clone()) {
                let count = tr!("%@ free resets available", credit.count.to_string());
                rows.push(Row::Item(
                    Item::new(tr!("Reset ChatGPT Limits…"), move |c| c.confirm_reset(credit.clone())).sub(count),
                ));
            }
        }
        if rows.is_empty() {
            rows.push(Row::Item(if self.is_checking_providers() {
                Item::says(tr!("Checking usage…"))
            } else if !self.usage_providers().is_empty() {
                Item::says(tr!("No plan limits to show"))
            } else {
                Item::new(tr!("Turn On Claude or Codex…"), Core::show_providers_page)
            }));
        }
        rows.push(Row::Separator);
        rows.extend(self.pin_item().map(Row::Item));
        rows.push(Row::Item(Item::new(tr!("Refresh"), |c| c.refresh_usage(false)).stays()));
        rows.push(Row::Item(Item::new(tr!("AI Settings…"), Core::show_usage_settings)));
        rows
    }
    fn pin_item(&self) -> Option<Item> {
        let all = self.usage.monitor.usage();
        if all.values().map(|u| u.windows.len()).sum::<usize>() < 2 {
            return None;
        }
        let pinned = self.pin().effective(&all);
        let option = |title: String, pin: Pin| {
            let on = pin == pinned;
            Row::Item(Item::new(title, move |c| c.defaults.set_raw(PIN, json!(pin.raw()))).on(on))
        };
        let mut items = vec![option(tr!("Most Used"), Pin::Automatic)];
        for (p, usage) in &all {
            items.extend([Row::Separator, Row::Heading(p.title().into())]);
            items.extend(usage.windows.iter().map(|w| option(w.title.clone(), Pin::Window(*p, w.id.clone()))));
        }
        Some(Item::more(tr!("Show in System Tray"), items))
    }
    fn usage_section(&self, p: Provider, entry: &Entry) -> Value {
        let now = self.now();
        let calendar: &Calendar = &self.calc.calendar;
        let window = |w: &Window| {
            let reset = w.resets_at.map(|at| match at > now {
                true => format!("{} · {}", duration_text(at - now), reset_text(at, now, calendar)),
                false => tr!("Reset due"),
            });
            let runs_out = w.exhaustion(now).map(|at| tr!("At this pace, runs out in %@", duration_text(at - now)));
            json!({
                "title": w.title, "reset": reset, "used": tr!("%@ used", self.used_text(w)), "fraction": w.fraction(),
                "pace": w.elapsed(now), "level": w.level().raw(), "warning": runs_out,
            })
        };
        let says = entry.usage.is_none().then(|| if entry.failed { tr!("Couldn't read usage") } else { tr!("Checking usage…") });
        json!({
            "icon": brand_icon(Some(p.brand())), "title": p.title(), "plan": entry.usage.as_ref().and_then(|u| u.plan.clone()),
            "note": note_text(entry, now), "says": says,
            "windows": entry.usage.iter().flat_map(|u| &u.windows).map(window).collect::<Vec<_>>(),
        })
    }
    fn confirm_reset(&mut self, credit: ResetCredit) {
        let message = tr!("Uses one of your %@ free resets. Your 5-hour and weekly limits start over.", credit.count.to_string());
        let dialog = Dialog::confirm(tr!("Reset ChatGPT limits?"), tr!("Reset"), Role::Standard)
            .message(message)
            .symbol("arrow.counterclockwise", Tone::Neutral);
        self.confirm(dialog, move |c| {
            if c.shows_usage_icon() && c.usage_providers().contains(&Provider::ChatGpt) {
                c.use_reset(credit);
            }
        });
    }
    fn use_reset(&mut self, credit: ResetCredit) {
        let (codex, launch) = (self.ai.codex(&self.cx), self.launch_of(Installed::Codex));
        self.background(
            move |p| {
                codex.apart(p, &launch, |ask| {
                    // It may have been spent elsewhere since it was shown.
                    if available_credit(&ask("account/rateLimits/read", json!({}))?, Some(&credit.id)).is_none() {
                        return Ok(ResetOutcome::NoCredit);
                    }
                    let once = Uuid::new_v4().to_string();
                    let answer =
                        ask("account/rateLimitResetCredit/consume", json!({"idempotencyKey": once, "creditId": credit.id}))?;
                    answer["outcome"].as_str().and_then(ResetOutcome::from_raw).ok_or_else(String::new)
                })
            },
            |c, outcome| {
                match outcome {
                    Ok(outcome) => c.hud(outcome.tone(), &outcome.message()),
                    Err(_) => c.report(&tr!("Couldn't reset ChatGPT limits")),
                }
                c.read_usage(Provider::ChatGpt, true);
            },
        );
    }

    // ---- On its card

    pub(crate) fn usage_shown(&self) -> Vec<Shown> {
        if !self.defaults.bool(Key::AiEnabled) {
            return vec![];
        }
        let (now, known) = (self.now(), self.usage_providers());
        let entries = self.usage.monitor.entries.iter().filter(|(p, _)| known.contains(p));
        let shown = entries.flat_map(|(p, entry)| {
            let status = note_text(entry, now);
            let windows = entry.usage.iter().flat_map(|u| &u.windows);
            windows.map(move |w| Shown { provider: *p, window: w.clone(), status: status.clone() })
        });
        shown.collect()
    }
    pub(crate) fn is_reading_usage(&self) -> bool {
        self.is_checking_providers() || self.usage.monitor.entries.values().any(|e| e.is_refreshing)
    }
    pub(crate) fn usage_view(&self, s: &Shown) -> Value {
        let (w, calendar) = (&s.window, &self.calc.calendar);
        let used = self.used_text(w);
        let resets = w.resets_at.map(|at| {
            let at = crate::calculator::instant(at);
            tr!("Resets %@", tr!("%@ at %@", calendar.text(at, &calendar.style.medium), calendar.clock(at, false)))
        });
        let words =
            [Some(s.provider.title().into()), Some(w.title.clone()), Some(tr!("%@ used", used)), resets, s.status.clone()];
        let help = words.into_iter().flatten().collect::<Vec<String>>().join(" · ");
        json!({
            "id": format!("{}.{}", s.provider.raw(), w.id), "icon": brand_icon(Some(s.provider.brand())), "title": w.title, "percent": used,
            "used": tr!("%@ used", used), "fraction": w.fraction(), "level": w.level().raw(), "old": s.status.is_some(), "help": help,
        })
    }

    // ---- To the settings

    pub(crate) fn show_usage_settings(&mut self) {
        self.show_ai_group("Usage");
    }
    fn show_providers_page(&mut self) {
        self.show_ai_group("Providers");
    }
    fn show_ai_group(&mut self, title: &'static str) {
        let entry = Found { tab: SettingsTab::Ai, target: Target::Section(title), title, keywords: &[] };
        self.reveal_settings(Some(SettingsTab::Ai), Some(entry));
    }
}

fn note_text(entry: &Entry, now: f64) -> Option<String> {
    entry.note(now).map(|note| match note {
        Note::RefreshFailed => tr!("Couldn't refresh"),
        Note::Updated { ago } => tr!("Updated %@ ago", duration_text(ago)),
    })
}

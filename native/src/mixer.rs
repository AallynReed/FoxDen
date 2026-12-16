//! The mixer: channels fed by devices and by single apps, with volume, chat mix and EQ.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use foxden_mixer::Channel;
use foxden_mixer::chain::{Processing, Reduction};
use foxden_mixer::dsp::{self, Band, FilterType};
use foxden_mixer::park::{self, AppState, Parker, Plan, RunningApp};
use foxden_mixer::router::{
    Controls, DeviceList, DeviceRoute, MixState, Router, VirtualMic, list_devices,
};
use foxden_mixer::system::{self, Process, Session};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::profiles::{self, Gate, Kind, Profile};
use crate::state::{Shared, lock};

const CURVE_POINTS: usize = 96;
const LAUNCH_TRIES: u32 = 6;
const LAUNCH_WAIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_secs(1);
const JOURNAL: &str = "audio-parked.json";
const VMIC_RETRY: Duration = Duration::from_secs(5);
/// How often to look for apps recording from the virtual mic, and how long it runs after the last.
const VMIC_LISTEN: Duration = Duration::from_millis(500);
const VMIC_LINGER: Duration = Duration::from_secs(5);
const GATE_DB: f32 = -50.0;
const FOLLOW_RETRY: Duration = Duration::from_secs(10);
const AUTO_EVERY: Duration = Duration::from_secs(3);
const HEARD_FOR: Duration = Duration::from_secs(2);
const CACHE_FOR: Duration = Duration::from_secs(30);
const VMIC_PAGE: Duration = Duration::from_secs(5);
const PAGE_OPEN: Duration = Duration::from_secs(3);
const STOP_WAIT: Duration = Duration::from_secs(8);
const MONITOR_VOLUME: f32 = 0.5;
const GAME_SIDES: [Channel; 3] = [Channel::Game, Channel::Media, Channel::Aux];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelConfig {
    pub channel: Channel,
    pub source: String,
    /// The source is an output: what plays on it is recorded.
    pub loopback: bool,
    /// Executables whose sound goes to this channel.
    pub apps: Vec<String>,
    pub on: bool,
    pub volume: f32,
    pub muted: bool,
    pub eq_on: bool,
    pub eq: Vec<Band>,
    pub processing: Processing,
}

impl Default for ChannelConfig {
    fn default() -> Self {
        Self::new(Channel::Game)
    }
}

impl ChannelConfig {
    fn new(channel: Channel) -> Self {
        ChannelConfig {
            channel,
            source: String::new(),
            loopback: !channel.is_capture(),
            apps: Vec::new(),
            on: false,
            volume: 1.0,
            muted: false,
            eq_on: false,
            eq: dsp::default_bands(),
            processing: Processing::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub output: String,
    /// Output assigned apps are parked on, muted; empty picks one.
    pub park: String,
    pub channels: Vec<ChannelConfig>,
    pub master: f32,
    pub master_muted: bool,
    pub chat_mix: f32,
    /// Running when FoxDen last closed, so it starts again with FoxDen.
    pub running: bool,
    /// The mic is played into VB-CABLE for apps to record.
    pub virtual_mic: bool,
    /// The virtual mic runs even while no app records from it.
    pub virtual_mic_always: bool,
    pub gate_on: bool,
    pub gate_db: f32,
    pub priority: crate::priority::PriorityConfig,
    /// Apps that start playing go to their preset channel.
    pub auto_assign: bool,
    /// Lowercase executables placed by auto-assign, not by hand.
    pub auto: Vec<String>,
    /// Lowercase executables auto-assign leaves alone.
    pub no_auto: Vec<String>,
    /// Saved and imported sound profiles; the built-in ones are not stored.
    pub profiles: Vec<Profile>,
    /// Hear the mic on the mixer's output.
    pub monitor: bool,
    pub monitor_volume: f32,
    pub master_processing: Processing,
    /// Channels on the game side of the chat mix.
    pub game_side: Vec<Channel>,
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig {
            output: String::new(),
            park: String::new(),
            channels: Channel::ALL.map(ChannelConfig::new).to_vec(),
            master: 1.0,
            master_muted: false,
            chat_mix: 0.0,
            running: false,
            virtual_mic: false,
            virtual_mic_always: true,
            gate_on: false,
            gate_db: GATE_DB,
            priority: Default::default(),
            auto_assign: true,
            auto: Vec::new(),
            no_auto: Vec::new(),
            profiles: Vec::new(),
            monitor: false,
            monitor_volume: MONITOR_VOLUME,
            master_processing: Processing::default(),
            game_side: vec![Channel::Game],
        }
    }
}

/// What the audio thread plays.
#[derive(Clone, Debug, PartialEq)]
struct Spec {
    output: String,
    routes: Vec<DeviceRoute>,
    park: String,
    apps: BTreeMap<String, Channel>,
    /// Outputs never to park on: the output priority list, by name and id.
    avoid: Vec<String>,
}

impl AudioConfig {
    /// One entry per channel, values in range, each app on one channel and never on the mic.
    fn tidy(mut self) -> Self {
        let mut seen: Vec<String> = Vec::new();
        self.channels = Channel::ALL
            .map(|c| {
                let mut ch = self
                    .channels
                    .iter()
                    .find(|x| x.channel == c)
                    .cloned()
                    .unwrap_or_else(|| ChannelConfig::new(c));
                ch.volume = finite(ch.volume, 1.0).clamp(0.0, 1.0);
                ch.eq.truncate(dsp::MAX_BANDS);
                if ch.eq.is_empty() {
                    ch.eq = dsp::default_bands();
                }
                if c.is_capture() {
                    ch.apps.clear();
                }
                ch.processing = ch.processing.clean(c.is_capture());
                ch.apps.retain(|a| {
                    let k = park::lower(a);
                    !a.trim().is_empty() && !seen.contains(&k) && {
                        seen.push(k);
                        true
                    }
                });
                ch
            })
            .to_vec();
        self.master = finite(self.master, 1.0).clamp(0.0, 1.0);
        self.chat_mix = finite(self.chat_mix, 0.0).clamp(-1.0, 1.0);
        self.gate_db = finite(self.gate_db, GATE_DB).clamp(-90.0, 0.0);
        self.monitor_volume = finite(self.monitor_volume, MONITOR_VOLUME).clamp(0.0, 1.0);
        self.master_processing = self.master_processing.clean(false);
        self.game_side = GAME_SIDES
            .into_iter()
            .filter(|c| self.game_side.contains(c))
            .collect();
        self.priority = std::mem::take(&mut self.priority).tidy();
        let placed = self.apps_anywhere();
        for list in [&mut self.auto, &mut self.no_auto] {
            for a in list.iter_mut() {
                *a = park::lower(a);
            }
            list.sort();
            list.dedup();
        }
        self.auto.retain(|a| placed.contains(a));
        self
    }

    /// Every assigned app, lowercase, on or off.
    fn apps_anywhere(&self) -> Vec<String> {
        self.channels
            .iter()
            .flat_map(|c| c.apps.iter().map(|a| park::lower(a)))
            .collect()
    }

    /// The mic source the virtual mic plays, while it is on.
    fn vmic(&self) -> Option<(String, bool)> {
        let mic = self.channels.iter().find(|c| c.channel.is_capture())?;
        (self.virtual_mic && !mic.source.is_empty()).then(|| (mic.source.clone(), mic.loopback))
    }

    fn channel(&mut self, c: Channel) -> &mut ChannelConfig {
        let i = self
            .channels
            .iter()
            .position(|x| x.channel == c)
            .unwrap_or(0);
        &mut self.channels[i]
    }

    fn apps(&self) -> BTreeMap<String, Channel> {
        self.channels
            .iter()
            .filter(|c| c.on && !c.channel.is_capture())
            .flat_map(|c| c.apps.iter().map(|a| (park::lower(a), c.channel)))
            .collect()
    }

    /// What to play, refusing any route that would feed an output back into itself.
    fn spec(&self) -> Result<Spec, String> {
        if self.output.is_empty() {
            return Err("Pick an output to play on".into());
        }
        let routes: Vec<DeviceRoute> = self
            .channels
            .iter()
            .filter(|c| c.on && !c.source.is_empty())
            .filter(|c| self.monitor || !c.channel.is_capture())
            .map(|c| DeviceRoute {
                channel: c.channel,
                source: c.source.clone(),
                source_is_output: c.loopback,
            })
            .collect();
        if let Some(r) = routes
            .iter()
            .find(|r| r.source_is_output && r.source == self.output)
        {
            return Err(format!(
                "{} would play back into itself; pick another source or output",
                r.channel.label()
            ));
        }
        let apps = self.apps();
        if routes.is_empty() && apps.is_empty() {
            return Err("Turn on at least one channel with a source or an app".into());
        }
        Ok(Spec {
            output: self.output.clone(),
            routes,
            park: self.park.clone(),
            apps,
            avoid: self
                .priority
                .outputs
                .iter()
                .flat_map(|e| [e.id.clone(), e.name.clone()])
                .collect(),
        })
    }

    fn state(&self) -> MixState {
        let mut s = MixState::default();
        (s.master, s.master_muted, s.chat_mix) = (self.master, self.master_muted, self.chat_mix);
        for c in &self.channels {
            s.set_volume(c.channel, c.volume);
            s.set_muted(c.channel, c.muted);
            s.set_eq(c.channel, c.eq_on, c.eq.clone());
            s.set_processing(Some(c.channel), c.processing);
        }
        s.set_processing(None, self.master_processing);
        s.gate = self.gate();
        s.monitor = self.monitor_gain();
        s.game_side = self.sides();
        s
    }

    fn monitor_gain(&self) -> f32 {
        if self.monitor {
            self.monitor_volume
        } else {
            0.0
        }
    }

    fn sides(&self) -> [bool; 5] {
        let mut out = [false; 5];
        for c in &self.game_side {
            out[c.index()] = true;
        }
        out
    }

    fn gate(&self) -> Option<f32> {
        self.gate_on.then(|| dsp::db_to_linear(self.gate_db))
    }
}

fn finite(v: f32, or: f32) -> f32 {
    if v.is_finite() { v } else { or }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Output {
        name: String,
    },
    Park {
        name: String,
    },
    Route {
        channel: Channel,
        source: String,
        loopback: bool,
        on: bool,
    },
    Apps {
        channel: Channel,
        apps: Vec<String>,
    },
    Volume {
        channel: Channel,
        volume: f32,
    },
    Mute {
        channel: Channel,
        muted: bool,
    },
    Master {
        volume: f32,
    },
    MasterMute {
        muted: bool,
    },
    ChatMix {
        balance: f32,
    },
    Eq {
        channel: Channel,
        enabled: bool,
        bands: Vec<Band>,
    },
    Run {
        on: bool,
    },
    VirtualMic {
        on: bool,
    },
    VirtualMicAlways {
        on: bool,
    },
    Gate {
        on: bool,
        threshold_db: f32,
    },
    AutoAssign {
        on: bool,
    },
    /// Lets auto-assign place this app again.
    AllowAuto {
        exe: String,
    },
    /// `channel` null is the master.
    Processing {
        channel: Option<Channel>,
        processing: Processing,
    },
    Monitor {
        on: bool,
        volume: f32,
    },
    /// Channels on the game side of the chat mix.
    MixSides {
        channels: Vec<Channel>,
    },
    ApplyProfile {
        channel: Channel,
        profile: Profile,
    },
    SaveProfile {
        channel: Channel,
        name: String,
    },
    AddProfile {
        profile: Profile,
    },
    RenameProfile {
        from: String,
        to: String,
    },
    DeleteProfile {
        name: String,
    },
}

fn kind_of(c: Channel) -> Kind {
    if c.is_capture() {
        Kind::Mic
    } else {
        Kind::Output
    }
}

/// Adds or replaces a stored profile by name.
fn store(list: &mut Vec<Profile>, p: Profile) -> Result<(), String> {
    if profiles::builtins().iter().any(|b| b.name == p.name) {
        return Err(format!(
            "{} is a built-in profile; pick another name",
            p.name
        ));
    }
    let full = list.len() >= profiles::MAX_PROFILES;
    match list.iter_mut().find(|x| x.name == p.name) {
        Some(x) => *x = p,
        None if full => return Err("Too many profiles; delete one first".into()),
        None => list.push(p),
    }
    Ok(())
}

/// What the audio thread last saw of the apps.
#[derive(Clone, Debug, Default)]
struct Parked {
    states: BTreeMap<String, AppState>,
    sink: Option<String>,
    error: Option<String>,
}

/// The virtual mic as the panel shows it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct VmicView {
    /// VB-CABLE's driver is present.
    installed: bool,
    /// FoxDen installed it, so FoxDen may remove it.
    ours: bool,
    /// Both endpoints are up; until then Windows may need a restart.
    ready: bool,
    /// VB-Audio's setup ran since Windows started, and VB-Audio asks for a restart after it.
    restart: bool,
    /// The recording endpoint's name, as apps list it.
    name: Option<String>,
    playing: bool,
    error: Option<String>,
}

/// What the audio thread keeps for the virtual mic.
#[derive(Default)]
struct Vmic {
    want: Option<(String, bool)>,
    always: bool,
    /// The endpoint apps record from.
    mic: Option<String>,
    /// When an app was last seen recording from it.
    heard: Option<Instant>,
    playing: Option<((String, bool, String), VirtualMic)>,
    failed: Option<((String, bool, String), Instant)>,
}

impl Vmic {
    /// Looks for apps recording from the virtual mic. When that cannot be read it counts as used.
    fn listen(&mut self) {
        if self.want.is_some()
            && !self.always
            && self.mic.as_ref().is_some_and(|id| system::recorded(id).unwrap_or(true))
        {
            self.heard = Some(Instant::now());
        }
    }

    fn used(&self) -> bool {
        self.always || self.heard.is_some_and(|t| t.elapsed() < VMIC_LINGER)
    }

    /// Starts, restarts or stops the virtual mic to match `want`, the apps recording from it and
    /// VB-CABLE's feed endpoint.
    fn tick(&mut self, controls: &Controls, view: &Mutex<VmicView>) {
        let status = foxden_vcable::status();
        self.mic = status.mic.as_ref().filter(|e| e.active).map(|e| e.id.clone());
        self.listen();
        let feed = status.feed.as_ref().filter(|e| e.active);
        let key = self
            .want
            .clone()
            .filter(|_| self.used())
            .zip(feed)
            .map(|((s, l), f)| (s, l, f.name.clone()));
        let mut error = None;
        match key {
            None => self.playing = None,
            Some(k) if self.playing.as_ref().is_some_and(|(p, _)| *p == k) => {}
            Some(k) => {
                self.playing = None;
                let wait = self
                    .failed
                    .as_ref()
                    .is_some_and(|(f, at)| *f == k && at.elapsed() < VMIC_RETRY);
                if !wait {
                    match VirtualMic::start(&k.0, k.1, &k.2, controls.clone()) {
                        Ok(v) => {
                            self.failed = None;
                            self.playing = Some((k, v));
                        }
                        Err(e) => {
                            crate::log::warn("audio", format!("virtual mic did not start: {e}"));
                            self.failed = Some((k, Instant::now()));
                        }
                    }
                }
                if self.playing.is_none() {
                    error = Some("The virtual mic could not start; check the microphone".into());
                }
            }
        }
        *lock(view) = VmicView {
            installed: status.driver,
            ours: status.ours,
            ready: status.ready(),
            restart: status.restart,
            name: status.mic.map(|e| e.name),
            playing: self.playing.is_some(),
            error,
        };
    }
}

/// VB-CABLE's endpoints are never offered as sources, outputs or a place to park apps.
fn hidden() -> Vec<foxden_vcable::Endpoint> {
    foxden_vcable::endpoints().unwrap_or_default()
}

/// Read at this change count and time; fresh only while Windows reports changes.
pub fn fresh(at: Option<(Option<u64>, Instant)>, mark: Option<u64>) -> bool {
    at.is_some_and(|(m, t)| mark.is_some() && m == mark && t.elapsed() < CACHE_FOR)
}

/// [`hidden`], read again only after a device change or half a minute. COM must be initialised.
pub fn vcable_endpoints() -> Vec<foxden_vcable::Endpoint> {
    type Cache = Option<((Option<u64>, Instant), Vec<foxden_vcable::Endpoint>)>;
    static CACHE: Mutex<Cache> = Mutex::new(None);
    let mark = system::changes();
    let mut c = lock(&CACHE);
    if !fresh(c.as_ref().map(|c| c.0), mark) {
        match foxden_vcable::endpoints() {
            Ok(list) => *c = Some(((mark, Instant::now()), list)),
            Err(_) => return Vec::new(),
        }
    }
    c.as_ref().map(|c| c.1.clone()).unwrap_or_default()
}

/// Active outputs, cached like [`vcable_endpoints`]. Audio thread only.
#[derive(Default)]
struct Outputs {
    at: Option<(Option<u64>, Instant)>,
    list: Vec<system::Endpoint>,
}

impl Outputs {
    fn get(&mut self) -> &[system::Endpoint] {
        let mark = system::changes();
        if !fresh(self.at, mark) {
            match system::endpoints() {
                Ok(list) => (self.at, self.list) = (Some((mark, Instant::now())), list),
                Err(_) => (self.at, self.list) = (None, Vec::new()),
            }
        }
        &self.list
    }
}

/// One look at sessions and processes, taken when first needed and shared within a tick.
#[derive(Default)]
struct Look {
    taken: Option<(Vec<Session>, Vec<Process>)>,
}

impl Look {
    fn get(&mut self) -> (&[Session], &[Process]) {
        let (s, p) = self
            .taken
            .get_or_insert_with(|| (system::sessions().unwrap_or_default(), system::processes()));
        (s, p)
    }
}

enum Job {
    /// The mic source, and whether it runs with no app recording from it.
    Vmic(Option<(String, bool)>, bool),
    Devices(SyncSender<Result<DeviceList, String>>),
    Apps(SyncSender<Vec<RunningApp>>),
    /// Executable name and process id of each app playing sound now.
    Sounding(SyncSender<Vec<(String, u32)>>),
    /// Reads the virtual mic's state again.
    Look(SyncSender<()>),
    Start(Spec, SyncSender<Result<(), String>>),
    /// New app assignments or parking output while playing.
    Plan(Spec),
    /// Answers once the apps are put back.
    Stop(Option<SyncSender<()>>),
    Shutdown(SyncSender<()>),
}

struct Inner {
    config: AudioConfig,
    running: bool,
    error: Option<String>,
    devices: Option<DeviceList>,
    apps: Vec<RunningApp>,
    /// The output the priority picked, in place of the configured one.
    follow: Option<String>,
    playing_on: Option<String>,
    tried: Option<Instant>,
}

impl Inner {
    fn output(&self) -> &str {
        self.follow.as_deref().unwrap_or(&self.config.output)
    }

    fn spec(&self) -> Result<Spec, String> {
        match &self.follow {
            None => self.config.spec(),
            Some(o) => AudioConfig {
                output: o.clone(),
                ..self.config.clone()
            }
            .spec(),
        }
    }
}

#[derive(Clone)]
pub struct Mixer {
    inner: Arc<Mutex<Inner>>,
    controls: Controls,
    parked: Arc<Mutex<Parked>>,
    vmic: Arc<Mutex<VmicView>>,
    /// When the audio page last asked for anything.
    page: Arc<Mutex<Option<Instant>>>,
    jobs: Arc<Mutex<Sender<Job>>>,
    shared: Shared,
}

struct Playing {
    router: Router,
    spec: Spec,
}

/// Puts back what the parker still holds, when there is no plan.
fn unpark(parker: &mut Parker, look: &mut Look, outputs: &mut Outputs) {
    if parker.dirty() {
        let (sessions, procs) = look.get();
        parker.tick_with(None, sessions, procs, outputs.get());
    }
}

/// Parks the spec's apps and starts or stops their captures. Runs on the audio thread.
fn park_apps(
    parker: &mut Parker,
    playing: Option<&mut Playing>,
    parked: &Mutex<Parked>,
    look: &mut Look,
    outputs: &mut Outputs,
) {
    let mut out = Parked::default();
    match playing {
        None => unpark(parker, look, outputs),
        Some(p) if p.spec.apps.is_empty() => {
            unpark(parker, look, outputs);
            p.router.set_apps(&[]);
        }
        Some(p) => {
            let hide = vcable_endpoints();
            let all = outputs.get().to_vec();
            let mut endpoints = all.clone();
            endpoints.retain(|e| !hide.iter().any(|h| h.id == e.id));
            let avoid: Vec<&str> = p
                .spec
                .routes
                .iter()
                .filter(|r| r.source_is_output)
                .map(|r| r.source.as_str())
                .chain(p.spec.avoid.iter().map(String::as_str))
                .collect();
            match park::choose_sink(&endpoints, &p.spec.park, &p.spec.output, &avoid) {
                Ok(sink) => {
                    out.sink = Some(sink.name.clone());
                    let plan = Plan {
                        sink,
                        apps: p.spec.apps.clone(),
                    };
                    let (sessions, procs) = look.get();
                    let (caps, mut states) = parker.tick_with(Some(&plan), sessions, procs, &all);
                    p.router.set_apps(&caps);
                    let exe: BTreeMap<u32, String> =
                        procs.iter().map(|x| (x.pid, park::lower(&x.exe))).collect();
                    for (pid, message) in p.router.app_errors() {
                        if let Some(name) = exe.get(&pid) {
                            states.insert(name.clone(), AppState::Error { message });
                        }
                    }
                    out.states = states;
                }
                Err(e) => {
                    unpark(parker, look, outputs);
                    p.router.set_apps(&[]);
                    out.error = Some(e);
                }
            }
        }
    }
    *lock(parked) = out;
}

fn sounding(look: &mut Look) -> Vec<(String, u32)> {
    let (sessions, procs) = look.get();
    let own = std::process::id();
    let mut out: Vec<(String, u32)> = Vec::new();
    for s in sessions {
        if !s.active || s.pid == own {
            continue;
        }
        let Some(p) = procs.iter().find(|p| p.pid == s.pid) else {
            continue;
        };
        if !out.iter().any(|(e, _)| e.eq_ignore_ascii_case(&p.exe)) {
            out.push((p.exe.clone(), s.pid));
        }
    }
    out
}

/// Puts back parked apps and the parking output's mute from the journal, on this thread. Used
/// when the audio thread cannot do it.
fn unpark_here(journal: std::path::PathBuf) {
    system::com_init();
    let mut parker = Parker::new(journal);
    parker.tick(None);
}

/// cpal's streams and the COM objects stay on this thread.
fn audio_thread(
    rx: Receiver<Job>,
    controls: Controls,
    parked: Arc<Mutex<Parked>>,
    vmic_view: Arc<Mutex<VmicView>>,
    page: Arc<Mutex<Option<Instant>>>,
    journal: std::path::PathBuf,
) {
    system::com_init();
    let mut parker = Parker::new(journal);
    let mut playing: Option<Playing> = None;
    let mut vmic = Vmic::default();
    let mut outputs = Outputs::default();
    let mut heard: Option<(Instant, Vec<(String, u32)>)> = None;
    let mut last_vmic = Instant::now();
    let mut last_listen = Instant::now();
    let mut vmic_mark = system::changes();
    let mut last_park = Instant::now();
    loop {
        let listens = vmic.want.is_some() && !vmic.always;
        match rx.recv_timeout(if listens { VMIC_LISTEN } else { TICK }) {
            Ok(Job::Vmic(want, always)) => {
                (vmic.want, vmic.always) = (want, always);
                vmic.failed = None;
                vmic.tick(&controls, &vmic_view);
                last_vmic = Instant::now();
            }
            Ok(Job::Look(reply)) => {
                vmic.tick(&controls, &vmic_view);
                last_vmic = Instant::now();
                let _ = reply.send(());
            }
            Ok(Job::Devices(reply)) => {
                let hide = hidden();
                let _ = reply.send(list_devices().map(|mut l| {
                    l.outputs
                        .retain(|o| !hide.iter().any(|h| !h.capture && h.name == *o));
                    l.inputs
                        .retain(|i| !hide.iter().any(|h| h.capture && h.name == *i));
                    l.default_output = l.default_output.filter(|d| l.outputs.contains(d));
                    l
                }));
            }
            Ok(Job::Apps(reply)) => {
                let sessions = system::sessions().unwrap_or_default();
                let _ = reply.send(park::running_apps(&sessions, &system::processes()));
            }
            Ok(Job::Sounding(reply)) => {
                let list = match &heard {
                    Some((at, list)) if at.elapsed() < HEARD_FOR => list.clone(),
                    _ => sounding(&mut Look::default()),
                };
                let _ = reply.send(list);
            }
            Ok(Job::Start(spec, reply)) => {
                playing = None;
                last_park = Instant::now();
                let out = Router::start(&spec.output, &spec.routes, controls.clone())
                    .map(|router| playing = Some(Playing { router, spec }));
                // Right away either way: a new output may be the old parking output, still muted.
                let look = &mut Look::default();
                park_apps(&mut parker, playing.as_mut(), &parked, look, &mut outputs);
                let _ = reply.send(out);
            }
            Ok(Job::Plan(spec)) => {
                if let Some(p) = playing.as_mut() {
                    p.spec = spec;
                    let look = &mut Look::default();
                    park_apps(&mut parker, Some(p), &parked, look, &mut outputs);
                }
            }
            Ok(Job::Stop(reply)) => {
                playing = None;
                let look = &mut Look::default();
                park_apps(&mut parker, None, &parked, look, &mut outputs);
                last_park = Instant::now();
                if let Some(r) = reply {
                    let _ = r.send(());
                }
            }
            Ok(Job::Shutdown(reply)) => {
                playing = None;
                vmic = Vmic::default();
                let look = &mut Look::default();
                park_apps(&mut parker, None, &parked, look, &mut outputs);
                let _ = reply.send(());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // By the clock, so a steady stream of requests never holds off parking.
        if last_park.elapsed() >= TICK {
            if playing.is_some() || parker.dirty() {
                let mut look = Look::default();
                park_apps(
                    &mut parker,
                    playing.as_mut(),
                    &parked,
                    &mut look,
                    &mut outputs,
                );
                if look.taken.is_some() {
                    heard = Some((Instant::now(), sounding(&mut look)));
                }
            }
            last_park = Instant::now();
        }
        if vmic.want.is_some() && !vmic.always && last_listen.elapsed() >= VMIC_LISTEN {
            let was = vmic.used();
            vmic.listen();
            if vmic.used() != was || !vmic.used() && vmic.playing.is_some() {
                vmic.tick(&controls, &vmic_view);
                last_vmic = Instant::now();
            }
            last_listen = Instant::now();
        }
        // VB-CABLE is looked at only while the virtual mic is wanted or the audio page is open.
        let open = lock(&page).is_some_and(|t| t.elapsed() < PAGE_OPEN);
        let mark = system::changes();
        let since = last_vmic.elapsed();
        let due = match mark {
            None => since >= TICK,
            Some(_) => {
                mark != vmic_mark
                    || since >= if open { VMIC_PAGE } else { CACHE_FOR }
                    || vmic.failed.is_some() && since >= VMIC_RETRY
            }
        };
        if due && (open || vmic.want.is_some() || vmic.playing.is_some()) {
            vmic.tick(&controls, &vmic_view);
            last_vmic = Instant::now();
            vmic_mark = mark;
        }
    }
}

impl Mixer {
    /// Starts the audio thread, and the routes too if they were playing when FoxDen closed.
    pub fn start(shared: Shared) -> Mixer {
        let config = lock(&shared).config.audio.clone().tidy();
        let controls: Controls = Arc::new(Mutex::new(config.state()));
        let parked: Arc<Mutex<Parked>> = Arc::default();
        let vmic: Arc<Mutex<VmicView>> = Arc::default();
        let (tx, rx) = channel();
        let _ = tx.send(Job::Vmic(config.vmic(), config.virtual_mic_always));
        let page: Arc<Mutex<Option<Instant>>> = Arc::default();
        let (c, p, v, pg) = (controls.clone(), parked.clone(), vmic.clone(), page.clone());
        let journal = crate::config::dir().join(JOURNAL);
        thread::Builder::new()
            .name("foxden-mixer".into())
            .spawn(move || audio_thread(rx, c, p, v, pg, journal))
            .expect("audio mixer thread");
        let resume = config.running;
        let mixer = Mixer {
            inner: Arc::new(Mutex::new(Inner {
                config,
                running: false,
                error: None,
                devices: None,
                apps: Vec::new(),
                follow: None,
                playing_on: None,
                tried: None,
            })),
            controls,
            parked,
            vmic,
            page,
            jobs: Arc::new(Mutex::new(tx)),
            shared,
        };
        if resume {
            let m = mixer.clone();
            crate::state::spawn_named("foxden-mixer-resume", move || m.resume());
        }
        let m = mixer.clone();
        crate::state::spawn_named("foxden-auto-assign", move || {
            loop {
                thread::sleep(AUTO_EVERY);
                m.auto_assign();
            }
        });
        mixer
    }

    /// Audio devices can still be appearing just after sign-in, so a failed start is retried a few times.
    fn resume(&self) {
        for attempt in 1..=LAUNCH_TRIES {
            match self.play() {
                Ok(()) => return crate::log::info("audio", "mixer resumed"),
                Err(e) if attempt == LAUNCH_TRIES => {
                    crate::log::warn("audio", format!("mixer did not resume: {e}"))
                }
                Err(_) => thread::sleep(LAUNCH_WAIT),
            }
        }
    }

    /// Stops playing and puts parked apps and the parking output back. Called on exit.
    pub fn shutdown(&self) {
        let (tx, rx) = sync_channel(1);
        if !self.send(Job::Shutdown(tx)) || rx.recv_timeout(Duration::from_secs(5)).is_err() {
            crate::log::warn(
                "audio",
                "audio thread did not stop; putting apps back from here",
            );
            unpark_here(crate::config::dir().join(JOURNAL));
        }
    }

    fn guard(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    fn send(&self, job: Job) -> bool {
        lock(&self.jobs).send(job).is_ok()
    }

    fn ask<T>(&self, job: impl FnOnce(SyncSender<T>) -> Job) -> Result<T, String> {
        let (tx, rx) = sync_channel(1);
        if !self.send(job(tx)) {
            return Err("the audio thread has stopped".into());
        }
        rx.recv()
            .map_err(|_| "the audio thread has stopped".to_string())
    }

    fn devices(&self, rescan: bool) -> Result<(), String> {
        let apps = self.ask(Job::Apps)?;
        self.guard().apps = apps;
        if !rescan && self.guard().devices.is_some() {
            return Ok(());
        }
        let list = self.ask(Job::Devices)??;
        let mut inner = self.guard();
        if inner.config.output.is_empty() {
            inner.config.output = list.default_output.clone().unwrap_or_default();
        }
        inner.devices = Some(list);
        Ok(())
    }

    /// Starts or restarts the routes, keeping the error for the panel.
    fn play(&self) -> Result<(), String> {
        let spec = self.guard().spec();
        let output = spec.as_ref().ok().map(|s| s.output.clone());
        let out = match spec {
            Ok(spec) => self.ask(|tx| Job::Start(spec, tx)).and_then(|r| r),
            Err(e) => {
                self.send(Job::Stop(None));
                Err(e)
            }
        };
        let mut inner = self.guard();
        inner.playing_on = output.filter(|_| out.is_ok());
        inner.running = out.is_ok();
        inner.error = out.as_ref().err().cloned();
        out
    }

    fn stop(&self) {
        let (tx, rx) = sync_channel(1);
        if !self.send(Job::Stop(Some(tx))) || rx.recv_timeout(STOP_WAIT).is_err() {
            crate::log::warn(
                "audio",
                "audio thread did not answer; putting apps back from here",
            );
            unpark_here(crate::config::dir().join(JOURNAL));
        }
        let mut inner = self.guard();
        inner.running = false;
        inner.error = None;
    }

    fn controls(&self) -> MutexGuard<'_, MixState> {
        lock(&self.controls)
    }

    pub fn running(&self) -> bool {
        self.guard().running
    }

    /// Hands the chat mix to a headset's dial, as game and chat in 0..=100, or back to the slider.
    pub fn set_dial(&self, dial: Option<(u8, u8)>) {
        self.controls().dial = dial.map(|(g, c)| (f32::from(g) / 100.0, f32::from(c) / 100.0));
    }

    fn apply(&self, change: Change) -> Result<(), String> {
        let mut replan = false;
        let vmic_changed = matches!(
            change,
            Change::Route { .. } | Change::VirtualMic { .. } | Change::VirtualMicAlways { .. }
        );
        let restart = {
            let mut inner = self.guard();
            let running = inner.running;
            let cfg = &mut inner.config;
            match change {
                Change::Output { name } => {
                    if cfg
                        .channels
                        .iter()
                        .any(|c| c.on && c.loopback && c.source == name)
                    {
                        return Err(
                            "That output is a source; it would play back into itself".into()
                        );
                    }
                    cfg.output = name;
                    running
                }
                Change::Park { name } => {
                    cfg.park = name;
                    replan = running;
                    false
                }
                Change::Route {
                    channel,
                    source,
                    loopback,
                    on,
                } => {
                    if on && loopback && source == cfg.output {
                        return Err(format!(
                            "{} would play back into itself; pick another source or output",
                            channel.label()
                        ));
                    }
                    let ch = cfg.channel(channel);
                    let only_on = ch.source == source && ch.loopback == loopback;
                    (ch.source, ch.loopback, ch.on) = (source, loopback, on);
                    // Switching a channel with only apps on or off needs no new streams.
                    replan = running && only_on && ch.source.is_empty();
                    running && !replan
                }
                Change::Apps { channel, apps } => {
                    if channel.is_capture() {
                        return Err("The mic takes an input, not apps".into());
                    }
                    let taken: Vec<String> = apps.iter().map(|a| park::lower(a)).collect();
                    let before: Vec<String> = cfg
                        .channel(channel)
                        .apps
                        .iter()
                        .map(|a| park::lower(a))
                        .collect();
                    for c in cfg.channels.iter_mut().filter(|c| c.channel != channel) {
                        c.apps.retain(|a| !taken.contains(&park::lower(a)));
                    }
                    // A hand-placed app is no longer automatic; a removed one is not placed again.
                    let moved_here: Vec<&String> =
                        taken.iter().filter(|a| !before.contains(a)).collect();
                    cfg.auto.retain(|a| !moved_here.contains(&a));
                    cfg.no_auto.retain(|a| !moved_here.contains(&a));
                    cfg.no_auto
                        .extend(before.iter().filter(|a| !taken.contains(a)).cloned());
                    let ch = cfg.channel(channel);
                    if !apps.is_empty() && ch.apps.is_empty() && ch.source.is_empty() {
                        ch.on = true;
                    }
                    ch.apps = apps;
                    *cfg = std::mem::take(cfg).tidy();
                    replan = running;
                    false
                }
                Change::Volume { channel, volume } => {
                    let volume = finite(volume, 1.0).clamp(0.0, 1.0);
                    cfg.channel(channel).volume = volume;
                    self.controls().set_volume(channel, volume);
                    false
                }
                Change::Mute { channel, muted } => {
                    cfg.channel(channel).muted = muted;
                    self.controls().set_muted(channel, muted);
                    false
                }
                Change::Master { volume } => {
                    cfg.master = finite(volume, 1.0).clamp(0.0, 1.0);
                    self.controls().master = cfg.master;
                    false
                }
                Change::MasterMute { muted } => {
                    cfg.master_muted = muted;
                    self.controls().master_muted = muted;
                    false
                }
                Change::ChatMix { balance } => {
                    cfg.chat_mix = finite(balance, 0.0).clamp(-1.0, 1.0);
                    self.controls().chat_mix = cfg.chat_mix;
                    false
                }
                Change::Eq {
                    channel,
                    enabled,
                    mut bands,
                } => {
                    bands.truncate(dsp::MAX_BANDS);
                    let ch = cfg.channel(channel);
                    (ch.eq_on, ch.eq) = (enabled, bands.clone());
                    self.controls().set_eq(channel, enabled, bands);
                    false
                }
                Change::VirtualMic { on } => {
                    cfg.virtual_mic = on;
                    false
                }
                Change::VirtualMicAlways { on } => {
                    cfg.virtual_mic_always = on;
                    false
                }
                Change::Gate { on, threshold_db } => {
                    cfg.gate_on = on;
                    cfg.gate_db = finite(threshold_db, GATE_DB).clamp(-90.0, 0.0);
                    self.controls().gate = cfg.gate();
                    false
                }
                Change::Processing {
                    channel,
                    processing,
                } => {
                    let p = processing.clean(channel.is_some_and(|c| c.is_capture()));
                    match channel {
                        Some(c) => cfg.channel(c).processing = p,
                        None => cfg.master_processing = p,
                    }
                    self.controls().set_processing(channel, p);
                    false
                }
                Change::Monitor { on, volume } => {
                    let was = cfg.monitor;
                    cfg.monitor = on;
                    cfg.monitor_volume = finite(volume, MONITOR_VOLUME).clamp(0.0, 1.0);
                    self.controls().monitor = cfg.monitor_gain();
                    let mic = cfg.channel(Channel::ChatCapture);
                    running && was != on && mic.on && !mic.source.is_empty()
                }
                Change::MixSides { channels } => {
                    cfg.game_side = channels;
                    *cfg = std::mem::take(cfg).tidy();
                    self.controls().game_side = cfg.sides();
                    false
                }
                Change::AutoAssign { on } => {
                    cfg.auto_assign = on;
                    false
                }
                Change::AllowAuto { exe } => {
                    let key = park::lower(&exe);
                    cfg.no_auto.retain(|a| *a != key);
                    false
                }
                Change::ApplyProfile { channel, profile } => {
                    let p = profile.clean();
                    if p.kind != kind_of(channel) {
                        return Err(match p.kind {
                            Kind::Mic => "That is a mic profile; apply it to the mic".into(),
                            Kind::Output => {
                                "That profile is for an output channel, not the mic".into()
                            }
                        });
                    }
                    let ch = cfg.channel(channel);
                    if let Some(eq) = p.eq {
                        (ch.eq_on, ch.eq) = (eq.on, eq.bands.clone());
                        self.controls().set_eq(channel, eq.on, eq.bands);
                    }
                    if let Some(v) = p.volume {
                        ch.volume = v;
                        self.controls().set_volume(channel, v);
                    }
                    if let Some(proc) = p.processing {
                        ch.processing = proc;
                        self.controls().set_processing(Some(channel), proc);
                    }
                    if let Some(g) = p.gate {
                        (cfg.gate_on, cfg.gate_db) = (g.on, g.db);
                        self.controls().gate = cfg.gate();
                    }
                    false
                }
                Change::SaveProfile { channel, name } => {
                    let (gate_on, gate_db) = (cfg.gate_on, cfg.gate_db);
                    let ch = cfg.channel(channel).clone();
                    let kind = kind_of(channel);
                    let p = Profile {
                        name,
                        kind,
                        builtin: false,
                        eq: Some(profiles::Eq {
                            on: ch.eq_on,
                            bands: ch.eq,
                        }),
                        volume: Some(ch.volume),
                        processing: Some(ch.processing),
                        gate: (kind == Kind::Mic).then_some(Gate {
                            on: gate_on,
                            db: gate_db,
                        }),
                    }
                    .clean();
                    store(&mut cfg.profiles, p)?;
                    false
                }
                Change::AddProfile { profile } => {
                    store(&mut cfg.profiles, profile.clean())?;
                    false
                }
                Change::RenameProfile { from, to } => {
                    let to = profiles::clean_name(&to);
                    if to.is_empty() {
                        return Err("Give the profile a name".into());
                    }
                    if to != from
                        && (cfg.profiles.iter().any(|p| p.name == to)
                            || profiles::builtins().iter().any(|b| b.name == to))
                    {
                        return Err(format!("There is already a profile called {to}"));
                    }
                    let p = cfg
                        .profiles
                        .iter_mut()
                        .find(|p| p.name == from)
                        .ok_or("That profile is gone")?;
                    p.name = to;
                    false
                }
                Change::DeleteProfile { name } => {
                    cfg.profiles.retain(|p| p.name != name);
                    false
                }
                Change::Run { on } => {
                    cfg.running = on;
                    if !on {
                        drop(inner);
                        self.stop();
                        self.save();
                        return Ok(());
                    }
                    true
                }
            }
        };
        self.save();
        if vmic_changed {
            let (want, always) = {
                let cfg = &self.guard().config;
                (cfg.vmic(), cfg.virtual_mic_always)
            };
            self.send(Job::Vmic(want, always));
        }
        if replan {
            match self.guard().spec() {
                Ok(spec) if !spec.routes.is_empty() || !spec.apps.is_empty() => {
                    self.send(Job::Plan(spec));
                }
                _ => {
                    // Nothing left to play.
                    self.stop();
                    self.guard().config.running = false;
                    self.save();
                }
            }
        }
        if restart {
            let out = self.play();
            let mut inner = self.guard();
            if inner.config.running != out.is_ok() {
                inner.config.running = out.is_ok();
                drop(inner);
                self.save();
            }
            return out;
        }
        Ok(())
    }

    /// Plays on the priority's pick, or on the configured output with `None`. A failed start is
    /// tried again on a later call while the mixer is meant to run.
    pub fn follow(&self, output: Option<String>) {
        let restart = {
            let mut inner = self.guard();
            inner.follow = output;
            let want = inner.config.running;
            let moved = inner.running && inner.playing_on.as_deref() != Some(inner.output());
            let retry = !inner.running && inner.tried.is_none_or(|t| t.elapsed() >= FOLLOW_RETRY);
            if want && (moved || retry && inner.follow.is_some()) {
                inner.tried = Some(Instant::now());
                Some(inner.output().to_string())
            } else {
                None
            }
        };
        let Some(name) = restart else { return };
        match self.play() {
            Ok(()) => crate::log::info("audio", format!("mixer output: {name}")),
            Err(e) => crate::log::warn("audio", format!("mixer did not move to {name}: {e}")),
        }
    }

    /// Outputs the priority must not pick: the chosen parking output and recorded outputs.
    pub fn avoid(&self) -> Vec<String> {
        let cfg = &self.guard().config;
        cfg.channels
            .iter()
            .filter(|c| c.on && c.loopback && !c.source.is_empty())
            .map(|c| c.source.clone())
            .chain((!cfg.park.is_empty()).then(|| cfg.park.clone()))
            .collect()
    }

    /// Sends apps that just started playing to their preset channel, while the mixer runs.
    fn auto_assign(&self) {
        {
            let inner = self.guard();
            if !inner.running || !inner.config.auto_assign {
                return;
            }
        }
        let Ok(now) = self.ask(Job::Sounding) else {
            return;
        };
        let replan = {
            let mut inner = self.guard();
            let cfg = &mut inner.config;
            let placed = cfg.apps_anywhere();
            let mut added = false;
            for (exe, pid) in now {
                let key = park::lower(&exe);
                if placed.contains(&key) || cfg.no_auto.contains(&key) {
                    continue;
                }
                let path = system::exe_path(pid).unwrap_or_default();
                let Some(channel) = foxden_mixer::presets::preset(&exe, &path) else {
                    continue;
                };
                crate::log::info(
                    "audio",
                    format!("{exe} auto-assigned to {}", channel.label()),
                );
                let ch = cfg.channel(channel);
                ch.apps.push(exe);
                ch.on = true;
                cfg.auto.push(key);
                added = true;
            }
            added
        };
        if replan {
            self.save();
            if let Ok(spec) = self.guard().spec() {
                self.send(Job::Plan(spec));
            }
        }
    }

    /// The output assigned apps are parked on, while the mixer runs.
    pub fn parking(&self) -> Option<String> {
        if !self.guard().running {
            return None;
        }
        lock(&self.parked).sink.clone()
    }

    pub fn priority(&self) -> crate::priority::PriorityConfig {
        self.guard().config.priority.clone()
    }

    pub fn set_priority(&self, p: crate::priority::PriorityConfig) {
        self.guard().config.priority = p;
        self.save();
    }

    /// Hands the settings to the config saver.
    fn save(&self) {
        let config = self.guard().config.clone();
        let mut state = lock(&self.shared);
        state.config.audio = config;
        state.changed = Some(Instant::now());
    }

    /// Notes that the audio page is open; true when it was not a moment ago.
    fn mark_page(&self) -> bool {
        let mut at = lock(&self.page);
        let was = at.is_some_and(|t| t.elapsed() < PAGE_OPEN);
        *at = Some(Instant::now());
        !was
    }

    fn view(&self) -> View {
        self.mark_page();
        let inner = self.guard();
        let parked = lock(&self.parked).clone();
        let devices = inner.devices.clone().unwrap_or_default();
        View {
            curves: inner.config.channels.iter().map(curve).collect(),
            vmic: lock(&self.vmic).clone(),
            config: inner.config.clone(),
            profiles: profiles::builtins()
                .into_iter()
                .chain(inner.config.profiles.iter().cloned())
                .collect(),
            playing_on: inner.playing_on.clone().filter(|_| inner.running),
            following: inner.follow.is_some(),
            running: inner.running,
            error: inner.error.clone(),
            outputs: devices.outputs,
            inputs: devices.inputs,
            apps: inner.apps.clone(),
            app_states: if inner.running {
                parked.states
            } else {
                BTreeMap::new()
            },
            parked_on: parked.sink.filter(|_| inner.running),
            park_error: parked.error.filter(|_| inner.running),
            filters: FilterType::ALL
                .map(|f| Filter {
                    id: f,
                    label: f.label(),
                    gain: f.uses_gain(),
                })
                .into(),
        }
    }
}

/// The EQ's response in dB, from 20 Hz to 20 kHz on a log scale.
fn curve(c: &ChannelConfig) -> Vec<f32> {
    (0..CURVE_POINTS)
        .map(|i| {
            let f = dsp::MIN_FREQ * 1000f32.powf(i as f32 / (CURVE_POINTS - 1) as f32);
            if c.eq_on {
                dsp::response_db(&c.eq, 48_000.0, f)
            } else {
                0.0
            }
        })
        .collect()
}

#[derive(Serialize)]
pub struct Filter {
    id: FilterType,
    label: &'static str,
    gain: bool,
}

#[derive(Serialize)]
pub struct View {
    config: AudioConfig,
    /// The output it plays on, which the priority may have picked.
    playing_on: Option<String>,
    following: bool,
    profiles: Vec<Profile>,
    running: bool,
    error: Option<String>,
    outputs: Vec<String>,
    inputs: Vec<String>,
    /// Running apps with sound, to pick from.
    apps: Vec<RunningApp>,
    /// Each assigned app's state while playing, by lowercase executable name.
    app_states: BTreeMap<String, AppState>,
    parked_on: Option<String>,
    park_error: Option<String>,
    filters: Vec<Filter>,
    curves: Vec<Vec<f32>>,
    vmic: VmicView,
}

/// Lists the audio devices the first time, or again with `rescan`, and the apps with sound.
#[tauri::command(async)]
pub fn get_mixer(mixer: State<'_, Mixer>, rescan: bool) -> Result<View, String> {
    if mixer.mark_page() {
        let _ = mixer.ask(Job::Look);
    }
    if let Err(e) = mixer.devices(rescan) {
        mixer.guard().error = Some(e);
    }
    Ok(mixer.view())
}

#[tauri::command(async)]
pub fn mixer_set(mixer: State<'_, Mixer>, change: Change) -> Result<View, String> {
    mixer.apply(change)?;
    Ok(mixer.view())
}

/// Installs VB-CABLE from the copy of VB-Audio's pack in FoxDen's folder, or keeps one already
/// there, then turns the virtual mic on.
#[tauri::command(async)]
pub fn virtual_mic_install(mixer: State<'_, Mixer>) -> Result<View, String> {
    foxden_vcable::com_init();
    let setup = foxden_vcable::files_dir(&crate::modules::install_dir()?).join(foxden_vcable::SETUP);
    if !foxden_vcable::driver_present() && !setup.exists() {
        return Err("VB-Audio's setup is missing from FoxDen's folder. Reinstall FoxDen to put it back.".into());
    }
    vmic_action("install")?;
    system::bump();
    crate::log::info("audio", "virtual mic: VB-CABLE install done");
    mixer.apply(Change::VirtualMic { on: true })?;
    Ok(mixer.view())
}

/// Turns the virtual mic off and removes VB-CABLE if FoxDen installed it.
#[tauri::command(async)]
pub fn virtual_mic_remove(mixer: State<'_, Mixer>) -> Result<View, String> {
    let was = mixer.guard().config.virtual_mic;
    mixer.apply(Change::VirtualMic { on: false })?;
    if let Err(e) = vmic_action("remove") {
        let _ = mixer.apply(Change::VirtualMic { on: was });
        return Err(e);
    }
    system::bump();
    crate::log::info("audio", "virtual mic: VB-CABLE remove done");
    Ok(mixer.view())
}

/// Runs `foxden-service.exe vcable <action>` elevated in the signed-in user's session, so
/// VB-Audio's setup and the saving and restoring of the default devices happen there.
fn vmic_action(action: &str) -> Result<(), String> {
    let exe = crate::modules::install_dir()?.join("foxden-service.exe");
    match crate::modules::run_elevated(&exe, &format!("vcable {action}")) {
        Ok(0) => Ok(()),
        Ok(3) if action == "install" => {
            Err("VB-CABLE could not be installed. Close apps that use it, then try again.".into())
        }
        Ok(3) => Err("VB-CABLE could not be removed. Close apps that use it, then try again.".into()),
        Ok(code) => Err(format!("VB-CABLE {action} failed (exit code {code})")),
        Err(e) if e == crate::modules::DECLINED => Err("Windows admin permission was declined".into()),
        Err(e) => Err(e),
    }
}

#[derive(Serialize)]
pub struct Levels {
    peaks: [f32; 5],
    /// Per channel in [`Channel::ALL`] order, then master.
    reduction: [Reduction; 6],
}

/// Peak level and gain reduction of each channel since the last call, in [`Channel::ALL`] order.
#[tauri::command]
pub fn get_mixer_levels(mixer: State<'_, Mixer>) -> Levels {
    mixer.mark_page();
    let mut c = mixer.controls();
    let peaks = Channel::ALL.map(|ch| c.peak(ch));
    let mut reduction = [Reduction::default(); 6];
    for (n, ch) in Channel::ALL.iter().enumerate() {
        reduction[n] = c.reduction[ch.index()];
    }
    reduction[5] = c.reduction[5];
    c.peaks = [0.0; 5];
    for r in c.reduction.iter_mut() {
        *r = Reduction {
            agc: r.agc,
            ..Default::default()
        };
    }
    Levels { peaks, reduction }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routed(output: &str, source: &str, loopback: bool) -> AudioConfig {
        let mut c = AudioConfig {
            output: output.into(),
            ..AudioConfig::default()
        };
        let ch = c.channel(Channel::Game);
        (ch.source, ch.loopback, ch.on) = (source.into(), loopback, true);
        c
    }

    #[test]
    fn an_output_never_plays_into_itself() {
        assert!(routed("Speakers", "Speakers", true).spec().is_err());
        assert_eq!(
            routed("Speakers", "Speakers", false)
                .spec()
                .unwrap()
                .routes
                .len(),
            1
        );
        assert_eq!(
            routed("Speakers", "Game cable", true)
                .spec()
                .unwrap()
                .routes[0]
                .source,
            "Game cable"
        );
        assert!(AudioConfig::default().spec().is_err());
    }

    #[test]
    fn apps_alone_are_enough_to_play_and_go_by_lowercase_name() {
        let mut c = routed("Speakers", "", true);
        c.channel(Channel::Game).apps = vec!["Game.EXE".into()];
        c.channel(Channel::ChatRender).apps = vec!["chat.exe".into()];
        let spec = c.spec().unwrap();
        assert!(spec.routes.is_empty());
        assert_eq!(
            spec.apps.into_iter().collect::<Vec<_>>(),
            [("game.exe".to_string(), Channel::Game)]
        );
    }

    #[test]
    fn tidy_keeps_one_entry_per_channel_in_range() {
        let c = AudioConfig {
            channels: vec![
                ChannelConfig {
                    channel: Channel::Aux,
                    volume: 3.0,
                    eq: Vec::new(),
                    apps: vec!["a.exe".into(), "A.exe".into()],
                    ..ChannelConfig::default()
                },
                ChannelConfig {
                    channel: Channel::ChatCapture,
                    apps: vec!["b.exe".into()],
                    ..ChannelConfig::default()
                },
            ],
            chat_mix: f32::NAN,
            ..AudioConfig::default()
        }
        .tidy();
        assert_eq!(
            c.channels.iter().map(|x| x.channel).collect::<Vec<_>>(),
            Channel::ALL
        );
        assert_eq!(c.channels[3].volume, 1.0);
        assert_eq!(c.channels[3].eq.len(), dsp::MAX_BANDS);
        assert_eq!(c.channels[3].apps, ["a.exe"]);
        assert!(c.channels[4].apps.is_empty());
        assert_eq!(c.chat_mix, 0.0);
    }

    #[test]
    fn the_virtual_mic_runs_only_while_used_unless_told_to_stay() {
        let mut v = Vmic { want: Some(("Microphone".into(), false)), ..Default::default() };
        assert!(!v.used());
        v.heard = Some(Instant::now());
        assert!(v.used());
        v.heard = Instant::now().checked_sub(VMIC_LINGER);
        assert!(!v.used());
        v.always = true;
        assert!(v.used());
        let old: AudioConfig = serde_json::from_str(r#"{"virtual_mic":true}"#).unwrap();
        assert!(old.virtual_mic && old.virtual_mic_always, "stays on unless switched off");
        let c: Change = serde_json::from_str(r#"{"kind":"virtual_mic_always","on":true}"#).unwrap();
        assert!(matches!(c, Change::VirtualMicAlways { on: true }));
    }

    #[test]
    fn the_mic_plays_on_the_output_only_while_monitored() {
        let mut c = routed("Speakers", "Game cable", true);
        let mic = c.channel(Channel::ChatCapture);
        (mic.source, mic.on) = ("Microphone".into(), true);
        assert_eq!(c.spec().unwrap().routes.len(), 1);
        assert_eq!(c.state().monitor, 0.0);
        c.monitor = true;
        c.monitor_volume = 0.3;
        assert_eq!(c.spec().unwrap().routes.len(), 2);
        assert!((c.state().monitor - 0.3).abs() < 1e-6);
    }

    #[test]
    fn mix_sides_keep_known_channels_and_reach_the_gains() {
        let mut c = AudioConfig {
            game_side: vec![
                Channel::Aux,
                Channel::ChatRender,
                Channel::Media,
                Channel::ChatCapture,
            ],
            chat_mix: 1.0,
            ..AudioConfig::default()
        }
        .tidy();
        assert_eq!(c.game_side, [Channel::Media, Channel::Aux]);
        let s = c.state();
        assert!(s.gain(Channel::Media) < 1e-6);
        assert!(
            (s.gain(Channel::Game) - 1.0).abs() < 1e-6,
            "Game left out follows nothing"
        );
        c.game_side = vec![Channel::Game];
        assert!((c.state().gain(Channel::Media) - 1.0).abs() < 1e-6);
        assert_eq!(AudioConfig::default().game_side, [Channel::Game]);
    }

    #[test]
    fn processing_is_cleaned_per_channel() {
        let mut c = AudioConfig::default();
        let p = &mut c.channel(Channel::Media).processing;
        p.denoise.on = true;
        p.limiter.ceiling_db = 40.0;
        c.channel(Channel::ChatCapture).processing.denoise.on = true;
        let c = c.tidy();
        assert!(!c.channels[2].processing.denoise.on);
        assert_eq!(c.channels[2].processing.limiter.ceiling_db, 0.0);
        assert!(c.channels[4].processing.denoise.on);
        let ch: Change = serde_json::from_str(
            r#"{"kind":"processing","channel":null,"processing":{"limiter":{"on":true}}}"#,
        )
        .unwrap();
        assert!(
            matches!(ch, Change::Processing { channel: None, processing } if processing.limiter.on && processing.limiter.ceiling_db == -1.0)
        );
        let ch: Change =
            serde_json::from_str(r#"{"kind":"mix_sides","channels":["game","media"]}"#).unwrap();
        assert!(matches!(ch, Change::MixSides { .. }));
    }

    #[test]
    fn changes_read_from_the_ui() {
        let c: Change = serde_json::from_str(
            r#"{"kind":"eq","channel":"media","enabled":true,"bands":[{"enabled":true,"filter":"LowShelving","frequency":80,"gain_db":3,"q":0.7}]}"#,
        )
        .unwrap();
        assert!(
            matches!(c, Change::Eq { channel: Channel::Media, enabled: true, ref bands } if bands[0].filter == FilterType::LowShelving)
        );
        let c: Change = serde_json::from_str(
            r#"{"kind":"apps","channel":"chatRender","apps":["Discord.exe"]}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Change::Apps {
                channel: Channel::ChatRender,
                apps: vec!["Discord.exe".into()]
            }
        );
    }
}

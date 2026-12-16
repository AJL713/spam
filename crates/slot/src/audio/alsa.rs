use std::ffi::{c_char, c_int, c_long, c_uint, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use libloading::Library;

use super::bt::{self, Route};
use super::jack::{follows_jack, Jack, RouteWatch};
use super::pacer::Pacer;
use super::ring::Ring;
use super::silence::Silence;
use super::sink::{AudioError, AudioSink};
use super::usb::{devices, present_usb_card};

const SND_PCM_STREAM_PLAYBACK: c_int = 0;
const SND_PCM_FORMAT_S16_LE: c_int = 2;
const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;
const CHANNELS: c_uint = 2;

const LATENCY_US: c_uint = 40_000;

const PERIOD_FRAMES: usize = 512;

const RELEASE_AFTER: Duration = Duration::from_secs(3);

const DEVICES: [&str; 4] = ["plug:default", "default", "plughw:0,0", "hw:0,0"];

const USB_CHECK_EVERY: Duration = Duration::from_secs(1);
/// How many failed writes in one period are recovered before the output is reopened.
const MAX_RECOVERIES: u8 = 4;
/// How long an output may take no sound at all before it is reopened.
const STALL_MS: c_int = 2000;
/// `SND_PCM_STATE_RUNNING` in alsa/pcm.h.
const SND_PCM_STATE_RUNNING: c_int = 3;

/// BlueALSA's mixer: one playback control per connected headset.
const BT_MIXER: &str = "bluealsa";

/// Silence played after the headset gives the volume back, while samples that were queued
/// at full scale for it drain away instead of reaching the speaker.
const QUIET_AFTER_HEADSET: Duration = Duration::from_millis(200);

type PcmOpen = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type PcmSetParams =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type PcmWritei = unsafe extern "C" fn(*mut c_void, *const c_void, u64) -> i64;
type PcmWait = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type PcmState = unsafe extern "C" fn(*mut c_void) -> c_int;
type PcmGetParams = unsafe extern "C" fn(*mut c_void, *mut u64, *mut u64) -> c_int;
type PcmRecover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type PcmDrop = unsafe extern "C" fn(*mut c_void) -> c_int;
type PcmClose = unsafe extern "C" fn(*mut c_void) -> c_int;
type StrError = unsafe extern "C" fn(c_int) -> *const c_char;

type MixerOpen = unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int;
type MixerAttach = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
type MixerRegister = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> c_int;
type MixerCall = unsafe extern "C" fn(*mut c_void) -> c_int;
type MixerElem = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type SelemName = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type SelemRange = unsafe extern "C" fn(*mut c_void, *mut c_long, *mut c_long) -> c_int;
type SelemSetVolume = unsafe extern "C" fn(*mut c_void, c_long) -> c_int;
type SelemSetSwitch = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

/// libasound's simple mixer calls, used only to move a Bluetooth headset's volume.
#[derive(Clone, Copy)]
struct MixerFns {
    open: MixerOpen,
    attach: MixerAttach,
    register: MixerRegister,
    load: MixerCall,
    close: MixerCall,
    first: MixerElem,
    next: MixerElem,
    name: SelemName,
    has_volume: MixerCall,
    range: SelemRange,
    set_volume: SelemSetVolume,
    set_switch: SelemSetSwitch,
}

impl MixerFns {
    fn load(lib: &Library) -> Option<Self> {
        macro_rules! get {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes()).ok()?
            };
        }
        unsafe {
            Some(MixerFns {
                open: get!("snd_mixer_open"),
                attach: get!("snd_mixer_attach"),
                register: get!("snd_mixer_selem_register"),
                load: get!("snd_mixer_load"),
                close: get!("snd_mixer_close"),
                first: get!("snd_mixer_first_elem"),
                next: get!("snd_mixer_elem_next"),
                name: get!("snd_mixer_selem_get_name"),
                has_volume: get!("snd_mixer_selem_has_playback_volume"),
                range: get!("snd_mixer_selem_get_playback_volume_range"),
                set_volume: get!("snd_mixer_selem_set_playback_volume_all"),
                set_switch: get!("snd_mixer_selem_set_playback_switch_all"),
            })
        }
    }
}

/// An open BlueALSA mixer. Setting a level there reaches the headset as an absolute volume.
struct HeadsetVolume {
    fns: MixerFns,
    mixer: *mut c_void,
    level: u8,
}

impl HeadsetVolume {
    fn open(fns: MixerFns, level: u8) -> Result<Self, String> {
        let name = CString::new(BT_MIXER).map_err(|e| e.to_string())?;
        let mut mixer: *mut c_void = std::ptr::null_mut();
        if unsafe { (fns.open)(&mut mixer, 0) } < 0 || mixer.is_null() {
            return Err("the mixer did not open".into());
        }
        let mut volume = HeadsetVolume { fns, mixer, level };
        let ready = unsafe {
            (fns.attach)(mixer, name.as_ptr()) >= 0
                && (fns.register)(mixer, std::ptr::null_mut(), std::ptr::null_mut()) >= 0
                && (fns.load)(mixer) >= 0
        };
        match ready && volume.set(level) {
            true => Ok(volume),
            false => Err(format!("{BT_MIXER} has no headset volume control")),
        }
    }

    /// Moves every headset playback control. False when there was none to move.
    fn set(&mut self, level: u8) -> bool {
        let mut moved = false;
        let mut elem = unsafe { (self.fns.first)(self.mixer) };
        while !elem.is_null() {
            let name = unsafe { (self.fns.name)(elem) };
            let ours = !name.is_null()
                && bt::is_playback_control(&unsafe { CStr::from_ptr(name) }.to_string_lossy())
                && unsafe { (self.fns.has_volume)(elem) } > 0;
            if ours {
                let (mut min, mut max): (c_long, c_long) = (0, 0);
                if unsafe { (self.fns.range)(elem, &mut min, &mut max) } >= 0 {
                    let step = bt::mixer_step(level, min, max);
                    moved |= unsafe { (self.fns.set_volume)(elem, step) } >= 0;
                    unsafe { (self.fns.set_switch)(elem, 1) };
                }
            }
            elem = unsafe { (self.fns.next)(elem) };
        }
        if moved {
            self.level = level;
        }
        moved
    }
}

impl Drop for HeadsetVolume {
    fn drop(&mut self) {
        unsafe { (self.fns.close)(self.mixer) };
    }
}

struct Alsa {
    mixer: Option<MixerFns>,
    open: PcmOpen,
    set_params: PcmSetParams,
    writei: PcmWritei,
    wait: Option<PcmWait>,
    state: Option<PcmState>,
    get_params: Option<PcmGetParams>,
    recover: PcmRecover,
    drop: PcmDrop,
    close: PcmClose,
    strerror: StrError,
    _lib: Library,
}

impl Alsa {
    fn load() -> Result<Self, AudioError> {
        let lib = unsafe { Library::new("libasound.so.2") }
            .or_else(|_| unsafe { Library::new("libasound.so") })
            .map_err(|e| AudioError::Device(format!("libasound: {e}")))?;
        macro_rules! get {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes())
                    .map_err(|e| AudioError::Device(format!("{}: {e}", $name)))?
            };
        }
        unsafe {
            Ok(Alsa {
                mixer: MixerFns::load(&lib),
                open: get!("snd_pcm_open"),
                set_params: get!("snd_pcm_set_params"),
                writei: get!("snd_pcm_writei"),
                wait: lib.get(b"snd_pcm_wait\0").ok().map(|f| *f),
                state: lib.get(b"snd_pcm_state\0").ok().map(|f| *f),
                get_params: lib.get(b"snd_pcm_get_params\0").ok().map(|f| *f),
                recover: get!("snd_pcm_recover"),
                drop: get!("snd_pcm_drop"),
                close: get!("snd_pcm_close"),
                strerror: get!("snd_strerror"),
                _lib: lib,
            })
        }
    }

    fn message(&self, err: c_int) -> String {
        let text = unsafe { (self.strerror)(err) };
        match text.is_null() {
            true => format!("error {err}"),
            false => unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned(),
        }
    }

    /// The buffer and period the device chose, for the log.
    fn sizes(&self, pcm: *mut c_void) -> String {
        let Some(get_params) = self.get_params else {
            return String::new();
        };
        let (mut buffer, mut period) = (0u64, 0u64);
        match unsafe { get_params(pcm, &mut buffer, &mut period) } {
            0 => format!(", buffer {buffer} frames, period {period}"),
            _ => String::new(),
        }
    }

    /// Whether the output is playing. One that cannot say is taken to be playing.
    fn running(&self, pcm: *mut c_void) -> bool {
        match self.state {
            Some(state) => (unsafe { state(pcm) }) == SND_PCM_STATE_RUNNING,
            None => true,
        }
    }

    fn open_pcm(
        &self,
        rate: u32,
        usb: Option<u32>,
        headset: Option<&str>,
    ) -> Result<*mut c_void, AudioError> {
        let mut last = AudioError::NoDevice;
        let names = match headset {
            Some(address) => vec![bt::device(address)],
            None => devices(usb, &DEVICES),
        };
        for name in names {
            let Ok(cname) = CString::new(name.as_str()) else {
                continue;
            };
            let mut pcm: *mut c_void = std::ptr::null_mut();
            let err = unsafe { (self.open)(&mut pcm, cname.as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) };
            if err < 0 || pcm.is_null() {
                last = AudioError::Device(format!("{name}: {}", self.message(err)));
                continue;
            }
            let err = unsafe {
                (self.set_params)(
                    pcm,
                    SND_PCM_FORMAT_S16_LE,
                    SND_PCM_ACCESS_RW_INTERLEAVED,
                    CHANNELS,
                    rate,
                    1,
                    LATENCY_US,
                )
            };
            if err < 0 {
                unsafe { (self.close)(pcm) };
                last = AudioError::Config(format!("{name}: {}", self.message(err)));
                continue;
            }
            eprintln!("slot: audio {name} at {rate} Hz{}", self.sizes(pcm));
            return Ok(pcm);
        }
        Err(last)
    }
}

pub struct AlsaSink {
    ring: Arc<Ring>,
    jack: Arc<Jack>,
    device: Option<Device>,
}

struct Device {
    stop: Arc<AtomicBool>,
    join: JoinHandle<()>,
}

impl AlsaSink {
    pub fn new() -> Self {
        AlsaSink {
            ring: Arc::new(Ring::new(0)),
            jack: Arc::new(Jack::default()),
            device: None,
        }
    }
}

impl Default for AlsaSink {
    fn default() -> Self {
        AlsaSink::new()
    }
}

impl Drop for AlsaSink {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioSink for AlsaSink {
    fn open(&mut self, sample_rate: u32) -> Result<(), AudioError> {
        self.close();
        let ring = self.ring.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let jack = self.jack.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("slot-audio".into())
            .spawn(move || match play(&ring, sample_rate) {
                Ok(mut device) => {
                    let _ = ready_tx.send(Ok(()));
                    device.run(&ring, &flag, &jack);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(|e| AudioError::Device(e.to_string()))?;
        match ready_rx.recv() {
            Ok(Ok(())) => {
                self.device = Some(Device { stop, join });
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => {
                let _ = join.join();
                Err(AudioError::Device("output thread stopped".into()))
            }
        }
    }

    fn ring(&self) -> Arc<Ring> {
        self.ring.clone()
    }

    fn close(&mut self) {
        if let Some(d) = self.device.take() {
            d.stop.store(true, Ordering::Relaxed);
            let _ = d.join.join();
        }
    }

    fn hold_open(&self, held: bool) {
        self.jack.set(held);
    }
}

struct Playback {
    alsa: Alsa,
    pcm: Option<*mut c_void>,
    rate: u32,
    failing: bool,
    follow_jack: bool,
    usb: Option<u32>,
    bt: Route,
    bt_route: std::path::PathBuf,
    bt_volume: std::path::PathBuf,
    /// Open while the headset has the volume.
    volume: Option<HeadsetVolume>,
    volume_refused: bool,
    quiet_until: Option<Instant>,
    /// The last write gave up on an output that took no sound.
    stalled: bool,
}

fn play(ring: &Arc<Ring>, sample_rate: u32) -> Result<Playback, AudioError> {
    let alsa = Alsa::load()?;
    ring.reopen(sample_rate);
    Ok(Playback {
        alsa,
        pcm: None,
        rate: sample_rate,
        failing: false,
        follow_jack: follows_jack(std::env::var("IS_DSOS").ok().as_deref()),
        usb: present_usb_card(),
        bt: Route::default(),
        bt_volume: bt::volume_file(&bt::route_file()),
        bt_route: bt::route_file(),
        volume: None,
        volume_refused: false,
        quiet_until: None,
        stalled: false,
    })
}

impl Playback {
    fn run(&mut self, ring: &Ring, stop: &AtomicBool, jack: &Jack) {
        let mut buf = vec![0i16; PERIOD_FRAMES * CHANNELS as usize];
        let span = Duration::from_secs_f64(PERIOD_FRAMES as f64 / self.rate as f64);
        let mut silence = Silence::quiet(RELEASE_AFTER);
        let mut pace = Pacer::new(span);
        let mut route = RouteWatch::new(std::env::var("ALSA_CONFIG_PATH").ok().as_deref());
        let mut usb_checked = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            ring.fill(&mut buf);
            match self.quiet_until {
                Some(until) if Instant::now() < until => buf.fill(0),
                Some(_) => self.quiet_until = None,
                None => {}
            }
            self.follow_volume(ring);
            // A headset takes about a second to start playing, which swallows a menu click,
            // so its stream stays open through silence, as it does for a plugged jack.
            let hold = silence.hear(&buf, span) || ring.awake() || self.bt.headset().is_some();
            let rerouted = self.follow_jack && route.changed();
            if rerouted && self.pcm.is_some() {
                self.release();
                eprintln!("slot: audio released to follow the new audio route");
            }
            if usb_checked.elapsed() >= USB_CHECK_EVERY {
                usb_checked = Instant::now();
                let usb = present_usb_card();
                if usb != self.usb {
                    match usb {
                        Some(n) => eprintln!("slot: audio moved to USB audio card {n}"),
                        None => eprintln!("slot: audio moved off USB audio"),
                    }
                    self.usb = usb;
                    self.release();
                    self.failing = false;
                }
                if self.bt.see(bt::connected_headset(&self.bt_route)) {
                    match self.bt.headset() {
                        Some(address) => {
                            eprintln!("slot: audio moved to Bluetooth headset {address}")
                        }
                        None => eprintln!("slot: audio moved off Bluetooth"),
                    }
                    self.volume_back(ring);
                    self.volume_refused = false;
                    self.release();
                    self.failing = false;
                }
                self.offer_volume(ring);
            }
            match (self.pcm, hold) {
                (Some(_), false) if !jack.plugged() => {
                    self.release();
                    eprintln!("slot: audio released after silence");
                }
                (None, true) => match self.alsa.open_pcm(self.rate, self.usb, self.bt.headset()) {
                    Ok(pcm) => {
                        eprintln!("slot: audio reopened at {:.1} ms", crate::boot_time::ms());
                        self.pcm = Some(pcm);
                        self.failing = false;
                        self.bt.opened();
                    }
                    Err(e) => {
                        if self.bt.failed() {
                            self.volume_back(ring);
                            eprintln!("slot: audio: {e}, Bluetooth headset left alone");
                            self.failing = false;
                        } else if !self.failing {
                            eprintln!("slot: audio: {e}, retrying");
                            self.failing = true;
                        }
                    }
                },
                _ => {}
            }
            match self.pcm {
                Some(pcm) => {
                    pace.reset();
                    if !self.write(pcm, &buf, ring) {
                        let stalled = std::mem::take(&mut self.stalled);
                        if self.usb.is_none() && self.bt.headset().is_none() && !stalled {
                            return;
                        }
                        if self.bt.failed() {
                            self.volume_back(ring);
                        }
                        self.release();
                    }
                }
                None => std::thread::sleep(pace.wait(Instant::now())),
            }
        }
    }

    /// Gives the headset the volume once btaudio.sh says it takes one and it is playing.
    fn offer_volume(&mut self, ring: &Ring) {
        let takes = self.bt.headset().is_some() && bt::headset_takes_volume(&self.bt_volume);
        if !takes {
            self.volume_back(ring);
            return;
        }
        if self.volume.is_some() || self.pcm.is_none() {
            return;
        }
        let opened = match self.alsa.mixer {
            Some(fns) => HeadsetVolume::open(fns, bt::wanted_volume()),
            None => Err("libasound has no mixer".into()),
        };
        match opened {
            Ok(volume) => {
                eprintln!("slot: audio volume handed to the Bluetooth headset");
                self.volume = Some(volume);
                self.volume_refused = false;
                bt::set_headset_volume(true);
            }
            Err(e) if !self.volume_refused => {
                eprintln!("slot: audio: {e}, keeping the volume here");
                self.volume_refused = true;
            }
            Err(_) => {}
        }
    }

    /// Passes a volume change on to the headset.
    fn follow_volume(&mut self, ring: &Ring) {
        let level = bt::wanted_volume();
        let lost = match &mut self.volume {
            Some(volume) if volume.level != level => !volume.set(level),
            _ => false,
        };
        if lost {
            eprintln!("slot: audio: the headset stopped taking a volume");
            self.volume_back(ring);
            self.volume_refused = true;
        }
    }

    /// Takes the volume back. Samples already queued are at full scale, so they are
    /// dropped and a moment of silence covers any that are still on their way.
    fn volume_back(&mut self, ring: &Ring) {
        if self.volume.take().is_none() {
            return;
        }
        bt::set_headset_volume(false);
        ring.hush();
        self.quiet_until = Some(Instant::now() + QUIET_AFTER_HEADSET);
        eprintln!("slot: audio volume taken back from the Bluetooth headset");
    }

    fn write(&mut self, pcm: *mut c_void, buf: &[i16], ring: &Ring) -> bool {
        let mut written = 0;
        // An output that is gone, such as a headset whose BlueALSA stopped for deep sleep,
        // can fail every write and still "recover". Without a limit this loop never ends
        // and no sound reaches the speaker either.
        let mut recovered = 0;
        while written < PERIOD_FRAMES {
            let at = written * CHANNELS as usize;
            // On the device the speaker has stopped taking sound after a deep sleep, and a
            // write then blocks for good: no sound, no move to a headset, a slow power-off.
            // So the output is asked first, and one that stays full is reopened.
            // Only a playing output is asked. One that has not started yet only starts
            // once its buffer is full, and with a 1920-frame buffer, 480-frame periods and
            // 512-frame writes it never reaches full while waiting for a whole period, so
            // asking it first stalled the speaker every time it opened.
            let playing = self.alsa.running(pcm);
            if let (Some(wait), true) = (self.alsa.wait, playing) {
                if unsafe { wait(pcm, STALL_MS) } == 0 {
                    eprintln!("slot: audio: the output stopped taking sound, reopening it");
                    self.stalled = true;
                    return false;
                }
            }
            let frames = unsafe {
                (self.alsa.writei)(
                    pcm,
                    buf[at..].as_ptr() as *const c_void,
                    (PERIOD_FRAMES - written) as u64,
                )
            };
            if frames < 0 {
                ring.note_xrun();
                let err = unsafe { (self.alsa.recover)(pcm, frames as c_int, 1) };
                if err < 0 {
                    eprintln!("slot: audio: {}", self.alsa.message(err));
                    return false;
                }
                recovered += 1;
                let leaves = self.usb.is_some() || self.bt.headset().is_some();
                if leaves && recovered > MAX_RECOVERIES {
                    eprintln!("slot: audio: the output keeps failing, reopening it");
                    return false;
                }
                continue;
            }
            written += frames as usize;
        }
        true
    }

    fn release(&mut self) {
        if let Some(pcm) = self.pcm.take() {
            unsafe {
                (self.alsa.drop)(pcm);
                (self.alsa.close)(pcm);
            }
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if self.volume.take().is_some() {
            bt::set_headset_volume(false);
        }
        self.release();
    }
}

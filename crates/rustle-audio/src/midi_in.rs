//! Cross-platform hardware MIDI keyboard & controller input (Linux ALSA, macOS CoreMIDI, Windows WinMM).

use std::sync::mpsc::{self, Receiver};
#[cfg(target_os = "linux")]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn { pitch: u8, velocity: u8 },
    NoteOff { pitch: u8 },
    Sustain { down: bool },
    ModWheel { value: u8 },
    PitchBend { value: i16 },
}

/// Decode a standard 3-byte MIDI Channel Voice message (`NoteOn` / `NoteOff` / CC64 / CC1 / PitchBend).
pub fn parse_midi_message(bytes: &[u8]) -> Option<MidiEvent> {
    if bytes.len() < 3 {
        return None;
    }
    let status = bytes[0] & 0xF0;
    let d1 = bytes[1].min(127);
    let d2 = bytes[2].min(127);
    match status {
        0x90 if d2 > 0 => Some(MidiEvent::NoteOn {
            pitch: d1.clamp(24, 96),
            velocity: d2,
        }),
        0x90 | 0x80 => Some(MidiEvent::NoteOff {
            pitch: d1.clamp(24, 96),
        }),
        0xB0 => match d1 {
            64 => Some(MidiEvent::Sustain { down: d2 >= 64 }),
            1 => Some(MidiEvent::ModWheel { value: d2 }),
            _ => None,
        },
        0xE0 => {
            let raw = (((bytes[2] & 0x7F) as u16) << 7) | ((bytes[1] & 0x7F) as u16);
            Some(MidiEvent::PitchBend {
                value: raw as i16 - 8192,
            })
        }
        _ => None,
    }
}

pub struct MidiInputManager {
    selected: Option<String>,
    rx: Option<Receiver<MidiEvent>>,
    #[cfg(target_os = "linux")]
    stop_flag: Option<Arc<AtomicBool>>,
    #[cfg(target_os = "macos")]
    mac_handle: Option<mac_midi::MacMidiHandle>,
    #[cfg(target_os = "windows")]
    win_handle: Option<win_midi::WinMidiHandle>,
}

impl Default for MidiInputManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MidiInputManager {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

impl MidiInputManager {
    pub fn new() -> Self {
        Self {
            selected: None,
            rx: None,
            #[cfg(target_os = "linux")]
            stop_flag: None,
            #[cfg(target_os = "macos")]
            mac_handle: None,
            #[cfg(target_os = "windows")]
            win_handle: None,
        }
    }

    fn stop_worker(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        #[cfg(target_os = "macos")]
        {
            self.mac_handle = None;
        }
        #[cfg(target_os = "windows")]
        {
            self.win_handle = None;
        }
        self.rx = None;
    }

    pub fn selected_port(&self) -> Option<String> {
        self.selected.clone()
    }

    pub fn poll_events(&mut self) -> Vec<MidiEvent> {
        let Some(rx) = &self.rx else {
            return Vec::new();
        };
        let mut out = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            out.push(ev);
        }
        out
    }

    #[cfg(target_os = "linux")]
    pub fn list_ports(&self) -> Vec<String> {
        let Ok(seq) = alsa::seq::Seq::open(None, Some(alsa::Direction::Capture), false) else {
            return Vec::new();
        };
        let mut ports = Vec::new();
        for cinfo in alsa::seq::ClientIter::new(&seq) {
            let cid = cinfo.get_client();
            let cname = cinfo.get_name().unwrap_or("MIDI").to_string();
            for pinfo in alsa::seq::PortIter::new(&seq, cid) {
                let caps = pinfo.get_capability();
                let needed = alsa::seq::PortCap::READ | alsa::seq::PortCap::SUBS_READ;
                if caps.contains(needed) && !cname.eq_ignore_ascii_case("System") {
                    let pname = pinfo.get_name().unwrap_or("Port");
                    let full = if cname == pname {
                        cname.clone()
                    } else {
                        format!("{cname}: {pname}")
                    };
                    ports.push(full);
                }
            }
        }
        ports
    }

    #[cfg(target_os = "linux")]
    pub fn select_port(&mut self, name: Option<&str>) -> Result<(), String> {
        self.stop_worker();
        self.selected = None;
        let Some(target) = name else {
            return Ok(());
        };

        let seq = alsa::seq::Seq::open(None, Some(alsa::Direction::Capture), true)
            .map_err(|e| format!("Could not open ALSA MIDI sequencer: {e}"))?;
        let cname = c"Rustle MIDI In";
        let _ = seq.set_client_name(cname);

        let mut found_addr = None;
        for cinfo in alsa::seq::ClientIter::new(&seq) {
            let cid = cinfo.get_client();
            let client_name = cinfo.get_name().unwrap_or("MIDI").to_string();
            for pinfo in alsa::seq::PortIter::new(&seq, cid) {
                let caps = pinfo.get_capability();
                let needed = alsa::seq::PortCap::READ | alsa::seq::PortCap::SUBS_READ;
                if caps.contains(needed) && !client_name.eq_ignore_ascii_case("System") {
                    let pname = pinfo.get_name().unwrap_or("Port");
                    let full = if client_name == pname {
                        client_name.clone()
                    } else {
                        format!("{client_name}: {pname}")
                    };
                    if full == target {
                        found_addr = Some(pinfo.addr());
                        break;
                    }
                }
            }
            if found_addr.is_some() {
                break;
            }
        }

        let Some(sender_addr) = found_addr else {
            return Err(format!("MIDI device \"{target}\" is no longer connected."));
        };

        let local_port = seq
            .create_simple_port(
                c"In",
                alsa::seq::PortCap::WRITE | alsa::seq::PortCap::SUBS_WRITE,
                alsa::seq::PortType::MIDI_GENERIC | alsa::seq::PortType::APPLICATION,
            )
            .map_err(|e| format!("Could not create MIDI input port: {e}"))?;
        let dest_addr = alsa::seq::Addr {
            client: seq.client_id().unwrap_or(0),
            port: local_port,
        };

        let sub = alsa::seq::PortSubscribe::empty()
            .map_err(|e| format!("Could not prepare MIDI subscription: {e}"))?;
        sub.set_sender(sender_addr);
        sub.set_dest(dest_addr);
        seq.subscribe_port(&sub)
            .map_err(|e| format!("Could not connect to MIDI device: {e}"))?;

        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();

        std::thread::Builder::new()
            .name("rustle-midi-in".into())
            .spawn(move || {
                let mut input = seq.input();
                while !stop_clone.load(Ordering::Relaxed) {
                    match input.event_input_pending(true) {
                        Ok(n) if n > 0 => {
                            while let Ok(ev) = input.event_input() {
                                match ev.get_type() {
                                    alsa::seq::EventType::Noteon => {
                                        if let Some(d) = ev.get_data::<alsa::seq::EvNote>() {
                                            let pitch = d.note.clamp(24, 96);
                                            let mapped = if d.velocity > 0 {
                                                MidiEvent::NoteOn {
                                                    pitch,
                                                    velocity: d.velocity.min(127),
                                                }
                                            } else {
                                                MidiEvent::NoteOff { pitch }
                                            };
                                            let _ = tx.send(mapped);
                                        }
                                    }
                                    alsa::seq::EventType::Noteoff => {
                                        if let Some(d) = ev.get_data::<alsa::seq::EvNote>() {
                                            let _ = tx.send(MidiEvent::NoteOff {
                                                pitch: d.note.clamp(24, 96),
                                            });
                                        }
                                    }
                                    alsa::seq::EventType::Controller => {
                                        if let Some(c) = ev.get_data::<alsa::seq::EvCtrl>() {
                                            match c.param {
                                                64 => {
                                                    let _ = tx.send(MidiEvent::Sustain {
                                                        down: c.value >= 64,
                                                    });
                                                }
                                                1 => {
                                                    let _ = tx.send(MidiEvent::ModWheel {
                                                        value: c.value.clamp(0, 127) as u8,
                                                    });
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                    alsa::seq::EventType::Pitchbend => {
                                        if let Some(c) = ev.get_data::<alsa::seq::EvCtrl>() {
                                            let _ = tx.send(MidiEvent::PitchBend {
                                                value: c.value.clamp(-8192, 8191) as i16,
                                            });
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        _ => std::thread::sleep(std::time::Duration::from_millis(12)),
                    }
                }
            })
            .map_err(|e| format!("Could not start MIDI listener: {e}"))?;

        self.selected = Some(target.to_string());
        self.rx = Some(rx);
        self.stop_flag = Some(stop);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub fn list_ports(&self) -> Vec<String> {
        mac_midi::list_sources()
    }

    #[cfg(target_os = "macos")]
    pub fn select_port(&mut self, name: Option<&str>) -> Result<(), String> {
        self.stop_worker();
        self.selected = None;
        let Some(target) = name else {
            return Ok(());
        };
        let (tx, rx) = mpsc::channel();
        let handle = mac_midi::open_source(target, tx)?;
        self.mac_handle = Some(handle);
        self.rx = Some(rx);
        self.selected = Some(target.to_string());
        Ok(())
    }

    #[cfg(target_os = "windows")]
    pub fn list_ports(&self) -> Vec<String> {
        win_midi::list_devices()
    }

    #[cfg(target_os = "windows")]
    pub fn select_port(&mut self, name: Option<&str>) -> Result<(), String> {
        self.stop_worker();
        self.selected = None;
        let Some(target) = name else {
            return Ok(());
        };
        let (tx, rx) = mpsc::channel();
        let handle = win_midi::open_device(target, tx)?;
        self.win_handle = Some(handle);
        self.rx = Some(rx);
        self.selected = Some(target.to_string());
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    pub fn list_ports(&self) -> Vec<String> {
        Vec::new()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    pub fn select_port(&mut self, name: Option<&str>) -> Result<(), String> {
        self.stop_worker();
        self.selected = None;
        if name.is_some() {
            return Err("Hardware MIDI input is not available on this platform.".to_string());
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod mac_midi {
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;
    use std::sync::mpsc::Sender;

    use super::{MidiEvent, parse_midi_message};

    type OSStatus = i32;
    type MIDIClientRef = u32;
    type MIDIPortRef = u32;
    type MIDIEndpointRef = u32;
    type CFStringRef = *const c_void;

    #[repr(C)]
    struct MIDIPacket {
        time_stamp: u64,
        length: u16,
        data: [u8; 256],
    }

    #[repr(C)]
    struct MIDIPacketList {
        num_packets: u32,
        packet: [MIDIPacket; 1],
    }

    type MIDIReadProc = extern "C" fn(
        pktlist: *const MIDIPacketList,
        read_proc_refcon: *mut c_void,
        src_conn_refcon: *mut c_void,
    );

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> CFStringRef;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreMIDI", kind = "framework")]
    unsafe extern "C" {
        fn MIDIClientCreate(
            name: CFStringRef,
            notify_proc: *const c_void,
            notify_refcon: *mut c_void,
            out_client: *mut MIDIClientRef,
        ) -> OSStatus;
        fn MIDIClientDispose(client: MIDIClientRef) -> OSStatus;
        fn MIDIInputPortCreate(
            client: MIDIClientRef,
            port_name: CFStringRef,
            read_proc: MIDIReadProc,
            refcon: *mut c_void,
            out_port: *mut MIDIPortRef,
        ) -> OSStatus;
        fn MIDIPortDispose(port: MIDIPortRef) -> OSStatus;
        fn MIDIPortConnectSource(
            port: MIDIPortRef,
            source: MIDIEndpointRef,
            conn_refcon: *mut c_void,
        ) -> OSStatus;
        fn MIDIPortDisconnectSource(port: MIDIPortRef, source: MIDIEndpointRef) -> OSStatus;
        fn MIDIGetNumberOfSources() -> usize;
        fn MIDIGetSource(source_index: usize) -> MIDIEndpointRef;
        fn MIDIObjectGetStringProperty(
            obj: u32,
            property_id: CFStringRef,
            str_out: *mut CFStringRef,
        ) -> OSStatus;
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    fn cf_string(s: &CStr) -> CFStringRef {
        unsafe { CFStringCreateWithCString(ptr::null(), s.as_ptr(), K_CF_STRING_ENCODING_UTF8) }
    }

    fn endpoint_name(ep: MIDIEndpointRef) -> Option<String> {
        let key = cf_string(c"displayName");
        if key.is_null() {
            return None;
        }
        let mut out_ref: CFStringRef = ptr::null();
        let st = unsafe { MIDIObjectGetStringProperty(ep, key, &mut out_ref) };
        unsafe { CFRelease(key) };
        if st != 0 || out_ref.is_null() {
            return None;
        }
        let mut buf = [0i8; 256];
        let ok = unsafe {
            CFStringGetCString(
                out_ref,
                buf.as_mut_ptr() as *mut c_char,
                buf.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
            )
        };
        unsafe { CFRelease(out_ref) };
        if ok != 0 {
            let name = unsafe { CStr::from_ptr(buf.as_ptr() as *const c_char) }
                .to_string_lossy()
                .into_owned();
            Some(name)
        } else {
            None
        }
    }

    pub fn list_sources() -> Vec<String> {
        let count = unsafe { MIDIGetNumberOfSources() };
        let mut out = Vec::new();
        for i in 0..count {
            let ep = unsafe { MIDIGetSource(i) };
            if ep != 0 {
                out.push(endpoint_name(ep).unwrap_or_else(|| format!("MIDI Source {}", i + 1)));
            }
        }
        out
    }

    pub struct MacMidiHandle {
        client: MIDIClientRef,
        port: MIDIPortRef,
        source: MIDIEndpointRef,
        tx_ptr: *mut Sender<MidiEvent>,
    }

    unsafe impl Send for MacMidiHandle {}

    impl Drop for MacMidiHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = MIDIPortDisconnectSource(self.port, self.source);
                let _ = MIDIPortDispose(self.port);
                let _ = MIDIClientDispose(self.client);
                if !self.tx_ptr.is_null() {
                    drop(Box::from_raw(self.tx_ptr));
                }
            }
        }
    }

    extern "C" fn midi_read_proc(
        pktlist: *const MIDIPacketList,
        refcon: *mut c_void,
        _src_conn_refcon: *mut c_void,
    ) {
        if pktlist.is_null() || refcon.is_null() {
            return;
        }
        let tx = unsafe { &*(refcon as *const Sender<MidiEvent>) };
        let count = unsafe { (*pktlist).num_packets };
        let mut pkt_ptr = unsafe { (*pktlist).packet.as_ptr() };
        for _ in 0..count {
            let pkt = unsafe { &*pkt_ptr };
            let len = (pkt.length as usize).min(pkt.data.len());
            let mut off = 0usize;
            while off + 3 <= len {
                let status = pkt.data[off];
                if (status & 0x80) != 0 {
                    if let Some(ev) = parse_midi_message(&pkt.data[off..off + 3]) {
                        let _ = tx.send(ev);
                    }
                    off += 3;
                } else {
                    off += 1;
                }
            }
            let next_raw = unsafe { pkt.data.as_ptr().add(pkt.length as usize) as usize };
            #[cfg(target_arch = "aarch64")]
            let next_aligned = (next_raw + 3) & !3;
            #[cfg(not(target_arch = "aarch64"))]
            let next_aligned = next_raw;
            pkt_ptr = next_aligned as *const MIDIPacket;
        }
    }

    pub fn open_source(target: &str, tx: Sender<MidiEvent>) -> Result<MacMidiHandle, String> {
        let count = unsafe { MIDIGetNumberOfSources() };
        let mut matched = None;
        for i in 0..count {
            let ep = unsafe { MIDIGetSource(i) };
            if ep != 0 {
                let name = endpoint_name(ep).unwrap_or_else(|| format!("MIDI Source {}", i + 1));
                if name == target {
                    matched = Some(ep);
                    break;
                }
            }
        }
        let Some(source) = matched else {
            return Err(format!("MIDI device \"{target}\" is no longer connected."));
        };

        let cname = cf_string(c"Rustle MIDI Client");
        let pname = cf_string(c"Rustle In");
        let mut client: MIDIClientRef = 0;
        let st1 = unsafe { MIDIClientCreate(cname, ptr::null(), ptr::null_mut(), &mut client) };
        unsafe { CFRelease(cname) };
        if st1 != 0 {
            unsafe { CFRelease(pname) };
            return Err(format!("Could not create CoreMIDI client (status {st1})."));
        }

        let tx_ptr = Box::into_raw(Box::new(tx));
        let mut port: MIDIPortRef = 0;
        let st2 = unsafe {
            MIDIInputPortCreate(client, pname, midi_read_proc, tx_ptr as *mut c_void, &mut port)
        };
        unsafe { CFRelease(pname) };
        if st2 != 0 {
            unsafe {
                let _ = MIDIClientDispose(client);
                drop(Box::from_raw(tx_ptr));
            }
            return Err(format!("Could not create CoreMIDI port (status {st2})."));
        }

        let st3 = unsafe { MIDIPortConnectSource(port, source, ptr::null_mut()) };
        if st3 != 0 {
            unsafe {
                let _ = MIDIPortDispose(port);
                let _ = MIDIClientDispose(client);
                drop(Box::from_raw(tx_ptr));
            }
            return Err(format!("Could not connect CoreMIDI device \"{target}\" (status {st3})."));
        }

        Ok(MacMidiHandle {
            client,
            port,
            source,
            tx_ptr,
        })
    }
}

#[cfg(target_os = "windows")]
mod win_midi {
    use std::sync::mpsc::Sender;

    use super::{MidiEvent, parse_midi_message};

    const CALLBACK_FUNCTION: u32 = 0x0003_0000;
    const MIM_DATA: u32 = 0x03C3;

    #[repr(C)]
    struct MidiInCapsW {
        mid: u16,
        pid: u16,
        driver_version: u32,
        sz_pname: [u16; 32],
        dw_support: u32,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn midiInGetNumDevs() -> u32;
        fn midiInGetDevCapsW(device_id: usize, caps: *mut MidiInCapsW, size: u32) -> u32;
        fn midiInOpen(
            phmi: *mut isize,
            device_id: u32,
            callback: usize,
            instance: usize,
            flags: u32,
        ) -> u32;
        fn midiInStart(hmi: isize) -> u32;
        fn midiInStop(hmi: isize) -> u32;
        fn midiInReset(hmi: isize) -> u32;
        fn midiInClose(hmi: isize) -> u32;
    }

    fn dev_name(idx: u32) -> Option<String> {
        let mut caps = MidiInCapsW {
            mid: 0,
            pid: 0,
            driver_version: 0,
            sz_pname: [0; 32],
            dw_support: 0,
        };
        let r = unsafe {
            midiInGetDevCapsW(
                idx as usize,
                &mut caps,
                std::mem::size_of::<MidiInCapsW>() as u32,
            )
        };
        if r != 0 {
            return None;
        }
        let end = caps.sz_pname.iter().position(|&c| c == 0).unwrap_or(32);
        Some(String::from_utf16_lossy(&caps.sz_pname[..end]))
    }

    pub fn list_devices() -> Vec<String> {
        let count = unsafe { midiInGetNumDevs() };
        (0..count).filter_map(dev_name).collect()
    }

    pub struct WinMidiHandle {
        hmi: isize,
        tx_ptr: *mut Sender<MidiEvent>,
    }

    unsafe impl Send for WinMidiHandle {}

    impl Drop for WinMidiHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = midiInStop(self.hmi);
                let _ = midiInReset(self.hmi);
                let _ = midiInClose(self.hmi);
                if !self.tx_ptr.is_null() {
                    drop(Box::from_raw(self.tx_ptr));
                }
            }
        }
    }

    extern "system" fn winmm_callback(
        _hmi: isize,
        msg: u32,
        instance: usize,
        param1: usize,
        _param2: usize,
    ) {
        if msg == MIM_DATA && instance != 0 {
            let tx = unsafe { &*(instance as *const Sender<MidiEvent>) };
            let raw = [
                (param1 & 0xFF) as u8,
                ((param1 >> 8) & 0xFF) as u8,
                ((param1 >> 16) & 0xFF) as u8,
            ];
            if let Some(ev) = parse_midi_message(&raw) {
                let _ = tx.send(ev);
            }
        }
    }

    pub fn open_device(target: &str, tx: Sender<MidiEvent>) -> Result<WinMidiHandle, String> {
        let count = unsafe { midiInGetNumDevs() };
        let found = (0..count).find(|&i| dev_name(i).as_deref() == Some(target));
        let Some(dev_id) = found else {
            return Err(format!("MIDI device \"{target}\" is no longer connected."));
        };

        let tx_ptr = Box::into_raw(Box::new(tx));
        let mut hmi: isize = 0;
        let open_res = unsafe {
            midiInOpen(
                &mut hmi,
                dev_id,
                winmm_callback as *const () as usize,
                tx_ptr as usize,
                CALLBACK_FUNCTION,
            )
        };
        if open_res != 0 {
            unsafe {
                drop(Box::from_raw(tx_ptr));
            }
            return Err(format!("Could not open Windows MIDI input (code {open_res})."));
        }

        let start_res = unsafe { midiInStart(hmi) };
        if start_res != 0 {
            unsafe {
                let _ = midiInClose(hmi);
                drop(Box::from_raw(tx_ptr));
            }
            return Err(format!("Could not start Windows MIDI input (code {start_res})."));
        }

        Ok(WinMidiHandle { hmi, tx_ptr })
    }
}

//! PC-Ton von einem bestimmten Lautsprecher.
//! Ein Gerät komplett mitzuschneiden brächte auch Discord und MicTool selbst mit. Deshalb sucht ein eigener
//! Thread, welche Programme auf dem Gerät spielen, und schneidet jedes davon einzeln mit.

use crate::apps;
use crate::core::com_init;
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use wasapi::{AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, SampleType, SessionState, StreamMode, WasapiError, WaveFormat};

const EVERY: Duration = Duration::from_millis(300);
/// Ein Block von Windows. Weiter hängt keine laufende Aufnahme hinter einer anderen her.
const BLOCK: usize = 480;

enum Msg {
    Open(u32, AudioClient, AudioCaptureClient),
    Close(u32),
}

struct Tap {
    pid: u32,
    client: AudioClient,
    cap: AudioCaptureClient,
    queue: VecDeque<f32>,
}

/// Programme, die auf dem Gerät spielen. Eine Pause zählt mit, solange sie nicht woanders spielen,
/// so fehlt nach dem Weiterspielen nichts vom Anfang.
fn players(dev: &str) -> Result<HashSet<u32>, WasapiError> {
    let (mut here, mut paused, mut elsewhere) = (HashSet::new(), HashSet::new(), HashSet::new());
    let all = DeviceEnumerator::new()?.get_device_collection(Direction::Render)?;
    for i in 0..all.get_nbr_devices()? {
        let Ok(d) = all.get_device_at_index(i) else { continue };
        let this = d.get_id().is_ok_and(|id| id == dev);
        let Ok(sessions) = d.get_iaudiosessionmanager().and_then(|m| m.get_audiosessionenumerator()) else { continue };
        for s in sessions.into_iter().flatten() {
            let (Ok(state), Ok(pid)) = (s.get_state(), s.get_process_id()) else { continue };
            match (state, this) {
                (SessionState::Active, true) => here.insert(pid),
                (SessionState::Inactive, true) => paused.insert(pid),
                (SessionState::Active, false) => elsewhere.insert(pid),
                _ => false,
            };
        }
    }
    here.extend(paused.difference(&elsewhere));
    here.remove(&0); // Systemklänge
    Ok(here)
}

fn open(pid: u32) -> Result<(AudioClient, AudioCaptureClient), WasapiError> {
    let mut client = AudioClient::new_application_loopback_client(pid, true).join()?;
    let fmt = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    client.initialize_client(&fmt, Direction::Capture, StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 1_000_000 }, None)?;
    let cap = client.get_audiocaptureclient()?;
    client.start_stream()?;
    Ok((client, cap))
}

/// Sucht laufend nach Programmen und öffnet sie hier, damit die Aufnahme dabei nicht stockt
fn search(dev: &str, skip_chat: bool, stop: &AtomicBool, tx: &Sender<Msg>) {
    com_init();
    let mut known = HashSet::new();
    let mut next = Instant::now();
    while !stop.load(Relaxed) {
        if Instant::now() < next {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        next = Instant::now() + EVERY;
        let Ok(found) = players(dev) else { continue };
        let want = apps::to_record(&found, skip_chat);
        known.retain(|pid| want.contains(pid) || tx.send(Msg::Close(*pid)).is_err());
        for pid in want {
            if !known.contains(&pid) && let Ok((client, cap)) = open(pid) {
                known.insert(pid);
                let _ = tx.send(Msg::Open(pid, client, cap));
            }
        }
    }
}

/// So viele Samples lassen sich jetzt mischen. Wer nichts mehr liefert, hält die anderen höchstens einen Block auf.
fn ready(queues: impl Iterator<Item = usize>) -> usize {
    let (min, max) = queues.fold((usize::MAX, 0), |(a, b), n| (a.min(n), b.max(n)));
    min.min(max).max(max.saturating_sub(BLOCK))
}

/// Läuft, bis `stop` gesetzt ist, und reicht den gemischten Ton blockweise an `out` weiter
pub fn record(dev: &str, skip_chat: bool, stop: &AtomicBool, mono: impl Fn(&[u8]) -> f32, mut out: impl FnMut(&mut [f32])) -> Result<(), WasapiError> {
    // Gibt es das Gerät noch?
    DeviceEnumerator::new()?.get_device(dev)?;
    let (tx, rx) = unbounded();
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| search(dev, skip_chat, &done, &tx));
        mix(&rx, stop, mono, &mut out);
        done.store(true, Relaxed);
    });
    Ok(())
}

fn mix(rx: &Receiver<Msg>, stop: &AtomicBool, mono: impl Fn(&[u8]) -> f32, out: &mut impl FnMut(&mut [f32])) {
    let mut taps: Vec<Tap> = vec![];
    let mut bytes = vec![0u8; 4800 * 8];
    let mut buf: Vec<f32> = Vec::with_capacity(9600);
    let mut last = Instant::now();
    while !stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(4));
        for m in rx.try_iter() {
            match m {
                Msg::Open(pid, client, cap) => taps.push(Tap { pid, client, cap, queue: VecDeque::with_capacity(9600) }),
                Msg::Close(pid) => taps.retain(|t| t.pid != pid),
            }
        }
        for t in &mut taps {
            while let Ok(Some(n)) = t.cap.get_next_packet_size() {
                if n == 0 {
                    break;
                }
                if bytes.len() < n as usize * 8 {
                    bytes.resize(n as usize * 8, 0);
                }
                let Ok((got, info)) = t.cap.read_from_device(&mut bytes) else { break };
                if got == 0 {
                    break;
                }
                t.queue.extend(bytes[..got as usize * 8].chunks_exact(8).map(|f| if info.flags.silent { 0.0 } else { mono(f) }));
            }
        }
        let mut n = ready(taps.iter().map(|t| t.queue.len()));
        // Spielt gerade nichts, läuft Stille weiter, sonst blieben Effekte und Anzeige stehen
        if n == 0 && last.elapsed() > Duration::from_millis(40) {
            n = (last.elapsed().as_secs_f32() * 48_000.0).min(9600.0) as usize;
        }
        if n > 0 {
            last = Instant::now();
            buf.clear();
            buf.resize(n, 0.0);
            for t in &mut taps {
                let k = n.min(t.queue.len());
                buf.iter_mut().zip(t.queue.drain(..k)).for_each(|(a, b)| *a += b);
            }
            out(&mut buf);
        }
    }
    taps.iter().for_each(|t| drop(t.client.stop_stream()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_program_does_not_block_the_others() {
        assert_eq!(ready([].into_iter()), 0);
        assert_eq!(ready([480, 960].into_iter()), 480, "gemeinsam im Takt");
        assert_eq!(ready([0, 480].into_iter()), 0, "kurz warten");
        assert_eq!(ready([0, 960].into_iter()), 480, "dann ohne ihn weiter");
        assert_eq!(ready([700].into_iter()), 700);
    }
}

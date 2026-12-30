//! Sortie audio : choix de l'appareil, taille du tampon et niveau affiché.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::Receiver;
use std::sync::{atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, Arc};
use tine73_engine::{Engine, Msg};

#[derive(Default)]
pub struct Meter { pub peak: AtomicU32, pub lost: AtomicBool, /// Plus grand bloc demandé par le système : la vraie taille du tampon sous Windows.
    pub frames: AtomicU32 }

/// cpal référence cette fonction (capture du son système, jamais utilisée ici), absente avant macOS 14.2 :
/// la définir localement permet à l'application de s'ouvrir sur les versions antérieures.
#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn AudioHardwareDestroyProcessTap(_tap: u32) -> i32 { -4 }

pub struct Audio { _stream: cpal::Stream, pub name: String, pub rate: u32, pub buffer: Option<u32> }

#[allow(deprecated)] // Device::name
fn name(d: &cpal::Device) -> String { d.name().unwrap_or_default() }

pub fn outputs() -> Vec<String> {
    cpal::default_host().output_devices().map(|d| d.map(|d| name(&d)).filter(|n| !n.is_empty()).collect()).unwrap_or_default()
}
pub fn default_output() -> Option<String> { cpal::default_host().default_output_device().map(|d| name(&d)) }

pub fn open(want: Option<&str>, buffer: u32, rx: Receiver<Msg>, m: Arc<Meter>) -> Result<Audio, String> {
    let host = cpal::default_host();
    let dev = want.and_then(|w| host.output_devices().ok()?.find(|d| name(d) == w)).or_else(|| host.default_output_device()).ok_or("aucune sortie audio trouvée")?;
    let sup = dev.default_output_config().map_err(|e| e.to_string())?;
    let fmt = sup.sample_format();
    let plain = sup.config();
    let mut cfg = plain.clone();
    let mut size = None;
    if let cpal::SupportedBufferSize::Range { min, max } = sup.buffer_size() {
        let n = buffer.clamp(*min, *max);
        cfg.buffer_size = cpal::BufferSize::Fixed(n);
        size = Some(n);
    }
    let build = |cfg: &cpal::StreamConfig| match fmt {
        cpal::SampleFormat::F32 => stream::<f32>(&dev, cfg, rx.clone(), m.clone()),
        cpal::SampleFormat::I16 => stream::<i16>(&dev, cfg, rx.clone(), m.clone()),
        cpal::SampleFormat::I32 => stream::<i32>(&dev, cfg, rx.clone(), m.clone()),
        f => Err(format!("format audio non géré : {f}")),
    };
    let s = match build(&cfg) { Ok(s) => s, Err(_) => { size = None; build(&plain)? } };
    s.play().map_err(|e| e.to_string())?;
    Ok(Audio { _stream: s, name: name(&dev), rate: plain.sample_rate, buffer: size })
}

fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(dev: &cpal::Device, cfg: &cpal::StreamConfig, rx: Receiver<Msg>, m: Arc<Meter>) -> Result<cpal::Stream, String> {
    let ch = cfg.channels as usize;
    let mut eng = Engine::new(cfg.sample_rate as f32);
    let mut buf = [0.0f32; 512];
    let err = m.clone();
    dev.build_output_stream(cfg, move |out: &mut [T], _| {
        m.frames.fetch_max((out.len() / ch) as u32, Relaxed);
        while let Ok(x) = rx.try_recv() { eng.handle(x); }
        let mut peak = f32::from_bits(m.peak.load(Relaxed));
        for part in out.chunks_mut(256 * ch) {
            let n = part.len() / ch;
            eng.render(&mut buf[..n * 2]);
            for (i, fr) in part.chunks_mut(ch).enumerate() {
                let (l, r) = (buf[i * 2], buf[i * 2 + 1]);
                peak = peak.max(l.abs()).max(r.abs());
                if ch == 1 { fr[0] = T::from_sample((l + r) * 0.5); continue; }
                for (c, s) in fr.iter_mut().enumerate() { *s = T::from_sample(match c { 0 => l, 1 => r, _ => 0.0 }); }
            }
        }
        // Remis à zéro par l'interface à chaque lecture.
        m.peak.store(peak.to_bits(), Relaxed);
    }, move |_| err.lost.store(true, Relaxed), None).map_err(|e| e.to_string())
}

// many <model> <lines.tsv: name \t voice|none \t seed \t temp \t text> <out dir>
use ptts::checkpoint::{Checkpoint, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, SpeechOptions};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let c = Checkpoint::resolve(&a[1], ResolveOptions { quant: Quant::Q80, weights: None })?;
    let mut b = c.builder(Lang::En).device(DeviceKind::Cpu);
    for f in std::fs::read_dir(&a[4])? { let p = f?.path(); b = b.add_voice(p.file_stem().unwrap().to_string_lossy().into_owned(), p); }
    let mut with = b.build()?;
    c.register_voices(&mut with);
    for l in std::fs::read_to_string(&a[2])?.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let out = format!("{}/{}.wav", a[3], f[0]);
        if std::path::Path::new(&out).exists() { continue }
        let o = SpeechOptions::default().seed(f[2].parse()?).temperature(f[3].parse()?);
        let (t, o) = (&with, o.voice(f[1]));
        match t.say_with(f[4], &o) {
            Ok(pcm) => ptts::wav::write_wav_file(&out, &pcm, t.sample_rate())?,
            Err(e) => eprintln!("{l}: {e}"),
        }
    }
    Ok(())
}

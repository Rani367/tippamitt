// How long until the words are there, when the sound of the name arrives all at once and the rest in real time.
// lag <dictation|transcriber> <seconds of the clip that are there at once> file...
import Speech
import AVFoundation
@main struct M { static func main() async throws {
  var a = Array(CommandLine.arguments.dropFirst()); let kind = a.removeFirst()
  for spec in a { let q = spec.split(separator: "@"); let f = String(q[0]); let at = Double(q[1])!
    let file = try AVAudioFile(forReading: URL(fileURLWithPath: f)); let n = AVAudioFrameCount(file.length)
    let b = AVAudioPCMBuffer(pcmFormat: AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: true)!, frameCapacity: n)!
    let ff = try AVAudioFile(forReading: URL(fileURLWithPath: f), commonFormat: .pcmFormatInt16, interleaved: true); try ff.read(into: b)
    let (s, c) = AsyncStream<AnalyzerInput>.makeStream()
    let l = Locale(identifier: "en-US"); let mod: any SpeechModule; let t0 = Date(); nonisolated(unsafe) var out: [String] = []; nonisolated(unsafe) var live = ""; nonisolated(unsafe) var asked = 0; var done = false
    let task: Task<Void, Error>
    if kind == "dictation" { let m = DictationTranscriber(locale: l, contentHints: [.shortForm], transcriptionOptions: [.punctuation], reportingOptions: [.volatileResults], attributeOptions: []); mod = m; task = Task { for try await r in m.results { out.append("\(Int(Date().timeIntervalSince(t0)*1000)):\(String(r.text.characters))") } } }
    else { let m = SpeechTranscriber(locale: l, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [.audioTimeRange]); mod = m; task = Task { for try await r in m.results { let ms = Int(Date().timeIntervalSince(t0)*1000); if r.isFinal { out.append("\(ms):FINAL " + r.text.runs.compactMap { u in u.audioTimeRange.map { "\(String(r.text[u.range].characters))=\(String(format: "%.2f", $0.end.seconds))" } }.joined(separator: " ")) } else { live = String(r.text.characters); if live.count > 7, asked == 0 { asked = ms } } } } }
    let an = SpeechAnalyzer(modules: [mod], options: .init(priority: .userInitiated, modelRetention: .processLifetime)); try await an.start(inputSequence: s)
    func part(_ from: Int, _ to: Int) { let k = to - from; guard k > 0 else { return }; let p = AVAudioPCMBuffer(pcmFormat: b.format, frameCapacity: AVAudioFrameCount(k))!; p.frameLength = AVAudioFrameCount(k); p.int16ChannelData![0].update(from: b.int16ChannelData![0] + from, count: k); c.yield(AnalyzerInput(buffer: p)) }
    var i = min(Int(at*16000), Int(n)); part(0, i)
    while i < Int(n) { try await Task.sleep(for: .milliseconds(100)); if asked > 0, !done { done = true; let q = Date(); try await an.finalize(through: nil); out.append("asked at \(asked), finalize took \(Int(Date().timeIntervalSince(q)*1000)) ms (live: \(live))") }; let j = min(i+1600, Int(n)); part(i, j); i = j }
    c.finish(); try await an.finalizeAndFinishThroughEndOfInput(); try await task.value
    print(f.split(separator: "/").last!, "|", out.prefix(5).joined(separator: " / "))
  }
}}

import Speech
import AVFoundation
final class R: @unchecked Sendable { var w: [String] = [] }
@main struct M { static func main() async throws {
  for f in CommandLine.arguments.dropFirst() {
    let file = try AVAudioFile(forReading: URL(fileURLWithPath: f)); let m = SpeechTranscriber(locale: Locale(identifier: "en-US"), transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [.audioTimeRange])
    let an = SpeechAnalyzer(modules: [m], options: .init(priority: .userInitiated, modelRetention: .processLifetime)); let r = R()
    let t = Task { for try await x in m.results { r.w.append(x.isFinal ? "\nFINAL" : "\nlive"); for u in x.text.runs { let s = String(x.text[u.range].characters).trimmingCharacters(in: .whitespaces); if let q = u.audioTimeRange, !s.isEmpty { r.w.append("\(s)=\(String(format: "%.2f", q.start.seconds))-\(String(format: "%.2f", q.end.seconds))") } } } }
    if let e = try await an.analyzeSequence(from: file) { try await an.finalizeAndFinish(through: e) } else { await an.cancelAndFinishNow() }
    try await t.value; print("\(f)\t\(r.w.joined(separator: "\t"))")
  }
}}

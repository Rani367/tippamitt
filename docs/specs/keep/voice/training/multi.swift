import Speech
import AVFoundation
final class Box: @unchecked Sendable { var t = "", c = 0.0, n = 0, first: Double? }
@main struct M { static func main() async throws {
  let files = Array(CommandLine.arguments.dropFirst())
  func dict(_ l: String) -> DictationTranscriber { DictationTranscriber(locale: Locale(identifier:l), contentHints:[.shortForm], transcriptionOptions:[.punctuation], reportingOptions:[.volatileResults], attributeOptions:[.transcriptionConfidence]) }
  for locales in [["en-US"],["en-US","en-GB"],["en-US"],["en-US","en-GB"]] {
    var tot = 0.0, worst = 0.0
    for f in files {
      let file = try AVAudioFile(forReading: URL(fileURLWithPath: f))
      let mods = locales.map(dict); let boxes = locales.map { _ in Box() }
      let an = SpeechAnalyzer(modules: mods, options: .init(priority:.userInitiated, modelRetention:.processLifetime))
      let tasks = zip(mods, boxes).map { m, b in Task { for try await r in m.results { b.t = String(r.text.characters); b.c = 0; b.n = 0; if b.first == nil { b.first = 1 }; for x in r.text.runs { if let c = x.transcriptionConfidence { b.c += c; b.n += 1 } } } } }
      let t = Date()
      if let e = try await an.analyzeSequence(from: file) { try await an.finalizeAndFinish(through: e) } else { await an.cancelAndFinishNow() }
      for x in tasks { try await x.value }
      let ms = Date().timeIntervalSince(t)*1000; tot += ms; worst = max(worst, ms)
      if f == files[0] { print(locales, zip(locales, boxes).map { "\($0): \($1.t) \(String(format:"%.2f", $1.c/Double(max(1,$1.n))))" }) }
    }
    print(locales, "mean", Int(tot/Double(files.count)), "ms, worst", Int(worst))
  }
}}

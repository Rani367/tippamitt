// asr <dictation|transcriber> <locale> [--ctx words] files... -> tsv: file, seconds, ms, conf, text
import Speech
import AVFoundation
final class Acc: @unchecked Sendable { var text=""; var cs:[(Double,Int)]=[]; func add(_ s: AttributedString, _ c:(AttributedString.Runs.Run)->Double?) { text += String(s.characters); for r in s.runs { if let v = c(r) { cs.append((v, s[r.range].characters.count)) } } } }
@main struct M { static func main() async throws {
  var a = Array(CommandLine.arguments.dropFirst())
  let kind = a.removeFirst(), loc = Locale(identifier: a.removeFirst())
  var ctx:[String] = []
  if a.first == "--ctx" { a.removeFirst(); ctx = a.removeFirst().split(separator:"|").map(String.init) }
  if a.first == "@" { a = try! String(contentsOfFile: a[1], encoding:.utf8).split(separator:"\n").map(String.init) }
  for f in a {
    do {
      let file = try AVAudioFile(forReading: URL(fileURLWithPath: f))
      let secs = Double(file.length)/file.processingFormat.sampleRate
      let t = Date(); 
      let k = Acc()
      if kind == "dictation" {
        let m = DictationTranscriber(locale: loc, contentHints:[.shortForm], transcriptionOptions:[.punctuation], reportingOptions:[], attributeOptions:[.transcriptionConfidence])
        let an = SpeechAnalyzer(modules:[m], options:.init(priority:.userInitiated, modelRetention:.processLifetime))
        if !ctx.isEmpty { let c = AnalysisContext(); c.contextualStrings[.general] = ctx; try await an.setContext(c) }
        async let r: Void = { for try await x in m.results { k.add(x.text){$0.transcriptionConfidence} } }()
        if let e = try await an.analyzeSequence(from: file) { try await an.finalizeAndFinish(through: e) } else { await an.cancelAndFinishNow() }
        try await r
      } else {
        let m = SpeechTranscriber(locale: loc, transcriptionOptions:[], reportingOptions:[], attributeOptions:[.transcriptionConfidence])
        let an = SpeechAnalyzer(modules:[m], options:.init(priority:.userInitiated, modelRetention:.processLifetime))
        async let r: Void = { for try await x in m.results { k.add(x.text){$0.transcriptionConfidence} } }()
        if let e = try await an.analyzeSequence(from: file) { try await an.finalizeAndFinish(through: e) } else { await an.cancelAndFinishNow() }
        try await r
      }
      let text = k.text, cs = k.cs; let n = cs.reduce(0){$0+$1.1}; let conf = n > 0 ? cs.reduce(0){$0+$1.0*Double($1.1)}/Double(n) : 0
      print("\(f)\t\(String(format:"%.2f",secs))\t\(Int(Date().timeIntervalSince(t)*1000))\t\(String(format:"%.3f",conf))\t\(text.replacingOccurrences(of:"\n",with:" "))")
    } catch { print("\(f)\t0\t0\t0\tERROR \(error)") }
  }
}}

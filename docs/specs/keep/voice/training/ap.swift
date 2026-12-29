import AVFoundation
// ap <voice id> <lines> <out dir>
let a = CommandLine.arguments
let lines = try! String(contentsOfFile: a[2], encoding: .utf8).split(separator: "\n").map(String.init)
let s = AVSpeechSynthesizer(); var i = 0
func next() {
  guard i < lines.count else { exit(0) }
  let u = AVSpeechUtterance(string: lines[i]); u.voice = AVSpeechSynthesisVoice(identifier: a[1]); let t = Date(); var first: Double?; var file: AVAudioFile?; var n = 0; var last = Date(); let k = i
  s.write(u) { b in
    guard let p = b as? AVAudioPCMBuffer, p.frameLength > 0 else { return }
    if first == nil { first = Date().timeIntervalSince(t); file = try? AVAudioFile(forWriting: URL(fileURLWithPath: "\(a[3])/\(k).wav"), settings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: p.format.sampleRate, AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 16], commonFormat: p.format.commonFormat, interleaved: p.format.isInterleaved) }
    try? file?.write(from: p); n += Int(p.frameLength); last = Date()
  }
  Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { tm in if first != nil && Date().timeIntervalSince(last) > 0.6 { tm.invalidate(); print("\(k) first \(Int(first!*1000)) ms total \(Int(last.timeIntervalSince(t)*1000)) ms frames \(n)"); file = nil; i += 1; next() } }
}
next(); RunLoop.main.run(until: Date().addingTimeInterval(200))

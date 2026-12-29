import Speech
import AVFoundation
@main struct M { static func main() async {
  let d = await DictationTranscriber.supportedLocales.map{$0.identifier(.bcp47)}.sorted()
  let di = await DictationTranscriber.installedLocales.map{$0.identifier(.bcp47)}.sorted()
  let s = await SpeechTranscriber.supportedLocales.map{$0.identifier(.bcp47)}.sorted()
  let si = await SpeechTranscriber.installedLocales.map{$0.identifier(.bcp47)}.sorted()
  print("dictation supported \(d.count):", d.joined(separator:" "))
  print("dictation installed \(di.count):", di.joined(separator:" "))
  print("transcriber supported \(s.count):", s.joined(separator:" "))
  print("transcriber installed \(si.count):", si.joined(separator:" "))
  print("max reserved", AssetInventory.maximumReservedLocales, "reserved", await AssetInventory.reservedLocales.map{$0.identifier(.bcp47)})
  let legacy = SFSpeechRecognizer.supportedLocales().map{$0.identifier(.bcp47)}.sorted()
  print("SF supported \(legacy.count):", legacy.joined(separator:" "))
  print("SF on-device:", legacy.filter{ SFSpeechRecognizer(locale: Locale(identifier:$0))?.supportsOnDeviceRecognition == true }.joined(separator:" "))
  for l in ["en-US","he-IL","ar-SA","ar-001","es-ES","fr-FR","de-DE","ja-JP","pt-BR","it-IT","zh-CN"] {
    let loc = Locale(identifier:l)
    let a = await DictationTranscriber.supportedLocale(equivalentTo: loc)?.identifier(.bcp47) ?? "-"
    let b = await SpeechTranscriber.supportedLocale(equivalentTo: loc)?.identifier(.bcp47) ?? "-"
    var st = "-"
    if let k = await DictationTranscriber.supportedLocale(equivalentTo: loc) { st = "\(await AssetInventory.status(forModules:[DictationTranscriber(locale:k,preset:.shortDictation)]))" }
    var st2 = "-"
    if let k = await SpeechTranscriber.supportedLocale(equivalentTo: loc) { st2 = "\(await AssetInventory.status(forModules:[SpeechTranscriber(locale:k,preset:.transcription)]))" }
    print(l,"dict",a,st,"trans",b,st2)
  }
  print("preferred", Locale.preferredLanguages, Locale.current.identifier)
  var by:[String:[Int:Int]] = [:]
  for v in AVSpeechSynthesisVoice.speechVoices() { by[v.language, default:[:]][v.quality.rawValue, default:0] += 1 }
  for k in by.keys.sorted() { print("voice",k,by[k]!.sorted{$0.key<$1.key}.map{"q\($0.key)=\($0.value)"}.joined(separator:" "), AVSpeechSynthesisVoice(language:k)?.identifier ?? "-") }
}}

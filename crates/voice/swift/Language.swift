import NaturalLanguage

/// Which of `languages` a text is in, and how sure that is, from 0 to 1. Those in `likely` need less to be believed. Writes
/// the code, such as `he`, into `code`, which has room for `capacity` bytes. Returns 0 if it cannot tell.
@_cdecl("sky_language_of")
public func languageOf(
    _ text: UnsafePointer<CChar>,
    _ languages: UnsafePointer<CChar>,
    _ likely: UnsafePointer<CChar>,
    _ code: UnsafeMutablePointer<CChar>,
    _ capacity: Int
) -> Float {
    let recognizer = NLLanguageRecognizer()
    let all = lines(languages).map(NLLanguage.init(rawValue:))
    recognizer.languageConstraints = all
    // A hint is a weight, and nothing without one is looked at.
    let first = lines(likely).map(NLLanguage.init(rawValue:))
    recognizer.languageHints = Dictionary(uniqueKeysWithValues: Set(all).map { ($0, first.contains($0) ? 1.0 : 0.1) })
    recognizer.processString(string(text))
    guard let (best, sure) = recognizer.languageHypotheses(withMaximum: 1).first,
        best.rawValue.utf8.count < capacity
    else { return 0 }
    strlcpy(code, best.rawValue, capacity)
    return Float(sure)
}

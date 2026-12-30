import AVFoundation
import Speech

let speechRate = 16_000.0

/// One utterance: audio goes in, text comes out through a `TextSink`.
protocol Utterance: AnyObject {
    func feed(_ samples: UnsafeBufferPointer<Float>)
    /// No more audio. The sink receives `done` or `failed` later.
    func finish()
    /// Throw the utterance away.
    func cancel()
}

/// Values match `Readiness` in src/recognizer/apple.rs.
enum Readiness: Int32 {
    case ready = 0
    case missingLanguage = 1
    case unsupported = 2
    case needsPermission = 3
    case failed = 4
}

struct BridgeError: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

private final class Answer<T>: @unchecked Sendable {
    var value: T
    init(_ value: T) { self.value = value }
}

/// Waits for an answer that only async code can give. Never call it from async code.
func blocking<T>(_ otherwise: T, _ work: @escaping @Sendable () async -> T) -> T {
    let answer = Answer(otherwise)
    let answered = DispatchSemaphore(value: 0)
    Task.detached(priority: .userInitiated) {
        answer.value = await work()
        answered.signal()
    }
    answered.wait()
    return answer.value
}

/// Checks the on-device recognisers and loads their models. Ready if one of the languages is. Blocks, and never starts a
/// download.
@_cdecl("sky_asr_prepare")
public func asrPrepare(_ languages: UnsafePointer<CChar>) -> Int32 {
    let locales = lines(languages).map(Locale.init(identifier:))
    guard #available(macOS 26.0, *) else {
        let all = locales.map(LegacyUtterance.readiness)
        return (all.contains(.ready) ? .ready : all.first ?? .unsupported).rawValue
    }
    return blocking(.failed) { await AnalyzerUtterance.prepare(locales) }.rawValue
}

/// Lets go of the models that were kept for the next time. Blocks.
@_cdecl("sky_asr_let_go")
public func asrLetGo() {
    // The older recogniser keeps nothing in here.
    guard #available(macOS 26.0, *) else { return }
    blocking(()) { await SpeechModels.endRetention() }
}

/// Calls `found` at once for each language: its place in the list, its `Readiness`, and the code that macOS has for it, such
/// as `en-US` for `en-IL`. Loads nothing. Blocks.
@_cdecl("sky_asr_languages")
public func asrLanguages(
    _ languages: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer,
    _ found: @convention(c) (UnsafeMutableRawPointer, Int32, Int32, UnsafePointer<UInt8>, Int) -> Void
) {
    let locales = lines(languages).map(Locale.init(identifier:))
    let all: [(Readiness, String)]
    if #available(macOS 26.0, *) {
        all = blocking([]) {
            var all: [(Readiness, String)] = []
            for locale in locales { all.append(await AnalyzerUtterance.look(up: locale)) }
            return all
        }
    } else {
        all = locales.map { (LegacyUtterance.readiness($0), $0.identifier(.bcp47)) }
    }
    for (index, (readiness, code)) in all.enumerated() {
        withBytes(code) { found(context, Int32(index), readiness.rawValue, $0, $1) }
    }
}

/// Lets macOS fetch the language from Apple, and waits until it is there. Returns a `Readiness`.
@_cdecl("sky_asr_install")
public func asrInstall(_ language: UnsafePointer<CChar>) -> Int32 {
    let locale = Locale(identifier: string(language))
    guard #available(macOS 26.0, *) else { return LegacyUtterance.readiness(locale).rawValue }
    return blocking(.failed) { await AnalyzerUtterance.install(locale) }.rawValue
}

/// `languages` and `vocabulary` are newline-separated. Takes ownership of `context`, even when it returns nil.
@_cdecl("sky_asr_open")
public func asrOpen(
    _ languages: UnsafePointer<CChar>,
    _ vocabulary: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer,
    _ emit: @escaping TextCallback,
    _ release: @escaping ReleaseCallback
) -> UnsafeMutableRawPointer? {
    let sink = TextSink(context: context, emit: emit, release: release)
    let locales = lines(languages).map(Locale.init(identifier:))
    let words = lines(vocabulary)
    let utterance: Utterance?
    if #available(macOS 26.0, *) {
        utterance = AnalyzerUtterance(locales: locales, vocabulary: words, sink: sink)
    } else {
        utterance = LegacyUtterance(locales: locales, vocabulary: words, sink: sink)
    }
    return utterance.map { Unmanaged.passRetained(Box($0)).toOpaque() }
}

/// Gives a protocol value a single class to retain across the C boundary.
private final class Box {
    let utterance: Utterance
    init(_ utterance: Utterance) { self.utterance = utterance }
}

@_cdecl("sky_asr_feed")
public func asrFeed(_ handle: UnsafeMutableRawPointer, _ samples: UnsafePointer<Float>, _ count: Int) {
    let box = Unmanaged<Box>.fromOpaque(handle).takeUnretainedValue()
    box.utterance.feed(UnsafeBufferPointer(start: samples, count: count))
}

@_cdecl("sky_asr_finish")
public func asrFinish(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Box>.fromOpaque(handle).takeUnretainedValue().utterance.finish()
}

/// Cancels whatever is still running and frees the handle.
@_cdecl("sky_asr_close")
public func asrClose(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Box>.fromOpaque(handle).takeRetainedValue().utterance.cancel()
}

/// Copies mono samples into a buffer of `format`, which must be 16 kHz mono Int16 or Float32.
func pcmBuffer(_ samples: UnsafeBufferPointer<Float>, _ format: AVAudioFormat) -> AVAudioPCMBuffer? {
    let frames = AVAudioFrameCount(samples.count)
    guard frames > 0, let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames) else { return nil }
    buffer.frameLength = frames
    if let channel = buffer.int16ChannelData?[0] {
        for (index, sample) in samples.enumerated() {
            channel[index] = Int16(max(-1, min(1, sample)) * Float(Int16.max))
        }
    } else if let channel = buffer.floatChannelData?[0], let base = samples.baseAddress {
        channel.update(from: base, count: samples.count)
    } else {
        return nil
    }
    return buffer
}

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

private final class Answer: @unchecked Sendable {
    var value = Readiness.failed
}

/// Checks the on-device recogniser and loads its model. Blocks, and never starts a download.
@_cdecl("sky_asr_prepare")
public func asrPrepare(_ locale: UnsafePointer<CChar>) -> Int32 {
    let locale = Locale(identifier: string(locale))
    guard #available(macOS 26.0, *) else {
        return LegacyUtterance.readiness(locale).rawValue
    }
    let answer = Answer()
    let answered = DispatchSemaphore(value: 0)
    Task.detached(priority: .userInitiated) {
        answer.value = await AnalyzerUtterance.prepare(locale)
        answered.signal()
    }
    answered.wait()
    return answer.value.rawValue
}

/// `vocabulary` is newline-separated. Takes ownership of `context`, even when it returns nil.
@_cdecl("sky_asr_open")
public func asrOpen(
    _ locale: UnsafePointer<CChar>,
    _ vocabulary: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer,
    _ emit: @escaping TextCallback,
    _ release: @escaping ReleaseCallback
) -> UnsafeMutableRawPointer? {
    let sink = TextSink(context: context, emit: emit, release: release)
    let locale = Locale(identifier: string(locale))
    let words = string(vocabulary).split(separator: "\n").map(String.init)
    let utterance: Utterance?
    if #available(macOS 26.0, *) {
        utterance = AnalyzerUtterance(locale: locale, vocabulary: words, sink: sink)
    } else {
        utterance = LegacyUtterance(locale: locale, vocabulary: words, sink: sink)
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

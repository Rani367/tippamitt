import AVFoundation

/// Values match `Kind` in src/speaker/apple.rs.
private enum AudioKind: Int32 {
    case samples = 0
    case done = 1
}

private final class AudioSink: @unchecked Sendable {
    private let context: UnsafeMutableRawPointer
    private let emit: AudioCallback
    private let release: ReleaseCallback

    init(context: UnsafeMutableRawPointer, emit: @escaping AudioCallback, release: @escaping ReleaseCallback) {
        self.context = context
        self.emit = emit
        self.release = release
    }

    func send(_ pcm: AVAudioPCMBuffer) {
        let frames = Int(pcm.frameLength)
        let step = pcm.stride
        let samples: [Float]
        if let data = pcm.floatChannelData?[0] {
            samples = (0..<frames).map { data[$0 * step] }
        } else if let data = pcm.int16ChannelData?[0] {
            samples = (0..<frames).map { Float(data[$0 * step]) / 32_768 }
        } else if let data = pcm.int32ChannelData?[0] {
            samples = (0..<frames).map { Float(data[$0 * step]) / 2_147_483_648 }
        } else {
            return
        }
        emit(context, AudioKind.samples.rawValue, samples, frames, pcm.format.sampleRate)
    }

    func done() { emit(context, AudioKind.done.rawValue, nil, 0, 0) }

    deinit { release(context) }
}

private struct Job {
    let utterance: AVSpeechUtterance
    let sink: AudioSink
}

/// Tells when AVSpeechSynthesizer is through with an utterance. The documented sign is an empty
/// buffer, but macOS 27.3 sends none and only lets go of the callback. Either one counts, once.
private final class Finish: @unchecked Sendable {
    private let lock = NSLock()
    private var action: (() -> Void)?

    init(_ action: @escaping () -> Void) { self.action = action }

    func fire() {
        let action = lock.withLock {
            defer { self.action = nil }
            return self.action
        }
        action?()
    }

    deinit { fire() }
}

/// The best voice for each language, looked up once. Only used on one queue.
private struct Voices {
    private var known: [String: String] = [:]

    /// `language` is an identifier such as `he-IL`. Returns nil for an empty one and for a language without a voice, and then
    /// the system uses its own.
    mutating func best(for language: String) -> AVSpeechSynthesisVoice? {
        if language.isEmpty { return nil }
        if let voice = known[language] { return AVSpeechSynthesisVoice(identifier: voice) }
        let wanted = Locale.Language(identifier: language)
        // Chinese and Portuguese are spoken in more than one way, so the region decides, and then the quality.
        let usual = Locale.Language(identifier: wanted.languageCode?.identifier ?? "").maximalIdentifier
        let regions = [wanted.region, Locale.Language(identifier: usual).region]
        func worth(_ voice: AVSpeechSynthesisVoice) -> (Int, Int, Int) {
            let region = Locale.Language(identifier: voice.language).region
            let place = regions.firstIndex { $0 != nil && $0 == region }.map { regions.count - $0 } ?? 0
            let isUsual = AVSpeechSynthesisVoice(language: voice.language)?.identifier == voice.identifier
            return (place, voice.quality.rawValue, isUsual ? 1 : 0)
        }
        let voice = AVSpeechSynthesisVoice.speechVoices()
            .filter { Locale.Language(identifier: $0.language).languageCode == wanted.languageCode }
            .filter { !Self.isOdd($0) }
            .map { ($0, worth($0)) }
            .max { $0.1 < $1.1 }?.0
        known[language] = voice?.identifier
        return voice
    }

    /// Robots and jokes.
    private static func isOdd(_ voice: AVSpeechSynthesisVoice) -> Bool {
        voice.identifier.hasPrefix("com.apple.eloquence.")
            || voice.identifier.hasPrefix("com.apple.speech.synthesis.voice.")
    }
}

/// Renders speech to memory. It never plays anything itself. State is only touched on `queue`.
private final class Synthesizer: @unchecked Sendable {
    private let engine = AVSpeechSynthesizer()
    private let queue = DispatchQueue(label: "voice.synthesizer", qos: .userInitiated)
    private var voices = Voices()
    private var waiting: [Job] = []
    /// Identifies the utterance being rendered.
    private var current: UUID?
    /// One that was stopped and has not let go yet. Another `write` before that would lose its audio.
    private var ending: UUID?

    func render(_ text: String, language: String, rate: Float, sink: AudioSink) {
        queue.async { [self] in
            let utterance = AVSpeechUtterance(string: text)
            if let voice = voices.best(for: language) { utterance.voice = voice }
            utterance.rate = AVSpeechUtteranceDefaultSpeechRate * rate
            waiting.append(Job(utterance: utterance, sink: sink))
            startNext()
        }
    }

    func stop() {
        queue.async { [self] in
            waiting.removeAll()
            guard let id = current else { return }
            (current, ending) = (nil, id)
            _ = engine.stopSpeaking(at: .immediate)
            // In case it never lets go.
            queue.asyncAfter(deadline: .now() + 0.5) { [weak self] in self?.finished(id) }
        }
    }

    /// One at a time: a second `write` during the first makes the first one lose its audio.
    private func startNext() {
        guard current == nil, ending == nil, !waiting.isEmpty else { return }
        let (job, id) = (waiting.removeFirst(), UUID())
        current = id
        let finish = Finish { [weak self] in
            job.sink.done()
            self?.finished(id)
        }
        engine.write(job.utterance) { buffer in
            if let pcm = buffer as? AVAudioPCMBuffer, pcm.frameLength > 0 {
                job.sink.send(pcm)
            } else {
                finish.fire()
            }
        }
    }

    private func finished(_ id: UUID) {
        queue.async { [self] in
            if current == id {
                current = nil
            } else if ending == id {
                ending = nil
            } else {
                return
            }
            startNext()
        }
    }
}

@_cdecl("sky_tts_create")
public func ttsCreate() -> UnsafeMutableRawPointer {
    Unmanaged.passRetained(Synthesizer()).toOpaque()
}

/// `language` is an identifier such as `he-IL`, or empty for the system voice. `rate` is a
/// multiple of the normal speed. Takes ownership of `context`.
@_cdecl("sky_tts_render")
public func ttsRender(
    _ handle: UnsafeMutableRawPointer,
    _ text: UnsafePointer<CChar>,
    _ language: UnsafePointer<CChar>,
    _ rate: Float,
    _ context: UnsafeMutableRawPointer,
    _ emit: @escaping AudioCallback,
    _ release: @escaping ReleaseCallback
) {
    let sink = AudioSink(context: context, emit: emit, release: release)
    Unmanaged<Synthesizer>.fromOpaque(handle).takeUnretainedValue()
        .render(string(text), language: string(language), rate: rate, sink: sink)
}

@_cdecl("sky_tts_stop")
public func ttsStop(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Synthesizer>.fromOpaque(handle).takeUnretainedValue().stop()
}

@_cdecl("sky_tts_destroy")
public func ttsDestroy(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Synthesizer>.fromOpaque(handle).takeRetainedValue().stop()
}

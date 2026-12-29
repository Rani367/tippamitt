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

/// Renders speech to memory. It never plays anything itself. State is only touched on `queue`.
private final class Synthesizer: @unchecked Sendable {
    private let engine = AVSpeechSynthesizer()
    private let queue = DispatchQueue(label: "voice.synthesizer", qos: .userInitiated)
    private var waiting: [Job] = []
    /// Identifies the utterance being rendered.
    private var current: UUID?

    func render(_ text: String, voice: String, rate: Float, sink: AudioSink) {
        queue.async { [self] in
            let utterance = AVSpeechUtterance(string: text)
            if !voice.isEmpty {
                utterance.voice = AVSpeechSynthesisVoice(identifier: voice) ?? AVSpeechSynthesisVoice(language: voice)
            }
            utterance.rate = AVSpeechUtteranceDefaultSpeechRate * rate
            waiting.append(Job(utterance: utterance, sink: sink))
            startNext()
        }
    }

    func stop() {
        queue.async { [self] in
            waiting.removeAll()
            current = nil
            _ = engine.stopSpeaking(at: .immediate)
        }
    }

    /// One at a time: a second `write` during the first makes the first one lose its audio.
    private func startNext() {
        guard current == nil, !waiting.isEmpty else { return }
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
            guard current == id else { return }
            current = nil
            startNext()
        }
    }
}

@_cdecl("sky_tts_create")
public func ttsCreate() -> UnsafeMutableRawPointer {
    Unmanaged.passRetained(Synthesizer()).toOpaque()
}

/// `voice` is a voice identifier, a language code, or empty for the system voice. `rate` is a
/// multiple of the normal speed. Takes ownership of `context`.
@_cdecl("sky_tts_render")
public func ttsRender(
    _ handle: UnsafeMutableRawPointer,
    _ text: UnsafePointer<CChar>,
    _ voice: UnsafePointer<CChar>,
    _ rate: Float,
    _ context: UnsafeMutableRawPointer,
    _ emit: @escaping AudioCallback,
    _ release: @escaping ReleaseCallback
) {
    let sink = AudioSink(context: context, emit: emit, release: release)
    Unmanaged<Synthesizer>.fromOpaque(handle).takeUnretainedValue()
        .render(string(text), voice: string(voice), rate: rate, sink: sink)
}

@_cdecl("sky_tts_stop")
public func ttsStop(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Synthesizer>.fromOpaque(handle).takeUnretainedValue().stop()
}

@_cdecl("sky_tts_destroy")
public func ttsDestroy(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Synthesizer>.fromOpaque(handle).takeRetainedValue().stop()
}

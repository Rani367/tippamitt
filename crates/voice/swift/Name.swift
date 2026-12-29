import AVFoundation
import Speech

/// Writes down a few seconds of sound, to see whether they begin with the name. English, whatever the person speaks, and
/// apart from the recogniser of the request.
///
/// SpeechTranscriber and not DictationTranscriber: of 151 clips of the name it wrote something that sounds like it for 124,
/// and the other one for 84.
///
/// The sink gets `tentative` with the text so far, and `committed` with one line for each word: the second at which it ends,
/// a tab, and the word. Only final results know when a word ended.
@available(macOS 26.0, *)
private final class NameCheck: @unchecked Sendable {
    private let input: AsyncStream<AnalyzerInput>.Continuation
    private let format: AVAudioFormat
    private let analyzer: SpeechAnalyzer
    private let work: Task<Void, Never>

    init?(sink: TextSink) {
        guard let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: speechRate, channels: 1, interleaved: true)
        else { return nil }
        let (audio, input) = AsyncStream<AnalyzerInput>.makeStream()
        let ear = Self.ear()
        let analyzer = SpeechAnalyzer(
            modules: [ear], options: .init(priority: .userInitiated, modelRetention: .processLifetime))
        (self.input, self.format, self.analyzer) = (input, format, analyzer)
        work = Task.detached(priority: .userInitiated) {
            do {
                try await analyzer.start(inputSequence: audio)
                for try await result in ear.results {
                    if result.isFinal {
                        sink.send(.committed, Self.words(result.text))
                    } else {
                        sink.send(.tentative, String(result.text.characters))
                    }
                }
                sink.send(.done)
            } catch {
                sink.send(.failed, error.localizedDescription)
            }
        }
    }

    func feed(_ samples: UnsafeBufferPointer<Float>) {
        if let buffer = pcmBuffer(samples, format) { input.yield(AnalyzerInput(buffer: buffer)) }
    }

    /// Asks for a final result now. It comes within 30 ms, and more sound may follow.
    func settle() {
        let analyzer = analyzer
        Task.detached(priority: .userInitiated) { try? await analyzer.finalize(through: nil) }
    }

    func cancel() {
        input.finish()
        work.cancel()
        let analyzer = analyzer
        Task.detached { await analyzer.cancelAndFinishNow() }
    }

    static func ear() -> SpeechTranscriber {
        SpeechTranscriber(
            locale: Locale(identifier: "en-US"),
            transcriptionOptions: [],
            reportingOptions: [.volatileResults, .fastResults],
            attributeOptions: [.audioTimeRange])
    }

    private static func words(_ text: AttributedString) -> String {
        text.runs.compactMap { run in
            guard let time = run.audioTimeRange else { return nil }
            let word = String(text[run.range].characters).trimmingCharacters(in: .whitespacesAndNewlines)
            return word.isEmpty ? nil : "\(time.end.seconds)\t\(word)"
        }.joined(separator: "\n")
    }

    /// Whether the model is here. Fetches it from Apple if it is not.
    static func prepare() async -> Readiness {
        guard await SpeechTranscriber.supportedLocale(equivalentTo: Locale(identifier: "en-US")) != nil else {
            return .unsupported
        }
        do {
            if let request = try await AssetInventory.assetInstallationRequest(supporting: [ear()]) {
                try await request.downloadAndInstall()
            }
        } catch {
            return .failed
        }
        return .ready
    }
}

/// Returns a `Readiness`. Blocks, and may take minutes if macOS has to fetch the model.
@_cdecl("sky_name_prepare")
public func namePrepare() -> Int32 {
    guard #available(macOS 26.0, *) else { return Readiness.unsupported.rawValue }
    return blocking(.failed) { await NameCheck.prepare() }.rawValue
}

/// Takes ownership of `context`, even when it returns nil.
@_cdecl("sky_name_open")
public func nameOpen(
    _ context: UnsafeMutableRawPointer,
    _ emit: @escaping TextCallback,
    _ release: @escaping ReleaseCallback
) -> UnsafeMutableRawPointer? {
    let sink = TextSink(context: context, emit: emit, release: release)
    guard #available(macOS 26.0, *), let check = NameCheck(sink: sink) else { return nil }
    return Unmanaged.passRetained(check).toOpaque()
}

@available(macOS 26.0, *)
private func check(_ handle: UnsafeMutableRawPointer) -> NameCheck {
    Unmanaged<NameCheck>.fromOpaque(handle).takeUnretainedValue()
}

@_cdecl("sky_name_feed")
public func nameFeed(_ handle: UnsafeMutableRawPointer, _ samples: UnsafePointer<Float>, _ count: Int) {
    guard #available(macOS 26.0, *) else { return }
    check(handle).feed(UnsafeBufferPointer(start: samples, count: count))
}

@_cdecl("sky_name_settle")
public func nameSettle(_ handle: UnsafeMutableRawPointer) {
    guard #available(macOS 26.0, *) else { return }
    check(handle).settle()
}

@_cdecl("sky_name_close")
public func nameClose(_ handle: UnsafeMutableRawPointer) {
    guard #available(macOS 26.0, *) else { return }
    Unmanaged<NameCheck>.fromOpaque(handle).takeRetainedValue().cancel()
}

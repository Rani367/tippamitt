import AVFoundation
import Speech

/// One of the two on-device modules of SpeechAnalyzer.
///
/// Dictation comes first, because it is the one that uses the vocabulary. SpeechTranscriber takes the
/// words without an error and ignores them, and it knows fewer names.
@available(macOS 26.0, *)
private enum Ear {
    case dictation(DictationTranscriber)
    case transcriber(SpeechTranscriber)

    /// Only uses what is installed. Returns nil if that is nothing.
    init?(_ locale: Locale) async {
        if let known = await DictationTranscriber.supportedLocale(equivalentTo: locale),
            await DictationTranscriber.installedLocales.contains(where: known.isSame)
        {
            self = .dictation(
                DictationTranscriber(
                    locale: known,
                    contentHints: [.shortForm],
                    transcriptionOptions: [.punctuation],
                    reportingOptions: [.volatileResults],
                    attributeOptions: []))
        } else if let known = await SpeechTranscriber.supportedLocale(equivalentTo: locale),
            // AssetInventory.status reports `supported` for languages that already work, so ask the
            // transcriber itself.
            await SpeechTranscriber.installedLocales.contains(where: known.isSame)
        {
            self = .transcriber(
                SpeechTranscriber(
                    locale: known,
                    transcriptionOptions: [],
                    reportingOptions: [.volatileResults, .fastResults],
                    attributeOptions: []))
        } else {
            return nil
        }
    }

    static func supports(_ locale: Locale) async -> Bool {
        if await DictationTranscriber.supportedLocale(equivalentTo: locale) != nil { return true }
        return await SpeechTranscriber.supportedLocale(equivalentTo: locale) != nil
    }

    var module: any SpeechModule {
        switch self {
        case .dictation(let module): module
        case .transcriber(let module): module
        }
    }

    func report(to sink: TextSink) async throws {
        switch self {
        case .dictation(let module):
            for try await result in module.results {
                sink.send(result.isFinal ? .committed : .tentative, String(result.text.characters))
            }
        case .transcriber(let module):
            for try await result in module.results {
                sink.send(result.isFinal ? .committed : .tentative, String(result.text.characters))
            }
        }
    }
}

extension Locale {
    fileprivate func isSame(_ other: Locale) -> Bool { identifier(.bcp47) == other.identifier(.bcp47) }
}

/// macOS 26 and later.
@available(macOS 26.0, *)
final class AnalyzerUtterance: Utterance {
    private let input: AsyncStream<[Float]>.Continuation
    private let work: Task<Void, Never>

    init(locale: Locale, vocabulary: [String], sink: TextSink) {
        let (audio, input) = AsyncStream<[Float]>.makeStream()
        self.input = input
        work = Task.detached(priority: .userInitiated) {
            do {
                try await Self.run(locale: locale, vocabulary: vocabulary, audio: audio, sink: sink)
                sink.send(.done)
            } catch {
                sink.send(.failed, error.localizedDescription)
            }
        }
    }

    func feed(_ samples: UnsafeBufferPointer<Float>) { input.yield(Array(samples)) }

    func finish() { input.finish() }

    func cancel() {
        work.cancel()
        input.finish()
    }

    private static func run(locale: Locale, vocabulary: [String], audio: AsyncStream<[Float]>, sink: TextSink) async throws {
        guard let ear = await Ear(locale) else {
            throw BridgeError("Speech recognition is not installed for this language.")
        }
        let format = try await inputFormat(ear)
        let analyzer = analyzer(ear)
        if !vocabulary.isEmpty {
            let context = AnalysisContext()
            context.contextualStrings[.general] = vocabulary
            try await analyzer.setContext(context)
        }
        let results = Task { try await ear.report(to: sink) }
        do {
            let buffers = audio.compactMap { samples in
                samples.withUnsafeBufferPointer { pcmBuffer($0, format) }.map { AnalyzerInput(buffer: $0) }
            }
            let end = try await analyzer.analyzeSequence(buffers)
            try Task.checkCancellation()
            guard end != nil else {
                // Without any audio the results never end by themselves.
                results.cancel()
                await analyzer.cancelAndFinishNow()
                return
            }
            try await analyzer.finalizeAndFinishThroughEndOfInput()
            try await results.value
        } catch {
            results.cancel()
            await analyzer.cancelAndFinishNow()
            throw error
        }
    }

    static func prepare(_ locale: Locale) async -> Readiness {
        guard let ear = await Ear(locale) else {
            return await Ear.supports(locale) ? .missingLanguage : .unsupported
        }
        do {
            let format = try await inputFormat(ear)
            let analyzer = analyzer(ear)
            try await analyzer.prepareToAnalyze(in: format)
            await analyzer.cancelAndFinishNow()
            return .ready
        } catch {
            return .failed
        }
    }

    private static func analyzer(_ ear: Ear) -> SpeechAnalyzer {
        SpeechAnalyzer(modules: [ear.module], options: .init(priority: .userInitiated, modelRetention: .processLifetime))
    }

    private static func inputFormat(_ ear: Ear) async throws -> AVAudioFormat {
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [ear.module]) else {
            throw BridgeError("Speech recognition is not installed for this language.")
        }
        guard format.sampleRate == speechRate, format.channelCount == 1 else {
            throw BridgeError("Speech recognition asked for an audio format that is not supported.")
        }
        return format
    }
}
